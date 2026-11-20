use std::{convert::Infallible, future::pending, ops::ControlFlow, time::Duration};

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    time::{self, Instant},
};
use zeroize::Zeroizing;

use crate::{
    input::{InputError, Prepared},
    session::{Notice, State},
    telnet::WireBytes,
    trace::{Direction, End, Trace},
};

use super::{
    ClientError, ClientFailure, Connection, Failure, Phase,
    config::{Socket, before},
};

const READ_BLOCK: usize = 8192;

enum ReadTiming {
    Absolute(Instant),
    Reply {
        timeout: Duration,
        fallback: Instant,
    },
}

pub(super) struct Transport {
    socket: Option<Socket>,
    end: Option<ClientError>,
    trace: Option<Trace>,
}

impl Transport {
    pub(super) fn new(socket: Socket) -> Self {
        Self {
            socket: Some(socket),
            end: None,
            trace: None,
        }
    }

    pub(super) fn end_reason(&self) -> Option<ClientError> {
        self.end
    }

    pub(super) fn require_open(&self, phase: Phase) -> Result<(), ClientError> {
        if self.socket.is_some() {
            Ok(())
        } else {
            Err(ClientError::local(phase, Failure::Closed))
        }
    }

    fn socket(&mut self, phase: Phase) -> Result<&mut Socket, ClientError> {
        self.socket
            .as_mut()
            .ok_or_else(|| ClientError::local(phase, Failure::Closed))
    }

    pub(super) fn attach_trace(&mut self, trace: Trace) -> Result<Option<Trace>, ClientError> {
        self.require_open(Phase::Read)?;
        if trace.summary().end.is_some() {
            return Err(ClientError::invalid());
        }
        let previous = self.take_trace();
        self.trace = Some(trace);
        Ok(previous)
    }

    pub(super) fn take_trace(&mut self) -> Option<Trace> {
        let mut trace = self.trace.take()?;
        trace.finish(End::Detached);
        Some(trace)
    }

    fn record(&mut self, direction: Direction, bytes: &[u8]) {
        if let Some(trace) = &mut self.trace {
            trace.record(direction, bytes);
        }
    }

    fn retire(&mut self, error: ClientError) {
        self.socket = None;
        self.end = Some(error);
        if let Some(trace) = &mut self.trace {
            let reason = match error.failure {
                Failure::Eof => End::PeerEof,
                Failure::Closed => End::LocalClose,
                Failure::Timeout => End::Timeout,
                Failure::Cancelled => End::Cancelled,
                Failure::Session(_) => End::Protocol,
                _ => End::Transport,
            };
            trace.finish(reason);
        }
    }

    pub(super) async fn reply(
        &mut self,
        reply: WireBytes,
        deadline: Instant,
    ) -> Result<(), ClientError> {
        let mut write = Write::new(self, true)?;
        let result = write.bytes(reply.expose(), deadline).await;
        write.finish(result)
    }
}

impl Connection {
    /// Wait for notices, a final EOF batch, or the deadline. Read timeout
    /// retains a quiet connection. A failed reply returns only prior notices.
    pub async fn poll(&mut self, deadline: Instant) -> Result<Vec<Notice>, ClientFailure> {
        loop {
            match self
                .read_or(ReadTiming::Absolute(deadline), pending::<Infallible>())
                .await?
            {
                ControlFlow::Continue(notices) if !notices.is_empty() || !self.is_open() => {
                    return Ok(notices);
                }
                ControlFlow::Continue(_) => {}
                ControlFlow::Break(never) => match never {},
            }
        }
    }

    /// Process one block even if it produces no notice, or yield before its
    /// read. An interruption that becomes ready during a reply waits for the
    /// next call, so an unread suffix cannot be abandoned by operator input.
    pub async fn service_or<T>(
        &mut self,
        interrupt: impl Future<Output = T>,
        reply_timeout: Duration,
    ) -> Result<ControlFlow<T, Vec<Notice>>, ClientFailure> {
        let fallback = Instant::now()
            .checked_add(reply_timeout)
            .ok_or_else(ClientError::invalid)?;
        self.read_or(
            ReadTiming::Reply {
                timeout: reply_timeout,
                fallback,
            },
            interrupt,
        )
        .await
    }

