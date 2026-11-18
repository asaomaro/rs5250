//! Resources and actual work counters are disjoint owners, so one operation can borrow both.
//! A counter lease spans preflight, encoding, every reply and metadata admission without resetting
//! OperationWork. Its Drop restores the actual counter to its checked destination even on error.
//! Local invalidation remains separate from remote acknowledgement (parent architecture C5/C6;
//! 20261117-native-hostserver-database/03-statement-client T3, taskcheck R1).
use super::{ExecutionToken, ResultToken, StatementToken};
use crate::database::{
    diagnostic::DiagnosticReply,
    error::{DatabaseErrorKind as Kind, Result},
    format::{DescriptorRole, DescriptorSet, MetadataRecordRef, MetadataReply},
    limits::{
        DatabaseLimits, ExecutionWork, OperationWork, OwnedOperation, Resource, RetainedLedger,
        RetentionLease, WorkAffinity, WorkBudget,
    },
    request::{StatementKind, WireHandle},
};
use std::{
    mem::size_of,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

pub(super) mod locators;
use locators::{Locator, LocatorOwner, OutputLocators, OutputPlan};

const LAST_ID: u16 = 9998;

/// Identity and terminal failure remain paid until the last caller-held token disappears.
struct Identity {
    unusable: AtomicBool,
    _lease: RetentionLease,
}
impl Identity {
    /// No checked-counter failure can reopen the conversation through another resource owner.
    fn ready(&self) -> Result<()> {
        if self.unusable.load(Ordering::Relaxed) {
            Err(Kind::Closed.into())
        } else {
            Ok(())
        }
    }
    fn poison(&self) {
        self.unusable.store(true, Ordering::Relaxed);
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
struct Key {
    slot: usize,
    generation: u64,
}
/// Public capabilities can neither construct nor extract these private local coordinates.
pub(super) struct Token {
    identity: Arc<Identity>,
    key: Key,
    _lease: RetentionLease,
}
struct Slot<T> {
    generation: u64,
    value: Option<T>,
}
struct Slots<T> {
    values: Vec<Slot<T>>,
    _lease: RetentionLease,
}
impl<T> Slots<T> {
    /// Precharge requested backing and initialization before allocating, then admit actual capacity.
    fn new(count: usize, ledger: &RetainedLedger, work: &mut OperationWork<'_>) -> Result<Self> {
        let requested = count
            .checked_mul(size_of::<Slot<T>>())
            .ok_or(Kind::Overflow)?;
        charge(work, requested)?;
        let mut lease = ledger.lease(requested, 1)?;
        let mut values = Vec::new();
        values
            .try_reserve_exact(count)
            .map_err(|_| Kind::Allocation)?;
        let actual = values
            .capacity()
            .checked_mul(size_of::<Slot<T>>())
            .ok_or(Kind::Overflow)?;
        let additional = actual.checked_sub(requested).ok_or(Kind::Internal)?;
        charge(work, additional)?;
        lease.grow(additional)?;
        values.resize_with(count, || Slot {
            generation: 1,
            value: None,
        });
        Ok(Self {
            values,
            _lease: lease,
        })
    }
    /// Charge before every visited slot, including the final visit of a full-table refusal.
    fn vacant(&self, work: &mut OperationWork<'_>) -> Result<Key> {
        for (slot, entry) in self.values.iter().enumerate() {
            work.charge(1)?;
            if entry.value.is_none() {
                return Ok(Key {
                    slot,
                    generation: entry.generation,
                });
            }
        }
        Err(Kind::Limit.into())
    }
    fn get(&self, key: Key) -> Result<&T> {
        self.values
            .get(key.slot)
            .filter(|s| s.generation == key.generation)
            .and_then(|s| s.value.as_ref())
            .ok_or_else(|| Kind::StaleResource.into())
    }
    fn get_mut(&mut self, key: Key) -> Result<&mut T> {
        self.values
            .get_mut(key.slot)
            .filter(|s| s.generation == key.generation)
            .and_then(|s| s.value.as_mut())
            .ok_or_else(|| Kind::StaleResource.into())
    }
    /// Compute checked replacement generation before changing or dropping any owner.
    fn next_generation(&self, key: Key) -> Result<u64> {
        self.get(key)?;
        key.generation
            .checked_add(1)
            .ok_or_else(|| Kind::Overflow.into())
    }
    /// Pending reservation validates the selected vacant candidate itself, never an occupied-only lookup.
    fn vacant_next_generation(&self, key: Key) -> Result<u64> {
        let slot = self
            .values
            .get(key.slot)
            .filter(|slot| slot.generation == key.generation && slot.value.is_none())
            .ok_or(Kind::StaleResource)?;
        slot.generation
            .checked_add(1)
            .ok_or_else(|| Kind::Overflow.into())
    }
    /// Caller has already validated the generation and admitted every fallible cleanup prerequisite.
    fn remove(&mut self, key: Key, generation: u64) {
        let slot = &mut self.values[key.slot];
        slot.value = None;
        slot.generation = generation;
    }
}

/// Reserved is proven unallocated only until the network owner records its first send attempt.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RemoteState {
    Reserved,
    Live,
    Closing,
    Gone,
    Unknown,
}
impl RemoteState {
    /// Preserve uncertainty before the first network write can occur.
    fn attempted(&mut self) -> Result<()> {
        if *self != Self::Reserved {
            return Err(Kind::InvalidInput.into());
        }
        *self = Self::Unknown;
        Ok(())
    }
    /// Admit only the matching complete creation acknowledgement.
    fn created(&mut self) -> Result<()> {
        if *self != Self::Unknown {
            return Err(Kind::InvalidInput.into());
        }
        *self = Self::Live;
        Ok(())
    }
    /// Permit a first cleanup attempt, never an automatic retry of an uncertain deletion.
    fn delete_attempted(&mut self) -> Result<()> {
        if !matches!(*self, Self::Live | Self::Unknown) {
            return Err(Kind::InvalidInput.into());
        }
        *self = Self::Closing;
        Ok(())
    }
    /// Record a complete acknowledgement independently from local invalidation.
    fn deleted(&mut self) -> Result<()> {
        if *self != Self::Closing {
            return Err(Kind::InvalidInput.into());
        }
        *self = Self::Gone;
        Ok(())
    }
    /// Only proven unallocated or acknowledged terminal state permits local reclamation.
    fn settled(self) -> bool {
        matches!(self, Self::Reserved | Self::Gone)
    }
}
struct MetadataSlot {
    owner: MetadataReply,
    index: usize,
}
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "20261117-native-hostserver-database/03-statement-client T5/T7 own metadata consumers"
    )
)]
impl MetadataSlot {
    /// Retain the validated reply instead of extracting or duplicating a borrowed descriptor set.
    fn new(
        owner: MetadataReply,
        index: usize,
        role: DescriptorRole,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        if !ledger.same_domain(owner.envelope().raw().ledger()) {
            return Err(Kind::WrongOwner.into());
        }
        owner.check_current_limits(work)?;
        match owner.record(index) {
            Some(MetadataRecordRef::Descriptors(set)) if set.role() == role => {}
            _ => return Err(Kind::InvalidInput.into()),
        }
        Ok(Self { owner, index })
    }
}
/// Admission failures return the existing charged diagnostic owner rather than losing reply evidence.
pub(super) struct MetadataAdmissionFailure {
    pub(super) kind: Kind,
    pub(super) diagnostics: Option<DiagnosticReply>,
}
/// One prepare envelope owns every metadata record; the marker index preserves NoData distinctly.
struct StatementMetadata {
    owner: MetadataReply,
    marker_index: usize,
    diagnostics: Option<DiagnosticReply>,
}
struct Statement {
    valid: bool,
    kind: StatementKind,
    rpb: u16,
    rpb_state: RemoteState,
    descriptor_state: RemoteState,
    stored_state: RemoteState,
    metadata: Option<StatementMetadata>,
    freed_input_lobs: Option<CleanupVec<u64>>,
    creation_diagnostics: Option<DiagnosticReply>,
    _lease: RetentionLease,
}
struct Execution {
    valid: bool,
    parent: Key,
    state: RemoteState,
    declared_results: Option<u64>,
    _lease: RetentionLease,
}
struct CursorResult {
    valid: bool,
    parent: Key,
    state: RemoteState,
    columns: Option<MetadataSlot>,
    prepared_columns: Option<usize>,
    exhausted: bool,
    _lease: RetentionLease,
}

/// One unleased actual counter exists for every occupied execution resource slot.
struct CounterSlot {
    generation: u64,
    value: Option<ExecutionWork>,
}
/// Counter backing is fixed and paid independently from resource entries.
pub(super) struct ExecutionCounters {
    slots: Vec<CounterSlot>,
    identity: Arc<Identity>,
    affinity: WorkAffinity,
    _lease: RetentionLease,
}
pub(super) struct ControlCounter {
    value: Option<ExecutionWork>,
    identity: Arc<Identity>,
}
/// Control and execution counter borrows are independent, permitting cleanup under control work.
pub(super) struct Counters {
    pub(super) control: ControlCounter,
    pub(super) executions: ExecutionCounters,
}
/// Counter storage cannot be extracted, cloned, or restored to another generation.
pub(super) struct CounterLease<'a> {
    counter: Option<CounterOwner>,
    destination: CounterDestination<'a>,
}
enum CounterOwner {
    Fresh(ExecutionWork),
    Active(OwnedOperation),
}
impl CounterOwner {
    /// Ending this scope returns the same actual counter, including every charge already committed.
    fn into_execution(self) -> ExecutionWork {
        match self {
            Self::Fresh(counter) => counter,
            Self::Active(owner) => owner.into_execution(),
        }
    }
}
enum Destination<'a> {
    Control(&'a mut ControlCounter),
    Execution {
        counters: &'a mut ExecutionCounters,
        key: Option<Key>,
    },
}
/// Borrowed alongside the counter so a new slot can bind while OperationWork borrows the counter.
pub(super) struct CounterDestination<'a> {
    target: Destination<'a>,
}
impl ControlCounter {
    /// Taking a control counter never borrows the separate execution counter collection.
    pub(super) fn lease(&mut self) -> Result<CounterLease<'_>> {
        self.identity.ready()?;
        let counter = self.value.take().ok_or(Kind::Busy)?;
        Ok(CounterLease {
            counter: Some(CounterOwner::Fresh(counter)),
            destination: CounterDestination {
                target: Destination::Control(self),
            },
        })
    }
}
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "20261117-native-hostserver-database/03-statement-client T6-T8 lease execution counters"
    )
)]
impl ExecutionCounters {
    #[cfg(test)]
    pub(super) fn work_for_test(&self, token: &ExecutionToken) -> u64 {
        self.slots[token.inner.key.slot]
            .value
            .as_ref()
            .expect("unleased execution counter")
            .used()
            .0
    }

    /// Initialize fixed counter destinations under the same constructor operation and ledger.
    fn new(
        count: usize,
        identity: Arc<Identity>,
        affinity: WorkAffinity,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        let requested = count
            .checked_mul(size_of::<CounterSlot>())
            .ok_or(Kind::Overflow)?;
        charge(work, requested)?;
        let mut lease = ledger.lease(requested, 1)?;
        let mut slots = Vec::new();
        slots
            .try_reserve_exact(count)
            .map_err(|_| Kind::Allocation)?;
        let actual = slots
            .capacity()
            .checked_mul(size_of::<CounterSlot>())
            .ok_or(Kind::Overflow)?;
        let additional = actual.checked_sub(requested).ok_or(Kind::Internal)?;
        charge(work, additional)?;
        lease.grow(additional)?;
        slots.resize_with(count, || CounterSlot {
            generation: 1,
            value: None,
        });
        Ok(Self {
            slots,
            identity,
            affinity,
            _lease: lease,
        })
    }
    /// An unbound fresh counter charges failed preflight to session work without publishing a slot.
    pub(super) fn fresh(&mut self) -> Result<CounterLease<'_>> {
        self.identity.ready()?;
        let counter = self.affinity.execution();
        Ok(CounterLease {
            counter: Some(CounterOwner::Fresh(counter)),
            destination: CounterDestination {
                target: Destination::Execution {
                    counters: self,
                    key: None,
                },
            },
        })
    }
    /// Take the actual previous counter, preserving every accumulated row, result and work charge.
    pub(super) fn lease(&mut self, token: &ExecutionToken) -> Result<CounterLease<'_>> {
        self.take(&token.inner.identity, token.inner.key)
    }
    fn take(&mut self, identity: &Arc<Identity>, key: Key) -> Result<CounterLease<'_>> {
        self.identity.ready()?;
        if !Arc::ptr_eq(&self.identity, identity) {
            return Err(Kind::WrongOwner.into());
        }
        let slot = self
            .slots
            .get_mut(key.slot)
            .filter(|s| s.generation == key.generation)
            .ok_or(Kind::StaleResource)?;
        let counter = slot.value.take().ok_or(Kind::Busy)?;
        Ok(CounterLease {
            counter: Some(CounterOwner::Fresh(counter)),
            destination: CounterDestination {
                target: Destination::Execution {
                    counters: self,
                    key: Some(key),
                },
            },
        })
    }
    /// Reclamation requires matching unleased actual counter authority, not just a local state flag.
    fn check_reclaim(&self, identity: &Arc<Identity>, key: Key) -> Result<()> {
        if !Arc::ptr_eq(&self.identity, identity) {
            return Err(Kind::WrongOwner.into());
        }
        let slot = self
            .slots
            .get(key.slot)
            .filter(|s| s.generation == key.generation)
            .ok_or(Kind::StaleResource)?;
        if slot.value.is_none() {
            return Err(Kind::Busy.into());
        }
        Ok(())
    }
    fn remove(&mut self, key: Key, generation: u64) {
        let slot = &mut self.slots[key.slot];
        slot.value = None;
        slot.generation = generation;
    }
}
impl<'a> CounterLease<'a> {
    /// Seal the actual operation together with its return destination; callers cannot mismatch them.
    pub(super) fn operation<'b>(
        &'b mut self,
        session: &'b mut WorkBudget,
    ) -> Result<RegistryOperation<'b, 'a>> {
        if matches!(self.counter, Some(CounterOwner::Fresh(_))) {
            let Some(CounterOwner::Fresh(counter)) = self.counter.take() else {
                return Err(Kind::Internal.into());
            };
            match OwnedOperation::start(counter, session) {
                Ok(owner) => self.counter = Some(CounterOwner::Active(owner)),
                Err((error, counter)) => {
                    self.counter = Some(CounterOwner::Fresh(counter));
                    return Err(error);
                }
            }
        }
        let Some(CounterOwner::Active(owner)) = self.counter.as_mut() else {
            return Err(Kind::Internal.into());
        };
        let work = owner.borrow(session)?;
        Ok(RegistryOperation {
            work,
            destination: &mut self.destination,
        })
    }
}
/// This proof cannot be cloned or detached from the actual counter borrowed by its operation.
pub(super) struct RegistryOperation<'a, 'b> {
    work: OperationWork<'a>,
    destination: &'a mut CounterDestination<'b>,
}
impl<'a> RegistryOperation<'a, '_> {
    /// Borrow the same operation for pure encode/decode and every frame without restarting it.
    pub(super) fn work(&mut self) -> &mut OperationWork<'a> {
        &mut self.work
    }
    fn check_registry(&self, identity: &Arc<Identity>) -> Result<()> {
        let owner = match &self.destination.target {
            Destination::Control(owner) => &owner.identity,
            Destination::Execution { counters, .. } => &counters.identity,
        };
        if !Arc::ptr_eq(owner, identity) {
            return Err(Kind::WrongOwner.into());
        }
        Ok(())
    }
    fn control(&self, identity: &Arc<Identity>) -> Result<()> {
        self.check_registry(identity)?;
        if !matches!(self.destination.target, Destination::Control(_)) {
            return Err(Kind::WrongOwner.into());
        }
        Ok(())
    }
    fn execution(&self, identity: &Arc<Identity>, key: Key) -> Result<()> {
        self.destination.authorizes(identity, key)
    }
    fn control_or_execution(&self, identity: &Arc<Identity>, key: Key) -> Result<()> {
        match &self.destination.target {
            Destination::Control(_) => self.control(identity),
            _ => self.execution(identity, key),
        }
    }
}
impl CounterDestination<'_> {
    /// Validate every fallible condition before either resource or counter binding is published.
    fn can_bind(&self, identity: &Arc<Identity>, key: Key) -> Result<()> {
        let Destination::Execution {
            counters,
            key: bound,
        } = &self.target
        else {
            return Err(Kind::WrongOwner.into());
        };
        if !Arc::ptr_eq(&counters.identity, identity) {
            return Err(Kind::WrongOwner.into());
        }
        if bound.is_some() {
            return Err(Kind::Busy.into());
        }
        let slot = counters
            .slots
            .get(key.slot)
            .filter(|s| s.generation == key.generation)
            .ok_or(Kind::StaleResource)?;
        if slot.value.is_some() {
            return Err(Kind::Busy.into());
        }
        Ok(())
    }
    /// Only called directly after can_bind with the same exclusive resource/counter borrows.
    fn bind(&mut self, key: Key) {
        if let Destination::Execution { key: bound, .. } = &mut self.target {
            *bound = Some(key);
        }
    }
    /// Result counters must advance the execution currently owned by this lease.
    fn authorizes(&self, identity: &Arc<Identity>, key: Key) -> Result<()> {
        match &self.target {
            Destination::Execution {
                counters,
                key: Some(bound),
            } if Arc::ptr_eq(&counters.identity, identity) && *bound == key => Ok(()),
            _ => Err(Kind::WrongOwner.into()),
        }
    }
}
impl Drop for CounterLease<'_> {
    fn drop(&mut self) {
        let Some(counter) = self.counter.take().map(CounterOwner::into_execution) else {
            return;
        };
        match &mut self.destination.target {
            Destination::Control(owner) => {
                if owner.value.is_none() {
                    owner.value = Some(counter);
                } else {
                    owner.identity.poison();
                }
            }
            Destination::Execution {
                counters,
                key: Some(key),
            } => match counters.slots.get_mut(key.slot) {
                Some(slot) if slot.generation == key.generation && slot.value.is_none() => {
                    slot.value = Some(counter)
                }
                _ => counters.identity.poison(),
            },
            // No resource was admitted, so only monotonic session charges survive this fresh attempt.
            Destination::Execution { key: None, .. } => {}
        }
    }
}

