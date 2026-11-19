//! A printer conversation leases one stream, preserves Telnet order and holds a job's own reply.
use super::{
    core::{PrinterCore, PrinterRecordError, PrinterReply, PrinterStartup},
    job::{DecodedPrinterJob, PrinterDecodeError, PrinterDecoder},
};
use crate::{
    Utf16, WireLimits,
    session::{
        auth::{AuthError, Authentication, Challenge},
        client::SessionTiming,
        replay::{ReplayReader, ReplayScript},
        trace::TraceCapture,
        transport::{Transport, TransportConfig, TransportError, TransportFailure},
    },
    telnet::{
        device_name::DeviceNameEnv,
        engine::{TelnetEngine, WireEvent},
        options::TelnetOptions,
    },
    terminal_type::printer_declaration,
};
use std::{collections::VecDeque, fmt, num::NonZeroUsize};
use tokio::time::{self, Instant};
use ts5250_scs::model::ScsLimits;

const READ_BYTES: usize = 8192;

/// The printer's socket has its own negotiated device and job. Device text is not diagnostic data.
pub struct PrinterOptions {
    pub ccsid: u32,
    pub transform_to: Option<Utf16>,
    pub device_name: Option<Utf16>,
    pub device_environment: DeviceNameEnv,
    pub authentication: Option<Authentication>,
    pub wire_limits: WireLimits,
    pub max_job_bytes: NonZeroUsize,
    pub scs_limits: ScsLimits,
}
impl PrinterOptions {
    /// Start with SCS, locally assigned budgets, and no credentials or requested device name.
    pub fn new(ccsid: u32) -> Self {
        Self {
            ccsid,
            transform_to: None,
            device_name: None,
            device_environment: DeviceNameEnv::default(),
            authentication: None,
            wire_limits: WireLimits::default(),
            max_job_bytes: const { NonZeroUsize::new(8 * 1024 * 1024).unwrap() },
            scs_limits: ScsLimits::default(),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum PrinterConnectionError {
    Transport(TransportError),
    Record(PrinterRecordError),
    Decode(PrinterDecodeError),
    Authentication(AuthError),
    Wire,
    IncompleteWire,
    ModeInterrupted,
    Timeout,
    HoldLimit,
    JobReplyPending,
    NoJobReply,
    Closed,
}
impl fmt::Display for PrinterConnectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TN5250 printer connection: {self:?}")
    }
}
impl std::error::Error for PrinterConnectionError {}
impl From<TransportError> for PrinterConnectionError {
    fn from(error: TransportError) -> Self {
        Self::Transport(error)
    }
}
impl From<PrinterRecordError> for PrinterConnectionError {
    fn from(error: PrinterRecordError) -> Self {
        Self::Record(error)
    }
}
impl From<PrinterDecodeError> for PrinterConnectionError {
    fn from(error: PrinterDecodeError) -> Self {
        Self::Decode(error)
    }
}

/// A job publication requires its own reply before dispatch can advance past it.
#[derive(Debug)]
pub enum PrinterNotice {
    Startup(PrinterStartup),
    Job(DecodedPrinterJob),
}

pub struct PrinterConversation {
    active: Option<Active>,
    timing: SessionTiming,
}

struct Active {
    transport: Transport,
    wire: TelnetEngine,
    wire_limits: WireLimits,
    core: PrinterCore,
    decoder: PrinterDecoder,
    challenge: Option<Challenge>,
    events: VecDeque<WireEvent>,
    record_mode: bool,
    startup_deadline: Option<Instant>,
    incomplete_since: Option<Instant>,
    last_read_at: Instant,
    pending_reply: Option<PrinterReply>,
}

pub(super) struct HeldInput {
    max_events: usize,
    max_bytes: usize,
    bytes: usize,
}
impl HeldInput {
    fn charge<'a>(
        &mut self,
        count: usize,
        inbound: usize,
        retained: usize,
        mut events: impl Iterator<Item = &'a WireEvent>,
    ) -> Result<(), PrinterConnectionError> {
        if count > self.max_events {
            return Err(PrinterConnectionError::HoldLimit);
        }
        let bytes = self
            .bytes
            .checked_add(inbound)
            .ok_or(PrinterConnectionError::HoldLimit)?;
        self.bytes = events
            .try_fold(bytes, |total, event| {
                let body = match event {
                    WireEvent::Send(body) | WireEvent::Record(body) | WireEvent::NvtText(body) => {
                        body.as_slice().len()
                    }
                    WireEvent::RecordMode(_) | WireEvent::AuthRequest { .. } => 0,
                };
                total.checked_add(size_of::<WireEvent>())?.checked_add(body)
            })
            .filter(|bytes| {
                bytes
                    .checked_add(retained)
                    .is_some_and(|total| total <= self.max_bytes)
            })
            .ok_or(PrinterConnectionError::HoldLimit)?;
        Ok(())
    }
}

