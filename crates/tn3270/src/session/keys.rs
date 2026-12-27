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
        let (function, bypass_lock) = match key {
            IbmIKey::Attention => (9, true),
            IbmIKey::SystemRequest => (11, true),
            IbmIKey::Help => (1, false),
            IbmIKey::Print => (4, false),
        };
        let aid = Aid::Pf(FunctionKey::new(function).expect("IBM i function code"));
        if !bypass_lock {
            return self.send_aid(aid);
        }
        self.display_mode()?;
        let mut staged = self.screen.clone();
        let data = aid.submit_bypass_lock(&mut staged);
        let frame = self
            .engine()?
            .encode_display(data.expose())
            .map_err(SessionError::Telnet)?;
        self.screen = staged;
        self.editor.insert = false;
        self.pending = None;
        self.changed();
        Ok(frame)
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

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use crate::{
        datastream::FunctionKey,
        geometry::Model,
        telnet::Mode,
        terminal::{HostProfile, TerminalOptions},
    };

    use super::{IbmIKey, Session, SessionError};

    fn ibm_i_basic_session(now: Instant) -> Session {
        let mut session = Session::new(
            TerminalOptions::new(Model::Two, 37, HostProfile::IbmI).unwrap(),
        )
        .unwrap();
        let events = session
            .receive(&[255, 253, 25, 255, 251, 25, 255, 253, 0, 255, 251, 0], now)
            .unwrap();
        assert_eq!(events.len(), 4);
        assert_eq!(session.mode(), Mode::Basic3270);
        session
    }

    fn unlock_keyboard(session: &mut Session, now: Instant) {
        // Write (0xf1) with WCC keyboard restore bit (0x02) + IAC EOR.
        session.receive(&[0xf1, 0x02, 0xff, 0xef], now).unwrap();
        assert!(!session.view().keyboard_locked);
    }

    #[test]
    fn attention_and_system_request_bypass_keyboard_lock_and_cancel_pending_key() {
        let now = Instant::now();
        let mut session = ibm_i_basic_session(now);
        assert!(session.view().keyboard_locked);

        // Help and Print still respect the keyboard lock.
        assert_eq!(
            session.send_ibm_i_key(IbmIKey::Help),
            Err(SessionError::KeyboardLocked)
        );
        assert_eq!(
            session.send_ibm_i_key(IbmIKey::Print),
            Err(SessionError::KeyboardLocked)
        );

        // Attention (PF9 = 0xf9) and SystemRequest (PF11 = 0x7b) succeed while locked.
        let gen0 = session.generation();
        let attn = session.send_ibm_i_key(IbmIKey::Attention).unwrap();
        assert_eq!(attn.expose()[0], 0xf9);
        assert!(session.view().keyboard_locked);
        assert_eq!(session.generation(), gen0 + 1);

        let sysreq = session.send_ibm_i_key(IbmIKey::SystemRequest).unwrap();
        assert_eq!(sysreq.expose()[0], 0x7b);
        assert!(session.view().keyboard_locked);
        assert_eq!(session.generation(), gen0 + 2);

        // Both also cancel a pending 2-stage F1-F12 key instead of failing with KeyAlreadyPending.
        for (key, expected_aid) in [(IbmIKey::Attention, 0xf9), (IbmIKey::SystemRequest, 0x7b)] {
            unlock_keyboard(&mut session, now);
            session
                .send_function(
                    FunctionKey::new(3).unwrap(),
                    now,
                    Duration::from_secs(5),
                )
                .unwrap();
            assert!(session.view().keyboard_locked);
            assert!(session.pending_key_deadline().is_some());

            let frame = session.send_ibm_i_key(key).unwrap();
            assert_eq!(frame.expose()[0], expected_aid);
            assert!(session.view().keyboard_locked);
            assert_eq!(session.pending_key_deadline(), None);
            assert_eq!(session.view().pending_key, None);
        }
    }
}