/// Resource state and counters can be borrowed independently throughout one operation scope.
pub(super) struct Registry {
    pub(super) resources: Resources,
    pub(super) counters: Counters,
    _lease: RetentionLease,
}
pub(super) struct Resources {
    statements: Slots<Statement>,
    executions: Slots<Execution>,
    results: Slots<CursorResult>,
    locators: Option<Slots<Locator>>,
    identity: Arc<Identity>,
    ledger: RetainedLedger,
    affinity: WorkAffinity,
    limits: DatabaseLimits,
}
// A Pending guard never lends a general mutable Resources reference. Its real counter and the
// exclusive resource borrow stay together until reserved rollback or Active counter return.
const RESERVATION_CLEANUP_WORK: u64 = 4;
struct RollbackAdmission {
    generation: u64,
    _lease: RetentionLease,
}
struct ExecutionReservation {
    token: ExecutionToken,
    rollback: Option<RollbackAdmission>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReservationPhase {
    Pending,
    Active,
    Settled,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReservationDisposition {
    Ready,
    ClosedRequired,
}
pub(super) struct ReservedExecutionGuard<'a> {
    resources: &'a mut Resources,
    lease: Option<CounterLease<'a>>,
    token: Option<ExecutionToken>,
    rollback: RollbackAdmission,
    phase: ReservationPhase,
    settlement: Option<bool>,
}
impl Registry {
    /// The payload cannot borrow these Resources/RegistryOperation loans; external captures may still be borrowed.
    pub(super) fn reserve_pending_execution<'a, T, F>(
        &'a mut self,
        session: &mut WorkBudget,
        statement: &StatementToken,
        preflight: F,
    ) -> Result<(ReservedExecutionGuard<'a>, T)>
    where
        F: for<'resources, 'work, 'destination> FnOnce(
            &'resources Resources,
            &mut RegistryOperation<'work, 'destination>,
        ) -> Result<T>,
    {
        let Self {
            resources,
            counters,
            ..
        } = self;
        let mut lease = counters.executions.fresh()?;
        let (reservation, payload) = {
            let mut operation = lease.operation(session)?;
            resources.ready(&mut operation)?;
            resources.statement(statement)?;
            let payload = preflight(resources, &mut operation)?;
            let reservation = resources.reserve_execution_entry(statement, &mut operation, true)?;
            (reservation, payload)
        };
        let rollback = reservation
            .rollback
            .expect("Pending admission includes checked rollback");
        Ok((
            ReservedExecutionGuard {
                resources,
                lease: Some(lease),
                token: Some(reservation.token),
                rollback,
                phase: ReservationPhase::Pending,
                settlement: None,
            },
            payload,
        ))
    }
}
impl<'owner> ReservedExecutionGuard<'owner> {
    /// Reborrow only the matching execution and its actual resident operation state.
    pub(super) fn operation<'a>(
        &'a mut self,
        session: &'a mut WorkBudget,
    ) -> Result<RegistryOperation<'a, 'owner>> {
        let token = self.token.as_ref().ok_or(Kind::StaleResource)?;
        self.resources.statement_parent_ready(token)?;
        let operation = self
            .lease
            .as_mut()
            .ok_or(Kind::Internal)?
            .operation(session)?;
        operation.execution(&self.resources.identity, token.inner.key)?;
        Ok(operation)
    }
    /// T6 calls this immediately before its first transport attempt, including descriptor changes.
    pub(super) fn mark_wire_attempt(&mut self) -> Result<()> {
        if self.phase != ReservationPhase::Pending {
            return Err(Kind::Busy.into());
        }
        let token = self.token.as_ref().ok_or(Kind::StaleResource)?;
        let key = self.resources.execution_key(token)?;
        if self.resources.executions.get(key)?.state != RemoteState::Reserved {
            self.resources.identity.poison();
            return Err(Kind::Closed.into());
        }
        self.phase = ReservationPhase::Active;
        Ok(())
    }
    /// Descriptor changes, SQL and cursor admission all consume the same resident execution scope.
    fn with_operation<T>(
        &mut self,
        session: &mut WorkBudget,
        apply: impl FnOnce(&mut Resources, &ExecutionToken, &mut RegistryOperation<'_, '_>) -> Result<T>,
    ) -> Result<T> {
        let token = self.token.as_ref().ok_or(Kind::StaleResource)?;
        self.resources.statement_parent_ready(token)?;
        let mut operation = self
            .lease
            .as_mut()
            .ok_or(Kind::Internal)?
            .operation(session)?;
        operation.execution(&self.resources.identity, token.inner.key)?;
        apply(self.resources, token, &mut operation)
    }
    /// A fresh descriptor may replace a confirmed predecessor, never an uncertain change.
    pub(super) fn descriptor_attempted(&mut self, session: &mut WorkBudget) -> Result<()> {
        self.with_operation(session, |resources, token, operation| {
            resources.admit(operation)?;
            let key = resources.executions.get(token.inner.key)?.parent;
            let state = &mut resources.statements.get_mut(key)?.descriptor_state;
            if !matches!(*state, RemoteState::Reserved | RemoteState::Live) {
                return Err(Kind::Busy.into());
            }
            *state = RemoteState::Unknown;
            Ok(())
        })
    }
    /// Only a complete descriptor acknowledgement establishes its new layout.
    pub(super) fn descriptor_created(&mut self, session: &mut WorkBudget) -> Result<()> {
        self.with_operation(session, |resources, token, operation| {
            resources.admit(operation)?;
            let key = resources.executions.get(token.inner.key)?.parent;
            resources
                .statements
                .get_mut(key)?
                .descriptor_state
                .created()
        })
    }
    /// SQL uncertainty is independent of an earlier completed descriptor exchange.
    pub(super) fn sql_attempted(&mut self, session: &mut WorkBudget) -> Result<()> {
        self.with_operation(session, |resources, token, operation| {
            resources.execution_attempted(token, operation)
        })
    }
    /// Admit the actual host count and optional current cursor under the resident counter.
    pub(super) fn sql_created(
        &mut self,
        session: &mut WorkBudget,
        count: Option<u64>,
        cursor: bool,
        prepared_columns: Option<usize>,
    ) -> Result<Option<ResultToken>> {
        self.with_operation(session, |resources, token, operation| {
            resources.execution_created(token, count, operation)?;
            if !cursor {
                return Ok(None);
            }
            let result = resources.reserve_result(token, operation)?;
            resources.result_attempted(&result, operation)?;
            resources.result_created(&result, operation)?;
            resources
                .results
                .get_mut(result.inner.key)?
                .prepared_columns = prepared_columns;
            Ok(Some(result))
        })
    }
    /// A first CALL cursor is opened only after the advertised count is known.
    pub(super) fn first_result(&mut self, session: &mut WorkBudget) -> Result<ResultToken> {
        self.with_operation(session, |resources, token, operation| {
            let result = resources.reserve_result(token, operation)?;
            resources.result_attempted(&result, operation)?;
            resources.result_created(&result, operation)?;
            Ok(result)
        })
    }
    /// Validate any returned marker format without replacing original directions or fixed spans.
    pub(super) fn inspect_markers(
        &mut self,
        session: &mut WorkBudget,
        metadata: &MetadataReply,
        directions: &mut [u8],
    ) -> Result<bool> {
        self.with_operation(session, |resources, token, operation| {
            let parent = resources.executions.get(token.inner.key)?.parent;
            let owner = resources
                .statements
                .get(parent)?
                .metadata
                .as_ref()
                .ok_or(Kind::Internal)?;
            let original = match owner.owner.record(owner.marker_index) {
                Some(MetadataRecordRef::Descriptors(set)) => Some(set),
                _ => None,
            };
            let mut seen = false;
            let mut late_locator = false;
            operation
                .work()
                .charge(u64::try_from(metadata.record_count()).map_err(|_| Kind::Overflow)?)?;
            for index in 0..metadata.record_count() {
                match metadata.record(index) {
                    Some(MetadataRecordRef::Descriptors(set))
                        if set.role() == DescriptorRole::Markers =>
                    {
                        if seen {
                            return Err(Kind::UnexpectedReply.into());
                        }
                        seen = true;
                        let original = original.ok_or(Kind::UnexpectedReply)?;
                        if set.len() != original.len()
                            || set.physical_width() != original.physical_width()
                        {
                            return Err(Kind::UnexpectedReply.into());
                        }
                        operation
                            .work()
                            .charge(u64::try_from(set.len()).map_err(|_| Kind::Overflow)?)?;
                        for (ordinal, direction) in directions.iter_mut().enumerate() {
                            let actual = set.field(ordinal).ok_or(Kind::Internal)?;
                            let expected = original.field(ordinal).ok_or(Kind::Internal)?;
                            if actual.width() != expected.width()
                                || actual.data_offset() != expected.data_offset()
                            {
                                return Err(Kind::UnexpectedReply.into());
                            }
                            if matches!(actual.native().sql_type() & 0xfffe, 960 | 964 | 968) {
                                if *direction & 3 == 0 {
                                    // The execute echo may confirm the prepared input, but cannot
                                    // grant a replacement locator or alter its verified bounds.
                                    let locator = actual.locator_metadata();
                                    if locator.is_none()
                                        || locator != expected.locator_metadata()
                                        || actual.native() != expected.native()
                                        || set.marker_direction(ordinal)
                                            != Some(crate::database::format::MarkerDirection::Input)
                                    {
                                        return Err(Kind::UnsupportedCapability.into());
                                    }
                                } else {
                                    *direction |= crate::database::row::OUTPUT_UNSUPPORTED;
                                    late_locator = true;
                                }
                            } else if actual.native() != expected.native() {
                                return Err(Kind::UnsupportedCapability.into());
                            }
                        }
                    }
                    Some(MetadataRecordRef::NoData {
                        role: DescriptorRole::Markers,
                        ..
                    }) => {
                        if seen {
                            return Err(Kind::UnexpectedReply.into());
                        }
                        seen = true;
                    }
                    _ => {}
                }
            }
            Ok(late_locator)
        })
    }
    /// Decode output spans against the original complete prepared parameter owner.
    pub(super) fn outputs(
        &mut self,
        session: &mut WorkBudget,
        envelope: crate::database::wire::ReplyEnvelope,
        directions: &[u8],
    ) -> Result<crate::database::row::RowBatch> {
        self.with_operation(session, |resources, token, operation| {
            let parent = resources.executions.get(token.inner.key)?.parent;
            let metadata = resources
                .statements
                .get(parent)?
                .metadata
                .as_ref()
                .ok_or(Kind::UnsupportedCapability)?;
            let Some(MetadataRecordRef::Descriptors(markers)) =
                metadata.owner.record(metadata.marker_index)
            else {
                return Err(Kind::UnexpectedReply.into());
            };
            crate::database::row::RowBatch::parse_outputs(
                envelope,
                markers,
                directions,
                operation.work(),
            )
        })
    }
    /// Complete metadata admission before socket finish; the exclusive guard prevents slot changes.
    pub(super) fn check_columns(
        &mut self,
        session: &mut WorkBudget,
        result: &ResultToken,
        metadata: &MetadataReply,
        index: usize,
    ) -> Result<()> {
        self.with_operation(session, |resources, _, operation| {
            resources.check_result_columns(result, metadata, index, operation)
        })
    }
    /// Commit the previously checked owner with no allocation, work charge, suspension or lookup failure.
    pub(super) fn install_columns(
        &mut self,
        result: &ResultToken,
        metadata: MetadataReply,
        index: usize,
    ) {
        self.resources.results.values[result.inner.key.slot]
            .value
            .as_mut()
            .expect("exclusive admitted cursor slot")
            .columns = Some(MetadataSlot {
            owner: metadata,
            index,
        });
    }
    /// Admit final lifecycle work while the final socket exchange is still leased.
    pub(super) fn check_settle(
        &mut self,
        session: &mut WorkBudget,
        has_results: bool,
    ) -> Result<()> {
        if self.settlement.is_some() {
            return Err(Kind::Busy.into());
        }
        self.with_operation(session, |resources, token, operation| {
            if has_results {
                resources.admit(operation)?;
                let entry = resources.executions.get(token.inner.key)?;
                if entry.state != RemoteState::Live
                    || !resources.has_result(token.inner.key, operation.work())?
                {
                    return Err(Kind::Busy.into());
                }
                Ok(())
            } else {
                resources.execution_completed(token, operation)
            }
        })?;
        self.settlement = Some(has_results);
        Ok(())
    }
    /// Consume the checked success with no new scope or budget charge after socket finish.
    pub(super) fn settle(mut self, has_results: bool) -> Result<Option<ExecutionToken>> {
        if self.phase != ReservationPhase::Active || self.settlement != Some(has_results) {
            return Err(Kind::InvalidInput.into());
        }
        let token = self.token.as_ref().ok_or(Kind::Internal)?;
        let entry = self.resources.executions.get(token.inner.key)?;
        if has_results {
            if entry.state != RemoteState::Live {
                return Err(Kind::Closed.into());
            }
            self.phase = ReservationPhase::Settled;
            return Ok(self.token.take());
        }
        if entry.state != RemoteState::Gone {
            return Err(Kind::Closed.into());
        }
        // The checked vacant generation and fixed cleanup were admitted before Pending escaped.
        let key = self.token.as_ref().ok_or(Kind::Internal)?.inner.key;
        let lease_ref = self.lease.as_ref().ok_or(Kind::Internal)?;
        let Destination::Execution {
            counters,
            key: Some(bound),
        } = &lease_ref.destination.target
        else {
            return Err(Kind::Internal.into());
        };
        if *bound != key
            || !Arc::ptr_eq(&counters.identity, &self.resources.identity)
            || self.rollback.generation <= key.generation
            || lease_ref.counter.is_none()
            || counters
                .slots
                .get(key.slot)
                .is_none_or(|slot| slot.generation != key.generation || slot.value.is_some())
        {
            self.resources.identity.poison();
            return Err(Kind::Closed.into());
        }
        let mut lease = self.lease.take().ok_or(Kind::Internal)?;
        let Destination::Execution {
            counters,
            key: bound,
        } = &mut lease.destination.target
        else {
            unreachable!("checked execution destination")
        };
        self.resources
            .executions
            .remove(key, self.rollback.generation);
        counters.remove(key, self.rollback.generation);
        *bound = None;
        lease.counter.take();
        self.token.take();
        self.phase = ReservationPhase::Settled;
        Ok(None)
    }
    /// The caller performs socket abort when local rollback is no longer a proven safe action.
    pub(super) fn abandon(mut self) -> ReservationDisposition {
        self.release()
    }
    /// Apply prepaid local rollback, or permanently fence a possibly active conversation.
    fn release(&mut self) -> ReservationDisposition {
        if self.phase == ReservationPhase::Settled {
            return ReservationDisposition::Ready;
        }
        if self.phase == ReservationPhase::Active {
            // A descriptor may have been attempted before SQL; even a still-Reserved execution
            // must never become a reusable local reservation after its Active guard is abandoned.
            self.resources.identity.poison();
            self.phase = ReservationPhase::Settled;
            return ReservationDisposition::ClosedRequired;
        }
        let valid = (|| {
            self.resources.identity.ready().ok()?;
            let token = self.token.as_ref()?;
            let lease = self.lease.as_ref()?;
            if lease.counter.is_none()
                || !Arc::ptr_eq(&token.inner.identity, &self.resources.identity)
            {
                return None;
            }
            let key = token.inner.key;
            let entry = self.resources.executions.get(key).ok()?;
            if !entry.valid
                || entry.state != RemoteState::Reserved
                || self.rollback.generation <= key.generation
            {
                return None;
            }
            let Destination::Execution {
                counters,
                key: Some(bound),
            } = &lease.destination.target
            else {
                return None;
            };
            if *bound != key || !Arc::ptr_eq(&counters.identity, &self.resources.identity) {
                return None;
            }
            let slot = counters.slots.get(key.slot)?;
            if slot.generation != key.generation || slot.value.is_some() {
                return None;
            }
            Some(key)
        })();
        let Some(key) = valid else {
            self.resources.identity.poison();
            self.phase = ReservationPhase::Settled;
            return ReservationDisposition::ClosedRequired;
        };
        let mut lease = self.lease.take().expect("checked actual lease");
        let Destination::Execution {
            counters,
            key: bound,
        } = &mut lease.destination.target
        else {
            unreachable!("checked execution destination");
        };
        self.resources
            .executions
            .remove(key, self.rollback.generation);
        counters.remove(key, self.rollback.generation);
        *bound = None;
        // The actual counter is consumed with its reclaimed execution; ordinary Drop must not reinsert it.
        lease.counter.take();
        self.token.take();
        self.phase = ReservationPhase::Settled;
        ReservationDisposition::Ready
    }
}
impl Drop for ReservedExecutionGuard<'_> {
    fn drop(&mut self) {
        self.release();
    }
}

impl Registry {
    /// Pure registry fixtures still exercise exactly one initialization scope.
    #[cfg(test)]
    pub(super) fn new(ledger: RetainedLedger, session: &mut WorkBudget) -> Result<Self> {
        let affinity = session.affinity();
        let mut control = session.execution();
        let pending = {
            let mut work = control.operation(session)?;
            RegistryPending::initialize(ledger, affinity, &mut work)?
        };
        Ok(pending.install(control))
    }
}
// Source fetch and getMoreResults borrow the existing execution counter. Unlike a fresh execution,
// an unrun cursor operation has no reservation to reclaim; attempted abandonment still fences it.
enum CursorTarget<'a> {
    Fetch(&'a ResultToken),
    Next(&'a ExecutionToken),
}
impl CursorTarget<'_> {
    fn execution_key(&self, resources: &Resources) -> Result<Key> {
        match self {
            Self::Fetch(result) => {
                let key = resources.result_key(result)?;
                Ok(resources.results.get(key)?.parent)
            }
            Self::Next(execution) => resources.execution_key(execution),
        }
    }
}
enum CursorAdmission {
    None,
    Fetch,
    Next {
        index: usize,
        backing: usize,
        length: usize,
    },
}
pub(super) struct CursorOperationGuard<'a> {
    resources: &'a mut Resources,
    lease: Option<CounterLease<'a>>,
    target: CursorTarget<'a>,
    attempted: bool,
    settled: bool,
    reserved: Option<ResultToken>,
    admission: CursorAdmission,
    fetch_rows: Option<crate::database::row::RowBatch>,
    output_plan: Option<OutputPlan>,
    _lease: RetentionLease,
}
impl Registry {
    /// Synchronous fetch admission cannot return a payload borrowing the temporary resource/work loans.
    pub(super) fn pending_fetch<'a, T, F>(
        &'a mut self,
        session: &mut WorkBudget,
        result: &'a ResultToken,
        preflight: F,
    ) -> Result<(CursorOperationGuard<'a>, T)>
    where
        F: for<'r, 'w, 'd> FnOnce(&'r Resources, &mut RegistryOperation<'w, 'd>) -> Result<T>,
    {
        self.cursor_operation(session, CursorTarget::Fetch(result), preflight)
    }
    /// Next-result admission borrows the same actual counter used by execute and every fetch.
    pub(super) fn pending_next<'a, T, F>(
        &'a mut self,
        session: &mut WorkBudget,
        execution: &'a ExecutionToken,
        preflight: F,
    ) -> Result<(CursorOperationGuard<'a>, T)>
    where
        F: for<'r, 'w, 'd> FnOnce(&'r Resources, &mut RegistryOperation<'w, 'd>) -> Result<T>,
    {
        self.cursor_operation(session, CursorTarget::Next(execution), preflight)
    }
    fn cursor_operation<'a, T, F>(
        &'a mut self,
        session: &mut WorkBudget,
        target: CursorTarget<'a>,
        preflight: F,
    ) -> Result<(CursorOperationGuard<'a>, T)>
    where
        F: for<'r, 'w, 'd> FnOnce(&'r Resources, &mut RegistryOperation<'w, 'd>) -> Result<T>,
    {
        let key = target.execution_key(&self.resources)?;
        let mut lease = self
            .counters
            .executions
            .take(&self.resources.identity, key)?;
        let (payload, owner) = {
            let mut operation = lease.operation(session)?;
            self.resources.ready(&mut operation)?;
            let payload = preflight(&self.resources, &mut operation)?;
            charge(operation.work(), size_of::<CursorOperationGuard<'_>>())?;
            let owner = self
                .resources
                .ledger
                .lease(size_of::<CursorOperationGuard<'_>>(), 1)?;
            (payload, owner)
        };
        Ok((
            CursorOperationGuard {
                resources: &mut self.resources,
                lease: Some(lease),
                target,
                attempted: false,
                settled: false,
                reserved: None,
                admission: CursorAdmission::None,
                fetch_rows: None,
                output_plan: None,
                _lease: owner,
            },
            payload,
        ))
    }
}
impl<'owner> CursorOperationGuard<'owner> {
    fn with_operation<T>(
        &mut self,
        session: &mut WorkBudget,
        apply: impl FnOnce(
            &mut Resources,
            &CursorTarget<'_>,
            &mut RegistryOperation<'_, '_>,
        ) -> Result<T>,
    ) -> Result<T> {
        let key = self.target.execution_key(self.resources)?;
        let mut operation = self
            .lease
            .as_mut()
            .ok_or(Kind::Internal)?
            .operation(session)?;
        operation.execution(&self.resources.identity, key)?;
        apply(self.resources, &self.target, &mut operation)
    }
    /// Lend work without exposing a general mutable Resources capability.
    pub(super) fn operation<'a>(
        &'a mut self,
        session: &'a mut WorkBudget,
    ) -> Result<RegistryOperation<'a, 'owner>> {
        let key = self.target.execution_key(self.resources)?;
        let operation = self
            .lease
            .as_mut()
            .ok_or(Kind::Internal)?
            .operation(session)?;
        operation.execution(&self.resources.identity, key)?;
        Ok(operation)
    }
    /// A one-way local fact; NotSent transport delivery cannot reopen a failed operation.
    pub(super) fn mark_wire_attempt(&mut self) -> Result<()> {
        if self.attempted || self.settled {
            return Err(Kind::Busy.into());
        }
        self.target.execution_key(self.resources)?;
        self.attempted = true;
        Ok(())
    }
    /// Count all DATA rows before decoding against the unchanged registered column owner.
    pub(super) fn decode_fetch_rows(
        &mut self,
        session: &mut WorkBudget,
        envelope: crate::database::wire::ReplyEnvelope,
        maximum: usize,
    ) -> Result<()> {
        if !self.attempted || self.settled || self.fetch_rows.is_some() {
            return Err(Kind::Busy.into());
        }
        self.fetch_rows = self.with_operation(session, |resources, target, operation| {
            let CursorTarget::Fetch(result) = target else {
                return Err(Kind::InvalidInput.into());
            };
            let Some(columns) = resources.columns(result)? else {
                operation.work().charge(
                    u64::try_from(envelope.parameter_count()).map_err(|_| Kind::Overflow)?,
                )?;
                if envelope
                    .parameters()
                    .any(|cp| matches!(cp.code_point(), 0x3806 | 0x380e) && !cp.expose().is_empty())
                {
                    return Err(Kind::UnsupportedCapability.into());
                }
                return Ok(None);
            };
            crate::database::row::RowBatch::parse_bounded(
                envelope,
                columns,
                maximum,
                operation.work(),
            )
            .map(Some)
        })?;
        Ok(())
    }
    /// Only the rows decoded by this guard can grant capabilities for its own result.
    pub(super) fn stage_fetch_locators(&mut self, session: &mut WorkBudget) -> Result<()> {
        if !self.attempted || self.settled || self.output_plan.is_some() {
            return Err(Kind::Busy.into());
        }
        let rows = self.fetch_rows.take();
        let plan = match &rows {
            Some(rows) => self.with_operation(session, |resources, target, operation| {
                let CursorTarget::Fetch(result) = target else {
                    return Err(Kind::InvalidInput.into());
                };
                resources.prepare_output_locators(result, rows, operation)
            }),
            None => Ok(None),
        };
        self.fetch_rows = rows;
        self.output_plan = plan?;
        Ok(())
    }
    /// Preserve validated rows on failure without publishing any output capabilities.
    pub(super) fn take_fetch_rows(&mut self) -> Option<crate::database::row::RowBatch> {
        self.fetch_rows.take()
    }
    /// End forbids another fetch but retains the remote cursor; CursorClosed also establishes Gone.
    pub(super) fn fetched(
        &mut self,
        session: &mut WorkBudget,
        state: super::fetch::FetchState,
    ) -> Result<()> {
        if !self.attempted || !matches!(self.admission, CursorAdmission::None) {
            return Err(Kind::Busy.into());
        }
        self.with_operation(session, |resources, target, operation| {
            let CursorTarget::Fetch(result) = target else {
                return Err(Kind::InvalidInput.into());
            };
            resources.admit(operation)?;
            let key = resources.result_key(result)?;
            operation.execution(&resources.identity, resources.results.get(key)?.parent)?;
            if state == super::fetch::FetchState::CursorClosed {
                resources.cursor_closed(result, operation)
            } else {
                resources.results.get_mut(key)?.exhausted = state == super::fetch::FetchState::End;
                Ok(())
            }
        })?;
        if state == super::fetch::FetchState::CursorClosed {
            self.output_plan = None;
        }
        self.admission = CursorAdmission::Fetch;
        Ok(())
    }
    /// Reserve and mark the next result before its first open write; failures after reservation close.
    pub(super) fn next_attempted(&mut self, session: &mut WorkBudget) -> Result<()> {
        let result = self.with_operation(session, |resources, target, operation| {
            let CursorTarget::Next(execution) = target else {
                return Err(Kind::InvalidInput.into());
            };
            resources.reserve_result(execution, operation)
        })?;
        self.reserved = Some(result);
        self.attempted = true;
        let result = self.reserved.as_ref().ok_or(Kind::Internal)?;
        let key = self.target.execution_key(self.resources)?;
        let mut operation = self
            .lease
            .as_mut()
            .ok_or(Kind::Internal)?
            .operation(session)?;
        operation.execution(&self.resources.identity, key)?;
        self.resources.result_attempted(result, &mut operation)
    }
    /// Validate the complete next-result format before finish; retain the owner with its caller on error.
    pub(super) fn next_created(
        &mut self,
        session: &mut WorkBudget,
        metadata: &MetadataReply,
        index: usize,
    ) -> Result<()> {
        if !matches!(self.target, CursorTarget::Next(_))
            || !self.attempted
            || !matches!(self.admission, CursorAdmission::None)
        {
            return Err(Kind::InvalidInput.into());
        }
        let result = self.reserved.as_ref().ok_or(Kind::Internal)?;
        let key = self.target.execution_key(self.resources)?;
        let mut operation = self
            .lease
            .as_mut()
            .ok_or(Kind::Internal)?
            .operation(session)?;
        operation.execution(&self.resources.identity, key)?;
        self.resources
            .check_result_columns(result, metadata, index, &mut operation)?;
        self.resources.result_created(result, &mut operation)?;
        self.admission = CursorAdmission::Next {
            index,
            backing: metadata.envelope().raw().expose().as_ptr() as usize,
            length: metadata.envelope().raw().len(),
        };
        Ok(())
    }
    /// No suspension or allocation separates this move-only publication from finish.
    pub(super) fn publish_next(
        &mut self,
        metadata: MetadataReply,
        index: usize,
    ) -> Result<ResultToken> {
        let CursorAdmission::Next {
            index: admitted,
            backing,
            length,
        } = self.admission
        else {
            return Err(Kind::InvalidInput.into());
        };
        if !matches!(self.target, CursorTarget::Next(_))
            || !self.attempted
            || self.settled
            || admitted != index
            || backing != metadata.envelope().raw().expose().as_ptr() as usize
            || length != metadata.envelope().raw().len()
        {
            return Err(Kind::InvalidInput.into());
        }
        let result = self.reserved.take().ok_or(Kind::Internal)?;
        self.resources.results.values[result.inner.key.slot]
            .value
            .as_mut()
            .expect("exclusive admitted result")
            .columns = Some(MetadataSlot {
            owner: metadata,
            index,
        });
        self.settled = true;
        Ok(result)
    }
    /// Return only a completely admitted fetch; another role cannot clear an attempted guard.
    pub(super) fn settle_fetch(&mut self) -> Result<Option<OutputLocators>> {
        if !matches!(self.target, CursorTarget::Fetch(_))
            || !self.attempted
            || self.settled
            || !matches!(self.admission, CursorAdmission::Fetch)
        {
            return Err(Kind::InvalidInput.into());
        }
        self.settled = true;
        Ok(self
            .output_plan
            .take()
            .map(|plan| self.resources.install_output_locators(plan)))
    }
    /// Exhaustion has no wire effect; checked generation and cleanup admission precede both slot removals.
    pub(super) fn finish_exhausted(mut self, session: &mut WorkBudget) -> Result<()> {
        if self.attempted || self.reserved.is_some() || self.settled {
            return Err(Kind::InvalidInput.into());
        }
        let key = self.target.execution_key(self.resources)?;
        let lease = self.lease.as_ref().ok_or(Kind::Internal)?;
        let Destination::Execution {
            counters,
            key: Some(bound),
        } = &lease.destination.target
        else {
            self.resources.identity.poison();
            return Err(Kind::Closed.into());
        };
        if *bound != key
            || !Arc::ptr_eq(&counters.identity, &self.resources.identity)
            || lease.counter.is_none()
            || counters
                .slots
                .get(key.slot)
                .is_none_or(|slot| slot.generation != key.generation || slot.value.is_some())
        {
            self.resources.identity.poison();
            return Err(Kind::Closed.into());
        }
        let generation = self.with_operation(session, |resources, target, operation| {
            let CursorTarget::Next(execution) = target else {
                return Err(Kind::InvalidInput.into());
            };
            let key = resources.execution_key(execution)?;
            let generation = resources.generation(&resources.executions, key)?;
            operation.work().charge(RESERVATION_CLEANUP_WORK)?;
            resources.execution_completed(execution, operation)?;
            Ok(generation)
        })?;
        let mut lease = self.lease.take().ok_or(Kind::Internal)?;
        let Destination::Execution {
            counters,
            key: bound,
        } = &mut lease.destination.target
        else {
            unreachable!("checked actual execution destination")
        };
        self.resources.executions.remove(key, generation);
        counters.remove(key, generation);
        *bound = None;
        lease.counter.take();
        self.settled = true;
        Ok(())
    }
    /// A cursor attempt or admitted next-result reservation permanently fences abandoned state.
    pub(super) fn needs_close(&self) -> bool {
        !self.settled && (self.attempted || self.reserved.is_some())
    }
}
impl Drop for CursorOperationGuard<'_> {
    fn drop(&mut self) {
        if self.needs_close() {
            self.resources.identity.poison();
        }
    }
}

