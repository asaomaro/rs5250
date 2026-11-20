use std::time::{Duration, Instant};

use crate::{
    datastream::{Aid, FunctionKey},
    telnet::WireBytes,
    terminal::HostProfile,
};

use super::{PendingKey, Session, SessionError, SessionEvent};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IbmIKey {
    Attention,
    SystemRequest,
    Help,
    Print,
}

impl Session {
    /// For an IBM i F1–F12, PA1 goes out first and the PF is queued only after
    /// the host restores input. An absolute caller-supplied time drives the deadline.
    pub fn send_function(
        &mut self,
        function: FunctionKey,
        now: Instant,
        timeout: Duration,
    ) -> Result<WireBytes, SessionError> {
        if self.profile != HostProfile::IbmI || function.number() > 12 {
            return self.send_aid(Aid::Pf(function));
        }
        let expires_at = now
            .checked_add(timeout)
            .filter(|end| *end > now)
            .ok_or(SessionError::InvalidTimeout)?;
        let frame = self.send_aid(Aid::Pa1)?;
        self.pending = Some(PendingKey {
            function,
            expires_at,
        });
        Ok(frame)
    }

    pub fn send_ibm_i_key(&mut self, key: IbmIKey) -> Result<WireBytes, SessionError> {
        self.engine()?;
        if self.profile != HostProfile::IbmI {
            return Err(SessionError::UnsupportedHostKey);
        }
        let function = match key {
            IbmIKey::Attention => 9,
            IbmIKey::SystemRequest => 11,
            IbmIKey::Help => 1,
            IbmIKey::Print => 4,
        };
        self.send_aid(Aid::Pf(
            FunctionKey::new(function).expect("IBM i function code"),
        ))
    }

    pub fn pending_key_deadline(&self) -> Option<Instant> {
        self.pending.map(|key| key.expires_at)
    }

    /// Consume an expired second stage without sending a PF. A subsequent
    /// WCC may restore ordinary keyboard input but cannot revive the expired key.
    pub fn poll_deadline(&mut self, now: Instant) -> Option<SessionEvent> {
        let pending = self.pending.filter(|key| key.expires_at <= now)?;
        self.pending = None;
        self.changed();
        Some(SessionEvent::FunctionKeyExpired(pending.function))
    }
}