impl PrinterConversation {
    /// Validate the printer profile before opening the shared direct TCP or TLS transport.
    pub async fn connect(
        transport: &TransportConfig,
        options: PrinterOptions,
        timing: SessionTiming,
    ) -> Result<Self, PrinterConnectionError> {
        let (conversation, ()) = Self::connect_using(options, timing, async |deadline| {
            Ok((transport.open(deadline).await?, ()))
        })
        .await?;
        Ok(conversation)
    }

    /// Open the normal printer conversation with diagnostics for this connection only.
    pub async fn connect_traced(
        transport: &TransportConfig,
        options: PrinterOptions,
        timing: SessionTiming,
        capture: TraceCapture,
    ) -> Result<Self, PrinterConnectionError> {
        let (conversation, ()) = Self::connect_using(options, timing, async move |deadline| {
            Ok((transport.open_traced(deadline, capture).await?, ()))
        })
        .await?;
        Ok(conversation)
    }

    pub(super) async fn open_replay(
        options: PrinterOptions,
        timing: SessionTiming,
        script: ReplayScript,
        capture: Option<TraceCapture>,
    ) -> Result<(Self, ReplayReader), PrinterConnectionError> {
        Self::connect_using(options, timing, async move |_| {
            Ok(Transport::open_replay(script, capture))
        })
        .await
    }

    async fn connect_using<T>(
        mut options: PrinterOptions,
        timing: SessionTiming,
        open: impl AsyncFnOnce(Instant) -> Result<(Transport, T), TransportError>,
    ) -> Result<(Self, T), PrinterConnectionError> {
        if options.wire_limits.max_input_bytes == 0 {
            return Err(PrinterConnectionError::Wire);
        }
        let declaration = printer_declaration(
            options.ccsid,
            options.transform_to.as_deref(),
            &options.wire_limits,
        )
        .map_err(|_| PrinterConnectionError::Wire)?;
        let decoder = if options.transform_to.is_some() {
            PrinterDecoder::host_transformed()
        } else {
            PrinterDecoder::scs(options.ccsid, options.scs_limits)?
        };
        let mut settings = TelnetOptions::new(declaration.terminal_type.encode_utf16().collect());
        settings.device_name = options.device_name;
        options.device_environment.printer = true;
        settings.device_env = options.device_environment;
        settings.user_vars = declaration.user_vars;
        // ACS omits the display confirmation variable and keyboard declaration (printer research F1).
        settings.send_conf_rec = false;
        let challenge = options.authentication.map(|authentication| {
            let (mode, challenge) = authentication.into_wire();
            settings.auth = mode;
            challenge
        });
        let wire = TelnetEngine::new(settings, options.wire_limits)
            .map_err(|_| PrinterConnectionError::Wire)?
            .with_record_mode_events();
        let now = Instant::now();
        let startup_deadline = now + timing.startup;
        let (transport, extra) = open(startup_deadline).await?;
        let conversation = Self {
            active: Some(Active {
                transport,
                wire,
                wire_limits: options.wire_limits,
                core: PrinterCore::new(options.max_job_bytes),
                decoder,
                challenge,
                events: VecDeque::new(),
                record_mode: false,
                startup_deadline: Some(startup_deadline),
                incomplete_since: None,
                last_read_at: now,
                pending_reply: None,
            }),
            timing,
        };
        Ok((conversation, extra))
    }