pub(super) enum CleanupSelection<'a> {
    Locator(super::LobTokenRef<'a>),
    Result(&'a ResultToken),
    Statement(&'a StatementToken),
    All,
}
#[derive(Clone, Copy)]
enum SelectedCleanup {
    Locator(Key),
    Result(Key),
    Statement(Key),
    All,
}
#[derive(Clone, Copy)]
enum CleanupTarget {
    Locator {
        key: Key,
        statement: Key,
        parent_closed: bool,
    },
    Cursor {
        key: Key,
        statement: Key,
        reuse: crate::database::request::Reuse,
    },
    Descriptor(Key),
    ParameterBlock(Key),
    StoredResults(Key),
}
impl CleanupTarget {
    fn statement(self) -> Key {
        match self {
            Self::Locator { statement, .. }
            | Self::Cursor { statement, .. }
            | Self::Descriptor(statement)
            | Self::ParameterBlock(statement)
            | Self::StoredResults(statement) => statement,
        }
    }
    fn kind(self) -> super::cleanup::CleanupKind {
        use super::cleanup::CleanupKind as K;
        match self {
            Self::Locator { .. } => K::Locator,
            Self::Cursor { .. } => K::Cursor,
            Self::Descriptor(_) => K::Descriptor,
            Self::ParameterBlock(_) => K::ParameterBlock,
            Self::StoredResults(_) => K::StoredResults,
        }
    }
    fn encode(
        self,
        resources: &Resources,
        work: &mut OperationWork<'_>,
    ) -> Result<crate::database::wire::OwnedRequest> {
        use crate::database::request::{RpbOperation, StatementRequest, StatementTarget};
        let handle = WireHandle::new(resources.statements.get(self.statement())?.rpb);
        let destination = StatementTarget {
            instance: 0,
            handle,
        };
        let request = match self {
            Self::Locator { key, .. } => return resources.encode_lob_free(key, destination, work),
            Self::Cursor { reuse, .. } => StatementRequest::close(destination, reuse),
            Self::Descriptor(_) => StatementRequest::descriptor_delete(destination, handle),
            Self::ParameterBlock(_) => StatementRequest::rpb(destination, RpbOperation::Delete),
            Self::StoredResults(_) => StatementRequest::result_set_delete(destination),
        };
        request.encode_owned(&resources.ledger, work)
    }
}
#[derive(Clone, Copy)]
enum LocalCleanup {
    Locator(Key),
    Result(Key),
    Execution(Key),
    Statement(Key),
}
struct LocalReclaim {
    target: LocalCleanup,
    generation: u64,
}
struct CleanupStep {
    target: CleanupTarget,
    request: Option<crate::database::wire::OwnedRequest>,
    diagnostics: Option<DiagnosticReply>,
    state: super::cleanup::CleanupStepState,
    known_gone: bool,
}
struct CleanupVec<T> {
    items: Vec<T>,
    _lease: RetentionLease,
}
impl<T> CleanupVec<T> {
    fn new(count: usize, ledger: &RetainedLedger, work: &mut OperationWork<'_>) -> Result<Self> {
        let requested = count.checked_mul(size_of::<T>()).ok_or(Kind::Overflow)?;
        charge(
            work,
            requested
                .checked_add(size_of::<Self>())
                .ok_or(Kind::Overflow)?,
        )?;
        let mut lease = ledger.lease(
            requested
                .checked_add(size_of::<Self>())
                .ok_or(Kind::Overflow)?,
            1,
        )?;
        let mut items = Vec::new();
        items
            .try_reserve_exact(count)
            .map_err(|_| Kind::Allocation)?;
        let actual = items
            .capacity()
            .checked_mul(size_of::<T>())
            .ok_or(Kind::Overflow)?;
        let extra = actual.checked_sub(requested).ok_or(Kind::Internal)?;
        charge(work, extra)?;
        lease.grow(extra)?;
        Ok(Self {
            items,
            _lease: lease,
        })
    }
}
pub(super) struct CleanupPlan {
    steps: CleanupVec<CleanupStep>,
    locals: CleanupVec<LocalReclaim>,
    released: (usize, usize, usize),
    released_locators: usize,
    _lease: RetentionLease,
}
impl CleanupPlan {
    pub(super) fn len(&self) -> usize {
        self.steps.items.len()
    }
    pub(super) fn receipt(&self, index: usize) -> Option<super::cleanup::CleanupStepRef<'_>> {
        let step = self.steps.items.get(index)?;
        Some(super::cleanup::CleanupStepRef {
            kind: step.target.kind(),
            state: step.state,
            diagnostics: step.diagnostics.as_ref(),
        })
    }
    pub(super) fn acknowledged(&self) -> u32 {
        self.steps
            .items
            .iter()
            .filter(|step| step.state == super::cleanup::CleanupStepState::Acknowledged)
            .count() as u32
    }
    pub(super) fn released(&self) -> (usize, usize, usize) {
        self.released
    }
    pub(super) fn released_locators(&self) -> usize {
        self.released_locators
    }
}
pub(super) struct CleanupGuard<'a> {
    resources: &'a mut Resources,
    counters: &'a mut ExecutionCounters,
    lease: CounterLease<'a>,
    plan: Option<CleanupPlan>,
    next_step: usize,
    in_flight: Option<usize>,
    reply_admitted: Option<super::cleanup::CleanupStepState>,
    attempted: bool,
    settled: bool,
}
enum CleanupItem {
    Step(CleanupTarget, bool),
    Local(LocalReclaim),
}
impl Registry {
    /// Admit every selected owner, checked generation, fixed commit visit and encoded request before mutation.
    pub(super) fn cleanup<'a>(
        &'a mut self,
        session: &mut WorkBudget,
        selection: CleanupSelection<'_>,
        options: &super::DatabaseOptions,
        free_supported: bool,
        followup_frames: usize,
    ) -> Result<CleanupGuard<'a>> {
        let mut lease = self.counters.control.lease()?;
        let plan = {
            let mut operation = lease.operation(session)?;
            self.resources.ready(&mut operation)?;
            let selected = match selection {
                CleanupSelection::Locator(token) => {
                    SelectedCleanup::Locator(self.resources.locator_key(token)?)
                }
                CleanupSelection::Result(token) => {
                    let key = self.resources.key(&token.inner)?;
                    let result = self.resources.results.get(key)?;
                    let execution = self.resources.executions.get(result.parent)?;
                    let statement = self.resources.statements.get(execution.parent)?;
                    if matches!(result.state, RemoteState::Unknown | RemoteState::Closing)
                        || matches!(execution.state, RemoteState::Unknown | RemoteState::Closing)
                    {
                        self.resources.identity.poison();
                        return Err(Kind::Closed.into());
                    }
                    if (!result.valid && result.state != RemoteState::Gone)
                        || !execution.valid
                        || !statement.valid
                    {
                        return Err(Kind::StaleResource.into());
                    }
                    SelectedCleanup::Result(key)
                }
                CleanupSelection::Statement(token) => {
                    let key = self.resources.key(&token.inner)?;
                    let statement = self.resources.statements.get(key)?;
                    if [
                        statement.rpb_state,
                        statement.descriptor_state,
                        statement.stored_state,
                    ]
                    .iter()
                    .any(|state| matches!(state, RemoteState::Unknown | RemoteState::Closing))
                    {
                        self.resources.identity.poison();
                        return Err(Kind::Closed.into());
                    }
                    if !statement.valid {
                        return Err(Kind::StaleResource.into());
                    }
                    SelectedCleanup::Statement(key)
                }
                CleanupSelection::All => SelectedCleanup::All,
            };
            let mut steps = 0usize;
            let mut locals = 0usize;
            let mut wire = 0usize;
            cleanup_walk(
                &self.resources,
                &self.counters.executions,
                selected,
                operation.work(),
                &mut |item, _| {
                    match item {
                        CleanupItem::Step(target, known) => {
                            if matches!(target, CleanupTarget::Locator { .. }) && !free_supported {
                                return Err(Kind::UnsupportedCapability.into());
                            }
                            steps = steps.checked_add(1).ok_or(Kind::Overflow)?;
                            if !known {
                                wire = wire.checked_add(1).ok_or(Kind::Overflow)?;
                            }
                        }
                        CleanupItem::Local(_) => {
                            locals = locals.checked_add(1).ok_or(Kind::Overflow)?
                        }
                    }
                    Ok(())
                },
            )?;
            operation.work().limits().check(
                Resource::OperationFrames,
                wire.checked_mul(2)
                    .and_then(|count| count.checked_add(followup_frames))
                    .ok_or(Kind::Overflow)?,
            )?;
            let ledger = &self.resources.ledger;
            let mut plan = CleanupPlan {
                steps: CleanupVec::new(steps, ledger, operation.work())?,
                locals: CleanupVec::new(locals, ledger, operation.work())?,
                released: (0, 0, 0),
                released_locators: 0,
                _lease: ledger.lease(
                    size_of::<CleanupPlan>()
                        + size_of::<super::cleanup::CleanupFailure>()
                        + size_of::<super::cleanup::CleanupReport>(),
                    1,
                )?,
            };
            charge(
                operation.work(),
                size_of::<CleanupPlan>()
                    + size_of::<super::cleanup::CleanupFailure>()
                    + size_of::<super::cleanup::CleanupReport>(),
            )?;
            // Fixed state/receipt/commit visits are prepaid; no cleanup generation or fee remains after finish.
            operation.work().charge(
                u64::try_from(
                    steps
                        .checked_mul(8)
                        .and_then(|n| locals.checked_mul(8).and_then(|m| n.checked_add(m)))
                        .ok_or(Kind::Overflow)?,
                )
                .map_err(|_| Kind::Overflow)?,
            )?;
            cleanup_walk(
                &self.resources,
                &self.counters.executions,
                selected,
                operation.work(),
                &mut |item, work| {
                    match item {
                        CleanupItem::Local(local) => plan.locals.items.push(local),
                        CleanupItem::Step(target, known_gone) => {
                            let request = if known_gone {
                                None
                            } else {
                                Some(super::exchange::physical_request(
                                    target.encode(&self.resources, work)?,
                                    options.compression(),
                                    work,
                                )?)
                            };
                            plan.steps.items.push(CleanupStep {
                                target,
                                request,
                                diagnostics: None,
                                state: super::cleanup::CleanupStepState::Pending,
                                known_gone,
                            });
                        }
                    }
                    Ok(())
                },
            )?;
            plan
        };
        Ok(CleanupGuard {
            resources: &mut self.resources,
            counters: &mut self.counters.executions,
            lease,
            plan: Some(plan),
            next_step: 0,
            in_flight: None,
            reply_admitted: None,
            attempted: false,
            settled: false,
        })
    }
}
fn delete_needed(resources: &Resources, state: RemoteState) -> Result<bool> {
    match state {
        RemoteState::Live => Ok(true),
        RemoteState::Unknown => {
            resources.identity.poison();
            Err(Kind::Closed.into())
        }
        RemoteState::Reserved | RemoteState::Gone => Ok(false),
        RemoteState::Closing => Err(Kind::Closed.into()),
    }
}
fn cleanup_walk(
    resources: &Resources,
    counters: &ExecutionCounters,
    selected: SelectedCleanup,
    work: &mut OperationWork<'_>,
    emit: &mut impl FnMut(CleanupItem, &mut OperationWork<'_>) -> Result<()>,
) -> Result<()> {
    match selected {
        SelectedCleanup::Locator(key) => {
            resources.cleanup_locators(LocatorOwner::Exact(key), work, emit)?;
        }
        SelectedCleanup::Result(key) => {
            let result = resources.results.get(key)?;
            let execution = resources.executions.get(result.parent)?;
            counters.check_reclaim(&resources.identity, result.parent)?;
            let statement = resources.statements.get(execution.parent)?;
            let consumed = counters.slots[result.parent.slot]
                .value
                .as_ref()
                .ok_or(Kind::Busy)?
                .used()
                .2;
            if execution
                .declared_results
                .is_some_and(|count| consumed > count)
            {
                return Err(Kind::UnexpectedReply.into());
            }
            let preserve = statement.kind == StatementKind::Call
                && execution
                    .declared_results
                    .is_some_and(|count| consumed < count);
            cleanup_cursor(
                resources,
                key,
                execution.parent,
                if preserve {
                    crate::database::request::Reuse::ResultSet
                } else {
                    crate::database::request::Reuse::No
                },
                work,
                emit,
            )?;
            if statement.kind == StatementKind::Query {
                for (slot, other) in resources.results.values.iter().enumerate() {
                    work.charge(1)?;
                    if other
                        .value
                        .as_ref()
                        .is_some_and(|cursor| cursor.parent == result.parent)
                        && (slot != key.slot || other.generation != key.generation)
                    {
                        return Err(Kind::Busy.into());
                    }
                }
                emit(
                    CleanupItem::Local(LocalReclaim {
                        target: LocalCleanup::Execution(result.parent),
                        generation: resources.generation(&resources.executions, result.parent)?,
                    }),
                    work,
                )?;
            }
        }
        SelectedCleanup::Statement(_) | SelectedCleanup::All => {
            for (slot, entry) in resources.statements.values.iter().enumerate() {
                work.charge(1)?;
                let Some(statement) = entry.value.as_ref() else {
                    continue;
                };
                let key = Key {
                    slot,
                    generation: entry.generation,
                };
                if matches!(selected,SelectedCleanup::Statement(chosen)if chosen!=key) {
                    continue;
                }
                work.charge(3)?;
                if [
                    statement.rpb_state,
                    statement.descriptor_state,
                    statement.stored_state,
                ]
                .iter()
                .any(|state| matches!(state, RemoteState::Unknown | RemoteState::Closing))
                {
                    resources.identity.poison();
                    return Err(Kind::Closed.into());
                }
                if !statement.valid {
                    return Err(Kind::StaleResource.into());
                }
                for (slot, entry) in resources.executions.values.iter().enumerate() {
                    work.charge(1)?;
                    let Some(execution) = entry.value.as_ref() else {
                        continue;
                    };
                    if execution.parent != key {
                        continue;
                    }
                    if matches!(execution.state, RemoteState::Unknown | RemoteState::Closing) {
                        resources.identity.poison();
                        return Err(Kind::Closed.into());
                    }
                    if !execution.valid {
                        return Err(Kind::StaleResource.into());
                    }
                    let execution_key = Key {
                        slot,
                        generation: entry.generation,
                    };
                    counters.check_reclaim(&resources.identity, execution_key)?;
                    for (slot, entry) in resources.results.values.iter().enumerate() {
                        work.charge(1)?;
                        let Some(result) = entry.value.as_ref() else {
                            continue;
                        };
                        if result.parent != execution_key {
                            continue;
                        }
                        cleanup_cursor(
                            resources,
                            Key {
                                slot,
                                generation: entry.generation,
                            },
                            key,
                            crate::database::request::Reuse::No,
                            work,
                            emit,
                        )?;
                    }
                    emit(
                        CleanupItem::Local(LocalReclaim {
                            target: LocalCleanup::Execution(execution_key),
                            generation: resources
                                .generation(&resources.executions, execution_key)?,
                        }),
                        work,
                    )?;
                }
                resources.cleanup_locators(LocatorOwner::Input(key), work, emit)?;
                if delete_needed(resources, statement.descriptor_state)? {
                    emit(
                        CleanupItem::Step(CleanupTarget::Descriptor(key), false),
                        work,
                    )?;
                }
                if delete_needed(resources, statement.rpb_state)? {
                    emit(
                        CleanupItem::Step(CleanupTarget::ParameterBlock(key), false),
                        work,
                    )?;
                }
                if delete_needed(resources, statement.stored_state)? {
                    emit(
                        CleanupItem::Step(CleanupTarget::StoredResults(key), false),
                        work,
                    )?;
                }
                emit(
                    CleanupItem::Local(LocalReclaim {
                        target: LocalCleanup::Statement(key),
                        generation: resources.generation(&resources.statements, key)?,
                    }),
                    work,
                )?;
            }
        }
    }
    Ok(())
}
fn cleanup_cursor(
    resources: &Resources,
    key: Key,
    statement: Key,
    reuse: crate::database::request::Reuse,
    work: &mut OperationWork<'_>,
    emit: &mut impl FnMut(CleanupItem, &mut OperationWork<'_>) -> Result<()>,
) -> Result<()> {
    work.charge(1)?;
    let result = resources.results.get(key)?;
    let known = match result.state {
        RemoteState::Gone => true,
        RemoteState::Live => false,
        RemoteState::Unknown => {
            resources.identity.poison();
            return Err(Kind::Closed.into());
        }
        RemoteState::Closing => return Err(Kind::Closed.into()),
        RemoteState::Reserved => return Err(Kind::Busy.into()),
    };
    resources.cleanup_locators(LocatorOwner::Output(key), work, emit)?;
    emit(
        CleanupItem::Step(
            CleanupTarget::Cursor {
                key,
                statement,
                reuse,
            },
            known,
        ),
        work,
    )?;
    emit(
        CleanupItem::Local(LocalReclaim {
            target: LocalCleanup::Result(key),
            generation: resources.generation(&resources.results, key)?,
        }),
        work,
    )
}
impl<'owner> CleanupGuard<'owner> {
    pub(super) fn operation<'a>(
        &'a mut self,
        session: &'a mut WorkBudget,
    ) -> Result<RegistryOperation<'a, 'owner>> {
        self.lease.operation(session)
    }
    fn plan(&self) -> &CleanupPlan {
        self.plan.as_ref().expect("cleanup owns its admitted plan")
    }
    fn plan_mut(&mut self) -> &mut CleanupPlan {
        self.plan.as_mut().expect("cleanup owns its admitted plan")
    }
    pub(super) fn len(&self) -> usize {
        self.plan().len()
    }
    pub(super) fn kind(&self, index: usize) -> super::cleanup::CleanupKind {
        self.plan().steps.items[index].target.kind()
    }
    pub(super) fn locator_parent_closed(&self, index: usize) -> bool {
        matches!(
            self.plan().steps.items[index].target,
            CleanupTarget::Locator {
                parent_closed: true,
                ..
            }
        )
    }
    pub(super) fn known_gone(&self, index: usize) -> bool {
        self.plan().steps.items[index].known_gone
    }
    pub(super) fn record_known_gone(&mut self, index: usize) -> Result<()> {
        if self.settled
            || index != self.next_step
            || self.in_flight.is_some()
            || !self.plan().steps.items[index].known_gone
        {
            return Err(Kind::InvalidInput.into());
        }
        let CleanupTarget::Cursor { key, .. } = self.plan().steps.items[index].target else {
            return Err(Kind::InvalidInput.into());
        };
        if self.resources.results.get(key)?.state != RemoteState::Gone {
            return Err(Kind::InvalidInput.into());
        }
        self.plan_mut().steps.items[index].state = super::cleanup::CleanupStepState::KnownGone;
        self.next_step += 1;
        Ok(())
    }
    pub(super) fn take_request(&mut self, index: usize) -> crate::database::wire::OwnedRequest {
        self.plan_mut().steps.items[index]
            .request
            .take()
            .expect("wire step owns preencoded request")
    }
    pub(super) fn store_diagnostics(&mut self, index: usize, diagnostics: DiagnosticReply) {
        self.plan_mut().steps.items[index].diagnostics = Some(diagnostics);
    }
    pub(super) fn take_diagnostics(&mut self, index: usize) -> Option<DiagnosticReply> {
        self.plan_mut().steps.items[index].diagnostics.take()
    }
    pub(super) fn attempt(&mut self, index: usize) -> Result<()> {
        if self.settled
            || index != self.next_step
            || self.in_flight.is_some()
            || self.plan().steps.items[index].known_gone
        {
            return Err(Kind::InvalidInput.into());
        }
        self.in_flight = Some(index);
        self.reply_admitted = None;
        let target = self.plan().steps.items[index].target;
        self.attempted = true;
        match target {
            CleanupTarget::Locator { key, .. } => self.resources.cleanup_locator_attempted(key),
            CleanupTarget::Cursor { key, .. } => {
                let result = self.resources.results.get_mut(key)?;
                result.valid = false;
                result.state.delete_attempted()
            }
            CleanupTarget::Descriptor(key) => {
                let statement = self.resources.statements.get_mut(key)?;
                statement.valid = false;
                statement.descriptor_state.delete_attempted()
            }
            CleanupTarget::ParameterBlock(key) => {
                let statement = self.resources.statements.get_mut(key)?;
                statement.valid = false;
                if !statement.descriptor_state.settled() {
                    return Err(Kind::Busy.into());
                }
                statement.rpb_state.delete_attempted()
            }
            CleanupTarget::StoredResults(key) => {
                let statement = self.resources.statements.get_mut(key)?;
                statement.valid = false;
                if !statement.rpb_state.settled() {
                    return Err(Kind::Busy.into());
                }
                statement.stored_state.delete_attempted()
            }
        }
    }
    pub(super) fn admit_reply(&mut self, index: usize, gone: bool) -> Result<()> {
        if self.in_flight != Some(index)
            || self.reply_admitted.is_some()
            || self.plan().steps.items[index].diagnostics.is_none()
            || (gone && !self.locator_parent_closed(index))
        {
            return Err(Kind::InvalidInput.into());
        }
        match self.plan().steps.items[index].target {
            CleanupTarget::Locator { key, .. } => self.resources.cleanup_locator_settled(key),
            CleanupTarget::Cursor { key, .. } => {
                self.resources.results.get_mut(key)?.state.deleted()
            }
            CleanupTarget::Descriptor(key) => self
                .resources
                .statements
                .get_mut(key)?
                .descriptor_state
                .deleted(),
            CleanupTarget::ParameterBlock(key) => {
                self.resources.statements.get_mut(key)?.rpb_state.deleted()
            }
            CleanupTarget::StoredResults(key) => self
                .resources
                .statements
                .get_mut(key)?
                .stored_state
                .deleted(),
        }?;
        self.reply_admitted = Some(if gone {
            super::cleanup::CleanupStepState::KnownGone
        } else {
            super::cleanup::CleanupStepState::Acknowledged
        });
        Ok(())
    }
    pub(super) fn finish_step(&mut self, index: usize) -> Result<()> {
        if self.in_flight != Some(index) || index != self.next_step {
            return Err(Kind::InvalidInput.into());
        }
        let state = self.reply_admitted.take().ok_or(Kind::InvalidInput)?;
        self.plan_mut().steps.items[index].state = state;
        self.in_flight = None;
        self.next_step += 1;
        Ok(())
    }
    /// Every generation/destination and fixed commit visit was admitted before the first write.
    pub(super) fn commit(&mut self) -> Result<()> {
        if self.settled || self.next_step != self.len() || self.in_flight.is_some() {
            return Err(Kind::Busy.into());
        }
        for local in &self.plan().locals.items {
            match local.target {
                LocalCleanup::Locator(key) => self.resources.check_locator_reclaim(key)?,
                LocalCleanup::Result(key) => {
                    if !self.resources.results.get(key)?.state.settled() {
                        return Err(Kind::Busy.into());
                    }
                }
                LocalCleanup::Execution(key) => {
                    self.resources.executions.get(key)?;
                    self.counters.check_reclaim(&self.resources.identity, key)?;
                }
                LocalCleanup::Statement(key) => {
                    let statement = self.resources.statements.get(key)?;
                    if !statement.descriptor_state.settled()
                        || !statement.rpb_state.settled()
                        || !statement.stored_state.settled()
                    {
                        return Err(Kind::Busy.into());
                    }
                }
            }
        }
        let mut released = (0, 0, 0);
        let mut released_locators = 0;
        let plan = self
            .plan
            .as_ref()
            .expect("cleanup owns checked reclamations");
        for local in &plan.locals.items {
            match local.target {
                LocalCleanup::Locator(key) => {
                    self.resources
                        .reclaim_settled_locator(key, local.generation);
                    released_locators += 1;
                }
                LocalCleanup::Result(key) => {
                    self.resources.results.remove(key, local.generation);
                    released.0 += 1;
                }
                LocalCleanup::Execution(key) => {
                    self.resources.executions.remove(key, local.generation);
                    self.counters.remove(key, local.generation);
                    released.1 += 1;
                }
                LocalCleanup::Statement(key) => {
                    self.resources.statements.remove(key, local.generation);
                    released.2 += 1;
                }
            }
        }
        self.plan_mut().released = released;
        self.plan_mut().released_locators = released_locators;
        self.settled = true;
        Ok(())
    }
    pub(super) fn take_plan(&mut self) -> CleanupPlan {
        self.plan.take().expect("cleanup receipt moves once")
    }
    pub(super) fn needs_close(&self) -> bool {
        self.attempted && !self.settled
    }
}
impl Drop for CleanupGuard<'_> {
    fn drop(&mut self) {
        if self.needs_close() {
            self.resources.identity.poison();
        }
    }
}

