//! Native TCP and verified TLS client without a background session owner.
//! One mutable owner reads, applies, writes, and releases events in wire order.

mod config;
mod io;

use std::{fmt, time::Duration};

use tokio::time::Instant;

use crate::{
    datastream::{Aid, FunctionKey},
    edit::{EditError, EditKey, EditReason},
    screen::Field,
    session::{IbmIKey, Session, SessionError, SessionEvent, View},
    telnet::{Mode, WireBytes},
    terminal::TerminalOptions,
};

pub use config::{ConnectionConfig, Security, TlsTrust};

use config::Socket;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
    Prepare,
    Resolve,
    Connect,
    Tls,
    Negotiate,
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
    Session(SessionError),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Delivery {
    NotSent,
    PossiblySent,
}

/// Fixed transport diagnostics contain no address, certificate or screen data.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ClientError {
    pub phase: Phase,
    pub failure: Failure,
    pub delivery: Delivery,
}

impl fmt::Display for ClientError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "TN3270 {:?} in {:?} ({:?})",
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

    fn writing(failure: Failure) -> Self {
        Self {
            phase: Phase::Write,
            failure,
            delivery: Delivery::PossiblySent,
        }
    }
}

/// Events for confirmed frames are available even when a later frame in the
/// same socket read fails or its response cannot be delivered.
#[derive(Debug, Eq, PartialEq)]
pub struct ClientFailure {
    pub error: ClientError,
    pub events: Vec<SessionEvent>,
}

impl fmt::Display for ClientFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.error, formatter)
    }
}

impl std::error::Error for ClientFailure {}

impl ClientFailure {
    fn new(error: ClientError) -> Self {
        Self {
            error,
            events: Vec::new(),
        }
    }
}

pub struct Connection {
    socket: Option<Socket>,
    session: Session,
    end: Option<ClientError>,
    startup: Vec<SessionEvent>,
}

impl Connection {
    /// Use one absolute deadline for DNS, TCP, TLS and terminal negotiation.
    /// A successful connection owns everything needed to reach the next screen.
    pub async fn connect(
        config: &ConnectionConfig,
        options: TerminalOptions,
        deadline: Instant,
    ) -> Result<Self, ClientFailure> {
        let session =
            Session::new(options).map_err(|_| ClientFailure::new(ClientError::invalid()))?;
        let socket = config.open(deadline).await.map_err(ClientFailure::new)?;
        Self::from_socket(socket, session)
            .await_ready(deadline)
            .await
    }

    async fn await_ready(mut self, deadline: Instant) -> Result<Self, ClientFailure> {
        const MAX_STARTUP_EVENTS: usize = 512;
        while self.session.mode() == Mode::Negotiating {
            let (events, error) = match self.read_chunk(deadline, Phase::Negotiate).await {
                Ok(events) => (events, None),
                Err(failure) => (failure.events, Some(failure.error)),
            };
            let remaining = MAX_STARTUP_EVENTS - self.startup.len();
            let overflow = events.len() > remaining;
            self.startup.extend(events.into_iter().take(remaining));
            let limit = || ClientError::local(Phase::Negotiate, Failure::Limit);
            if let Some(error) = error.or_else(|| overflow.then(limit)) {
                return Err(ClientFailure {
                    error,
                    events: self.startup,
                });
            }
        }
        if Instant::now() >= deadline {
            return Err(ClientFailure {
                error: ClientError::local(Phase::Negotiate, Failure::Timeout),
                events: self.startup,
            });
        }
        Ok(self)
    }

    fn from_socket(socket: Socket, session: Session) -> Self {
        Self {
            socket: Some(socket),
            session,
            end: None,
            startup: Vec::new(),
        }
    }

    pub fn mode(&self) -> Mode {
        self.socket
            .as_ref()
            .map_or(Mode::Closed, |_| self.session.mode())
    }

    pub fn assigned_device(&self) -> Option<&str> {
        self.socket.as_ref()?;
        self.session.assigned_device()
    }

    pub fn view(&self) -> Option<View> {
        self.socket.as_ref().map(|_| self.session.view())
    }

    pub const fn generation(&self) -> u64 {
        self.session.generation()
    }

    pub fn field_at(&self, position: u16) -> Option<Field> {
        self.socket.as_ref()?;
        self.session.field_at(position)
    }

    /// The final local reason, including a cancelled write for which delivery is unknown.
    pub fn end_reason(&self) -> Option<ClientError> {
        self.end
    }

    pub fn set_cursor(&mut self, row: u16, column: u16) -> Result<(), ClientError> {
        self.require_open(Phase::Write)?;
        self.session.set_cursor(row, column).map_err(local_input)
    }

    pub fn edit(&mut self, key: EditKey) -> Result<(), ClientError> {
        self.require_open(Phase::Write)?;
        self.session.edit(key).map_err(local_input)
    }

    pub fn type_text(&mut self, text: &str) -> Result<usize, EditError> {
        if self.socket.is_none() {
            return Err(EditError {
                reason: EditReason::Closed,
                applied: 0,
            });
        }
        self.session.type_text(text)
    }

    pub async fn send_aid(&mut self, aid: Aid, deadline: Instant) -> Result<(), ClientError> {
        self.send(deadline, |session| session.send_aid(aid)).await
    }

    pub async fn send_ibm_i_key(
        &mut self,
        key: IbmIKey,
        deadline: Instant,
    ) -> Result<(), ClientError> {
        self.send(deadline, |session| session.send_ibm_i_key(key))
            .await
    }

    pub async fn send_function(
        &mut self,
        key: FunctionKey,
        host_timeout: Duration,
        deadline: Instant,
    ) -> Result<(), ClientError> {
        self.send(deadline, |session| {
            session.send_function(key, Instant::now().into_std(), host_timeout)
        })
        .await
    }

    pub async fn send_nvt(&mut self, payload: &[u8], deadline: Instant) -> Result<(), ClientError> {
        self.send(deadline, |session| session.send_nvt(payload))
            .await
    }

    async fn send(
        &mut self,
        deadline: Instant,
        prepare: impl FnOnce(&mut Session) -> Result<WireBytes, SessionError>,
    ) -> Result<(), ClientError> {
        self.require_open(Phase::Write)?;
        if Instant::now() >= deadline {
            return Err(ClientError::local(Phase::Write, Failure::Timeout));
        }
        let frame = prepare(&mut self.session).map_err(local_input)?;
        self.flush(frame, deadline).await
    }

    fn require_open(&self, phase: Phase) -> Result<(), ClientError> {
        if self.socket.is_none() {
            return Err(self
                .end
                .unwrap_or_else(|| ClientError::local(phase, Failure::Closed)));
        }
        Ok(())
    }

    fn retire(&mut self, error: ClientError) {
        self.socket = None;
        self.session.close();
        self.end = Some(error);
    }
}

fn local_input(error: SessionError) -> ClientError {
    ClientError::local(Phase::Write, Failure::Session(error))
}

#[cfg(test)]
mod tests;
