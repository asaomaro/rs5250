//! Locator lookups check the live statement/result chain before lending wire context.
//! Parent lifetimes and the known/unknown cleanup boundary come from Database research F30/F31/F33.
use super::{
    CleanupItem, CleanupTarget, CleanupVec, CounterLease, Key, LocalCleanup, LocalReclaim,
    Registry, RegistryOperation, RemoteState, Resources, Slots, Token, charge,
};
use crate::{
    client::database::{InputLobToken, LobTokenRef, OutputLobToken},
    database::{
        binding::InputLocatorWire,
        error::{DatabaseErrorKind as Kind, Result},
        format::{DescriptorRole, LocatorKind, LocatorMetadata, MarkerDirection},
        limits::{OperationWork, Resource, RetainedLedger, RetentionLease, WorkBudget},
        lob::{LobOperation, LobRequest, LobTarget},
        request::{StatementTarget, WireHandle},
        row::{DecodedCellRef, RowBatch},
        wire::OwnedRequest,
    },
};
use std::mem::size_of;
use zeroize::Zeroizing;

/// Only adapters for validated marker and result-row metadata create this private input.
pub(in crate::client::database) struct LocatorValue {
    pub(in crate::client::database) handle: Zeroizing<i32>,
    pub(in crate::client::database) kind: LocatorKind,
    pub(in crate::client::database) ccsid: u16,
    #[cfg(test)]
    pub(in crate::client::database) maximum: Option<i32>,
}

#[derive(Clone, Copy)]
enum Origin {
    Input { marker: usize },
    Output { result: Key, column: usize },
}

#[derive(Clone, Copy)]
pub(super) enum LocatorOwner {
    Exact(Key),
    Input(Key),
    Output(Key),
}

pub(super) struct Locator {
    statement: Key,
    rpb: u16,
    origin: Origin,
    value: LocatorValue,
    state: RemoteState,
    _lease: RetentionLease,
}

pub(in crate::client::database) struct LocatorContext<'a> {
    pub(in crate::client::database) target: LobTarget<'a>,
    pub(in crate::client::database) kind: LocatorKind,
    pub(in crate::client::database) ccsid: u16,
    #[cfg(test)]
    pub(in crate::client::database) maximum: Option<i32>,
}

struct Paid<T> {
    items: Vec<T>,
    _lease: RetentionLease,
}

impl<T> Paid<T> {
    fn new(count: usize, ledger: &RetainedLedger, work: &mut OperationWork<'_>) -> Result<Self> {
        work.limits().check(Resource::Locators, count)?;
        let requested = count.checked_mul(size_of::<T>()).ok_or(Kind::Overflow)?;
        charge(work, requested)?;
        let mut lease = ledger.lease(requested, 1)?;
        let mut items = Vec::new();
        items
            .try_reserve_exact(count)
            .map_err(|_| Kind::Allocation)?;
        work.limits().check(Resource::Locators, items.capacity())?;
        let extra = items
            .capacity()
            .checked_mul(size_of::<T>())
            .and_then(|actual| actual.checked_sub(requested))
            .ok_or(Kind::Overflow)?;
        charge(work, extra)?;
        lease.grow(extra)?;
        Ok(Self {
            items,
            _lease: lease,
        })
    }
}

struct OutputCell {
    row: usize,
    column: usize,
    token: OutputLobToken,
}

pub(in crate::client::database) struct OutputLocators(Paid<OutputCell>);

impl OutputLocators {
    pub(in crate::client::database) fn get(
        &self,
        row: usize,
        column: usize,
    ) -> Option<&OutputLobToken> {
        let index = self
            .0
            .items
            .binary_search_by_key(&(row, column), |cell| (cell.row, cell.column))
            .ok()?;
        Some(&self.0.items[index].token)
    }
}

pub(super) struct OutputPlan {
    initial: Option<Slots<Locator>>,
    entries: Paid<(Key, Locator)>,
    output: OutputLocators,
}