    async fn read_or<T>(
        &mut self,
        timing: ReadTiming,
        interrupt: impl Future<Output = T>,
    ) -> Result<ControlFlow<T, Vec<Notice>>, ClientFailure> {
        let mut bytes = Zeroizing::new([0; READ_BLOCK]);
        let socket = self.transport.socket(Phase::Read)?;
        let read = async {
            socket
                .read(bytes.as_mut())
                .await
                .map_err(|_| ClientError::local(Phase::Read, Failure::Io))
        };
        let count = tokio::select! {
            biased;
            value = interrupt => return Ok(ControlFlow::Break(value)),
            result = async {
                match timing {
                    ReadTiming::Absolute(deadline) => before(deadline, Phase::Read, read).await,
                    ReadTiming::Reply { .. } => read.await,
                }
            } => result,
        };
        let count = match count {
            Ok(count) => count,
            Err(error) => {
                if error.failure != Failure::Timeout {
                    self.transport.retire(error);
                    self.session.retire();
                }
                return Err(error.into());
            }
        };
        if count == 0 {
            let eof = self.session.finish();
            if let State::Failed(fault) = eof.state {
                let error = ClientError::local(Phase::Read, Failure::Session(fault));
                self.transport.retire(error);
                return Err(ClientFailure {
                    error,
                    notices: eof.notices,
                });
            }
            self.transport
                .retire(ClientError::local(Phase::Read, Failure::Eof));
            return Ok(ControlFlow::Continue(eof.notices));
        }

        let deadline = match timing {
            ReadTiming::Absolute(deadline) => deadline,
            // A representable entry deadline remains safe if the clock advances
            // past the representable range for this duration while waiting.
            ReadTiming::Reply { timeout, fallback } => {
                Instant::now().checked_add(timeout).unwrap_or(fallback)
            }
        };
        self.transport.record(Direction::Received, &bytes[..count]);
        let mut notices = Vec::new();
        let result = {
            let protocol = &mut self.session;
            let transport = &mut self.transport;
            match protocol.receive(&bytes[..count]) {
                Ok(mut block) => loop {
                    let progress = block.advance();
                    notices.extend(progress.notices);
                    match progress.state {
                        State::Reply(reply) => {
                            if let Err(error) = transport.reply(reply, deadline).await {
                                // Dropping the block discards its unread suffix.
                                break Err(error);
                            }
                        }
                        State::Complete => break Ok(()),
                        State::Failed(fault) => {
                            break Err(ClientError::local(Phase::Read, Failure::Session(fault)));
                        }
                    }
                },
                Err(fault) => Err(ClientError::local(Phase::Read, Failure::Session(fault))),
            }
        };
        if let Err(error) = result {
            self.transport.retire(error);
            self.session.retire();
            return Err(ClientFailure { error, notices });
        }
        Ok(ControlFlow::Continue(notices))
    }

    pub(super) async fn send_prepared(
        &mut self,
        input: &Prepared,
        deadline: Instant,
        mut admit: Option<impl FnOnce() -> bool>,
    ) -> Result<(), ClientError> {
        let mut units = self
            .session
            .application_units(input)
            .map_err(|fault| ClientError::local(Phase::Write, Failure::Session(fault)))?;
        if input.expose().is_empty() {
            return Ok(());
        }
        let mut remaining_pace = if admit.is_some() && !self.delay.is_zero() {
            let gaps = (units.clone().count() - 1) as u32;
            let duration = self.delay.saturating_mul(gaps);
            require_pacing_budget(
                next_write(self.last_user_write, self.delay),
                duration,
                deadline,
            )?;
            Some(duration)
        } else {
            None
        };
        let mut write = Write::new(&mut self.transport, false)?;
        let result = if self.delay.is_zero() {
            let mut packet = Zeroizing::new(Vec::with_capacity(input.expose().len() * 2));
            for unit in units {
                packet.extend_from_slice(unit.expose());
            }
            match check_admission(&mut admit, deadline) {
                Ok(()) => write.bytes(&packet, deadline).await,
                Err(error) => Err(error),
            }
        } else {
            async {
                for unit in &mut units {
                    wait_for_pace(self.last_user_write, self.delay, deadline).await?;
                    if let Some(remaining) = remaining_pace.take() {
                        // A late initial wake can exhaust the available pace budget.
                        require_pacing_budget(Some(Instant::now()), remaining, deadline)?;
                        check_admission(&mut admit, deadline)?;
                        require_pacing_budget(Some(Instant::now()), remaining, deadline)?;
                    }
                    write.bytes(unit.expose(), deadline).await?;
                    self.last_user_write = Some(Instant::now());
                }
                Ok(())
            }
            .await
        };
        let result = write.finish(result);
        if !self.is_open() {
            self.session.retire();
        }
        result
    }

