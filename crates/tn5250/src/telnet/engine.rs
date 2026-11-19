//! Original anchors: packages/tn5250/src/telnet/telnet.ts::feed/handleIac/handleOptNeg/
//! handleSubnegotiation/sendRecord/resume. ACS Telnet::receive/negotiate supplies duplex/SB facts.
//! D2/D3/D5/D6/D25/D26: callbacks become owned events; fatal calls return no partial batch.
//! The caller must stop dispatching an already-returned batch after close or transport failure.
use super::{
    environment::EnvPlan,
    options::{PreparedAuthKind, PreparedOptions, TelnetOptions},
};
use crate::limits::Budget;
use crate::protocol::gds;
use crate::{AuthOutcome, Bytes, Resource, WireError, WireLimits};
use std::{fmt, sync::Arc};
use ts5250_base::errors::{As400Error, ErrorCode};

/// Opaque connection identity plus monotonic generation; cloning never exposes mutation authority.
#[derive(Clone)]
pub struct AuthToken {
    identity: Arc<()>,
    generation: u64,
}
impl fmt::Debug for AuthToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AuthToken { .. }")
    }
}
impl PartialEq for AuthToken {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.identity, &other.identity) && self.generation == other.generation
    }
}
impl Eq for AuthToken {}
/// Own every byte returned to the caller. Debug intentionally omits seed and record values.
pub enum WireEvent {
    Send(Bytes),
    Record(Bytes),
    NvtText(Bytes),
    RecordMode(bool),
    AuthRequest {
        token: AuthToken,
        server_seed: Option<[u8; 8]>,
    },
}
impl fmt::Debug for WireEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Send(bytes) => f.debug_tuple("Send").field(bytes).finish(),
            Self::Record(bytes) => f.debug_tuple("Record").field(bytes).finish(),
            Self::NvtText(bytes) => f.debug_tuple("NvtText").field(bytes).finish(),
            Self::RecordMode(enabled) => f.debug_tuple("RecordMode").field(enabled).finish(),
            Self::AuthRequest { token, server_seed } => f
                .debug_struct("AuthRequest")
                .field("token", token)
                .field("server_seed_present", &server_seed.is_some())
                .finish(),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Data,
    Iac,
    Option(u8),
    Sb,
    SbIac,
    SbOption(u8),
}
struct PendingAuth {
    token: AuthToken,
    plan: EnvPlan,
}
/// Socket-free receiver. Mutable processing completes before any caller code handles its output.
pub struct TelnetEngine {
    options: PreparedOptions,
    limits: WireLimits,
    identity: Arc<()>,
    generation: u64,
    closed: bool,
    record_mode_events: bool,
    input_boundary: bool,
    state: State,
    local: [bool; 256],
    remote: [bool; 256],
    record: Vec<u8>,
    nvt: Vec<u8>,
    sb: Vec<u8>,
    stash: Vec<u8>,
    pending: Option<PendingAuth>,
}
impl fmt::Debug for TelnetEngine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TelnetEngine")
            .field("closed", &self.closed)
            .field("state", &self.state)
            .field("record_bytes", &self.record.len())
            .field("subnegotiation_bytes", &self.sb.len())
            .field("stash_bytes", &self.stash.len())
            .field("auth_pending", &self.pending.is_some())
            .finish()
    }
}
/// Use the shared base vocabulary without embedding received bytes in protocol failures.
fn protocol(message: &'static str) -> WireError {
    As400Error::new(ErrorCode::ProtocolError, message).into()
}
impl TelnetEngine {
    /// Validate all owned configuration before creating connection-local parser state.
    pub fn new(options: TelnetOptions, limits: WireLimits) -> Result<Self, WireError> {
        let options = PreparedOptions::new(options, limits)?;
        Ok(Self {
            options,
            limits,
            identity: Arc::new(()),
            generation: 0,
            closed: false,
            record_mode_events: false,
            input_boundary: false,
            state: State::Data,
            local: [false; 256],
            remote: [false; 256],
            record: vec![],
            nvt: vec![],
            sb: vec![],
            stash: vec![],
            pending: None,
        })
    }
    /// For ordered I/O dispatch, report record-mode transitions among the owned events.
    pub fn with_record_mode_events(mut self) -> Self {
        self.record_mode_events = true;
        self
    }
    /// Expose only a successfully generated name; configured patterns are not current devices.
    pub fn device_name(&self) -> Option<&[u16]> {
        self.options.device_name()
    }
    /// Query the shared bounded naming policy without advancing it.
    pub fn can_retry_device_name(&self) -> bool {
        self.options.can_retry_device_name()
    }
    /// Report terminal state; no later feed/send/completion can reopen it.
    pub fn is_closed(&self) -> bool {
        self.closed
    }
    /// Expose accepted directions as protocol booleans, never ACS's internal state numbers.
    pub fn option_state(&self, option: u8) -> (bool, bool) {
        (
            self.local[usize::from(option)],
            self.remote[usize::from(option)],
        )
    }
    /// Records require an accepted BINARY or EOR pair, rather than a one-sided sticky flag.
    pub fn record_mode(&self) -> bool {
        (self.local[0] && self.remote[0]) || (self.local[25] && self.remote[25])
    }
    /// Detect an unfinished command, record or authentication exchange at a transport EOF.
    pub fn has_incomplete_input(&self) -> bool {
        !matches!(self.state, State::Data) || !self.record.is_empty() || self.pending.is_some()
    }

