//! Display logical owned-byte accounting follows native-display-datastream design/D8.
use super::error::{DisplayError, DisplayResource};
use crate::screen::limits::{Budget, ScreenLimits};

/// Fixed per-owner limits; zero is valid and never silently replaced by a default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayLimits {
    pub screen: ScreenLimits,
    pub max_input_bytes: usize,
    pub max_commands: usize,
    pub max_field_controls: usize,
    pub max_effects: usize,
    pub max_saved_bytes: usize,
    /// Complete logical GDS size, including its header; zero is an explicit bound.
    pub max_reply_bytes: usize,
    pub max_retained_bytes: usize,
    pub max_working_bytes: usize,
}
impl Default for DisplayLimits {
    /// Product safety defaults bound logical costs, not RSS or allocator bookkeeping.
    fn default() -> Self {
        Self {
            screen: ScreenLimits::default(),
            max_input_bytes: 65535,
            max_commands: 4096,
            max_field_controls: 128,
            max_effects: 4096,
            max_saved_bytes: 60000,
            max_reply_bytes: 65535,
            max_retained_bytes: 2 * 1024 * 1024,
            // The cumulative ledger covers 130 alternate SysReq inputs with both saved and visible grids (grid snapshot D6).
            max_working_bytes: 64 * 1024 * 1024,
        }
    }
}
impl DisplayLimits {
    /// Centralize each resource's configured bound for all display consumers.
    pub const fn limit(&self, resource: DisplayResource) -> usize {
        match resource {
            DisplayResource::InputBytes => self.max_input_bytes,
            DisplayResource::Commands => self.max_commands,
            DisplayResource::FieldControls => self.max_field_controls,
            DisplayResource::Effects => self.max_effects,
            DisplayResource::SavedBytes => self.max_saved_bytes,
            DisplayResource::ReplyBytes => {
                if self.max_reply_bytes < 65535 {
                    self.max_reply_bytes
                } else {
                    65535
                }
            }
            DisplayResource::RetainedBytes => self.max_retained_bytes,
            DisplayResource::WorkingBytes => self.max_working_bytes,
        }
    }
    /// Preflight a borrowed count without creating output or changing a ledger.
    pub fn check(&self, resource: DisplayResource, amount: usize) -> Result<(), DisplayError> {
        if amount <= self.limit(resource) {
            Ok(())
        } else {
            Err(self.exceeded(resource))
        }
    }
    /// Reject overflow and oversized sums before allocation.
    pub fn checked_add(
        &self,
        resource: DisplayResource,
        left: usize,
        right: usize,
    ) -> Result<usize, DisplayError> {
        let sum = left.checked_add(right).ok_or(self.exceeded(resource))?;
        self.check(resource, sum)?;
        Ok(sum)
    }
    /// Reject multiplication overflow before frame expansion.
    pub fn checked_product(
        &self,
        resource: DisplayResource,
        left: usize,
        right: usize,
    ) -> Result<usize, DisplayError> {
        let product = left.checked_mul(right).ok_or(self.exceeded(resource))?;
        self.check(resource, product)?;
        Ok(product)
    }
    /// Fixed error construction cannot accidentally incorporate an operand value.
    const fn exceeded(&self, resource: DisplayResource) -> DisplayError {
        DisplayError::Limit {
            resource,
            limit: self.limit(resource),
        }
    }
}

/// One operation's monotonic allocation reservations and shared cumulative screen Work.
#[derive(Debug, Clone)]
pub(super) struct Ledger {
    limits: DisplayLimits,
    pub(super) screen: Budget,
    working: usize,
    commands: usize,
    effects: usize,
    input: usize,
    retained_aux: usize,
    retained_grid: usize,
    retained_windows: usize,
    retained_selections: usize,
}
impl Ledger {
    /// Start at original retained ownership for a query, or zero for initial construction.
    pub(super) fn new(limits: DisplayLimits, original: usize) -> Result<Self, DisplayError> {
        limits.check(DisplayResource::WorkingBytes, original)?;
        Ok(Self {
            limits,
            screen: Budget::new(limits.screen),
            working: original,
            commands: 0,
            effects: 0,
            input: 0,
            retained_aux: 0,
            retained_grid: 0,
            retained_windows: 0,
            retained_selections: 0,
        })
    }
    /// Internal owners use the same immutable limits when reconciling actual retained auxiliaries.
    pub(super) fn limits(&self) -> DisplayLimits {
        self.limits
    }
    /// Synthetic verification reads only cumulative resource metadata, never protocol bytes or field values.
    #[cfg(test)]
    pub(in crate::datastream) fn usage(&self) -> (usize, usize, usize) {
        (
            self.working,
            self.screen.used(crate::screen::error::ScreenResource::Work),
            self.input,
        )
    }
    /// Proposed retained auxiliaries are message cells, one deferred saved response and one shared tape, not temporary allocations.
    pub(super) fn set_aux(&mut self, bytes: usize) {
        self.retained_aux = bytes;
    }