    /// Shut down locally even if the caller cancels waiting for the peer.
    pub async fn close(&mut self, deadline: Instant) -> Result<(), ClientError> {
        let Some(mut socket) = self.transport.socket.take() else {
            self.session.retire();
            return Ok(());
        };
        self.session.retire();
        let closed = ClientError::local(Phase::Close, Failure::Closed);
        let closing = Closing(&mut self.transport);
        let result = before(deadline, Phase::Close, async {
            socket
                .shutdown()
                .await
                .map_err(|_| ClientError::local(Phase::Close, Failure::Io))
        })
        .await;
        closing.0.retire(result.err().unwrap_or(closed));
        result
    }
}

fn require_pacing_budget(
    first: Option<Instant>,
    remaining: Duration,
    deadline: Instant,
) -> Result<(), ClientError> {
    if first
        .and_then(|first| first.checked_add(remaining))
        .is_none_or(|last| last >= deadline)
    {
        return Err(ClientError::local(
            Phase::Write,
            Failure::Input(InputError::Limit),
        ));
    }
    Ok(())
}

struct Closing<'a>(&'a mut Transport);

impl Drop for Closing<'_> {
    fn drop(&mut self) {
        if self.0.end.is_none() {
            self.0
                .retire(ClientError::local(Phase::Close, Failure::Cancelled));
        }
    }
}

fn check_admission(
    admit: &mut Option<impl FnOnce() -> bool>,
    deadline: Instant,
) -> Result<(), ClientError> {
    if let Some(admit) = admit.take() {
        if Instant::now() >= deadline {
            return Err(ClientError::local(Phase::Write, Failure::Timeout));
        }
        if !admit() {
            return Err(ClientError::local(Phase::Write, Failure::AdmissionDenied));
        }
    }
    Ok(())
}

fn next_write(last: Option<Instant>, delay: Duration) -> Option<Instant> {
    let now = Instant::now();
    match last {
        Some(last) => last.checked_add(delay).map(|eligible| now.max(eligible)),
        None => Some(now),
    }
}

async fn wait_for_pace(
    last: Option<Instant>,
    delay: Duration,
    deadline: Instant,
) -> Result<(), ClientError> {
    if let Some(last) = last {
        let eligible = last.checked_add(delay).unwrap_or(deadline);
        let wake = eligible.min(deadline);
        if Instant::now() < wake {
            time::sleep_until(wake).await;
        }
    }
    if Instant::now() >= deadline {
        return Err(ClientError::local(Phase::Write, Failure::Timeout));
    }
    Ok(())
}

/// A write operation keeps ownership across pacing and every partial write.
/// An automatic reply also retires the socket if its unread suffix is abandoned.
struct Write<'a> {
    transport: &'a mut Transport,
    socket: Option<Socket>,
    attempted: bool,
    required: bool,
}

impl<'a> Write<'a> {
    fn new(transport: &'a mut Transport, required: bool) -> Result<Self, ClientError> {
        transport.require_open(Phase::Write)?;
        let socket = transport.socket.take();
        Ok(Self {
            transport,
            socket,
            attempted: false,
            required,
        })
    }

    async fn bytes(&mut self, mut payload: &[u8], deadline: Instant) -> Result<(), ClientError> {
        let socket = self.socket.as_mut().expect("write owns a live socket");
        while !payload.is_empty() {
            let count = before(deadline, Phase::Write, async {
                self.attempted = true;
                socket
                    .write(payload)
                    .await
                    .map_err(|_| ClientError::local(Phase::Write, Failure::Io))
            })
            .await?;
            if count == 0 {
                return Err(ClientError::local(Phase::Write, Failure::Io));
            }
            self.transport.record(Direction::Sent, &payload[..count]);
            payload = &payload[count..];
        }
        before(deadline, Phase::Write, async {
            socket
                .flush()
                .await
                .map_err(|_| ClientError::local(Phase::Write, Failure::Io))
        })
        .await
    }

    fn finish(mut self, result: Result<(), ClientError>) -> Result<(), ClientError> {
        let socket = self.socket.take();
        if let Err(error) = result {
            let error = ClientError::writing(error.failure, self.attempted);
            if self.attempted || self.required {
                self.transport.retire(error);
            } else {
                self.transport.socket = socket;
            }
            return Err(error);
        }
        self.transport.socket = socket;
        Ok(())
    }
}

impl Drop for Write<'_> {
    fn drop(&mut self) {
        let Some(socket) = self.socket.take() else {
            return;
        };
        if self.attempted || self.required {
            self.transport
                .retire(ClientError::writing(Failure::Cancelled, self.attempted));
        } else {
            self.transport.socket = Some(socket);
        }
    }
}