/// Initialization borrows the caller's one open operation; its control counter is installed last.
pub(super) struct RegistryPending {
    registry: Registry,
}
impl RegistryPending {
    /// Allocate registry storage under the same budget used for every open exchange.
    pub(super) fn initialize(
        ledger: RetainedLedger,
        affinity: WorkAffinity,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        work.check_affinity(&affinity)?;
        let limits = work.limits().clone();
        if ledger.capacity_limit() != limits.get(Resource::RetainedBytes) {
            return Err(Kind::WrongOwner.into());
        }
        let identity_bytes = size_of::<Identity>()
            .checked_add(2 * size_of::<usize>())
            .ok_or(Kind::Overflow)?;
        charge(
            work,
            size_of::<Registry>()
                .checked_add(identity_bytes)
                .ok_or(Kind::Overflow)?,
        )?;
        let lease = ledger.lease(size_of::<Registry>(), 1)?;
        let identity_lease = ledger.lease(identity_bytes, 1)?;
        let identity = Arc::new(Identity {
            unusable: AtomicBool::new(false),
            _lease: identity_lease,
        });
        let statement_count =
            usize::try_from(limits.get(Resource::Statements)).map_err(|_| Kind::Overflow)?;
        let result_count =
            usize::try_from(limits.get(Resource::Results)).map_err(|_| Kind::Overflow)?;
        let statements = Slots::new(statement_count, &ledger, work)?;
        let executions = Slots::new(statement_count, &ledger, work)?;
        let results = Slots::new(result_count, &ledger, work)?;
        let execution_counters = ExecutionCounters::new(
            statement_count,
            identity.clone(),
            affinity.clone(),
            &ledger,
            work,
        )?;
        if ledger.used()?.0 > limits.get(Resource::RetainedBytes) {
            return Err(Kind::Limit.into());
        }
        Ok(Self {
            registry: Registry {
                resources: Resources {
                    statements,
                    executions,
                    results,
                    locators: None,
                    identity: identity.clone(),
                    ledger,
                    affinity,
                    limits,
                },
                counters: Counters {
                    control: ControlCounter {
                        value: None,
                        identity,
                    },
                    executions: execution_counters,
                },
                _lease: lease,
            },
        })
    }
}
impl RegistryPending {
    /// Preserve the already charged counter after its one initialization/open operation ends.
    pub(super) fn install(mut self, control: ExecutionWork) -> Registry {
        self.registry.counters.control.value = Some(control);
        self.registry
    }
}

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "20261117-native-hostserver-database/03-statement-client T4-T8 consume shared-scope resource operations"
    )
)]
impl Resources {
    #[cfg(test)]
    pub(super) fn retained_locators_for_test(&self) -> Option<usize> {
        self.locators.as_ref().map(|slots| {
            slots
                .values
                .iter()
                .filter(|slot| slot.value.is_some())
                .count()
        })
    }

