//! Owned display intentions keep host replies separate from screen publication and future Session dispatch.
use super::{
    error::{DisplayError, DisplayResource as D},
    limits::{DisplayLimits, Ledger},
};
use crate::model::Bytes;

/// Screen READ intentions remain until their real serializer is connected; field READs already emit records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadKind {
    Screen,
    ScreenExtended,
    ScreenToPrint,
    ScreenToPrintExtended,
    ScreenToPrintGrid,
    ScreenToPrintExtendedGrid,
}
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
    ReadRequest(ReadKind),
    QueryRequest(QueryKind),
    Alarm,
    MessageWaiting(bool),
    ErrorMessage(bool),
}
/// Bounded exact-length storage reserves every replacement array before append, never refunds within a call.
pub(super) struct Effects {
    values: Box<[Effect]>,
}
impl Effects {
    /// An empty effect batch owns no variable-length allocation.
    pub(super) fn new() -> Self {
        Self {
            values: Box::new([]),
        }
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