    pub fn is_closed(&self) -> bool {
        self.active.is_none()
    }

    #[cfg(test)]
    pub(super) fn use_test_stream(&mut self, stream: tokio::io::DuplexStream) {
        self.active
            .as_mut()
            .expect("open test conversation")
            .transport = Transport::test_stream(stream);
    }

    /// Advance until a startup or job notice. Cancelling an admitted call ends the conversation.
    pub async fn receive(&mut self) -> Result<PrinterNotice, PrinterConnectionError> {
        let active = self.active.as_ref().ok_or(PrinterConnectionError::Closed)?;
        if active.pending_reply.is_some() {
            return Err(PrinterConnectionError::JobReplyPending);
        }
        let mut active = self.active.take().ok_or(PrinterConnectionError::Closed)?;
        let next = active.receive(self.timing).await?;
        self.active = Some(active);
        Ok(next)
    }

    /// Flush the reply that belongs to the preceding job notice before processing later input.
    pub async fn reply_to_job(&mut self) -> Result<(), PrinterConnectionError> {
        let existing = self.active.as_ref().ok_or(PrinterConnectionError::Closed)?;
        let reply = existing
            .pending_reply
            .ok_or(PrinterConnectionError::NoJobReply)?;
        let mut active = self.active.take().ok_or(PrinterConnectionError::Closed)?;
        let deadline = Instant::now() + self.timing.work;
        let deadline = active
            .read_deadline(self.timing)
            .map_or(deadline, |earlier| deadline.min(earlier));
        active.send_reply(reply, deadline).await?;
        active.pending_reply = None;
        self.active = Some(active);
        Ok(())
    }

    /// Close the local stream without sending pending application replies.
    pub async fn close(&mut self) -> Result<(), PrinterConnectionError> {
        if let Some(Active { transport, .. }) = self.active.take() {
            transport.close(Instant::now() + self.timing.close).await?;
        }
        Ok(())
    }

    pub(super) fn begin_hold(
        &self,
        max_events: usize,
        max_bytes: usize,
    ) -> Result<HeldInput, PrinterConnectionError> {
        let active = self.active.as_ref().ok_or(PrinterConnectionError::Closed)?;
        let mut held = HeldInput {
            max_events,
            max_bytes,
            bytes: 0,
        };
        held.charge(
            active.events.len(),
            0,
            active.wire.retained_input_bytes(),
            active.events.iter(),
        )?;
        Ok(held)
    }

    /// Ingest without dispatching anything after the awaiting job. Cancelling an idle read keeps the queue.
    pub(super) async fn observe_hold(
        &mut self,
        held: &mut HeldInput,
        deadline: Instant,
    ) -> Result<(), PrinterConnectionError> {
        let active = self.active.as_mut().ok_or(PrinterConnectionError::Closed)?;
        let deadline = active
            .read_deadline(self.timing)
            .map_or(deadline, |earlier| earlier.min(deadline));
        active.read_wire(Some(deadline), Some(held)).await
    }
}

fn before(deadline: Instant) -> Result<(), PrinterConnectionError> {
    if Instant::now() >= deadline {
        Err(PrinterConnectionError::Timeout)
    } else {
        Ok(())
    }
}

impl Active {
    fn read_deadline(&self, timing: SessionTiming) -> Option<Instant> {
        self.startup_deadline
            .into_iter()
            .chain(self.incomplete_since.map(|started| started + timing.work))
            .min()
    }

    fn record_partial_wire(&mut self) {
        if self.wire.has_incomplete_input() {
            if self.wire.saw_input_boundary() || self.incomplete_since.is_none() {
                self.incomplete_since = Some(self.last_read_at);
            }
        } else {
            self.incomplete_since = None;
        }
    }