    /// Verify both Database and session affinity before admitting work or inspecting resource state.
    fn admit(&self, operation: &mut RegistryOperation<'_, '_>) -> Result<()> {
        self.identity.ready()?;
        operation.check_registry(&self.identity)?;
        operation.work.check_affinity(&self.affinity)?;
        operation.work.charge(1)
    }
    /// Check local Database authority before any slot lookup.
    fn key(&self, token: &Token) -> Result<Key> {
        self.identity.ready()?;
        if !Arc::ptr_eq(&self.identity, &token.identity) {
            return Err(Kind::WrongOwner.into());
        }
        Ok(token.key)
    }
    /// Precharge each separately retained caller handle before admitting its storage.
    fn token(&self, key: Key, work: &mut OperationWork<'_>) -> Result<Token> {
        charge(work, size_of::<Token>())?;
        let lease = self.ledger.lease(size_of::<Token>(), 1)?;
        Ok(Token {
            identity: self.identity.clone(),
            key,
            _lease: lease,
        })
    }
    /// Every candidate and owner comparison is charged before it can affect an allocation decision.
    fn free_id(&self, work: &mut OperationWork<'_>) -> Result<u16> {
        unused_id(work, |id, work| {
            for slot in &self.statements.values {
                work.charge(1)?;
                if slot.value.as_ref().is_some_and(|entry| entry.rpb == id) {
                    return Ok(true);
                }
            }
            self.locator_rpb_occupied(id, work)
        })
    }
    /// A failed Busy search consumes exactly the same previsit work as a successful search.
    fn has_execution(&self, parent: Key, work: &mut OperationWork<'_>) -> Result<bool> {
        for slot in &self.executions.values {
            work.charge(1)?;
            if slot
                .value
                .as_ref()
                .is_some_and(|entry| entry.parent == parent)
            {
                return Ok(true);
            }
        }
        Ok(false)
    }
    fn has_result(&self, parent: Key, work: &mut OperationWork<'_>) -> Result<bool> {
        for slot in &self.results.values {
            work.charge(1)?;
            if slot
                .value
                .as_ref()
                .is_some_and(|entry| entry.parent == parent)
            {
                return Ok(true);
            }
        }
        Ok(false)
    }
    /// Counter overflow is terminal even if the remote deletion already succeeded.
    fn generation<T>(&self, slots: &Slots<T>, key: Key) -> Result<u64> {
        match slots.next_generation(key) {
            Err(error) if error.kind() == Kind::Overflow => {
                self.identity.poison();
                Err(error)
            }
            other => other,
        }
    }
    /// Reserve statement backing and its same-number RPB/marker descriptor under control work.
    pub(super) fn reserve_statement(
        &mut self,
        kind: StatementKind,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<StatementToken> {
        self.admit(operation)?;
        operation.control(&self.identity)?;
        let key = self.statements.vacant(&mut operation.work)?;
        let rpb = match self.free_id(&mut operation.work) {
            Err(error) if error.kind() == Kind::Overflow => {
                self.identity.poison();
                return Err(error);
            }
            other => other?,
        };
        let token = self.token(key, &mut operation.work)?;
        let lease = self.ledger.lease(0, 1)?;
        self.statements.values[key.slot].value = Some(Statement {
            valid: true,
            kind,
            rpb,
            rpb_state: RemoteState::Reserved,
            descriptor_state: RemoteState::Reserved,
            stored_state: RemoteState::Reserved,
            metadata: None,
            freed_input_lobs: None,
            creation_diagnostics: None,
            _lease: lease,
        });
        Ok(StatementToken { inner: token })
    }
    /// Borrow request context only while the statement's local authority is valid.
    pub(super) fn statement(
        &self,
        token: &StatementToken,
    ) -> Result<(WireHandle, WireHandle, StatementKind)> {
        let entry = self.statements.get(self.key(&token.inner)?)?;
        if !entry.valid {
            return Err(Kind::StaleResource.into());
        }
        Ok((
            WireHandle::new(entry.rpb),
            WireHandle::new(entry.rpb),
            entry.kind,
        ))
    }
    /// Record uncertainty before any create write can reach the peer.
    pub(super) fn statement_create_attempted(
        &mut self,
        token: &StatementToken,
        descriptor: bool,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<()> {
        self.admit(operation)?;
        operation.control(&self.identity)?;
        let key = self.key(&token.inner)?;
        let entry = self.statements.get_mut(key)?;
        if !entry.valid {
            return Err(Kind::StaleResource.into());
        }
        (if descriptor {
            &mut entry.descriptor_state
        } else {
            &mut entry.rpb_state
        })
        .attempted()
    }
    /// Admit only the matching complete creation reply, independently from local invalidation.
    pub(super) fn statement_created(
        &mut self,
        token: &StatementToken,
        descriptor: bool,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<()> {
        self.admit(operation)?;
        operation.control(&self.identity)?;
        let key = self.key(&token.inner)?;
        let entry = self.statements.get_mut(key)?;
        (if descriptor {
            &mut entry.descriptor_state
        } else {
            &mut entry.rpb_state
        })
        .created()
    }
    /// New operations detect poisoned generation/counter authority before touching their socket.
    pub(super) fn ready(&self, operation: &mut RegistryOperation<'_, '_>) -> Result<()> {
        self.admit(operation)
    }
    /// Local parent closure invalidates descendants without releasing remote ownership.
    pub(super) fn invalidate_statement(
        &mut self,
        token: &StatementToken,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<()> {
        self.admit(operation)?;
        operation.control(&self.identity)?;
        let key = self.key(&token.inner)?;
        self.statements.get_mut(key)?.valid = false;
        Ok(())
    }
    /// Children must settle before descriptor deletion, which must settle before RPB deletion.
    pub(super) fn statement_delete_attempted(
        &mut self,
        token: &StatementToken,
        descriptor: bool,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<()> {
        self.admit(operation)?;
        operation.control(&self.identity)?;
        let key = self.key(&token.inner)?;
        if self.has_execution(key, &mut operation.work)? {
            return Err(Kind::Busy.into());
        }
        let entry = self.statements.get_mut(key)?;
        if entry.valid || (!descriptor && !entry.descriptor_state.settled()) {
            return Err(Kind::Busy.into());
        }
        (if descriptor {
            &mut entry.descriptor_state
        } else {
            &mut entry.rpb_state
        })
        .delete_attempted()
    }
    /// Mark explicit matching deletion success; neither invalidation nor token drop calls this.
    pub(super) fn statement_deleted(
        &mut self,
        token: &StatementToken,
        descriptor: bool,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<()> {
        self.admit(operation)?;
        operation.control(&self.identity)?;
        let key = self.key(&token.inner)?;
        let entry = self.statements.get_mut(key)?;
        (if descriptor {
            &mut entry.descriptor_state
        } else {
            &mut entry.rpb_state
        })
        .deleted()
    }
    /// Keep the ID reserved until both remote owners and every execution are settled.
    pub(super) fn reclaim_statement(
        &mut self,
        token: &StatementToken,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<()> {
        self.admit(operation)?;
        operation.control(&self.identity)?;
        let key = self.key(&token.inner)?;
        let entry = self.statements.get(key)?;
        if entry.valid
            || !entry.rpb_state.settled()
            || !entry.descriptor_state.settled()
            || !entry.stored_state.settled()
        {
            return Err(Kind::Busy.into());
        }
        if self.has_execution(key, &mut operation.work)? {
            return Err(Kind::Busy.into());
        }
        let generation = self.generation(&self.statements, key)?;
        self.statements.remove(key, generation);
        Ok(())
    }
    /// Preserve acknowledged RPB diagnostics; admission failure returns that exact charged owner.
    pub(super) fn set_creation_diagnostics(
        &mut self,
        token: &StatementToken,
        diagnostics: DiagnosticReply,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> std::result::Result<(), MetadataAdmissionFailure> {
        let admission = (|| -> Result<()> {
            self.admit(operation)?;
            operation.control(&self.identity)?;
            self.statement(token)?;
            if !self
                .ledger
                .same_domain(diagnostics.envelope().raw().ledger())
            {
                return Err(Kind::WrongOwner.into());
            }
            Ok(())
        })();
        if let Err(error) = admission {
            return Err(MetadataAdmissionFailure {
                kind: error.kind(),
                diagnostics: Some(diagnostics),
            });
        }
        self.statements.values[token.inner.key.slot]
            .value
            .as_mut()
            .expect("validated create slot")
            .creation_diagnostics = Some(diagnostics);
        Ok(())
    }
    /// Explicitly borrow the create acknowledgement and any positive SQLCA warning it carried.
    pub(super) fn creation_diagnostics(
        &self,
        token: &StatementToken,
    ) -> Result<Option<&DiagnosticReply>> {
        self.statement(token)?;
        Ok(self
            .statements
            .get(token.inner.key)?
            .creation_diagnostics
            .as_ref())
    }
    /// Install every prepare metadata record only after validating its marker index and same backing.
    pub(super) fn set_prepared(
        &mut self,
        token: &StatementToken,
        metadata: MetadataReply,
        marker_index: usize,
        diagnostics: Option<DiagnosticReply>,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> std::result::Result<(), MetadataAdmissionFailure> {
        let admission = (|| -> Result<()> {
            self.admit(operation)?;
            operation.control(&self.identity)?;
            self.statement(token)?;
            if !self.ledger.same_domain(metadata.envelope().raw().ledger()) {
                return Err(Kind::WrongOwner.into());
            }
            metadata.check_current_limits(&mut operation.work)?;
            match metadata.record(marker_index) {
                Some(MetadataRecordRef::Descriptors(set))
                    if set.role() == DescriptorRole::Markers => {}
                Some(MetadataRecordRef::NoData {
                    role: DescriptorRole::Markers,
                    ..
                }) => {}
                _ => return Err(Kind::InvalidInput.into()),
            }
            if diagnostics.as_ref().is_some_and(|diagnostics| {
                !std::ptr::eq(
                    metadata.envelope().raw().expose().as_ptr(),
                    diagnostics.envelope().raw().expose().as_ptr(),
                ) || metadata.envelope().raw().len() != diagnostics.envelope().raw().len()
            }) {
                return Err(Kind::WrongOwner.into());
            }
            Ok(())
        })();
        if let Err(error) = admission {
            return Err(MetadataAdmissionFailure {
                kind: error.kind(),
                diagnostics,
            });
        }
        self.statements.values[token.inner.key.slot]
            .value
            .as_mut()
            .expect("validated prepared slot")
            .stored_state = RemoteState::Live;
        // Exclusive access preserves the slot/generation already checked by statement() above.
        self.statements.values[token.inner.key.slot]
            .value
            .as_mut()
            .expect("validated prepared slot")
            .metadata = Some(StatementMetadata {
            owner: metadata,
            marker_index,
            diagnostics,
        });
        Ok(())
    }
    /// Producer fixtures exercise the same metadata owner without fabricating typed diagnostics.
    #[cfg(test)]
    pub(super) fn set_markers(
        &mut self,
        token: &StatementToken,
        metadata: MetadataReply,
        index: usize,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<()> {
        self.set_prepared(token, metadata, index, None, operation)
            .map_err(|failure| failure.kind.into())
    }
    /// Borrow all prepared records through the checked statement authority.
    pub(super) fn prepared_metadata(
        &self,
        token: &StatementToken,
    ) -> Result<Option<&MetadataReply>> {
        self.statement(token)?;
        Ok(self
            .statements
            .get(token.inner.key)?
            .metadata
            .as_ref()
            .map(|metadata| &metadata.owner))
    }
    /// Borrow prepare diagnostics without cloning or detaching its charged envelope.
    pub(super) fn prepared_diagnostics(
        &self,
        token: &StatementToken,
    ) -> Result<Option<&DiagnosticReply>> {
        self.statement(token)?;
        Ok(self
            .statements
            .get(token.inner.key)?
            .metadata
            .as_ref()
            .and_then(|metadata| metadata.diagnostics.as_ref()))
    }
    /// A failed final deadline/finish returns evidence to the caller without changing remote ownership.
    pub(super) fn take_reply_diagnostics(
        &mut self,
        token: &StatementToken,
        stage: super::DatabaseStage,
    ) -> Result<Option<DiagnosticReply>> {
        self.statement(token)?;
        let entry = self.statements.get_mut(token.inner.key)?;
        match stage {
            super::DatabaseStage::CreateRpb => Ok(entry.creation_diagnostics.take()),
            super::DatabaseStage::Prepare => Ok(entry
                .metadata
                .as_mut()
                .and_then(|metadata| metadata.diagnostics.take())),
            _ => Err(Kind::InvalidInput.into()),
        }
    }
    /// NoData remains available in prepared_metadata; only an actual descriptor returns Some here.
    pub(super) fn markers(&self, token: &StatementToken) -> Result<Option<&DescriptorSet>> {
        self.statement(token)?;
        let Some(metadata) = self.statements.get(token.inner.key)?.metadata.as_ref() else {
            return Ok(None);
        };
        match metadata.owner.record(metadata.marker_index) {
            Some(MetadataRecordRef::Descriptors(set)) => Ok(Some(set)),
            Some(MetadataRecordRef::NoData { .. }) => Ok(None),
            _ => Err(Kind::Internal.into()),
        }
    }
    /// Ordinary producer fixtures and Pending share this exact candidate/admission/bind path.
    pub(super) fn reserve_execution(
        &mut self,
        statement: &StatementToken,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<ExecutionToken> {
        Ok(self
            .reserve_execution_entry(statement, operation, false)?
            .token)
    }
    /// No callback, allocation, generation arithmetic or new charge is permitted after final binding.
    fn reserve_execution_entry(
        &mut self,
        statement: &StatementToken,
        operation: &mut RegistryOperation<'_, '_>,
        pending: bool,
    ) -> Result<ExecutionReservation> {
        self.admit(operation)?;
        self.statement(statement)?;
        let parent = statement.inner.key;
        if self.statements.get(parent)?.rpb_state != RemoteState::Live {
            return Err(Kind::Busy.into());
        }
        if self.has_execution(parent, &mut operation.work)? {
            return Err(Kind::Busy.into());
        }
        let key = self.executions.vacant(&mut operation.work)?;
        if let Err(error) = operation.destination.can_bind(&self.identity, key) {
            if pending
                && matches!(
                    error.kind(),
                    Kind::StaleResource | Kind::Busy | Kind::Internal
                )
            {
                self.identity.poison();
                return Err(Kind::Closed.into());
            }
            return Err(error);
        }
        let rollback = if pending {
            let generation = match self.executions.vacant_next_generation(key) {
                Ok(generation) => generation,
                Err(error) => {
                    if error.kind() == Kind::Overflow {
                        self.identity.poison();
                    }
                    return Err(error);
                }
            };
            // 20261117-native-hostserver-database/03-statement-client D29: prepay identity/resource/
            // counter/destination visits; Drop never starts another scope.
            operation.work.charge(RESERVATION_CLEANUP_WORK)?;
            charge(&mut operation.work, size_of::<ReservedExecutionGuard<'_>>())?;
            Some(RollbackAdmission {
                generation,
                _lease: self
                    .ledger
                    .lease(size_of::<ReservedExecutionGuard<'_>>(), 1)?,
            })
        } else {
            None
        };
        let token = self.token(key, &mut operation.work)?;
        let lease = self.ledger.lease(0, 1)?;
        operation.destination.bind(key);
        self.executions.values[key.slot].value = Some(Execution {
            valid: true,
            parent,
            state: RemoteState::Reserved,
            declared_results: None,
            _lease: lease,
        });
        Ok(ExecutionReservation {
            token: ExecutionToken { inner: token },
            rollback,
        })
    }
    /// Validate execution generation and statement authority together.
    fn execution_key(&self, token: &ExecutionToken) -> Result<Key> {
        let key = self.key(&token.inner)?;
        let entry = self.executions.get(key)?;
        if !entry.valid || !self.statements.get(entry.parent)?.valid {
            return Err(Kind::StaleResource.into());
        }
        Ok(key)
    }
    /// Check the execution and its statement parent before lending the resident scope.
    fn statement_parent_ready(&self, token: &ExecutionToken) -> Result<()> {
        self.execution_key(token).map(|_| ())
    }
    /// An execute attempt remains Unknown until the complete reply is admitted.
    pub(super) fn execution_attempted(
        &mut self,
        token: &ExecutionToken,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<()> {
        self.admit(operation)?;
        let key = self.execution_key(token)?;
        operation.execution(&self.identity, key)?;
        self.executions.get_mut(key)?.state.attempted()
    }
    /// Store unknown versus known-zero advertised counts without guessing from statement kind.
    pub(super) fn execution_created(
        &mut self,
        token: &ExecutionToken,
        count: Option<u64>,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<()> {
        self.admit(operation)?;
        let key = self.execution_key(token)?;
        operation.execution(&self.identity, key)?;
        if count.is_some_and(|n| n > self.limits.get(Resource::ExecutionResults)) {
            return Err(Kind::Limit.into());
        }
        let entry = self.executions.get_mut(key)?;
        entry.state.created()?;
        entry.declared_results = count;
        Ok(())
    }
    /// A later advertised total can be supplied once and cannot erase already consumed results.
    pub(super) fn advertise_results(
        &mut self,
        token: &ExecutionToken,
        count: u64,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<()> {
        self.admit(operation)?;
        let key = self.execution_key(token)?;
        operation.execution(&self.identity, key)?;
        if count > self.limits.get(Resource::ExecutionResults) {
            return Err(Kind::Limit.into());
        }
        let entry = self.executions.get_mut(key)?;
        if entry.state != RemoteState::Live || entry.declared_results.is_some() {
            return Err(Kind::Busy.into());
        }
        if count < operation.work.execution_used().2 {
            return Err(Kind::UnexpectedReply.into());
        }
        entry.declared_results = Some(count);
        Ok(())
    }
    /// Local invalidation is allowed during matching execution work or explicit control cleanup.
    pub(super) fn invalidate_execution(
        &mut self,
        token: &ExecutionToken,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<()> {
        self.admit(operation)?;
        let key = self.key(&token.inner)?;
        operation.control_or_execution(&self.identity, key)?;
        self.executions.get_mut(key)?.valid = false;
        Ok(())
    }
    /// Completion requires the actual execution's advertised count and every cursor to be settled.
    pub(super) fn execution_completed(
        &mut self,
        token: &ExecutionToken,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<()> {
        self.admit(operation)?;
        let key = self.key(&token.inner)?;
        operation.execution(&self.identity, key)?;
        let entry = self.executions.get(key)?;
        if entry.state != RemoteState::Live {
            return Err(Kind::InvalidInput.into());
        }
        if entry
            .declared_results
            .is_some_and(|n| n != operation.work.execution_used().2)
        {
            return Err(Kind::Busy.into());
        }
        if self.has_result(key, &mut operation.work)? {
            return Err(Kind::Busy.into());
        }
        self.executions.get_mut(key)?.state = RemoteState::Gone;
        Ok(())
    }
    /// Only an unleased matching-generation actual counter authorizes reclaim and counter removal.
    pub(super) fn reclaim_execution(
        &mut self,
        token: &ExecutionToken,
        counters: &mut ExecutionCounters,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<()> {
        self.admit(operation)?;
        operation.control(&self.identity)?;
        let key = self.key(&token.inner)?;
        let entry = self.executions.get(key)?;
        if entry.valid || !entry.state.settled() {
            return Err(Kind::Busy.into());
        }
        if self.has_result(key, &mut operation.work)? {
            return Err(Kind::Busy.into());
        }
        counters.check_reclaim(&self.identity, key)?;
        let generation = self.generation(&self.executions, key)?;
        // No fallible action remains after both resource and actual-counter authority are checked.
        self.executions.remove(key, generation);
        counters.remove(key, generation);
        Ok(())
    }
    /// Count every result under its own execution's existing operation before publishing its owner.
    pub(super) fn reserve_result(
        &mut self,
        execution: &ExecutionToken,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<ResultToken> {
        self.admit(operation)?;
        let parent = self.execution_key(execution)?;
        operation.execution(&self.identity, parent)?;
        if self.has_result(parent, &mut operation.work)? {
            return Err(Kind::Busy.into());
        }
        let key = self.results.vacant(&mut operation.work)?;
        let entry = self.executions.get(parent)?;
        if entry.state != RemoteState::Live {
            return Err(Kind::Busy.into());
        }
        if entry
            .declared_results
            .is_some_and(|n| operation.work.execution_used().2 >= n)
        {
            return Err(Kind::UnexpectedReply.into());
        }
        let token = self.token(key, &mut operation.work)?;
        let lease = self.ledger.lease(0, 1)?;
        operation.work.results(1)?;
        self.results.values[key.slot].value = Some(CursorResult {
            valid: true,
            parent,
            state: RemoteState::Reserved,
            columns: None,
            prepared_columns: None,
            exhausted: false,
            _lease: lease,
        });
        Ok(ResultToken { inner: token })
    }
    /// Validate result generation and the complete parent chain before exposing remote authority.
    fn result_key(&self, token: &ResultToken) -> Result<Key> {
        let key = self.key(&token.inner)?;
        let entry = self.results.get(key)?;
        let execution = self.executions.get(entry.parent)?;
        if !entry.valid || !execution.valid || !self.statements.get(execution.parent)?.valid {
            return Err(Kind::StaleResource.into());
        }
        Ok(key)
    }
    /// Record cursor-open uncertainty within the same execution operation.
    pub(super) fn result_attempted(
        &mut self,
        token: &ResultToken,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<()> {
        self.admit(operation)?;
        let key = self.result_key(token)?;
        operation.execution(&self.identity, self.results.get(key)?.parent)?;
        self.results.get_mut(key)?.state.attempted()
    }
    /// A complete open reply admits the cursor without changing the operation scope.
    pub(super) fn result_created(
        &mut self,
        token: &ResultToken,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<()> {
        self.admit(operation)?;
        let key = self.result_key(token)?;
        operation.execution(&self.identity, self.results.get(key)?.parent)?;
        self.results.get_mut(key)?.state.created()
    }
    /// Shared operation-scoped result-format admission keeps ownership with the caller until commit.
    fn check_result_columns(
        &self,
        result: &ResultToken,
        metadata: &MetadataReply,
        index: usize,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<()> {
        self.admit(operation)?;
        let key = self.result_key(result)?;
        operation.execution(&self.identity, self.results.get(key)?.parent)?;
        if !self.ledger.same_domain(metadata.envelope().raw().ledger()) {
            return Err(Kind::WrongOwner.into());
        }
        metadata.check_current_limits(operation.work())?;
        match metadata.record(index) {
            Some(MetadataRecordRef::Descriptors(set)) if set.role() == DescriptorRole::Columns => {
                Ok(())
            }
            Some(MetadataRecordRef::NoData {
                role: DescriptorRole::Columns,
                ..
            }) => Ok(()),
            _ => Err(Kind::InvalidInput.into()),
        }
    }
    /// Keep metadata validation and installation in the same operation as encode and all frames.
    pub(super) fn set_columns(
        &mut self,
        token: &ResultToken,
        metadata: MetadataReply,
        index: usize,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<()> {
        self.admit(operation)?;
        let key = self.result_key(token)?;
        operation.execution(&self.identity, self.results.get(key)?.parent)?;
        let columns = MetadataSlot::new(
            metadata,
            index,
            DescriptorRole::Columns,
            &self.ledger,
            &mut operation.work,
        )?;
        self.results.get_mut(key)?.columns = Some(columns);
        Ok(())
    }
    /// Borrow column descriptors through the still-valid complete parent chain.
    pub(super) fn columns(&self, token: &ResultToken) -> Result<Option<&DescriptorSet>> {
        let key = self.result_key(token)?;
        let result = self.results.get(key)?;
        if let Some(columns) = result.columns.as_ref() {
            return match columns.owner.record(columns.index) {
                Some(MetadataRecordRef::Descriptors(set)) => Ok(Some(set)),
                Some(MetadataRecordRef::NoData {
                    role: DescriptorRole::Columns,
                    ..
                }) => Ok(None),
                _ => Err(Kind::Internal.into()),
            };
        }
        let Some(index) = result.prepared_columns else {
            return Ok(None);
        };
        let execution = self.executions.get(result.parent)?;
        let metadata = self
            .statements
            .get(execution.parent)?
            .metadata
            .as_ref()
            .ok_or(Kind::Internal)?;
        match metadata.owner.record(index) {
            Some(MetadataRecordRef::Descriptors(set)) if set.role() == DescriptorRole::Columns => {
                Ok(Some(set))
            }
            Some(MetadataRecordRef::NoData {
                role: DescriptorRole::Columns,
                ..
            }) => Ok(None),
            _ => Err(Kind::Internal.into()),
        }
    }
    /// Confirm a live, non-EOF cursor and its actual execution before any request allocation.
    pub(super) fn fetch_target(
        &self,
        result: &ResultToken,
        rows: u32,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<crate::database::request::StatementTarget> {
        self.admit(operation)?;
        let key = self.result_key(result)?;
        let cursor = self.results.get(key)?;
        operation.execution(&self.identity, cursor.parent)?;
        if cursor.state != RemoteState::Live || cursor.exhausted {
            return Err(Kind::Busy.into());
        }
        let remaining = self
            .limits
            .get(Resource::ExecutionRows)
            .checked_sub(operation.work.execution_used().1)
            .ok_or(Kind::Internal)?;
        if u64::from(rows) > remaining {
            return Err(Kind::Limit.into());
        }
        let execution = self.executions.get(cursor.parent)?;
        let statement = self.statements.get(execution.parent)?;
        Ok(crate::database::request::StatementTarget {
            instance: 0,
            handle: WireHandle::new(statement.rpb),
        })
    }
    /// No next open is sent until the previous cursor slot is acknowledged and reclaimed.
    pub(super) fn next_target(
        &self,
        execution: &ExecutionToken,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<Option<crate::database::request::StatementTarget>> {
        self.admit(operation)?;
        let key = self.execution_key(execution)?;
        operation.execution(&self.identity, key)?;
        let entry = self.executions.get(key)?;
        if entry.state != RemoteState::Live || self.has_result(key, operation.work())? {
            return Err(Kind::Busy.into());
        }
        let count = entry.declared_results.ok_or(Kind::UnsupportedCapability)?;
        let consumed = operation.work.execution_used().2;
        if consumed > count {
            return Err(Kind::UnexpectedReply.into());
        }
        if consumed == count {
            return Ok(None);
        }
        let statement = self.statements.get(entry.parent)?;
        Ok(Some(crate::database::request::StatementTarget {
            instance: 0,
            handle: WireHandle::new(statement.rpb),
        }))
    }
    /// Preserve NoData/absent/valid-zero distinctions by exposing the complete checked owner.
    pub(super) fn result_metadata(&self, result: &ResultToken) -> Result<Option<&MetadataReply>> {
        let key = self.result_key(result)?;
        let cursor = self.results.get(key)?;
        if let Some(columns) = cursor.columns.as_ref() {
            return Ok(Some(&columns.owner));
        }
        if cursor.prepared_columns.is_none() {
            return Ok(None);
        }
        let execution = self.executions.get(cursor.parent)?;
        Ok(self
            .statements
            .get(execution.parent)?
            .metadata
            .as_ref()
            .map(|metadata| &metadata.owner))
    }
    /// Revoke local authority without pretending that its remote cursor was closed.
    pub(super) fn invalidate_result(
        &mut self,
        token: &ResultToken,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<()> {
        self.admit(operation)?;
        let key = self.key(&token.inner)?;
        operation.control_or_execution(&self.identity, self.results.get(key)?.parent)?;
        self.results.get_mut(key)?.valid = false;
        Ok(())
    }
    /// Permit only the first explicit cleanup attempt; an uncertain deletion is never retried.
    pub(super) fn result_close_attempted(
        &mut self,
        token: &ResultToken,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<()> {
        self.admit(operation)?;
        let key = self.key(&token.inner)?;
        let entry = self.results.get_mut(key)?;
        operation.control_or_execution(&self.identity, entry.parent)?;
        if entry.valid {
            return Err(Kind::Busy.into());
        }
        entry.state.delete_attempted()
    }
    /// Only a matching explicit close acknowledgement establishes this terminal state.
    pub(super) fn result_closed(
        &mut self,
        token: &ResultToken,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<()> {
        self.admit(operation)?;
        let key = self.key(&token.inner)?;
        let entry = self.results.get_mut(key)?;
        operation.control_or_execution(&self.identity, entry.parent)?;
        entry.state.deleted()
    }
    /// A fully validated CursorClosed fetch reply establishes known remote termination.
    pub(super) fn cursor_closed(
        &mut self,
        token: &ResultToken,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<()> {
        self.admit(operation)?;
        let key = self.result_key(token)?;
        let entry = self.results.get_mut(key)?;
        operation.execution(&self.identity, entry.parent)?;
        if entry.state != RemoteState::Live {
            return Err(Kind::InvalidInput.into());
        }
        entry.valid = false;
        entry.state = RemoteState::Gone;
        Ok(())
    }
    /// Unacknowledged remote owners never become free slots, even after local invalidation.
    pub(super) fn reclaim_result(
        &mut self,
        token: &ResultToken,
        operation: &mut RegistryOperation<'_, '_>,
    ) -> Result<()> {
        self.admit(operation)?;
        let key = self.key(&token.inner)?;
        let entry = self.results.get(key)?;
        operation.control_or_execution(&self.identity, entry.parent)?;
        if entry.valid || !entry.state.settled() {
            return Err(Kind::Busy.into());
        }
        let generation = self.generation(&self.results, key)?;
        self.results.remove(key, generation);
        Ok(())
    }
}

/// The finite protocol range is traversed only after candidate work admission.
fn unused_id(
    work: &mut OperationWork<'_>,
    mut occupied: impl FnMut(u16, &mut OperationWork<'_>) -> Result<bool>,
) -> Result<u16> {
    for id in 1..=LAST_ID {
        work.charge(1)?;
        if !occupied(id, work)? {
            return Ok(id);
        }
    }
    Err(Kind::Overflow.into())
}
/// Registry size accounting uses existing hierarchical work arithmetic exclusively.
fn charge(work: &mut OperationWork<'_>, amount: usize) -> Result<()> {
    work.charge(u64::try_from(amount).map_err(|_| Kind::Overflow)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::database::LobTokenRef;
    use crate::database::{
        format::LocatorKind,
        limits::{ENTRY_BYTES, LEDGER_BYTES},
    };
    use locators::LocatorValue;
    use zeroize::Zeroizing;

    fn setup_limits(limits: DatabaseLimits) -> (RetainedLedger, WorkBudget, Registry) {
        let ledger = RetainedLedger::new(&limits);
        let mut session = WorkBudget::new(limits);
        let registry = Registry::new(ledger.clone(), &mut session).unwrap();
        (ledger, session, registry)
    }
    fn setup(statements: u64, results: u64) -> (RetainedLedger, WorkBudget, Registry) {
        let mut settings = DatabaseLimits::default().settings();
        settings.set(Resource::Statements, statements);
        settings.set(Resource::Results, results);
        settings.set(Resource::ExecutionResults, results);
        setup_limits(DatabaseLimits::new(settings).unwrap())
    }
    fn control<T>(
        registry: &mut Registry,
        session: &mut WorkBudget,
        run: impl FnOnce(&mut Resources, &mut RegistryOperation<'_, '_>) -> Result<T>,
    ) -> Result<T> {
        let mut lease = registry.counters.control.lease()?;
        let mut operation = lease.operation(session)?;
        run(&mut registry.resources, &mut operation)
    }
    fn with_execution<T>(
        registry: &mut Registry,
        session: &mut WorkBudget,
        token: &ExecutionToken,
        run: impl FnOnce(&mut Resources, &mut RegistryOperation<'_, '_>) -> Result<T>,
    ) -> Result<T> {
        let mut lease = registry.counters.executions.lease(token)?;
        let mut operation = lease.operation(session)?;
        run(&mut registry.resources, &mut operation)
    }
    fn reserve_statement(
        registry: &mut Registry,
        session: &mut WorkBudget,
    ) -> Result<StatementToken> {
        control(registry, session, |resources, operation| {
            resources.reserve_statement(StatementKind::Query, operation)
        })
    }
    fn live_statement(registry: &mut Registry, session: &mut WorkBudget) -> StatementToken {
        control(registry, session, |resources, operation| {
            let token = resources.reserve_statement(StatementKind::Query, operation)?;
            for descriptor in [false, true] {
                resources.statement_create_attempted(&token, descriptor, operation)?;
                resources.statement_created(&token, descriptor, operation)?;
            }
            Ok(token)
        })
        .unwrap()
    }
    fn reserve_execution(
        registry: &mut Registry,
        session: &mut WorkBudget,
        statement: &StatementToken,
    ) -> Result<ExecutionToken> {
        let mut lease = registry.counters.executions.fresh()?;
        let mut operation = lease.operation(session)?;
        registry
            .resources
            .reserve_execution(statement, &mut operation)
    }
    fn live_execution(
        registry: &mut Registry,
        session: &mut WorkBudget,
        statement: &StatementToken,
        count: Option<u64>,
    ) -> ExecutionToken {
        let mut lease = registry.counters.executions.fresh().unwrap();
        let mut operation = lease.operation(session).unwrap();
        let token = registry
            .resources
            .reserve_execution(statement, &mut operation)
            .unwrap();
        registry
            .resources
            .execution_attempted(&token, &mut operation)
            .unwrap();
        registry
            .resources
            .execution_created(&token, count, &mut operation)
            .unwrap();
        token
    }
    fn reserve_result(
        registry: &mut Registry,
        session: &mut WorkBudget,
        execution: &ExecutionToken,
    ) -> Result<ResultToken> {
        with_execution(registry, session, execution, |resources, operation| {
            resources.reserve_result(execution, operation)
        })
    }
    fn open_result(
        registry: &mut Registry,
        session: &mut WorkBudget,
        execution: &ExecutionToken,
    ) -> ResultToken {
        with_execution(registry, session, execution, |resources, operation| {
            let token = resources.reserve_result(execution, operation)?;
            resources.result_attempted(&token, operation)?;
            resources.result_created(&token, operation)?;
            Ok(token)
        })
        .unwrap()
    }
    fn close_result(registry: &mut Registry, session: &mut WorkBudget, token: &ResultToken) {
        control(registry, session, |resources, operation| {
            resources.invalidate_result(token, operation)?;
            resources.result_close_attempted(token, operation)?;
            resources.result_closed(token, operation)?;
            resources.reclaim_result(token, operation)
        })
        .unwrap();
    }
    fn reclaim_execution(
        registry: &mut Registry,
        session: &mut WorkBudget,
        token: &ExecutionToken,
    ) -> Result<()> {
        let mut lease = registry.counters.control.lease()?;
        let mut operation = lease.operation(session)?;
        registry.resources.reclaim_execution(
            token,
            &mut registry.counters.executions,
            &mut operation,
        )
    }
    fn used(registry: &Registry, token: &ExecutionToken) -> (u64, u64, u64) {
        registry.counters.executions.slots[token.inner.key.slot]
            .value
            .as_ref()
            .unwrap()
            .used()
    }
    fn error<T>(result: Result<T>, kind: Kind) {
        match result {
            Err(error) => assert_eq!(error.kind(), kind),
            Ok(_) => panic!("expected fixed local error"),
        }
    }
    fn metadata(
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
        markers: bool,
    ) -> MetadataReply {
        use crate::database::{
            cell::{RawBackingKind, RawRegion},
            format::{MetadataContext, TemporalPolicy},
            wire::ReplyEnvelope,
        };
        // Independent original-format CP: token 7, zero fields and zero record bytes.
        let mut bytes = vec![0; 54];
        bytes[..4].copy_from_slice(&54u32.to_be_bytes());
        bytes[6..8].copy_from_slice(&[0xe0, 4]);
        bytes[16..20].copy_from_slice(&[0, 20, 0x28, 0]);
        bytes[40..44].copy_from_slice(&14u32.to_be_bytes());
        bytes[44..46].copy_from_slice(&(if markers { 0x3808u16 } else { 0x3805u16 }).to_be_bytes());
        bytes[46..50].copy_from_slice(&7i32.to_be_bytes());
        let raw = RawRegion::copy(RawBackingKind::Frame, &bytes, ledger, work).unwrap();
        let envelope = ReplyEnvelope::parse(&raw, work).unwrap();
        MetadataReply::parse(
            envelope,
            MetadataContext {
                server_ccsid: 37,
                temporal: TemporalPolicy::Iso,
            },
            work,
        )
        .unwrap()
    }

    #[test]
    fn database_identity_generation_and_all_parent_links_are_checked() {
        let (_, mut session, mut registry) = setup(2, 2);
        let (_, _, other) = setup(2, 2);
        let statement = live_statement(&mut registry, &mut session);
        error(other.resources.statement(&statement), Kind::WrongOwner);
        let execution = live_execution(&mut registry, &mut session, &statement, Some(1));
        error(other.resources.execution_key(&execution), Kind::WrongOwner);
        let result = reserve_result(&mut registry, &mut session, &execution).unwrap();
        error(other.resources.result_key(&result), Kind::WrongOwner);
        let forged = control(&mut registry, &mut session, |r, op| {
            let mut token = r.token(statement.inner.key, op.work())?;
            token.key.generation += 1;
            Ok(StatementToken { inner: token })
        })
        .unwrap();
        error(registry.resources.statement(&forged), Kind::StaleResource);
        control(&mut registry, &mut session, |r, op| {
            error(r.invalidate_statement(&forged, op), Kind::StaleResource);
            Ok(())
        })
        .unwrap();
        control(&mut registry, &mut session, |r, op| {
            r.invalidate_execution(&execution, op)
        })
        .unwrap();
        error(registry.resources.result_key(&result), Kind::StaleResource);
        registry
            .resources
            .executions
            .get_mut(execution.inner.key)
            .unwrap()
            .valid = true;
        control(&mut registry, &mut session, |r, op| {
            r.invalidate_statement(&statement, op)
        })
        .unwrap();
        error(
            registry.resources.execution_key(&execution),
            Kind::StaleResource,
        );
        error(registry.resources.result_key(&result), Kind::StaleResource);
    }
    #[test]
    fn token_drop_never_releases_remote_slots_or_ids() {
        let (ledger, mut session, mut registry) = setup(1, 1);
        let token = live_statement(&mut registry, &mut session);
        let before = ledger.used().unwrap();
        drop(token);
        assert!(ledger.used().unwrap().0 < before.0);
        error(reserve_statement(&mut registry, &mut session), Kind::Limit);
        assert!(registry.resources.statements.values[0].value.is_some());
        assert_eq!(
            control(&mut registry, &mut session, |r, op| r.free_id(op.work())).unwrap(),
            2
        );
    }
    #[test]
    fn caller_handles_and_identity_remain_charged_after_registry_drop() {
        let (ledger, mut session, mut registry) = setup(1, 1);
        let statement = live_statement(&mut registry, &mut session);
        let execution = live_execution(&mut registry, &mut session, &statement, Some(1));
        let result = reserve_result(&mut registry, &mut session, &execution).unwrap();
        drop(registry);
        let before = ledger.used().unwrap();
        let entry = crate::database::limits::ENTRY_BYTES;
        let handle = size_of::<Token>() as u64 + entry;
        let identity = (size_of::<Identity>() + 2 * size_of::<usize>()) as u64 + entry;
        assert_eq!(before, (LEDGER_BYTES + identity + 3 * handle, 4));
        drop(statement);
        assert_eq!(ledger.used().unwrap(), (before.0 - handle, 3));
        drop(execution);
        assert_eq!(
            ledger.used().unwrap(),
            (LEDGER_BYTES + identity + handle, 2)
        );
        drop(result);
        assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
    }
    #[test]
    fn fixed_container_capacities_header_and_counter_storage_are_paid() {
        let (ledger, _, registry) = setup(2, 3);
        let backing = registry.resources.statements.values.capacity()
            * size_of::<Slot<Statement>>()
            + registry.resources.executions.values.capacity() * size_of::<Slot<Execution>>()
            + registry.resources.results.values.capacity() * size_of::<Slot<CursorResult>>()
            + registry.counters.executions.slots.capacity() * size_of::<CounterSlot>();
        let minimum = LEDGER_BYTES
            + u64::try_from(
                backing + size_of::<Registry>() + size_of::<Identity>() + 2 * size_of::<usize>(),
            )
            .unwrap();
        // Registry header, identity and four fixed container allocations each own one lease.
        assert_eq!(
            ledger.used().unwrap(),
            (minimum + 6 * crate::database::limits::ENTRY_BYTES, 6)
        );
        assert_eq!(registry.resources.statements.values.len(), 2);
        assert_eq!(registry.resources.executions.values.len(), 2);
        assert_eq!(registry.counters.executions.slots.len(), 2);
        assert_eq!(registry.resources.results.values.len(), 3);
        assert!(registry.resources.locators.is_none());
        drop(registry);
        assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
    }
    fn locator_value(handle: i32) -> LocatorValue {
        LocatorValue {
            handle: Zeroizing::new(handle),
            kind: LocatorKind::Blob,
            ccsid: 65535,
            maximum: Some(100),
        }
    }
    fn setup_locators(count: u64) -> (RetainedLedger, WorkBudget, Registry) {
        let mut settings = DatabaseLimits::default().settings();
        settings.set(Resource::Locators, count);
        setup_limits(DatabaseLimits::new(settings).unwrap())
    }
    #[test]
    fn locator_authority_follows_its_live_parent_and_direction() {
        use crate::client::database::InputLobToken;

        let (_, mut session, mut registry) = setup_locators(3);
        let statement = live_statement(&mut registry, &mut session);
        let other_statement = live_statement(&mut registry, &mut session);
        let execution = live_execution(&mut registry, &mut session, &statement, Some(1));
        let other_execution =
            live_execution(&mut registry, &mut session, &other_statement, Some(1));
        let result = open_result(&mut registry, &mut session, &execution);
        let input = control(&mut registry, &mut session, |r, op| {
            r.register_input_locator(&statement, 0, locator_value(-9), op)
        })
        .unwrap();
        with_execution(&mut registry, &mut session, &other_execution, |r, op| {
            error(
                r.register_output_locator(&result, 1, locator_value(5), op),
                Kind::WrongOwner,
            );
            Ok(())
        })
        .unwrap();
        let output = with_execution(&mut registry, &mut session, &execution, |r, op| {
            error(
                r.register_output_locator(&result, 1, locator_value(-9), op),
                Kind::Busy,
            );
            r.register_output_locator(&result, 1, locator_value(5), op)
        })
        .unwrap();
        let independent_input = control(&mut registry, &mut session, |r, op| {
            r.register_input_locator(&other_statement, 0, locator_value(-9), op)
        })
        .unwrap();
        let input_ref = LobTokenRef::Input(&input);
        let output_ref = LobTokenRef::Output(&output);
        with_execution(&mut registry, &mut session, &other_execution, |r, op| {
            error(r.locator_context(output_ref, op), Kind::WrongOwner);
            Ok(())
        })
        .unwrap();
        let (_, mut foreign_session, mut foreign) = setup_locators(3);
        control(&mut foreign, &mut foreign_session, |r, op| {
            error(r.locator_context(input_ref, op), Kind::WrongOwner);
            error(r.locator_context(output_ref, op), Kind::WrongOwner);
            Ok(())
        })
        .unwrap();
        control(&mut registry, &mut session, |r, op| {
            let input_context = r.locator_context(input_ref, op)?;
            assert_eq!(*input_context.target.handle, -9);
            assert_eq!(input_context.target.statement.handle.get(), 1);
            assert!(input_context.target.column.is_none());
            assert_eq!(input_context.kind, LocatorKind::Blob);
            assert_eq!(input_context.ccsid, 65535);
            assert_eq!(input_context.maximum, Some(100));
            let other_context = r.locator_context(LobTokenRef::Input(&independent_input), op)?;
            assert_eq!(*other_context.target.handle, -9);
            assert_eq!(other_context.target.statement.handle.get(), 2);
            let wrong_direction = InputLobToken {
                inner: r.token(output.inner.key, op.work())?,
            };
            error(
                r.locator_context(LobTokenRef::Input(&wrong_direction), op),
                Kind::WrongOwner,
            );
            // Ordinary EOF updates progress but retains the result and the output handle.
            r.results.get_mut(result.inner.key)?.exhausted = true;
            let output_context = r.locator_context(output_ref, op)?;
            assert_eq!(*output_context.target.handle, 5);
            assert_eq!(
                output_context.target.column,
                Some((DescriptorRole::Columns, 1))
            );
            r.invalidate_result(&result, op)?;
            error(r.locator_context(output_ref, op), Kind::StaleResource);
            assert!(r.locator_context(input_ref, op).is_ok());
            r.invalidate_statement(&statement, op)?;
            error(r.locator_context(input_ref, op), Kind::StaleResource);
            Ok(())
        })
        .unwrap();
        assert_eq!(format!("{input:?}"), "InputLobToken { redacted }");
        assert_eq!(format!("{output:?}"), "OutputLobToken { redacted }");
    }
    #[test]
    fn locator_table_is_charged_only_on_admission_and_reclaims_only_after_ack() {
        let (ledger, mut session, mut registry) = setup_locators(1);
        let statement = live_statement(&mut registry, &mut session);
        let before = ledger.used().unwrap();
        assert!(registry.resources.locators.is_none());
        let first = control(&mut registry, &mut session, |r, op| {
            error(
                r.register_input_locator(&statement, usize::MAX, locator_value(1), op),
                Kind::Overflow,
            );
            assert!(r.locators.is_none());
            r.register_input_locator(&statement, 0, locator_value(1), op)
        })
        .unwrap();
        let slots = registry.resources.locators.as_ref().unwrap();
        let actual_bytes = (slots.values.capacity() * size_of::<Slot<Locator>>()) as u64;
        let token_bytes = size_of::<Token>() as u64;
        assert_eq!(
            ledger.used().unwrap(),
            (
                before.0 + actual_bytes + token_bytes + 3 * ENTRY_BYTES,
                before.1 + 3
            )
        );
        let first_ref = LobTokenRef::Input(&first);
        let second = control(&mut registry, &mut session, |r, op| {
            error(
                r.register_input_locator(&statement, 0, locator_value(2), op),
                Kind::Busy,
            );
            error(
                r.register_input_locator(&statement, 1, locator_value(1), op),
                Kind::Busy,
            );
            error(
                r.locator_free_acknowledged(first_ref, op),
                Kind::InvalidInput,
            );
            r.locator_free_attempted(first_ref, op)?;
            error(r.locator_context(first_ref, op), Kind::Busy);
            error(r.locator_free_attempted(first_ref, op), Kind::Busy);
            error(
                r.register_input_locator(&statement, 1, locator_value(2), op),
                Kind::Limit,
            );
            r.locator_free_acknowledged(first_ref, op)?;
            error(r.locator_context(first_ref, op), Kind::StaleResource);
            r.register_input_locator(&statement, 1, locator_value(2), op)
        })
        .unwrap();
        assert_eq!(second.inner.key.slot, first.inner.key.slot);
        assert_eq!(second.inner.key.generation, first.inner.key.generation + 1);
        drop(second);
        control(&mut registry, &mut session, |r, op| {
            error(
                r.register_input_locator(&statement, 2, locator_value(3), op),
                Kind::Limit,
            );
            Ok(())
        })
        .unwrap();
    }
    #[test]
    fn failed_initial_locator_admission_drops_the_unpublished_table() {
        let (ledger, mut session, mut registry) = setup_locators(1);
        let statement = live_statement(&mut registry, &mut session);
        let before = ledger.used().unwrap();
        let table = size_of::<Slot<Locator>>() as u64 + ENTRY_BYTES;
        let blocker = ledger
            .lease(
                (ledger.capacity_limit()
                    - before.0
                    - table
                    - size_of::<Token>() as u64
                    - 2 * ENTRY_BYTES) as usize,
                1,
            )
            .unwrap();
        let pressure = ledger.used().unwrap();
        let used = session.used();
        control(&mut registry, &mut session, |r, op| {
            error(
                r.register_input_locator(&statement, 0, locator_value(1), op),
                Kind::Limit,
            );
            assert!(r.locators.is_none());
            Ok(())
        })
        .unwrap();
        assert_eq!(ledger.used().unwrap(), pressure);
        assert!(session.used() - used >= table - ENTRY_BYTES + size_of::<Token>() as u64);
        drop(blocker);
        assert_eq!(ledger.used().unwrap(), before);
        control(&mut registry, &mut session, |r, op| {
            r.register_input_locator(&statement, 0, locator_value(1), op)
        })
        .unwrap();
    }
    #[test]
    fn locator_search_cannot_consult_an_occupied_slot_without_work() {
        let (_, mut session, mut registry) = setup_locators(1);
        let statement = live_statement(&mut registry, &mut session);
        let _token = control(&mut registry, &mut session, |r, op| {
            r.register_input_locator(&statement, 0, locator_value(1), op)
        })
        .unwrap();
        control(&mut registry, &mut session, |r, op| {
            let work = op.work();
            let limit = work.limits().get(Resource::OperationWork);
            work.charge(limit - work.used().0 - 1)?;
            error(
                r.register_input_locator(&statement, 0, locator_value(1), op),
                Kind::Limit,
            );
            assert_eq!(op.work().used().0, limit);
            Ok(())
        })
        .unwrap();
    }
    #[test]
    fn unresolved_locator_keeps_its_rpb_number_after_parent_is_reclaimed() {
        let (_, mut session, mut registry) = setup_locators(1);
        let statement = live_statement(&mut registry, &mut session);
        let locator = control(&mut registry, &mut session, |r, op| {
            let locator = r.register_input_locator(&statement, 0, locator_value(1), op)?;
            r.invalidate_statement(&statement, op)?;
            for descriptor in [true, false] {
                r.statement_delete_attempted(&statement, descriptor, op)?;
                r.statement_deleted(&statement, descriptor, op)?;
            }
            r.reclaim_statement(&statement, op)?;
            assert_eq!(r.free_id(op.work())?, 2);
            error(
                r.locator_context(LobTokenRef::Input(&locator), op),
                Kind::StaleResource,
            );
            Ok(locator)
        })
        .unwrap();
        drop(locator);
        let replacement = live_statement(&mut registry, &mut session);
        assert_eq!(
            registry.resources.statement(&replacement).unwrap().0.get(),
            2
        );
    }
    #[test]
    fn locator_generation_exhaustion_closes_authority_before_free() {
        let (_, mut session, mut registry) = setup_locators(1);
        let statement = live_statement(&mut registry, &mut session);
        let mut token = control(&mut registry, &mut session, |r, op| {
            r.register_input_locator(&statement, 0, locator_value(1), op)
        })
        .unwrap();
        token.inner.key.generation = u64::MAX;
        let slots = registry.resources.locators.as_mut().unwrap();
        slots.values[token.inner.key.slot].generation = u64::MAX;
        control(&mut registry, &mut session, |r, op| {
            error(
                r.locator_free_attempted(LobTokenRef::Input(&token), op),
                Kind::Overflow,
            );
            Ok(())
        })
        .unwrap();
        assert!(
            registry.resources.locators.as_ref().unwrap().values[token.inner.key.slot]
                .value
                .is_some()
        );
        error(registry.counters.control.lease(), Kind::Closed);
    }
    #[test]
    fn not_sent_abort_is_distinct_from_unknown_and_both_delete_acknowledgements() {
        let (_, mut session, mut registry) = setup(2, 2);
        let unsent = reserve_statement(&mut registry, &mut session).unwrap();
        control(&mut registry, &mut session, |r, op| {
            r.invalidate_statement(&unsent, op)?;
            r.reclaim_statement(&unsent, op)
        })
        .unwrap();
        let token = live_statement(&mut registry, &mut session);
        assert_ne!(token.inner.key.generation, unsent.inner.key.generation);
        control(&mut registry, &mut session, |r, op| {
            r.invalidate_statement(&token, op)?;
            error(r.reclaim_statement(&token, op), Kind::Busy);
            error(r.statement_deleted(&token, true, op), Kind::InvalidInput);
            r.statement_delete_attempted(&token, true, op)?;
            error(
                r.statement_delete_attempted(&token, true, op),
                Kind::InvalidInput,
            );
            r.statement_deleted(&token, true, op)?;
            error(r.reclaim_statement(&token, op), Kind::Busy);
            Ok(())
        })
        .unwrap();
        let second = reserve_statement(&mut registry, &mut session).unwrap();
        assert_eq!(registry.resources.statement(&second).unwrap().0.get(), 2);
        control(&mut registry, &mut session, |r, op| {
            r.statement_delete_attempted(&token, false, op)?;
            error(r.reclaim_statement(&token, op), Kind::Busy);
            r.statement_deleted(&token, false, op)?;
            r.reclaim_statement(&token, op)
        })
        .unwrap();
        let reused = reserve_statement(&mut registry, &mut session).unwrap();
        let (rpb, descriptor, _) = registry.resources.statement(&reused).unwrap();
        assert_eq!((rpb.get(), descriptor.get()), (1, 1));
        assert_ne!(reused.inner.key.generation, token.inner.key.generation);
        error(registry.resources.statement(&token), Kind::StaleResource);
        let unknown = reserve_execution(&mut registry, &mut session, &reused);
        error(unknown, Kind::Busy);
    }
    #[test]
    fn unknown_create_cannot_be_reclaimed_as_not_sent() {
        let (_, mut session, mut registry) = setup(1, 1);
        let token = reserve_statement(&mut registry, &mut session).unwrap();
        control(&mut registry, &mut session, |r, op| {
            r.statement_create_attempted(&token, false, op)?;
            r.invalidate_statement(&token, op)?;
            error(r.reclaim_statement(&token, op), Kind::Busy);
            error(
                r.statement_create_attempted(&token, false, op),
                Kind::StaleResource,
            );
            Ok(())
        })
        .unwrap();
        error(reserve_statement(&mut registry, &mut session), Kind::Limit);
    }
    #[test]
    fn generation_and_id_exhaustion_never_wrap_or_reopen_admission() {
        let (_, mut session, mut registry) = setup(1, 1);
        control(&mut registry, &mut session, |_, op| {
            assert_eq!(unused_id(op.work(), |id, _| Ok(id < LAST_ID))?, 9998);
            error(unused_id(op.work(), |_, _| Ok(true)), Kind::Overflow);
            assert_eq!(unused_id(op.work(), |_, _| Ok(false))?, 1);
            Ok(())
        })
        .unwrap();
        let mut token = reserve_statement(&mut registry, &mut session).unwrap();
        registry.resources.statements.values[token.inner.key.slot].generation = u64::MAX;
        token.inner.key.generation = u64::MAX;
        control(&mut registry, &mut session, |r, op| {
            r.invalidate_statement(&token, op)?;
            error(r.reclaim_statement(&token, op), Kind::Overflow);
            Ok(())
        })
        .unwrap();
        assert!(registry.resources.statements.values[0].value.is_some());
        error(reserve_statement(&mut registry, &mut session), Kind::Closed);
        error(registry.resources.statement(&token), Kind::Closed);
    }
    #[test]
    fn unknown_execution_and_result_tombstones_cannot_be_forgotten() {
        let (_, mut session, mut registry) = setup(1, 1);
        let statement = live_statement(&mut registry, &mut session);
        let execution = live_execution(&mut registry, &mut session, &statement, Some(1));
        let result = with_execution(&mut registry, &mut session, &execution, |r, op| {
            let result = r.reserve_result(&execution, op)?;
            r.result_attempted(&result, op)?;
            r.invalidate_result(&result, op)?;
            error(r.reclaim_result(&result, op), Kind::Busy);
            r.invalidate_execution(&execution, op)?;
            Ok(result)
        })
        .unwrap();
        error(
            reclaim_execution(&mut registry, &mut session, &execution),
            Kind::Busy,
        );
        error(
            reserve_execution(&mut registry, &mut session, &statement),
            Kind::Busy,
        );
        close_result(&mut registry, &mut session, &result);
        with_execution(&mut registry, &mut session, &execution, |r, op| {
            r.execution_completed(&execution, op)
        })
        .unwrap();
        reclaim_execution(&mut registry, &mut session, &execution).unwrap();
        assert!(reserve_execution(&mut registry, &mut session, &statement).is_ok());
    }
    #[test]
    fn result_transition_requires_previous_close_and_preserves_cumulative_counts() {
        let (_, mut session, mut registry) = setup(1, 2);
        let statement = live_statement(&mut registry, &mut session);
        let execution = live_execution(&mut registry, &mut session, &statement, Some(2));
        let first = open_result(&mut registry, &mut session, &execution);
        error(
            reserve_result(&mut registry, &mut session, &execution),
            Kind::Busy,
        );
        with_execution(&mut registry, &mut session, &execution, |r, op| {
            error(r.execution_completed(&execution, op), Kind::Busy);
            op.work().charge(17)
        })
        .unwrap();
        let before = used(&registry, &execution);
        close_result(&mut registry, &mut session, &first);
        let second = open_result(&mut registry, &mut session, &execution);
        with_execution(&mut registry, &mut session, &execution, |r, op| {
            r.cursor_closed(&second, op)?;
            r.reclaim_result(&second, op)
        })
        .unwrap();
        let after = used(&registry, &execution);
        assert!(after.0 > before.0);
        assert_eq!((before.2, after.2), (1, 2));
        error(registry.resources.result_key(&first), Kind::StaleResource);
        error(
            reserve_result(&mut registry, &mut session, &execution),
            Kind::UnexpectedReply,
        );
        with_execution(&mut registry, &mut session, &execution, |r, op| {
            r.execution_completed(&execution, op)
        })
        .unwrap();
    }
    #[test]
    fn unknown_and_known_zero_advertised_counts_remain_distinct() {
        let (_, mut session, mut registry) = setup(2, 2);
        let statement = live_statement(&mut registry, &mut session);
        let execution = live_execution(&mut registry, &mut session, &statement, None);
        let result = reserve_result(&mut registry, &mut session, &execution).unwrap();
        assert_eq!(
            registry
                .resources
                .executions
                .get(execution.inner.key)
                .unwrap()
                .declared_results,
            None
        );
        with_execution(&mut registry, &mut session, &execution, |r, op| {
            error(
                r.advertise_results(&execution, 0, op),
                Kind::UnexpectedReply,
            );
            error(r.advertise_results(&execution, 3, op), Kind::Limit);
            r.advertise_results(&execution, 1, op)?;
            error(r.advertise_results(&execution, 2, op), Kind::Busy);
            r.invalidate_result(&result, op)?;
            r.reclaim_result(&result, op)?;
            r.execution_completed(&execution, op)
        })
        .unwrap();
        let second_statement = live_statement(&mut registry, &mut session);
        let empty = live_execution(&mut registry, &mut session, &second_statement, Some(0));
        error(
            reserve_result(&mut registry, &mut session, &empty),
            Kind::UnexpectedReply,
        );
    }
    #[test]
    fn wrong_session_and_wrong_execution_cannot_charge_another_owner() {
        let (_, mut session, mut registry) = setup(2, 2);
        let first_statement = live_statement(&mut registry, &mut session);
        let second_statement = live_statement(&mut registry, &mut session);
        let first = live_execution(&mut registry, &mut session, &first_statement, None);
        let second = live_execution(&mut registry, &mut session, &second_statement, None);
        let mut other_session = WorkBudget::new(DatabaseLimits::default());
        let original = used(&registry, &first);
        error(
            with_execution(&mut registry, &mut other_session, &first, |_, _| Ok(())),
            Kind::WrongOwner,
        );
        assert_eq!(other_session.used(), 0);
        assert_eq!(used(&registry, &first), original);
        let result = open_result(&mut registry, &mut session, &first);
        let ledger = registry.resources.ledger.clone();
        with_execution(&mut registry, &mut session, &second, |r, op| {
            error(r.reserve_result(&first, op), Kind::WrongOwner);
            error(r.advertise_results(&first, 1, op), Kind::WrongOwner);
            let columns = metadata(&ledger, op.work(), false);
            error(r.set_columns(&result, columns, 0, op), Kind::WrongOwner);
            error(r.execution_completed(&first, op), Kind::WrongOwner);
            Ok(())
        })
        .unwrap();
        assert_eq!(used(&registry, &first).2, 1);
        assert_eq!(used(&registry, &second).2, 0);
        assert!(registry.resources.columns(&result).unwrap().is_none());
    }
    #[test]
    fn equal_session_affinity_does_not_make_two_registries_interchangeable() {
        let (ledger, mut session, mut first) = setup(1, 1);
        let mut second = Registry::new(ledger, &mut session).unwrap();
        let mut lease = second.counters.control.lease().unwrap();
        let mut operation = lease.operation(&mut session).unwrap();
        error(
            first
                .resources
                .reserve_statement(StatementKind::Query, &mut operation),
            Kind::WrongOwner,
        );
        assert!(first.resources.statements.values[0].value.is_none());
    }
    #[test]
    fn counter_lease_drop_restores_actual_counters_on_error_unwind_and_failed_scope_start() {
        let (_, mut session, mut registry) = setup(1, 1);
        let statement = live_statement(&mut registry, &mut session);
        let execution = live_execution(&mut registry, &mut session, &statement, Some(1));
        let old = used(&registry, &execution);
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut lease = registry.counters.executions.lease(&execution).unwrap();
            let mut operation = lease.operation(&mut session).unwrap();
            operation.work().charge(19).unwrap();
            panic!("synthetic operation cancellation");
        }));
        assert!(outcome.is_err());
        assert_eq!(used(&registry, &execution).0, old.0 + 20);
        let old = used(&registry, &execution);
        with_execution(&mut registry, &mut session, &execution, |_, op| {
            op.work().charge(3)?;
            Err::<(), _>(Kind::InvalidInput.into())
        })
        .unwrap_err();
        assert_eq!(used(&registry, &execution).0, old.0 + 4);
        let mut other_session = WorkBudget::new(DatabaseLimits::default());
        let old = used(&registry, &execution);
        error(
            with_execution(&mut registry, &mut other_session, &execution, |_, _| Ok(())),
            Kind::WrongOwner,
        );
        assert_eq!(used(&registry, &execution), old);
    }
    #[test]
    fn fresh_failure_publishes_no_owner_and_admitted_counter_restores_on_drop() {
        let (ledger, mut session, mut registry) = setup(1, 1);
        let statement = live_statement(&mut registry, &mut session);
        let baseline = ledger.used().unwrap();
        let available = ledger.capacity_limit() - baseline.0 - crate::database::limits::ENTRY_BYTES;
        let blocker = ledger
            .lease(usize::try_from(available).unwrap(), 1)
            .unwrap();
        let full = ledger.used().unwrap();
        let previous = session.used();
        error(
            reserve_execution(&mut registry, &mut session, &statement),
            Kind::Limit,
        );
        assert!(session.used() > previous);
        assert_eq!(ledger.used().unwrap(), full);
        assert!(registry.resources.executions.values[0].value.is_none());
        assert!(registry.counters.executions.slots[0].value.is_none());
        drop(blocker);
        let execution = reserve_execution(&mut registry, &mut session, &statement).unwrap();
        assert!(registry.counters.executions.slots[0].value.is_some());
        assert_eq!(
            registry.counters.executions.slots[0].generation,
            execution.inner.key.generation
        );
        with_execution(&mut registry, &mut session, &execution, |r, op| {
            r.invalidate_execution(&execution, op)
        })
        .unwrap();
        reclaim_execution(&mut registry, &mut session, &execution).unwrap();
        let next = reserve_execution(&mut registry, &mut session, &statement).unwrap();
        assert_ne!(next.inner.key.generation, execution.inner.key.generation);
        error(
            registry.counters.executions.lease(&execution),
            Kind::StaleResource,
        );
    }
    #[test]
    fn reclaim_requires_actual_unleased_matching_generation_counter_authority() {
        let (_, mut session, mut registry) = setup(1, 1);
        let statement = live_statement(&mut registry, &mut session);
        let execution = reserve_execution(&mut registry, &mut session, &statement).unwrap();
        control(&mut registry, &mut session, |r, op| {
            r.invalidate_execution(&execution, op)
        })
        .unwrap();
        let key = execution.inner.key;
        // A forgotten lease cannot convert a missing counter into proof that its work is settled.
        let actual = registry.counters.executions.slots[key.slot]
            .value
            .take()
            .unwrap();
        error(
            reclaim_execution(&mut registry, &mut session, &execution),
            Kind::Busy,
        );
        assert!(registry.resources.executions.get(key).is_ok());
        registry.counters.executions.slots[key.slot].value = Some(actual);
        registry.counters.executions.slots[key.slot].generation += 1;
        error(
            reclaim_execution(&mut registry, &mut session, &execution),
            Kind::StaleResource,
        );
        registry.counters.executions.slots[key.slot].generation = key.generation;
        // The control counter is leased here while the distinct execution counter is reclaimed.
        reclaim_execution(&mut registry, &mut session, &execution).unwrap();
        assert_eq!(
            registry.counters.executions.slots[key.slot].generation,
            key.generation + 1
        );
        assert!(registry.counters.executions.slots[key.slot].value.is_none());
    }
    #[test]
    fn mismatched_counter_return_poison_never_inserts_into_a_reused_slot() {
        let (_, mut session, mut registry) = setup(1, 1);
        let statement = live_statement(&mut registry, &mut session);
        let execution = reserve_execution(&mut registry, &mut session, &statement).unwrap();
        {
            let mut lease = registry.counters.executions.lease(&execution).unwrap();
            if let Destination::Execution {
                counters,
                key: Some(key),
            } = &mut lease.destination.target
            {
                // Only the test can corrupt an exclusively borrowed destination behind the guard.
                counters.slots[key.slot].generation += 1;
            }
        }
        assert!(registry.resources.identity.unusable.load(Ordering::Relaxed));
        assert!(registry.counters.executions.slots[0].value.is_none());
        error(registry.counters.control.lease(), Kind::Closed);
        error(registry.resources.statement(&statement), Kind::Closed);
    }
    #[test]
    fn one_scope_covers_reserve_encode_frames_reply_and_metadata_application() {
        use crate::database::request::{StatementRequest, StatementTarget};
        let mut settings = DatabaseLimits::default().settings();
        for resource in [
            Resource::Statements,
            Resource::Results,
            Resource::ExecutionResults,
            Resource::OperationFrames,
        ] {
            settings.set(resource, 1);
        }
        let (ledger, mut session, mut registry) =
            setup_limits(DatabaseLimits::new(settings).unwrap());
        let statement = live_statement(&mut registry, &mut session);
        let mut lease = registry.counters.executions.fresh().unwrap();
        let token;
        let result;
        let final_work;
        {
            let mut operation = lease.operation(&mut session).unwrap();
            token = registry
                .resources
                .reserve_execution(&statement, &mut operation)
                .unwrap();
            let (handle, _, kind) = registry.resources.statement(&statement).unwrap();
            let encoded = StatementRequest::execute(
                StatementTarget {
                    instance: 1,
                    handle,
                },
                kind,
                false,
            )
            .encode_owned(&ledger, operation.work())
            .unwrap();
            assert!(!encoded.expose().is_empty());
            registry
                .resources
                .execution_attempted(&token, &mut operation)
                .unwrap();
            operation.work().frame(54).unwrap();
            let columns = metadata(&ledger, operation.work(), false);
            registry
                .resources
                .execution_created(&token, Some(1), &mut operation)
                .unwrap();
            result = registry
                .resources
                .reserve_result(&token, &mut operation)
                .unwrap();
            registry
                .resources
                .result_attempted(&result, &mut operation)
                .unwrap();
            registry
                .resources
                .result_created(&result, &mut operation)
                .unwrap();
            registry
                .resources
                .set_columns(&result, columns, 0, &mut operation)
                .unwrap();
            assert!(
                registry
                    .resources
                    .columns(&result)
                    .unwrap()
                    .unwrap()
                    .is_empty()
            );
            final_work = operation.work().execution_used();
            assert_eq!(operation.work().used().1, 1);
            error(operation.work().frame(54), Kind::Limit);
            assert_eq!(operation.work().used().1, 1);
        }
        drop(lease);
        assert_eq!(used(&registry, &token), final_work);
        assert_eq!(final_work.2, 1);
    }
    #[test]
    fn individually_admissible_stages_share_one_operation_limit() {
        let mut settings = DatabaseLimits::default().settings();
        settings.set(Resource::Statements, 1);
        settings.set(Resource::Results, 1);
        settings.set(Resource::ExecutionResults, 1);
        settings.set(Resource::OperationWork, 8192);
        let (ledger, mut session, mut registry) =
            setup_limits(DatabaseLimits::new(settings).unwrap());
        let statement = live_statement(&mut registry, &mut session);
        // A frame and metadata application are each admissible in a fresh complete operation.
        control(&mut registry, &mut session, |_, op| op.work().frame(8000)).unwrap();
        control(&mut registry, &mut session, |r, op| {
            let markers = metadata(&ledger, op.work(), true);
            r.set_markers(&statement, markers, 0, op)
        })
        .unwrap();
        control(&mut registry, &mut session, |r, op| {
            let markers = metadata(&ledger, op.work(), true);
            let remaining = op.work().limits().get(Resource::OperationWork) - op.work().used().0;
            // This synthetic physical frame fills the remaining budget; admission must share it.
            op.work().frame(usize::try_from(remaining - 1).unwrap())?;
            assert_eq!(op.work().used().0, 8192);
            error(r.set_markers(&statement, markers, 0, op), Kind::Limit);
            assert_eq!(op.work().used().0, 8192);
            Ok(())
        })
        .unwrap();
    }
    #[test]
    fn bounded_scans_charge_before_visit_on_limit_busy_and_success() {
        let (_, mut session, mut registry) = setup(2, 1);
        let first_statement = live_statement(&mut registry, &mut session);
        let second_statement = live_statement(&mut registry, &mut session);
        let before = session.used();
        assert_eq!(
            control(&mut registry, &mut session, |r, op| r.free_id(op.work())).unwrap(),
            3
        );
        // Entry + three candidates + owner comparisons (1, 2, 2).
        assert_eq!(session.used() - before, 9);
        let before = session.used();
        error(reserve_statement(&mut registry, &mut session), Kind::Limit);
        assert_eq!(session.used() - before, 4); // operation entry, resource admission, two visits
        let first = live_execution(&mut registry, &mut session, &first_statement, Some(1));
        let second = live_execution(&mut registry, &mut session, &second_statement, Some(1));
        let before = session.used();
        error(
            reserve_execution(&mut registry, &mut session, &first_statement),
            Kind::Busy,
        );
        assert_eq!(session.used() - before, 3); // operation entry, resource admission, matching parent
        let before = used(&registry, &first).0;
        let result = reserve_result(&mut registry, &mut session, &first).unwrap();
        assert_eq!(
            used(&registry, &first).0 - before,
            4 + size_of::<Token>() as u64
        );
        let before = used(&registry, &second).0;
        error(
            reserve_result(&mut registry, &mut session, &second),
            Kind::Limit,
        );
        assert_eq!(used(&registry, &second).0 - before, 4); // entry, admission, parent visit, full slot
        drop(result);
        error(
            reserve_result(&mut registry, &mut session, &second),
            Kind::Limit,
        );
    }
    #[test]
    fn repeated_limit_and_busy_refusals_spend_monotonic_session_work_until_capped() {
        fn limits() -> DatabaseLimits {
            let mut settings = DatabaseLimits::default().settings();
            for (resource, amount) in [
                (Resource::Statements, 1),
                (Resource::Results, 1),
                (Resource::ExecutionResults, 1),
                (Resource::OperationWork, 8192),
                (Resource::ExecutionWork, 16384),
                (Resource::SessionWork, 16384),
            ] {
                settings.set(resource, amount);
            }
            DatabaseLimits::new(settings).unwrap()
        }
        let (_, mut session, mut registry) = setup_limits(limits());
        let statement = live_statement(&mut registry, &mut session);
        let execution = live_execution(&mut registry, &mut session, &statement, Some(0));
        for _ in 0..3 {
            let before = session.used();
            error(reserve_statement(&mut registry, &mut session), Kind::Limit);
            assert!(session.used() > before);
            let before = session.used();
            error(
                reserve_execution(&mut registry, &mut session, &statement),
                Kind::Busy,
            );
            assert!(session.used() > before);
        }
        let mut capped = false;
        for _ in 0..16384 {
            match reserve_execution(&mut registry, &mut session, &statement) {
                Err(error) if error.kind() == Kind::Busy => {}
                Err(error) if error.kind() == Kind::Limit => {
                    capped = true;
                    break;
                }
                _ => panic!("occupied execution cannot admit another owner"),
            }
        }
        assert!(capped);
        assert_eq!(session.used(), 16384);
        assert_eq!(
            registry
                .resources
                .executions
                .get(execution.inner.key)
                .unwrap()
                .parent
                .generation,
            statement.inner.key.generation
        );
    }
    #[test]
    fn previsit_charge_prevents_scans_when_the_operation_is_already_full() {
        let (_, mut session, mut registry) = setup(1, 1);
        control(&mut registry, &mut session, |r, op| {
            let remaining = op.work().limits().get(Resource::OperationWork) - op.work().used().0;
            op.work().charge(remaining)?;
            // An early vacant slot must not be observed before its charged visit.
            error(r.statements.vacant(op.work()), Kind::Limit);
            let mut visited = false;
            error(
                unused_id(op.work(), |_, _| {
                    visited = true;
                    Ok(false)
                }),
                Kind::Limit,
            );
            assert!(!visited);
            Ok(())
        })
        .unwrap();
    }
    #[test]
    fn metadata_owners_keep_their_ledger_role_and_parent_affinity() {
        let (ledger, mut session, mut registry) = setup(1, 1);
        let statement = live_statement(&mut registry, &mut session);
        control(&mut registry, &mut session, |r, op| {
            let markers = metadata(&ledger, op.work(), true);
            r.set_markers(&statement, markers, 0, op)
        })
        .unwrap();
        assert!(
            registry
                .resources
                .markers(&statement)
                .unwrap()
                .unwrap()
                .is_empty()
        );
        let foreign = RetainedLedger::new(&DatabaseLimits::default());
        control(&mut registry, &mut session, |r, op| {
            let markers = metadata(&foreign, op.work(), true);
            error(r.set_markers(&statement, markers, 0, op), Kind::WrongOwner);
            Ok(())
        })
        .unwrap();
        assert_eq!(foreign.used().unwrap(), (LEDGER_BYTES, 0));
        let execution = live_execution(&mut registry, &mut session, &statement, Some(1));
        let result = reserve_result(&mut registry, &mut session, &execution).unwrap();
        with_execution(&mut registry, &mut session, &execution, |r, op| {
            let wrong_role = metadata(&ledger, op.work(), true);
            error(
                r.set_columns(&result, wrong_role, 0, op),
                Kind::InvalidInput,
            );
            let columns = metadata(&ledger, op.work(), false);
            r.set_columns(&result, columns, 0, op)
        })
        .unwrap();
        assert!(
            registry
                .resources
                .columns(&result)
                .unwrap()
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            registry
                .resources
                .columns(&result)
                .unwrap()
                .unwrap()
                .token(),
            7
        );
        control(&mut registry, &mut session, |r, op| {
            r.invalidate_statement(&statement, op)
        })
        .unwrap();
        error(registry.resources.markers(&statement), Kind::StaleResource);
        error(registry.resources.columns(&result), Kind::StaleResource);
        drop(registry);
        drop((statement, execution, result));
        assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
    }
    #[test]
    fn initialization_failure_releases_retention_and_keeps_admitted_work() {
        let limits = DatabaseLimits::default();
        let ledger = RetainedLedger::new(&limits);
        let blocker = ledger
            .lease(
                usize::try_from(limits.get(Resource::RetainedBytes)).unwrap() - 256,
                1,
            )
            .unwrap();
        let retained = ledger.used().unwrap();
        let mut session = WorkBudget::new(limits);
        error(Registry::new(ledger.clone(), &mut session), Kind::Limit);
        assert_eq!(ledger.used().unwrap(), retained);
        assert!(session.used() > 0);
        drop(blocker);
        assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
    }
    #[test]
    fn registry_policy_derives_from_work_and_rejects_a_different_ledger_cap() {
        let mut settings = DatabaseLimits::default().settings();
        settings.set(Resource::RetainedBytes, 32 << 20);
        let ledger = RetainedLedger::new(&DatabaseLimits::new(settings).unwrap());
        let mut session = WorkBudget::new(DatabaseLimits::default());
        error(
            Registry::new(ledger.clone(), &mut session),
            Kind::WrongOwner,
        );
        assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
        assert_eq!(session.used(), 1);
    }
    #[test]
    fn token_debug_is_fixed_and_contains_neither_identity_nor_slot() {
        let (_, mut session, mut registry) = setup(1, 1);
        let statement = live_statement(&mut registry, &mut session);
        let execution = live_execution(&mut registry, &mut session, &statement, Some(1));
        let result = reserve_result(&mut registry, &mut session, &execution).unwrap();
        assert_eq!(format!("{statement:?}"), "StatementToken { redacted }");
        assert_eq!(format!("{execution:?}"), "ExecutionToken { redacted }");
        assert_eq!(format!("{result:?}"), "ResultToken { redacted }");
    }
    #[test]
    #[allow(
        clippy::forget_non_drop,
        reason = "prove that resident counters are updated before the short borrow is forgotten"
    )]
    fn counter_lease_reborrow_forget_and_return_preserve_actual_accumulation() {
        let (_, mut session, mut registry) = setup(1, 1);
        let before = registry.counters.control.value.as_ref().unwrap().used().0;
        {
            let mut lease = registry.counters.control.lease().unwrap();
            let mut operation = lease.operation(&mut session).unwrap();
            operation.work().charge(9).unwrap();
            operation.work().frame(4).unwrap();
            assert_eq!(operation.work().used(), (15, 1));
            std::mem::forget(operation);
            let mut operation = lease.operation(&mut session).unwrap();
            assert_eq!(operation.work().used(), (15, 1));
            operation.work().charge(7).unwrap();
        }
        assert_eq!(
            registry.counters.control.value.as_ref().unwrap().used().0,
            before + 22
        );
        let mut lease = registry.counters.control.lease().unwrap();
        let mut operation = lease.operation(&mut session).unwrap();
        assert_eq!(operation.work().used(), (1, 0));
    }
    #[test]
    #[allow(
        clippy::forget_non_drop,
        reason = "prove that resident counters are updated before the short borrow is forgotten"
    )]
    fn pending_drop_reclaims_matching_slots_at_prechecked_generation_without_refunding_work() {
        let (ledger, mut session, mut registry) = setup(2, 2);
        let statement = live_statement(&mut registry, &mut session);
        let retained = ledger.used().unwrap();
        let before = session.used();
        let (mut guard, payload) = registry
            .reserve_pending_execution(&mut session, &statement, |_, _| Ok([7u8; 4]))
            .unwrap();
        assert_eq!(payload, [7; 4]);
        let key = guard.token.as_ref().unwrap().inner.key;
        let mut wrong_session = WorkBudget::new(DatabaseLimits::default());
        error(guard.operation(&mut wrong_session), Kind::WrongOwner);
        assert_eq!(wrong_session.used(), 0);
        let expected = 1
            + 1
            + 1
            + 2
            + 1
            + RESERVATION_CLEANUP_WORK
            + (size_of::<ReservedExecutionGuard<'_>>() + size_of::<Token>()) as u64;
        {
            let mut operation = guard.operation(&mut session).unwrap();
            assert_eq!(operation.work().used(), (expected, 0));
            operation.work().frame(5).unwrap();
            std::mem::forget(operation);
        }
        {
            let mut operation = guard.operation(&mut session).unwrap();
            assert_eq!(operation.work().used(), (expected + 6, 1));
        }
        assert_eq!(ledger.used().unwrap().1, retained.1 + 3);
        assert_eq!(guard.abandon(), ReservationDisposition::Ready);
        assert_eq!(ledger.used().unwrap(), retained);
        assert_eq!(session.used(), before + expected + 6);
        error(registry.resources.executions.get(key), Kind::StaleResource);
        assert_eq!(
            registry.counters.executions.slots[key.slot].generation,
            key.generation + 1
        );
        assert!(registry.counters.executions.slots[key.slot].value.is_none());
        let (guard, ()) = registry
            .reserve_pending_execution(&mut session, &statement, |_, _| Ok(()))
            .unwrap();
        let next = guard.token.as_ref().unwrap().inner.key;
        assert_eq!(next.slot, key.slot);
        assert_eq!(next.generation, key.generation + 1);
        drop(guard);
        assert_eq!(ledger.used().unwrap(), retained);
        assert_eq!(
            registry.resources.executions.values[next.slot].generation,
            next.generation + 1
        );
    }
    #[test]
    fn active_abandon_retains_resource_and_actual_counter_and_permanently_blocks_reclaim() {
        for acknowledged in [None, Some(false), Some(true)] {
            let (_, mut session, mut registry) = setup(1, 1);
            let statement = live_statement(&mut registry, &mut session);
            let (mut guard, ()) = registry
                .reserve_pending_execution(&mut session, &statement, |_, _| Ok(()))
                .unwrap();
            let key = guard.token.as_ref().unwrap().inner.key;
            guard.mark_wire_attempt().unwrap();
            error(guard.mark_wire_attempt(), Kind::Busy);
            if let Some(created) = acknowledged {
                let ReservedExecutionGuard {
                    resources,
                    lease,
                    token,
                    ..
                } = &mut guard;
                let mut operation = lease.as_mut().unwrap().operation(&mut session).unwrap();
                resources
                    .execution_attempted(token.as_ref().unwrap(), &mut operation)
                    .unwrap();
                if created {
                    resources
                        .execution_created(token.as_ref().unwrap(), Some(0), &mut operation)
                        .unwrap();
                }
            }
            {
                let mut operation = guard.operation(&mut session).unwrap();
                operation.work().charge(19).unwrap();
            }
            let used = {
                let operation = guard.operation(&mut session).unwrap();
                operation.work.execution_used()
            };
            assert_eq!(guard.abandon(), ReservationDisposition::ClosedRequired);
            let state = registry.resources.executions.get(key).unwrap().state;
            assert!(
                state
                    == match acknowledged {
                        None => RemoteState::Reserved,
                        Some(false) => RemoteState::Unknown,
                        Some(true) => RemoteState::Live,
                    }
            );
            assert_eq!(
                registry.counters.executions.slots[key.slot].generation,
                key.generation
            );
            assert_eq!(
                registry.counters.executions.slots[key.slot]
                    .value
                    .as_ref()
                    .unwrap()
                    .used(),
                used
            );
            error(registry.counters.control.lease(), Kind::Closed);
            error(
                registry.reserve_pending_execution(&mut session, &statement, |_, _| Ok(())),
                Kind::Closed,
            );
        }
    }
    #[test]
    fn active_plain_drop_and_unwind_preserve_resources_counter_work_and_poison() {
        use crate::database::limits::ENTRY_BYTES;
        for unwind in [false, true] {
            for acknowledged in [None, Some(false), Some(true)] {
                let (ledger, mut session, mut registry) = setup(1, 1);
                let statement = live_statement(&mut registry, &mut session);
                let retained = ledger.used().unwrap();
                let (mut guard, ()) = registry
                    .reserve_pending_execution(&mut session, &statement, |_, _| Ok(()))
                    .unwrap();
                let key = guard.token.as_ref().unwrap().inner.key;
                guard.mark_wire_attempt().unwrap();
                if let Some(created) = acknowledged {
                    let ReservedExecutionGuard {
                        resources,
                        lease,
                        token,
                        ..
                    } = &mut guard;
                    let mut operation = lease.as_mut().unwrap().operation(&mut session).unwrap();
                    resources
                        .execution_attempted(token.as_ref().unwrap(), &mut operation)
                        .unwrap();
                    if created {
                        resources
                            .execution_created(token.as_ref().unwrap(), Some(0), &mut operation)
                            .unwrap();
                    }
                }
                let used = {
                    let mut operation = guard.operation(&mut session).unwrap();
                    operation.work().charge(19).unwrap();
                    operation.work.execution_used()
                };
                let spent = session.used();
                let state = match acknowledged {
                    None => RemoteState::Reserved,
                    Some(false) => RemoteState::Unknown,
                    Some(true) => RemoteState::Live,
                };
                if unwind {
                    let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
                        let _guard = guard;
                        panic!("synthetic Active reservation unwind");
                    }));
                    assert!(panic.is_err());
                } else {
                    drop(guard);
                }
                assert_eq!(session.used(), spent);
                let entry = registry.resources.executions.get(key).unwrap();
                assert!(entry.valid && entry.state == state);
                assert_eq!(
                    registry.resources.executions.values[key.slot].generation,
                    key.generation
                );
                let counter = &registry.counters.executions.slots[key.slot];
                assert_eq!(counter.generation, key.generation);
                assert_eq!(counter.value.as_ref().unwrap().used(), used);
                assert_eq!(
                    ledger.used().unwrap(),
                    (retained.0 + ENTRY_BYTES, retained.1 + 1)
                );
                // Control is the sole ordinary reclaim authority; poison denies that lease too.
                error(registry.counters.control.lease(), Kind::Closed);
                error(
                    registry.reserve_pending_execution(&mut session, &statement, |_, _| Ok(())),
                    Kind::Closed,
                );
            }
        }
    }

    #[test]
    fn pending_retention_admission_at_each_owner_boundary_never_binds_either_slot() {
        use crate::database::limits::ENTRY_BYTES;
        for boundary in 0..3 {
            let (ledger, mut session, mut registry) = setup(1, 1);
            let statement = live_statement(&mut registry, &mut session);
            let retained = ledger.used().unwrap();
            let guard_fee = (size_of::<ReservedExecutionGuard<'_>>() as u64) + ENTRY_BYTES;
            let token_fee = (size_of::<Token>() as u64) + ENTRY_BYTES;
            let allowance = match boundary {
                0 => guard_fee - 1,
                1 => guard_fee + token_fee - 1,
                _ => guard_fee + token_fee + ENTRY_BYTES - 1,
            };
            let filler = ledger
                .lease(
                    usize::try_from(ledger.capacity_limit() - retained.0 - allowance - ENTRY_BYTES)
                        .unwrap(),
                    1,
                )
                .unwrap();
            let filled = ledger.used().unwrap();
            let before = session.used();
            error(
                registry.reserve_pending_execution(&mut session, &statement, |_, _| Ok(())),
                Kind::Limit,
            );
            assert_eq!(ledger.used().unwrap(), filled);
            assert!(session.used() > before);
            assert!(
                registry
                    .resources
                    .executions
                    .values
                    .iter()
                    .all(|slot| slot.value.is_none())
            );
            assert!(
                registry
                    .counters
                    .executions
                    .slots
                    .iter()
                    .all(|slot| slot.value.is_none())
            );
            assert_eq!(registry.resources.executions.values[0].generation, 1);
            assert_eq!(registry.counters.executions.slots[0].generation, 1);
            drop(filler);
            assert_eq!(ledger.used().unwrap(), retained);
            let (guard, ()) = registry
                .reserve_pending_execution(&mut session, &statement, |_, _| Ok(()))
                .unwrap();
            assert_eq!(
                ledger.used().unwrap(),
                (
                    retained.0 + guard_fee + token_fee + ENTRY_BYTES,
                    retained.1 + 3
                )
            );
            assert_eq!(guard.abandon(), ReservationDisposition::Ready);
            assert_eq!(ledger.used().unwrap(), retained);
        }
    }

    #[test]
    fn unexpected_unknown_pending_entry_is_never_reclaimed_by_drop() {
        let (_, mut session, mut registry) = setup(1, 1);
        let statement = live_statement(&mut registry, &mut session);
        let (guard, ()) = registry
            .reserve_pending_execution(&mut session, &statement, |_, _| Ok(()))
            .unwrap();
        let key = guard.token.as_ref().unwrap().inner.key;
        guard.resources.executions.get_mut(key).unwrap().state = RemoteState::Unknown;
        assert_eq!(guard.abandon(), ReservationDisposition::ClosedRequired);
        assert!(registry.resources.executions.get(key).unwrap().state == RemoteState::Unknown);
        assert!(registry.counters.executions.slots[key.slot].value.is_some());
        error(registry.counters.control.lease(), Kind::Closed);
    }
    #[test]
    fn pending_reservation_uses_its_selected_vacant_slot_and_checks_generation_before_bind() {
        let (_, mut session, mut registry) = setup(2, 2);
        let first = live_statement(&mut registry, &mut session);
        let second = live_statement(&mut registry, &mut session);
        let prior = live_execution(&mut registry, &mut session, &first, Some(0));
        let prior_used = used(&registry, &prior);
        let (guard, ()) = registry
            .reserve_pending_execution(&mut session, &second, |_, _| Ok(()))
            .unwrap();
        let key = guard.token.as_ref().unwrap().inner.key;
        assert_eq!(key.slot, 1);
        assert_eq!(guard.abandon(), ReservationDisposition::Ready);
        assert_eq!(used(&registry, &prior), prior_used);
        let (_, mut session, mut registry) = setup(1, 1);
        let statement = live_statement(&mut registry, &mut session);
        registry.resources.executions.values[0].generation = u64::MAX;
        registry.counters.executions.slots[0].generation = u64::MAX;
        error(
            registry.reserve_pending_execution(&mut session, &statement, |_, _| Ok(())),
            Kind::Overflow,
        );
        assert!(registry.resources.executions.values[0].value.is_none());
        assert!(registry.counters.executions.slots[0].value.is_none());
        error(registry.counters.control.lease(), Kind::Closed);
        error(
            registry.reserve_pending_execution(&mut session, &statement, |_, _| Ok(())),
            Kind::Closed,
        );
    }
    #[test]
    fn preflight_and_cleanup_budget_failure_never_publish_half_bound_execution() {
        let (ledger, mut session, mut registry) = setup(2, 2);
        let statement = live_statement(&mut registry, &mut session);
        let retained = ledger.used().unwrap();
        let before = session.used();
        error(
            registry.reserve_pending_execution(&mut session, &statement, |_, operation| {
                operation.work().charge(37)?;
                Err::<(), _>(Kind::InvalidValue.into())
            }),
            Kind::InvalidValue,
        );
        assert_eq!(session.used(), before + 39);
        assert_eq!(ledger.used().unwrap(), retained);
        error(
            registry.reserve_pending_execution(&mut session, &statement, |resources, operation| {
                let work = operation.work();
                let remaining = work.limits().get(Resource::OperationWork) - work.used().0;
                let visits = resources.executions.values.len() as u64 + 2;
                work.charge(remaining - visits - (RESERVATION_CLEANUP_WORK - 1))?;
                Ok(())
            }),
            Kind::Limit,
        );
        assert!(
            registry
                .resources
                .executions
                .values
                .iter()
                .all(|slot| slot.value.is_none())
        );
        assert!(
            registry
                .counters
                .executions
                .slots
                .iter()
                .all(|slot| slot.value.is_none())
        );
        assert_eq!(ledger.used().unwrap(), retained);
    }
    #[test]
    fn wrong_registry_session_and_counter_generation_never_gain_guard_authority() {
        let (_, mut session, mut registry) = setup(1, 1);
        let (_, mut other_session, mut other) = setup(1, 1);
        let foreign = live_statement(&mut other, &mut other_session);
        error(
            registry.reserve_pending_execution(&mut session, &foreign, |_, _| Ok(())),
            Kind::WrongOwner,
        );
        let statement = live_statement(&mut registry, &mut session);
        let before = session.used();
        let wrong_before = other_session.used();
        error(
            registry.reserve_pending_execution(&mut other_session, &statement, |_, _| Ok(())),
            Kind::WrongOwner,
        );
        assert_eq!(session.used(), before);
        assert_eq!(other_session.used(), wrong_before);
        registry.counters.executions.slots[0].generation += 1;
        error(
            registry.reserve_pending_execution(&mut session, &statement, |_, _| Ok(())),
            Kind::Closed,
        );
        error(registry.counters.control.lease(), Kind::Closed);
        assert!(registry.resources.executions.values[0].value.is_none());
        assert!(registry.counters.executions.slots[0].value.is_none());
    }
    #[test]
    fn cursor_success_is_sealed_to_its_role_and_complete_reply_admission() {
        let (ledger, mut session, mut registry) = setup(1, 1);
        let statement = live_statement(&mut registry, &mut session);
        let execution = live_execution(&mut registry, &mut session, &statement, Some(1));
        let result = open_result(&mut registry, &mut session, &execution);
        let (mut guard, ()) = registry
            .pending_fetch(&mut session, &result, |_, _| Ok(()))
            .unwrap();
        error(guard.settle_fetch(), Kind::InvalidInput);
        guard.mark_wire_attempt().unwrap();
        error(guard.settle_fetch(), Kind::InvalidInput);
        drop(guard);
        error(registry.counters.control.lease(), Kind::Closed);
        drop(ledger);
        let (ledger, mut session, mut registry) = setup(1, 1);
        let statement = live_statement(&mut registry, &mut session);
        let execution = live_execution(&mut registry, &mut session, &statement, Some(1));
        let (mut guard, ()) = registry
            .pending_next(&mut session, &execution, |_, _| Ok(()))
            .unwrap();
        guard.mark_wire_attempt().unwrap();
        error(guard.settle_fetch(), Kind::InvalidInput);
        error(
            guard.fetched(&mut session, super::super::fetch::FetchState::End),
            Kind::InvalidInput,
        );
        let metadata = {
            let mut operation = guard.operation(&mut session).unwrap();
            metadata(&ledger, operation.work(), false)
        };
        error(guard.publish_next(metadata, 0), Kind::InvalidInput);
        drop(guard);
        error(registry.counters.control.lease(), Kind::Closed);
    }
    #[test]
    fn exhausted_cursor_generation_failure_poison_preserves_unmodified_resource_and_actual_counter()
    {
        let (_, mut session, mut registry) = setup(1, 1);
        let statement = live_statement(&mut registry, &mut session);
        let mut execution = live_execution(&mut registry, &mut session, &statement, Some(0));
        let slot = execution.inner.key.slot;
        execution.inner.key.generation = u64::MAX;
        registry.resources.executions.values[slot].generation = u64::MAX;
        registry.counters.executions.slots[slot].generation = u64::MAX;
        let (guard, ()) = registry
            .pending_next(&mut session, &execution, |resources, operation| {
                assert!(resources.next_target(&execution, operation)?.is_none());
                Ok(())
            })
            .unwrap();
        error(guard.finish_exhausted(&mut session), Kind::Overflow);
        assert!(
            registry.resources.executions.values[slot]
                .value
                .as_ref()
                .unwrap()
                .state
                == RemoteState::Live
        );
        assert!(registry.counters.executions.slots[slot].value.is_some());
        error(registry.counters.control.lease(), Kind::Closed);
    }
    #[test]
    fn cleanup_unknown_ownership_is_terminal_before_a_delete_can_be_encoded() {
        for owner in 0..5 {
            let (_, mut session, mut registry) = setup(1, 1);
            let statement = live_statement(&mut registry, &mut session);
            let execution = live_execution(&mut registry, &mut session, &statement, Some(1));
            let result = open_result(&mut registry, &mut session, &execution);
            match owner {
                0 => {
                    registry.resources.statements.values[statement.inner.key.slot]
                        .value
                        .as_mut()
                        .unwrap()
                        .rpb_state = RemoteState::Unknown
                }
                1 => {
                    registry.resources.statements.values[statement.inner.key.slot]
                        .value
                        .as_mut()
                        .unwrap()
                        .descriptor_state = RemoteState::Unknown
                }
                2 => {
                    registry.resources.statements.values[statement.inner.key.slot]
                        .value
                        .as_mut()
                        .unwrap()
                        .stored_state = RemoteState::Unknown
                }
                3 => {
                    registry.resources.executions.values[execution.inner.key.slot]
                        .value
                        .as_mut()
                        .unwrap()
                        .state = RemoteState::Unknown
                }
                _ => {
                    registry.resources.results.values[result.inner.key.slot]
                        .value
                        .as_mut()
                        .unwrap()
                        .state = RemoteState::Unknown
                }
            }
            error(
                registry.cleanup(
                    &mut session,
                    CleanupSelection::All,
                    &super::super::open_tests::options(),
                    true,
                    0,
                ),
                Kind::Closed,
            );
            error(registry.counters.control.lease(), Kind::Closed);
            assert!(
                registry.resources.statements.values[statement.inner.key.slot]
                    .value
                    .is_some()
            );
            assert!(
                registry.resources.results.values[result.inner.key.slot]
                    .value
                    .is_some()
            );
        }
    }
    #[test]
    fn cleanup_generation_and_step_admission_precede_mutation_and_do_not_release_ids_on_abandonment()
     {
        let (_, mut session, mut registry) = setup(1, 1);
        let statement = live_statement(&mut registry, &mut session);
        let mut guard = registry
            .cleanup(
                &mut session,
                CleanupSelection::Statement(&statement),
                &super::super::open_tests::options(),
                true,
                0,
            )
            .unwrap();
        error(guard.attempt(1), Kind::InvalidInput);
        error(guard.record_known_gone(0), Kind::InvalidInput);
        error(guard.finish_step(0), Kind::InvalidInput);
        error(guard.commit(), Kind::Busy);
        guard.attempt(0).unwrap();
        error(guard.attempt(0), Kind::InvalidInput);
        error(guard.finish_step(0), Kind::InvalidInput);
        drop(guard);
        assert_eq!(
            registry.resources.statements.values[statement.inner.key.slot]
                .value
                .as_ref()
                .unwrap()
                .rpb,
            1
        );
        error(registry.counters.control.lease(), Kind::Closed);
        let (_, mut session, mut registry) = setup(1, 1);
        let mut statement = live_statement(&mut registry, &mut session);
        let slot = statement.inner.key.slot;
        statement.inner.key.generation = u64::MAX;
        registry.resources.statements.values[slot].generation = u64::MAX;
        error(
            registry.cleanup(
                &mut session,
                CleanupSelection::Statement(&statement),
                &super::super::open_tests::options(),
                true,
                0,
            ),
            Kind::Overflow,
        );
        let entry = registry.resources.statements.values[slot]
            .value
            .as_ref()
            .unwrap();
        assert!(entry.valid);
        assert!(entry.rpb_state == RemoteState::Live);
        assert!(entry.descriptor_state == RemoteState::Live);
        error(registry.counters.control.lease(), Kind::Closed);
    }
}