    /// A new partial lifetime may start only after all previous wire continuations have ended.
    #[cfg(feature = "client")]
    pub(crate) fn saw_input_boundary(&self) -> bool {
        self.input_boundary
    }

    /// A paused dispatcher must account for input still owned by the parser, including a deferred ENV request.
    #[cfg(all(feature = "client", feature = "printer"))]
    pub(crate) fn retained_input_bytes(&self) -> usize {
        let prefix = match self.state {
            State::Data => 0,
            State::Iac => 1,
            State::Option(_) | State::Sb => 2,
            State::SbIac => 3,
            State::SbOption(_) => 4,
        };
        [
            prefix,
            self.record.len(),
            self.nvt.len(),
            self.sb.len(),
            self.stash.len(),
            self.pending
                .as_ref()
                .map_or(0, |pending| pending.plan.retained_bytes()),
        ]
        .into_iter()
        .fold(0usize, usize::saturating_add)
    }
    /// Release retained receive/auth allocations idempotently; already-owned caller batches remain caller-owned.
    pub fn close(&mut self) {
        self.closed = true;
        self.state = State::Data;
        self.local = [false; 256];
        self.remote = [false; 256];
        self.record = vec![];
        self.nvt = vec![];
        self.sb = vec![];
        self.stash = vec![];
        self.pending = None;
    }
    /// A transport failure is an explicit terminal operation, not an implicit swallowed callback error.
    pub fn send_failed(&mut self) {
        self.close();
    }
    /// Escape one caller record without changing engine state, even if size validation rejects it.
    pub fn send_record(&self, record: &[u8]) -> Result<Vec<u8>, WireError> {
        if self.closed {
            return Err(WireError::Closed);
        }
        self.limits.check(Resource::RecordBytes, record.len())?;
        let length = self
            .limits
            .checked_add(Resource::OutgoingBytes, 2, record.len())?;
        let length = self.limits.checked_add(
            Resource::OutgoingBytes,
            length,
            record.iter().filter(|byte| **byte == 255).count(),
        )?;
        let mut output = Vec::with_capacity(length);
        for &byte in record {
            output.push(byte);
            if byte == 255 {
                output.push(byte);
            }
        }
        output.extend_from_slice(&[255, 239]);
        Ok(output)
    }
    /// Check one borrowed input before processing; any fatal failure discards this call's entire batch.
    pub fn feed(&mut self, input: &[u8]) -> Result<Vec<WireEvent>, WireError> {
        if self.closed {
            return Err(WireError::Closed);
        }
        self.input_boundary = false;
        let mut budget = Budget::new(self.limits);
        let mut events = vec![];
        let result = self
            .limits
            .check(Resource::InputBytes, input.len())
            .and_then(|()| self.process(input, &mut budget, &mut events));
        if let Err(error) = result {
            self.close();
            return Err(error);
        }
        Ok(events)
    }
    /// Verify ownership before touching a pending plan; stale completions cannot consume another request.
    pub fn complete_auth(
        &mut self,
        token: AuthToken,
        outcome: AuthOutcome,
    ) -> Result<Vec<WireEvent>, WireError> {
        if self.closed {
            return Err(WireError::Closed);
        }
        if !Arc::ptr_eq(&token.identity, &self.identity)
            || self
                .pending
                .as_ref()
                .is_none_or(|pending| pending.token != token)
        {
            return Err(WireError::StaleAuth);
        }
        let mut budget = Budget::new(self.limits);
        let mut events = vec![];
        let result = (|| {
            self.limits.check(Resource::InputBytes, self.stash.len())?;
            let pending = self
                .pending
                .take()
                .expect("validated pending authentication");
            self.environment_reply(&pending.plan, Some(&outcome), &mut budget, &mut events)?;
            let rest = std::mem::take(&mut self.stash);
            self.process(&rest, &mut budget, &mut events)
        })();
        if let Err(error) = result {
            self.close();
            return Err(error);
        }
        Ok(events)
    }
    /// Preserve cumulative auth stash accounting across feed calls and before copying a tail.
    fn stash(&mut self, bytes: &[u8]) -> Result<(), WireError> {
        self.limits
            .checked_add(Resource::AuthStashBytes, self.stash.len(), bytes.len())?;
        self.stash.extend_from_slice(bytes);
        Ok(())
    }
    /// Append receive bytes only inside the owning buffer's prechecked logical budget.
    fn data_byte(&mut self, byte: u8) -> Result<(), WireError> {
        let (resource, target) = if self.record_mode() {
            (Resource::RecordBytes, &mut self.record)
        } else {
            (Resource::InputBytes, &mut self.nvt)
        };
        self.limits.checked_add(resource, target.len(), 1)?;
        target.push(byte);
        Ok(())
    }
    /// Keep SB byte retention distinct from record and auth-tail retention.
    fn sb_byte(&mut self, byte: u8) -> Result<(), WireError> {
        self.limits
            .checked_add(Resource::SubnegotiationBytes, self.sb.len(), 1)?;
        self.sb.push(byte);
        Ok(())
    }
    /// Transfer an existing buffer only after an event slot is available.
    fn flush_nvt(
        &mut self,
        budget: &mut Budget,
        events: &mut Vec<WireEvent>,
    ) -> Result<(), WireError> {
        if !self.nvt.is_empty() {
            budget.charge(Resource::Events, 1)?;
            events.push(WireEvent::NvtText(std::mem::take(&mut self.nvt).into()));
        }
        Ok(())
    }
    /// Finish a record, including empty records, without exposing a partially accepted event.
    fn record_event(
        &mut self,
        budget: &mut Budget,
        events: &mut Vec<WireEvent>,
    ) -> Result<(), WireError> {
        budget.charge(Resource::Events, 1)?;
        events.push(WireEvent::Record(std::mem::take(&mut self.record).into()));
        Ok(())
    }
    /// Frame and escape a bounded reply; event and wire bytes are charged before the output allocation.
    fn send_sb(
        &self,
        payload: &[u8],
        budget: &mut Budget,
        events: &mut Vec<WireEvent>,
    ) -> Result<(), WireError> {
        let length = self.limits.checked_add(
            Resource::OutgoingBytes,
            payload.len(),
            payload.iter().filter(|byte| **byte == 255).count(),
        )?;
        let length = self
            .limits
            .checked_add(Resource::OutgoingBytes, length, 4)?;
        budget.charge_all(&[(Resource::Events, 1), (Resource::OutgoingBytes, length)])?;
        let mut wire = Vec::with_capacity(length);
        wire.extend_from_slice(&[255, 250]);
        for &byte in payload {
            wire.push(byte);
            if byte == 255 {
                wire.push(byte);
            }
        }
        wire.extend_from_slice(&[255, 240]);
        events.push(WireEvent::Send(wire.into()));
        Ok(())
    }
    /// Allocate TT's low8/escaped output only after charging its exact complete wire length.
    fn terminal_reply(
        &self,
        budget: &mut Budget,
        events: &mut Vec<WireEvent>,
    ) -> Result<(), WireError> {
        let units = self.options.terminal_type();
        let length = self
            .limits
            .checked_add(Resource::OutgoingBytes, 6, units.len())?;
        let length = self.limits.checked_add(
            Resource::OutgoingBytes,
            length,
            units.iter().filter(|unit| **unit as u8 == 255).count(),
        )?;
        budget.charge_all(&[(Resource::Events, 1), (Resource::OutgoingBytes, length)])?;
        let mut wire = Vec::with_capacity(length);
        wire.extend_from_slice(&[255, 250, 24, 0]);
        for unit in units {
            let byte = *unit as u8;
            wire.push(byte);
            if byte == 255 {
                wire.push(byte);
            }
        }
        wire.extend_from_slice(&[255, 240]);
        events.push(WireEvent::Send(wire.into()));
        Ok(())
    }
    /// Give ENV rendering the remaining wire budget before it evaluates providers or grows a reply.
    fn environment_reply(
        &mut self,
        plan: &EnvPlan,
        outcome: Option<&AuthOutcome>,
        budget: &mut Budget,
        events: &mut Vec<WireEvent>,
    ) -> Result<(), WireError> {
        budget.ensure(Resource::Events, 1)?;
        let remaining = self.limits.max_outgoing_bytes - budget.used(Resource::OutgoingBytes);
        let payload = self
            .options
            .answer_environment_budgeted(plan, outcome, remaining)
            .map_err(|error| match error {
                // Remaining headroom is internal; callers see the configured whole-call limit.
                WireError::LimitExceeded {
                    resource: Resource::OutgoingBytes,
                    ..
                } => WireError::LimitExceeded {
                    resource: Resource::OutgoingBytes,
                    limit: self.limits.max_outgoing_bytes,
                },
                other => other,
            })?;
        self.send_sb(payload.as_slice(), budget, events)
    }
    /// Convert a completed supported SB into a reply or an opaque external authentication request.
    fn subnegotiation(
        &mut self,
        budget: &mut Budget,
        events: &mut Vec<WireEvent>,
    ) -> Result<(), WireError> {
        let payload = std::mem::take(&mut self.sb);
        if payload.starts_with(&[24, 1]) {
            return self.terminal_reply(budget, events);
        }
        if payload.starts_with(&[39, 1]) {
            if self.options.auth_kind() == PreparedAuthKind::Substitute {
                let generation = self
                    .generation
                    .checked_add(1)
                    .ok_or_else(|| protocol("authentication generation exhausted"))?;
                budget.charge(Resource::Events, 1)?;
                let plan = EnvPlan::new(payload, &self.limits)?;
                let server_seed = plan.server_seed();
                let token = AuthToken {
                    identity: Arc::clone(&self.identity),
                    generation,
                };
                self.generation = generation;
                self.pending = Some(PendingAuth {
                    token: token.clone(),
                    plan,
                });
                events.push(WireEvent::AuthRequest { token, server_seed });
            } else {
                let plan = EnvPlan::new(payload, &self.limits)?;
                self.environment_reply(&plan, None, budget, events)?;
            }
        }
        Ok(())
    }
    /// Validate the entire retained GDS column before emitting any prefix record on mode withdrawal.
    fn release_record_prefix(
        &mut self,
        budget: &mut Budget,
        events: &mut Vec<WireEvent>,
    ) -> Result<(), WireError> {
        let mut offset = 0;
        let mut count = 0;
        while offset < self.record.len() {
            let length = prefix_length(&self.record[offset..])?;
            gds::parse_record(&self.record[offset..offset + length])?;
            offset += length;
            count += 1;
        }
        budget.ensure(Resource::Events, count)?;
        let bytes = std::mem::take(&mut self.record);
        let mut offset = 0;
        while offset < bytes.len() {
            let length = prefix_length(&bytes[offset..])?;
            budget.charge(Resource::Events, 1)?;
            events.push(WireEvent::Record(
                bytes[offset..offset + length].to_vec().into(),
            ));
            offset += length;
        }
        Ok(())
    }
    /// Update one accepted direction, validate real record-mode descent, then return its acknowledgement.
    fn negotiate(
        &mut self,
        command: u8,
        option: u8,
        budget: &mut Budget,
        events: &mut Vec<WireEvent>,
    ) -> Result<(), WireError> {
        let supported = matches!(option, 0 | 1 | 3 | 24 | 25 | 39);
        let was_record = self.record_mode();
        let index = usize::from(option);
        let response = match command {
            253 if !supported => Some(252),
            251 if !supported => Some(254),
            253 if !self.local[index] => {
                self.local[index] = true;
                Some(251)
            }
            251 if !self.remote[index] => {
                self.remote[index] = true;
                Some(253)
            }
            254 if self.local[index] => {
                self.local[index] = false;
                Some(252)
            }
            252 if self.remote[index] => {
                self.remote[index] = false;
                Some(254)
            }
            _ => None,
        };
        if was_record && !self.record_mode() && !self.record.is_empty() {
            self.release_record_prefix(budget, events)?;
        }
        if let Some(response) = response {
            budget.charge_all(&[(Resource::Events, 1), (Resource::OutgoingBytes, 3)])?;
            events.push(WireEvent::Send(vec![255, response, option].into()));
        }
        let record_mode = self.record_mode();
        if self.record_mode_events && was_record != record_mode {
            // A withdrawn GDS prefix still belongs to the old mode. Report the new
            // mode after its records and the negotiation reply, before newer data.
            budget.charge(Resource::Events, 1)?;
            events.push(WireEvent::RecordMode(record_mode));
        }
        Ok(())
    }
    /// Process receive states without callbacks; SB interruptions retain their original payload until SE/AO.
    fn process(
        &mut self,
        input: &[u8],
        budget: &mut Budget,
        events: &mut Vec<WireEvent>,
    ) -> Result<(), WireError> {
        for (index, &byte) in input.iter().enumerate() {
            if self.pending.is_some() {
                self.stash(&input[index..])?;
                return Ok(());
            }
            if self.record_mode_events && !self.input_boundary && !self.has_incomplete_input() {
                self.input_boundary = true;
            }
            match self.state {
                State::Data => {
                    if byte == 255 {
                        self.state = State::Iac;
                    } else {
                        self.data_byte(byte)?;
                    }
                }
                State::Iac => {
                    if byte != 255 {
                        self.flush_nvt(budget, events)?;
                    }
                    self.state = State::Data;
                    match byte {
                        255 => self.data_byte(255)?,
                        239 => {
                            if self.record_mode() {
                                self.record_event(budget, events)?;
                            }
                        }
                        251..=254 => self.state = State::Option(byte),
                        250 => {
                            self.sb = vec![];
                            self.state = State::Sb;
                        }
                        _ => {}
                    }
                }
                State::Option(command) => {
                    self.state = State::Data;
                    self.negotiate(command, byte, budget, events)?;
                }
                State::Sb => {
                    if byte == 255 {
                        self.state = State::SbIac;
                    } else {
                        self.sb_byte(byte)?;
                    }
                }
                State::SbIac => match byte {
                    255 => {
                        self.sb_byte(255)?;
                        self.state = State::Sb;
                    }
                    240 => {
                        self.state = State::Data;
                        self.subnegotiation(budget, events)?;
                    }
                    241 | 239 | 250 => self.state = State::Sb,
                    245 => {
                        self.sb = vec![];
                        self.state = State::Data;
                    }
                    _ => self.state = State::SbOption(byte),
                },
                State::SbOption(command) => {
                    self.state = State::Sb;
                    self.negotiate(command, byte, budget, events)?;
                }
            }
        }
        if matches!(self.state, State::Data | State::Iac) {
            self.flush_nvt(budget, events)?;
        }
        Ok(())
    }
}
/// A nonzero complete frame length is required to make progress through a retained column.
fn prefix_length(bytes: &[u8]) -> Result<usize, WireError> {
    if bytes.len() < 2 {
        return Err(protocol("incomplete GDS during mode withdrawal"));
    }
    let length = usize::from(u16::from_be_bytes([bytes[0], bytes[1]]));
    if length < 2 || length > bytes.len() {
        return Err(protocol("incomplete GDS during mode withdrawal"));
    }
    Ok(length)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telnet::options::AuthMode;
    #[test]
    fn generation_overflow_closes_without_auth_event_and_releases_all_receive_ownership() {
        let mut options = TelnetOptions::new(vec![84]);
        options.auth = AuthMode::Substitute {
            user: vec![85],
            password: vec![80],
        };
        let mut engine = TelnetEngine::new(options, WireLimits::default()).unwrap();
        engine.generation = u64::MAX;
        engine.feed(&[255, 253, 0, 255, 251, 0]).unwrap();
        engine.feed(&[65]).unwrap();
        let result = engine.feed(&[255, 250, 39, 1, 3, 255, 240]);
        assert_eq!(
            result.as_ref().unwrap_err().code(),
            ErrorCode::ProtocolError
        );
        assert!(matches!(result, Err(WireError::Base(_))));
        assert!(engine.is_closed());
        assert!(
            engine.record.is_empty()
                && engine.nvt.is_empty()
                && engine.sb.is_empty()
                && engine.stash.is_empty()
                && engine.pending.is_none()
        );
        assert_eq!(
            engine.record.capacity()
                + engine.nvt.capacity()
                + engine.sb.capacity()
                + engine.stash.capacity(),
            0
        );
        assert!(matches!(engine.feed(&[66]), Err(WireError::Closed)));
        assert!(matches!(engine.send_record(&[]), Err(WireError::Closed)));
    }
}
