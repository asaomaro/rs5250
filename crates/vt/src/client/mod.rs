//! Native, caller-driven VT I/O. The TCP/TLS socket remains with one
//! connection owner, including while a received block waits on a reply.

mod config;
mod io;

use std::{fmt, time::Duration};

use tokio::time::Instant;

use crate::{
    geometry::Size,
    input::{InputError, Key, Modifiers, MouseEvent, Prepared},
    screen::Terminal,
    session::{Config, ConfigError, Fault, Notice, PrepareError, Session},
    trace::Trace,
};

pub use config::{ConnectionConfig, Security, TlsTrust};

use config::Socket;
use io::Transport;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
    Prepare,
    Resolve,
    Connect,
    Tls,
    Read,
    Write,
    Close,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Failure {
    InvalidConfiguration,
    Resolve,
    Connect,
    Tls,
    Io,
    Timeout,
    Limit,
    Eof,
    Closed,
    Cancelled,
    AdmissionDenied,
    SessionConfig(ConfigError),
    Session(Fault),
    Input(InputError),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Delivery {
    NotSent,
    PossiblySent,
}

/// Fixed diagnostics suitable for routine operational logs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ClientError {
    pub phase: Phase,
    pub failure: Failure,
    pub delivery: Delivery,
}

impl fmt::Display for ClientError {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            output,
            "VT {:?} in {:?} ({:?})",
            self.failure, self.phase, self.delivery
        )
    }
}

impl std::error::Error for ClientError {}

impl ClientError {
    fn local(phase: Phase, failure: Failure) -> Self {
        Self {
            phase,
            failure,
            delivery: Delivery::NotSent,
        }
    }

    fn invalid() -> Self {
        Self::local(Phase::Prepare, Failure::InvalidConfiguration)
    }

    fn writing(failure: Failure, attempted: bool) -> Self {
        let mut error = Self::local(Phase::Write, failure);
        if attempted {
            error.delivery = Delivery::PossiblySent;
        }
        error
    }
}

/// Notices before a failing operation are still usable by the caller.
#[derive(Debug, Eq, PartialEq)]
pub struct ClientFailure {
    pub error: ClientError,
    pub notices: Vec<Notice>,
}

impl From<ClientError> for ClientFailure {
    fn from(error: ClientError) -> Self {
        Self {
            error,
            notices: Vec::new(),
        }
    }
}

impl fmt::Display for ClientFailure {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.error.fmt(output)
    }
}