    async fn read_wire(
        &mut self,
        deadline: Option<Instant>,
        held: Option<&mut HeldInput>,
    ) -> Result<(), PrinterConnectionError> {
        let mut bytes = [0; READ_BYTES];
        let capacity = READ_BYTES.min(self.wire_limits.max_input_bytes);
        let read = self.transport.read(&mut bytes[..capacity]);
        let received = match deadline {
            Some(deadline) => {
                before(deadline)?;
                let received = time::timeout_at(deadline, read)
                    .await
                    .map_err(|_| PrinterConnectionError::Timeout)?;
                before(deadline)?;
                received
            }
            None => read.await,
        };
        let size = match received {
            Err(error)
                if error.failure == TransportFailure::Eof && self.wire.has_incomplete_input() =>
            {
                return Err(PrinterConnectionError::IncompleteWire);
            }
            result => result?,
        };
        self.last_read_at = Instant::now();
        let events = self
            .wire
            .feed(&bytes[..size])
            .map_err(|_| PrinterConnectionError::Wire)?;
        if let Some(held) = held {
            let count = self
                .events
                .len()
                .checked_add(events.len())
                .ok_or(PrinterConnectionError::HoldLimit)?;
            held.charge(count, size, self.wire.retained_input_bytes(), events.iter())?;
            self.events
                .try_reserve_exact(events.len())
                .map_err(|_| PrinterConnectionError::HoldLimit)?;
            self.events.extend(events);
        } else {
            self.events = events.into();
        }
        self.record_partial_wire();
        Ok(())
    }

    async fn send_reply(
        &mut self,
        reply: PrinterReply,
        deadline: Instant,
    ) -> Result<(), PrinterConnectionError> {
        let bytes = self
            .wire
            .send_record(reply.record())
            .map_err(|_| PrinterConnectionError::Wire)?;
        self.transport.write(&bytes, deadline).await?;
        Ok(())
    }

    async fn receive(
        &mut self,
        timing: SessionTiming,
    ) -> Result<PrinterNotice, PrinterConnectionError> {
        loop {
            let prior = self.read_deadline(timing);
            if self.events.is_empty() {
                self.read_wire(prior, None).await?;
            }
            let work = Instant::now() + timing.work;
            let deadline = prior.map_or(work, |prior| prior.min(work));
            while let Some(event) = self.events.pop_front() {
                before(deadline)?;
                match event {
                    WireEvent::Send(bytes) => {
                        self.transport.write(bytes.as_slice(), deadline).await?
                    }
                    WireEvent::RecordMode(enabled) => {
                        if !enabled && self.startup_deadline.is_none() {
                            return Err(PrinterConnectionError::ModeInterrupted);
                        }
                        self.record_mode = enabled;
                    }
                    WireEvent::NvtText(_) => {}
                    WireEvent::AuthRequest { token, server_seed } => {
                        let challenge = self
                            .challenge
                            .as_mut()
                            .ok_or(PrinterConnectionError::Wire)?;
                        let response = time::timeout_at(deadline, challenge.response(server_seed))
                            .await
                            .map_err(|_| PrinterConnectionError::Timeout)?
                            .map_err(PrinterConnectionError::Authentication)?;
                        before(deadline)?;
                        if !self.events.is_empty() {
                            return Err(PrinterConnectionError::Wire);
                        }
                        self.events = self
                            .wire
                            .complete_auth(token, response)
                            .map_err(|_| PrinterConnectionError::Wire)?
                            .into();
                        self.record_partial_wire();
                    }
                    WireEvent::Record(bytes) => {
                        if !self.record_mode {
                            return Err(PrinterConnectionError::Wire);
                        }
                        let applied = self
                            .core
                            .apply_record(bytes.as_slice(), self.wire.can_retry_device_name())?;
                        if let Some(job) = applied.job {
                            let job = self.decoder.decode(job)?;
                            before(deadline)?;
                            self.pending_reply =
                                Some(applied.reply.ok_or(PrinterConnectionError::Wire)?);
                            return Ok(PrinterNotice::Job(job));
                        }
                        if let Some(reply) = applied.reply {
                            self.send_reply(reply, deadline).await?;
                        }
                        if let Some(startup) = applied.startup {
                            before(deadline)?;
                            if matches!(startup, PrinterStartup::Ready { .. }) {
                                self.startup_deadline = None;
                            }
                            return Ok(PrinterNotice::Startup(startup));
                        }
                    }
                }
            }
        }
    }
}