impl Registry {
    /// Output LOB work belongs to the actual execution that received its result row.
    pub(in crate::client::database) fn prepare_lob_operation<'a, T>(
        &'a mut self,
        token: LobTokenRef<'_>,
        session: &mut WorkBudget,
        prepare: impl for<'r, 'w> FnOnce(LocatorContext<'r>, &mut OperationWork<'w>) -> Result<T>,
    ) -> Result<(CounterLease<'a>, T)> {
        let key = self.resources.locator_key(token)?;
        let locator = self.resources.locator_slots()?.get(key)?;
        let mut lease = match locator.origin {
            Origin::Input { .. } => self.counters.control.lease()?,
            Origin::Output { result, .. } => {
                let (execution, _) = self.resources.live_locator_result(result)?;
                self.counters
                    .executions
                    .take(&self.resources.identity, execution)?
            }
        };
        let prepared = {
            let mut operation = lease.operation(session)?;
            let context = self.resources.locator_context(token, &mut operation)?;
            prepare(context, operation.work())?
        };
        Ok((lease, prepared))
    }
}

impl Resources {
    /// Use only the input marker's admitted descriptor as the source of the host handle.
    pub(in crate::client::database) fn input_from_metadata(
        &mut self,
        statement: &super::StatementToken,
        marker: usize,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<InputLobToken> {
        self.admit(operation)?;
        operation.control(&self.identity)?;
        let markers = self.markers(statement)?.ok_or(Kind::InvalidInput)?;
        let descriptor = markers.field(marker).ok_or(Kind::InvalidInput)?;
        if markers.marker_direction(marker) != Some(MarkerDirection::Input)
            || descriptor.width() != 4
        {
            return Err(Kind::UnsupportedCapability.into());
        }
        let locator = descriptor.locator_metadata().ok_or(Kind::UnsupportedType)?;
        let handle = locator.hint.ok_or(Kind::UnsupportedCapability)?;
        let key = self.key(&statement.inner)?;
        let words = markers.len().div_ceil(u64::BITS as usize);
        let history = match self.statements.get(key)?.freed_input_lobs.as_ref() {
            Some(history) => {
                // Distinct markers may carry the same prepared hint. Free retires the
                // former handle even when the caller selects a different marker.
                for (word, &retired) in history.items.iter().enumerate() {
                    operation.work().charge(1)?;
                    let mut unvisited = retired;
                    while unvisited != 0 {
                        operation.work().charge(1)?;
                        let bit = unvisited.trailing_zeros();
                        let previous = word * u64::BITS as usize + bit as usize;
                        let descriptor = markers.field(previous).ok_or(Kind::Internal)?;
                        if descriptor.locator_metadata().and_then(|value| value.hint)
                            == Some(handle)
                        {
                            return Err(Kind::StaleResource.into());
                        }
                        unvisited &= !(1u64 << bit);
                    }
                }
                None
            }
            None => {
                let mut history = CleanupVec::new(words, &self.ledger, operation.work())?;
                operation
                    .work()
                    .charge(u64::try_from(words).map_err(|_| Kind::Overflow)?)?;
                history.items.resize(words, 0);
                Some(history)
            }
        };
        let value = LocatorValue {
            handle: Zeroizing::new(handle),
            kind: locator.kind,
            ccsid: locator.ccsid,
            #[cfg(test)]
            maximum: locator.maximum,
        };
        let token = self.register_input_locator(statement, marker, value, operation)?;
        if let Some(history) = history {
            self.statements
                .get_mut(key)
                .expect("registering an input locator leaves its statement installed")
                .freed_input_lobs = Some(history);
        }
        Ok(token)
    }

    /// Lend the host handle only to the exact input marker that granted the capability.
    pub(in crate::client::database) fn binding_locator(
        &self,
        input: &InputLobToken,
        statement: &super::StatementToken,
        marker: usize,
        work: &mut OperationWork<'_>,
    ) -> Result<InputLocatorWire<'_>> {
        work.check_affinity(&self.affinity)?;
        work.charge(1)?;
        let key = self.locator_key(LobTokenRef::Input(input))?;
        let statement = self.key(&statement.inner)?;
        let entry = self.locator_slots()?.get(key)?;
        if entry.statement != statement
            || !matches!(entry.origin, Origin::Input { marker: source } if source == marker)
        {
            return Err(Kind::WrongOwner.into());
        }
        if entry.state != RemoteState::Live {
            return Err(Kind::Busy.into());
        }
        if self.live_locator_statement(statement)? != entry.rpb {
            return Err(Kind::WrongOwner.into());
        }
        Ok(InputLocatorWire::new(
            marker,
            entry.value.kind,
            entry.value.ccsid,
            &entry.value.handle,
        ))
    }