    pub(super) fn set_grid(&mut self, bytes: usize) {
        self.retained_grid = bytes;
    }

    pub(super) fn set_windows(&mut self, bytes: usize) {
        self.retained_windows = bytes;
    }

    pub(super) fn set_selections(&mut self, bytes: usize) {
        self.retained_selections = bytes;
    }
    /// Reserve prospective message/tape ownership without treating allocation lifetime as a refund.
    pub(super) fn add_aux(
        &mut self,
        bytes: usize,
        cells: usize,
        fields: usize,
    ) -> Result<(), DisplayError> {
        let next =
            self.limits
                .checked_add(DisplayResource::RetainedBytes, self.retained_aux, bytes)?;
        let base = super::frame::retained_bytes(&self.limits, cells, fields)?;
        let base =
            self.limits
                .checked_add(DisplayResource::RetainedBytes, base, self.retained_grid)?;
        let base =
            self.limits
                .checked_add(DisplayResource::RetainedBytes, base, self.retained_windows)?;
        let base = self.limits.checked_add(
            DisplayResource::RetainedBytes,
            base,
            self.retained_selections,
        )?;
        self.limits
            .checked_add(DisplayResource::RetainedBytes, base, next)?;
        self.retained_aux = next;
        Ok(())
    }
    /// Removed retained ownership does not subtract from monotonic Working.
    pub(super) fn remove_aux(&mut self, bytes: usize) -> Result<(), DisplayError> {
        self.retained_aux = self
            .retained_aux
            .checked_sub(bytes)
            .ok_or(DisplayError::InvalidFrame)?;
        Ok(())
    }
    /// Include retained message/saved-response/tape ownership before any frame-array growth.
    pub(super) fn check_retained(
        &self,
        cells: usize,
        fields: usize,
    ) -> Result<usize, DisplayError> {
        self.check_retained_with_grid(cells, fields, self.retained_grid)
    }

    /// A dimension change has a different prospective grid even while the old array exists.
    pub(super) fn check_retained_with_grid(
        &self,
        cells: usize,
        fields: usize,
        grid: usize,
    ) -> Result<usize, DisplayError> {
        self.check_retained_with_visuals(
            cells,
            fields,
            grid,
            self.retained_windows,
            self.retained_selections,
        )
    }

    /// Geometry changes and save restore can replace the visual owners at the same time.
    pub(super) fn check_retained_with_visuals(
        &self,
        cells: usize,
        fields: usize,
        grid: usize,
        windows: usize,
        selections: usize,
    ) -> Result<usize, DisplayError> {
        let base = super::frame::retained_bytes(&self.limits, cells, fields)?;
        let base = self
            .limits
            .checked_add(DisplayResource::RetainedBytes, base, grid)?;
        let base = self
            .limits
            .checked_add(DisplayResource::RetainedBytes, base, windows)?;
        let base = self
            .limits
            .checked_add(DisplayResource::RetainedBytes, base, selections)?;
        self.limits
            .checked_add(DisplayResource::RetainedBytes, base, self.retained_aux)
    }
    /// A retained continuation never resets accepted input bytes or its original record limit.
    pub(super) fn input(&mut self, bytes: usize) -> Result<(), DisplayError> {
        self.input = self
            .limits
            .checked_add(DisplayResource::InputBytes, self.input, bytes)?;
        Ok(())
    }
    /// Count effects across successful suspend prefixes and all subsequent acknowledgement calls.
    pub(super) fn effect(&mut self) -> Result<(), DisplayError> {
        self.effects = self
            .limits
            .checked_add(DisplayResource::Effects, self.effects, 1)?;
        Ok(())
    }
    /// Commands and orders share one finite operation counter within the record.
    pub(super) fn command(&mut self) -> Result<(), DisplayError> {
        self.commands = self
            .limits
            .checked_add(DisplayResource::Commands, self.commands, 1)?;
        Ok(())
    }
    /// Never refund dropped/moved buffers within the same operation (D8).
    pub(super) fn reserve(&mut self, bytes: usize) -> Result<(), DisplayError> {
        let next = self
            .limits
            .checked_add(DisplayResource::WorkingBytes, self.working, bytes)?;
        self.working = next;
        Ok(())
    }
}

/// A pure query may tighten every screen resource but cannot enlarge the owner's limits.
pub(super) fn screen_min(owner: ScreenLimits, caller: ScreenLimits) -> ScreenLimits {
    ScreenLimits {
        max_cells: owner.max_cells.min(caller.max_cells),
        max_fields: owner.max_fields.min(caller.max_fields),
        max_raw_bytes: owner.max_raw_bytes.min(caller.max_raw_bytes),
        max_text_bytes: owner.max_text_bytes.min(caller.max_text_bytes),
        max_query_bytes: owner.max_query_bytes.min(caller.max_query_bytes),
        max_matches: owner.max_matches.min(caller.max_matches),
        max_work: owner.max_work.min(caller.max_work),
    }
}