impl std::error::Error for ClientFailure {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Sent {
    /// Count before Telnet framing. This is data accepted by local I/O.
    pub application_bytes: usize,
    pub replacements: usize,
}

pub struct Connection {
    transport: Transport,
    session: Session,
    delay: Duration,
    last_user_write: Option<Instant>,
}

/// Operator input whose preparation has no socket effects.
pub enum ApplicationInput<'a> {
    Key { key: Key, modifiers: Modifiers },
    Text { text: &'a str, alt: bool },
    Paste(&'a str),
}

impl Connection {
    /// Establish TCP or verified TLS within one deadline. Telnet is advanced
    /// by polling and does not hold startup open on a quiet server.
    pub async fn connect(
        config: &ConnectionConfig,
        protocol: Config,
        deadline: Instant,
    ) -> Result<Self, ClientError> {
        let delay = config.write_delay(protocol.telnet.is_ibm_i());
        let session = Session::new(protocol)
            .map_err(|error| ClientError::local(Phase::Prepare, Failure::SessionConfig(error)))?;
        let socket = config.open(deadline).await?;
        Ok(Self::from_socket(socket, session, delay))
    }

    fn from_socket(socket: Socket, session: Session, delay: Duration) -> Self {
        Self {
            transport: Transport::new(socket),
            session,
            delay,
            last_user_write: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.transport.require_open(Phase::Read).is_ok()
    }

    /// Borrow the latest confirmed display, including after EOF.
    pub const fn terminal(&self) -> &Terminal {
        self.session.terminal()
    }

    pub const fn generation(&self) -> u64 {
        self.session.generation()
    }

    pub fn terminal_type(&self) -> Option<&str> {
        self.session.telnet().terminal_type()
    }

    pub fn host_echoes(&self) -> bool {
        self.session.telnet().host_echoes()
    }

    pub fn end_reason(&self) -> Option<ClientError> {
        self.transport.end_reason()
    }

    /// Hand an explicitly created capture to this connection. A previous
    /// recording, if present, is detached and returned to the caller.
    pub fn attach_trace(&mut self, trace: Trace) -> Result<Option<Trace>, ClientError> {
        self.transport.attach_trace(trace)
    }

    pub fn take_trace(&mut self) -> Option<Trace> {
        self.transport.take_trace()
    }

    pub fn host_suppresses_go_ahead(&self) -> bool {
        self.session.telnet().host_suppresses_go_ahead()
    }

    pub fn binary_mode(&self) -> (bool, bool) {
        (
            self.session.telnet().inbound_binary(),
            self.session.telnet().outbound_binary(),
        )
    }

    pub fn window_size_negotiated(&self) -> bool {
        self.session.telnet().window_size_negotiated()
    }

    pub async fn send_key(
        &mut self,
        key: Key,
        modifiers: Modifiers,
        deadline: Instant,
    ) -> Result<Sent, ClientError> {
        self.send(deadline, None::<fn() -> bool>, |session| {
            session.prepare_key(key, modifiers)
        })
        .await
    }

    pub async fn send_text(
        &mut self,
        text: &str,
        alt: bool,
        deadline: Instant,
    ) -> Result<Sent, ClientError> {
        self.send(deadline, None::<fn() -> bool>, |session| {
            session.prepare_text(text, alt)
        })
        .await
    }

    pub async fn send_paste(&mut self, text: &str, deadline: Instant) -> Result<Sent, ClientError> {
        self.send(deadline, None::<fn() -> bool>, |session| {
            session.prepare_paste(text)
        })
        .await
    }

    pub async fn send_mouse(
        &mut self,
        event: MouseEvent,
        deadline: Instant,
    ) -> Result<Sent, ClientError> {
        self.send(deadline, None::<fn() -> bool>, |session| {
            session.prepare_mouse(event)
        })
        .await
    }

    /// Check admission after preparation and pacing, before the first write.
    /// The caller owns any permit until this operation returns. An input
    /// whose pacing already exceeds the deadline is refused before it starts.
    pub async fn send_guarded(
        &mut self,
        input: ApplicationInput<'_>,
        deadline: Instant,
        admit: impl FnOnce() -> bool,
    ) -> Result<Sent, ClientError> {
        self.send(deadline, Some(admit), |session| match input {
            ApplicationInput::Key { key, modifiers } => session.prepare_key(key, modifiers),
            ApplicationInput::Text { text, alt } => session.prepare_text(text, alt),
            ApplicationInput::Paste(text) => session.prepare_paste(text),
        })
        .await
    }

    async fn send(
        &mut self,
        deadline: Instant,
        admit: Option<impl FnOnce() -> bool>,
        prepare: impl FnOnce(&Session) -> Result<Prepared, PrepareError>,
    ) -> Result<Sent, ClientError> {
        self.transport.require_open(Phase::Write)?;
        if Instant::now() >= deadline {
            return Err(ClientError::local(Phase::Write, Failure::Timeout));
        }
        let input = prepare(&self.session).map_err(|error| match error {
            PrepareError::Closed => ClientError::local(Phase::Write, Failure::Closed),
            PrepareError::Input(reason) => ClientError::local(Phase::Write, Failure::Input(reason)),
        })?;
        self.send_prepared(&input, deadline, admit).await?;
        Ok(Sent {
            application_bytes: input.expose().len(),
            replacements: input.replacements,
        })
    }

    /// Apply a user resize and return its display notice even when sending
    /// NAWS fails after the local size has changed.
    pub async fn resize(
        &mut self,
        size: Size,
        deadline: Instant,
    ) -> Result<Option<Notice>, ClientFailure> {
        self.transport.require_open(Phase::Write)?;
        if Instant::now() >= deadline {
            return Err(ClientError::local(Phase::Write, Failure::Timeout).into());
        }
        let change = self
            .session
            .resize(size)
            .map_err(|reason| ClientError::local(Phase::Write, Failure::Session(reason)))?;
        let Some(change) = change else {
            return Ok(None);
        };
        if let Some(reply) = change.reply
            && let Err(error) = self.transport.reply(reply, deadline).await
        {
            self.session.retire();
            return Err(ClientFailure {
                error,
                notices: vec![change.notice],
            });
        }
        Ok(Some(change.notice))
    }
}

#[cfg(test)]
mod tests;
