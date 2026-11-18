//! Owned display intentions keep host replies separate from screen publication and future Session dispatch.
use super::{
    error::{DisplayError, DisplayResource as D},
    limits::{DisplayLimits, Ledger},
};
use crate::{model::Bytes, protocol::gds};

/// Query identity is retained while Session owns eventual capability reply generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryKind {
    DeviceCapabilities,
    Unicode,
    CharsetSummary,
}
/// Only actually executed protocol operations create these effects.
#[derive(Debug)]
pub enum Effect {
    SendRecord(Bytes),
    QueryRequest(QueryKind),
    Alarm,
    MessageWaiting(bool),
    ErrorMessage(bool),
}
/// Bounded exact-length storage reserves every replacement array before append, never refunds within a call.
pub(super) struct Effects {
    values: Box<[Effect]>,
    trailing_sense: Option<u32>,
}
impl Effects {
    /// An empty effect batch owns no variable-length allocation.
    pub(super) fn new() -> Self {
        Self {
            values: Box::new([]),
            trailing_sense: None,
        }
    }
    /// ACS stops command dispatch at a sense but sends it after prior replies (Session research F9).
    pub(super) fn defer_sense(&mut self, code: u32) {
        self.trailing_sense = Some(code);
    }
    /// A pending negative response ends command scanning in the current record.
    pub(super) fn has_sense(&self) -> bool {
        self.trailing_sense.is_some()
    }
    /// Frame the deferred sense once at the record boundary, within the reply budgets.
    pub(super) fn finish_sense(
        &mut self,
        limits: &DisplayLimits,
        ledger: &mut Ledger,
    ) -> Result<(), DisplayError> {
        let Some(sense) = self.trailing_sense.take() else {
            return Ok(());
        };
        limits.check(D::ReplyBytes, 14)?;
        self.push_generated(limits, ledger, |ledger| {
            ledger.reserve(14)?;
            let record =
                gds::build_negative_response(sense).map_err(|_| DisplayError::ReplyCapacity)?;
            Ok(Effect::SendRecord(Bytes::new(record)))
        })
    }
    /// Cumulative effect count survives suspension while each emitted prefix remains caller-owned.
    pub(super) fn push(
        &mut self,
        value: Effect,
        limits: &DisplayLimits,
        ledger: &mut Ledger,
    ) -> Result<(), DisplayError> {
        self.push_generated(limits, ledger, |_| Ok(value))
    }
    /// Reserve the effect slot/count before a producer allocates private reply bytes.
    pub(super) fn push_generated(
        &mut self,
        limits: &DisplayLimits,
        ledger: &mut Ledger,
        produce: impl FnOnce(&mut Ledger) -> Result<Effect, DisplayError>,
    ) -> Result<(), DisplayError> {
        ledger.effect()?;
        let count = self
            .values
            .len()
            .checked_add(1)
            .ok_or(DisplayError::Limit {
                resource: D::Effects,
                limit: limits.max_effects,
            })?;
        ledger.reserve(limits.checked_product(D::WorkingBytes, count, size_of::<Effect>())?)?;
        ledger
            .screen
            .charge(crate::screen::error::ScreenResource::Work, count)?;
        let value = produce(ledger)?;
        let mut values = Vec::with_capacity(count);
        values.extend(std::mem::replace(&mut self.values, Box::new([])).into_vec());
        values.push(value);
        self.values = values.into_boxed_slice();
        Ok(())
    }
    /// Move the already-reserved exact-length batch to the caller without another allocation.
    pub(super) fn into_boxed(self) -> Box<[Effect]> {
        self.values
    }
}