    /// Register a host-supplied input locator under a live statement and its marker.
    pub(in crate::client::database) fn register_input_locator(
        &mut self,
        statement: &super::StatementToken,
        marker: usize,
        value: LocatorValue,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<InputLobToken> {
        self.admit(operation)?;
        operation.control(&self.identity)?;
        let statement = self.key(&statement.inner)?;
        operation.work.limits().check(
            Resource::Markers,
            marker.checked_add(1).ok_or(Kind::Overflow)?,
        )?;
        let inner = self.register_locator(statement, Origin::Input { marker }, value, operation)?;
        Ok(InputLobToken { inner })
    }

    /// Compose the same owner and duplicate checks for the isolated registry tests.
    #[cfg(test)]
    pub(in crate::client::database) fn register_output_locator(
        &mut self,
        result: &super::ResultToken,
        column: usize,
        value: LocatorValue,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<OutputLobToken> {
        let (result, statement) = self.output_owner(result, operation)?;
        operation.work.limits().check(
            Resource::Columns,
            column.checked_add(1).ok_or(Kind::Overflow)?,
        )?;
        let inner = self.register_locator(
            statement,
            Origin::Output { result, column },
            value,
            operation,
        )?;
        Ok(OutputLobToken { inner })
    }

    fn output_owner(
        &self,
        result: &super::ResultToken,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<(Key, Key)> {
        self.admit(operation)?;
        let result = self.key(&result.inner)?;
        let (execution, statement) = self.live_locator_result(result)?;
        operation.execution(&self.identity, execution)?;
        Ok((result, statement))
    }

    fn pending_slots(&self, work: &mut OperationWork<'_>) -> Result<Option<Slots<Locator>>> {
        // Open and scalar-only results need no locator storage.
        if self.locators.is_some() {
            return Ok(None);
        }
        let count =
            usize::try_from(self.limits.get(Resource::Locators)).map_err(|_| Kind::Overflow)?;
        Slots::new(count, &self.ledger, work).map(Some)
    }

    /// Allocate every output capability without publishing any part of the fetched batch.
    pub(super) fn prepare_output_locators(
        &self,
        result: &super::ResultToken,
        rows: &RowBatch,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<Option<OutputPlan>> {
        let (result, statement) = self.output_owner(result, operation)?;
        if rows.row_count() == 0 {
            return Ok(None);
        }
        let work = operation.work();
        charge(work, rows.column_count())?;
        if !rows.has_locator_columns() {
            return Ok(None);
        }
        let cells = rows
            .row_count()
            .checked_mul(rows.column_count())
            .ok_or(Kind::Overflow)?;
        charge(work, cells)?;
        let count = output_candidates(rows).count();
        work.limits().check(Resource::Locators, count)?;
        if count == 0 {
            return Ok(None);
        }
        let rpb = self.live_locator_statement(statement)?;
        let initial = self.pending_slots(work)?;
        let slots = self
            .locators
            .as_ref()
            .or(initial.as_ref())
            .ok_or(Kind::Internal)?;
        let mut entries = Paid::new(count, &self.ledger, work)?;
        let mut output = OutputLocators(Paid::new(count, &self.ledger, work)?);
        let mut slots_for_batch = slots.values.iter().enumerate();
        charge(work, cells)?;
        for (row, column, handle, metadata) in output_candidates(rows) {
            let origin = Origin::Output { result, column };
            for slot in &slots.values {
                work.charge(1)?;
                if let Some(entry) = &slot.value {
                    check_duplicate(entry, rpb, origin, *handle)?;
                }
            }
            for (_, entry) in &entries.items {
                work.charge(1)?;
                check_duplicate(entry, rpb, origin, *handle)?;
            }
            let key = loop {
                let (slot, entry) = slots_for_batch.next().ok_or(Kind::Limit)?;
                work.charge(1)?;
                if entry.value.is_none() {
                    break Key {
                        slot,
                        generation: entry.generation,
                    };
                }
            };
            let inner = self.token(key, work)?;
            let lease = self.ledger.lease(0, 1)?;
            entries.items.push((
                key,
                Locator {
                    statement,
                    rpb,
                    origin,
                    value: LocatorValue {
                        handle: Zeroizing::new(*handle),
                        kind: metadata.kind,
                        ccsid: metadata.ccsid,
                        #[cfg(test)]
                        maximum: metadata.maximum,
                    },
                    state: RemoteState::Live,
                    _lease: lease,
                },
            ));
            output.0.items.push(OutputCell {
                row,
                column,
                token: OutputLobToken { inner },
            });
        }
        Ok(Some(OutputPlan {
            initial,
            entries,
            output,
        }))
    }

    /// Install exactly the preadmitted slots after successful fetch finalization.
    pub(super) fn install_output_locators(&mut self, plan: OutputPlan) -> OutputLocators {
        if let Some(initial) = plan.initial {
            self.locators = Some(initial);
        }
        let slots = self
            .locators
            .as_mut()
            .expect("plan admitted locator storage");
        for (key, locator) in plan.entries.items {
            slots.values[key.slot].value = Some(locator);
        }
        plan.output
    }

    fn live_locator_statement(&self, key: Key) -> Result<u16> {
        let statement = self.statements.get(key)?;
        if !statement.valid {
            return Err(Kind::StaleResource.into());
        }
        if statement.rpb_state != RemoteState::Live {
            return Err(Kind::Busy.into());
        }
        Ok(statement.rpb)
    }

    fn live_locator_result(&self, key: Key) -> Result<(Key, Key)> {
        let result = self.results.get(key)?;
        let execution = self.executions.get(result.parent)?;
        if !result.valid || !execution.valid {
            return Err(Kind::StaleResource.into());
        }
        if result.state != RemoteState::Live || execution.state != RemoteState::Live {
            return Err(Kind::Busy.into());
        }
        self.live_locator_statement(execution.parent)?;
        Ok((result.parent, execution.parent))
    }

    /// Keep an admitted handle unique within its RPB until the matching resource is reclaimed.
    fn register_locator(
        &mut self,
        statement: Key,
        origin: Origin,
        value: LocatorValue,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<Token> {
        let rpb = self.live_locator_statement(statement)?;
        let pending = self.pending_slots(operation.work())?;
        let slots = self
            .locators
            .as_ref()
            .or(pending.as_ref())
            .ok_or(Kind::Internal)?;
        for slot in &slots.values {
            operation.work.charge(1)?;
            if let Some(entry) = &slot.value {
                check_duplicate(entry, rpb, origin, *value.handle)?;
            }
        }
        let key = slots.vacant(&mut operation.work)?;
        let token = self.token(key, &mut operation.work)?;
        let lease = self.ledger.lease(0, 1)?;
        if let Some(slots) = pending {
            self.locators = Some(slots);
        }
        let slots = self
            .locators
            .as_mut()
            .expect("admitted or installed locator slots");
        slots.values[key.slot].value = Some(Locator {
            statement,
            rpb,
            origin,
            value,
            state: RemoteState::Live,
            _lease: lease,
        });
        Ok(token)
    }

    pub(super) fn locator_key(&self, token: LobTokenRef<'_>) -> Result<Key> {
        let key = self.key(token.token())?;
        if !matches!(
            (token, self.locator_slots()?.get(key)?.origin),
            (LobTokenRef::Input(_), Origin::Input { .. })
                | (LobTokenRef::Output(_), Origin::Output { .. })
        ) {
            return Err(Kind::WrongOwner.into());
        }
        Ok(key)
    }

    fn locator_slots(&self) -> Result<&Slots<Locator>> {
        self.locators
            .as_ref()
            .ok_or_else(|| Kind::StaleResource.into())
    }

    /// Preserve RPB ownership while any locator still holds it, including a pending free.
    pub(super) fn locator_rpb_occupied(
        &self,
        id: u16,
        work: &mut OperationWork<'_>,
    ) -> Result<bool> {
        if let Some(slots) = &self.locators {
            for slot in &slots.values {
                work.charge(1)?;
                if slot.value.as_ref().is_some_and(|entry| entry.rpb == id) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// Parent cleanup preadmits each locator and generation before encoding the entire plan.
    pub(super) fn cleanup_locators(
        &self,
        owner: LocatorOwner,
        work: &mut OperationWork<'_>,
        emit: &mut impl FnMut(CleanupItem, &mut OperationWork<'_>) -> Result<()>,
    ) -> Result<()> {
        if let LocatorOwner::Exact(key) = owner {
            work.charge(1)?;
            return self.plan_locator_cleanup(key, self.locator_slots()?.get(key)?, work, emit);
        }
        let Some(slots) = &self.locators else {
            return Ok(());
        };
        for (index, slot) in slots.values.iter().enumerate() {
            work.charge(1)?;
            let Some(locator) = &slot.value else {
                continue;
            };
            let selected = match (owner, locator.origin) {
                (LocatorOwner::Input(statement), Origin::Input { .. }) => {
                    statement == locator.statement
                }
                (LocatorOwner::Output(expected), Origin::Output { result, .. }) => {
                    expected == result
                }
                _ => false,
            };
            if selected {
                let key = Key {
                    slot: index,
                    generation: slot.generation,
                };
                self.plan_locator_cleanup(key, locator, work, emit)?;
            }
        }
        Ok(())
    }

    fn plan_locator_cleanup(
        &self,
        key: Key,
        locator: &Locator,
        work: &mut OperationWork<'_>,
        emit: &mut impl FnMut(CleanupItem, &mut OperationWork<'_>) -> Result<()>,
    ) -> Result<()> {
        match locator.state {
            RemoteState::Live => {}
            RemoteState::Unknown | RemoteState::Closing => return Err(Kind::Closed.into()),
            _ => return Err(Kind::Internal.into()),
        }
        if self.live_locator_statement(locator.statement)? != locator.rpb {
            return Err(Kind::Internal.into());
        }
        let parent_closed = match locator.origin {
            Origin::Input { .. } => false,
            Origin::Output { result, .. } => {
                let cursor = self.results.get(result).map_err(|_| Kind::Internal)?;
                let execution = self
                    .executions
                    .get(cursor.parent)
                    .map_err(|_| Kind::Internal)?;
                if execution.parent != locator.statement
                    || !execution.valid
                    || execution.state != RemoteState::Live
                {
                    return Err(Kind::Internal.into());
                }
                match cursor.state {
                    RemoteState::Live if cursor.valid => false,
                    RemoteState::Gone if !cursor.valid => true,
                    RemoteState::Closing | RemoteState::Unknown => return Err(Kind::Closed.into()),
                    _ => return Err(Kind::Internal.into()),
                }
            }
        };
        let generation = self.generation(self.locator_slots()?, key)?;
        emit(
            CleanupItem::Step(
                CleanupTarget::Locator {
                    key,
                    statement: locator.statement,
                    parent_closed,
                },
                false,
            ),
            work,
        )?;
        emit(
            CleanupItem::Local(LocalReclaim {
                target: LocalCleanup::Locator(key),
                generation,
            }),
            work,
        )
    }

    pub(super) fn encode_lob_free(
        &self,
        key: Key,
        statement: StatementTarget,
        work: &mut OperationWork<'_>,
    ) -> Result<OwnedRequest> {
        let locator = self.locator_slots()?.get(key)?;
        LobRequest::new(
            LobTarget {
                statement,
                handle: &locator.value.handle,
                column: None,
            },
            LobOperation::Free,
            work,
        )?
        .encode_owned(&self.ledger, work)
    }

    pub(super) fn cleanup_locator_attempted(&mut self, key: Key) -> Result<()> {
        let locator = self.locators.as_mut().ok_or(Kind::Internal)?.get_mut(key)?;
        if locator.state != RemoteState::Live {
            return Err(Kind::Closed.into());
        }
        locator.state.delete_attempted()
    }

    pub(super) fn cleanup_locator_settled(&mut self, key: Key) -> Result<()> {
        self.locators
            .as_mut()
            .ok_or(Kind::Internal)?
            .get_mut(key)?
            .state
            .deleted()
    }

    pub(super) fn check_locator_reclaim(&self, key: Key) -> Result<()> {
        let locator = self.locator_slots()?.get(key)?;
        if locator.state != RemoteState::Gone {
            return Err(Kind::Busy.into());
        }
        if let Origin::Input { marker } = locator.origin
            && let Some(history) = &self.statements.get(locator.statement)?.freed_input_lobs
            && history.items.get(input_lob_bit(marker).0).is_none()
        {
            return Err(Kind::Internal.into());
        }
        Ok(())
    }

    pub(super) fn reclaim_settled_locator(&mut self, key: Key, generation: u64) {
        let slots = self.locators.as_mut().expect("checked locator table");
        let locator = slots.get(key).expect("checked settled locator");
        // Prepared metadata still contains the original input handle. Free cannot authorize
        // minting it again from that same marker; only a new prepare supplies fresh authority.
        if let Origin::Input { marker } = locator.origin
            && let Some(history) = self
                .statements
                .get_mut(locator.statement)
                .expect("checked parent statement")
                .freed_input_lobs
                .as_mut()
        {
            let (word, bit) = input_lob_bit(marker);
            history.items[word] |= bit;
        }
        slots.remove(key, generation);
    }

    /// Borrow the signed handle and checked statement/column context without detaching authority.
    pub(in crate::client::database) fn locator_context(
        &self,
        token: LobTokenRef<'_>,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<LocatorContext<'_>> {
        self.admit(operation)?;
        let key = self.locator_key(token)?;
        let entry = self.locator_slots()?.get(key)?;
        if entry.state != RemoteState::Live {
            return Err(Kind::Busy.into());
        }
        let handle = self.live_locator_statement(entry.statement)?;
        if handle != entry.rpb {
            return Err(Kind::WrongOwner.into());
        }
        let column = match entry.origin {
            Origin::Input { .. } => {
                operation.control(&self.identity)?;
                None
            }
            Origin::Output { result, column } => {
                let (execution, statement) = self.live_locator_result(result)?;
                operation.control_or_execution(&self.identity, execution)?;
                if statement != entry.statement {
                    return Err(Kind::WrongOwner.into());
                }
                Some((DescriptorRole::Columns, column))
            }
        };
        Ok(LocatorContext {
            target: LobTarget {
                statement: StatementTarget {
                    instance: 0,
                    handle: WireHandle::new(handle),
                },
                handle: &entry.value.handle,
                column,
            },
            kind: entry.value.kind,
            ccsid: entry.value.ccsid,
            #[cfg(test)]
            maximum: entry.value.maximum,
        })
    }

    /// First mark a pending free; a failed or dropped exchange must retain the slot.
    #[cfg(test)]
    pub(in crate::client::database) fn locator_free_attempted(
        &mut self,
        token: LobTokenRef<'_>,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<()> {
        operation.control(&self.identity)?;
        self.locator_context(token, operation)?;
        let key = self.locator_key(token)?;
        self.generation(self.locator_slots()?, key)?;
        self.cleanup_locator_attempted(key)
    }

    /// Only the consumer of the matching complete free acknowledgement may reclaim this slot.
    #[cfg(test)]
    pub(in crate::client::database) fn locator_free_acknowledged(
        &mut self,
        token: LobTokenRef<'_>,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<()> {
        self.admit(operation)?;
        operation.control(&self.identity)?;
        let key = self.locator_key(token)?;
        let generation = self.generation(self.locator_slots()?, key)?;
        self.cleanup_locator_settled(key)?;
        self.check_locator_reclaim(key)?;
        self.reclaim_settled_locator(key, generation);
        Ok(())
    }
}

fn input_lob_bit(marker: usize) -> (usize, u64) {
    let width = u64::BITS as usize;
    (marker / width, 1 << (marker % width))
}

fn check_duplicate(entry: &Locator, rpb: u16, origin: Origin, handle: i32) -> Result<()> {
    let same_marker = matches!(
        (origin, entry.origin),
        (Origin::Input { marker }, Origin::Input { marker: existing }) if marker == existing
    );
    if entry.rpb == rpb && (same_marker || *entry.value.handle == handle) {
        return Err(Kind::Busy.into());
    }
    Ok(())
}

fn output_candidates(
    rows: &RowBatch,
) -> impl Iterator<Item = (usize, usize, &i32, &LocatorMetadata)> {
    (0..rows.row_count()).flat_map(move |row| {
        (0..rows.column_count()).filter_map(move |column| match rows.decoded_cell(row, column)? {
            DecodedCellRef::Locator { locator, metadata } => {
                Some((row, column, locator.handle()?, metadata))
            }
            DecodedCellRef::Scalar(_) => None,
        })
    })
}
