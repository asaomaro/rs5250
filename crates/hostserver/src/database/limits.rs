//! Retention and monotonic work are independent: dropping a returned owner only releases retention.
//! native-hostserver-database design resource caps and architecture C2 define this accounting model.
use super::error::{DatabaseErrorKind as Kind, Result};
use crate::secret::SecretBytes;
use std::{
    fmt,
    mem::size_of,
    sync::{Arc, Mutex, MutexGuard},
};
use zeroize::{Zeroize, Zeroizing};

/// Limits are counts or bytes as named; values are validated for the current pointer width too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Resource {
    FrameBytes,
    ExpandedBytes,
    SqlUtf8Bytes,
    SqlHostBytes,
    Columns,
    Markers,
    Statements,
    Results,
    Locators,
    ChunkBytes,
    ValueBytes,
    RowBytes,
    RetainedBytes,
    OperationWork,
    OperationFrames,
    ExecutionRows,
    ExecutionResults,
    ExecutionWork,
    SessionWork,
    LogicalCodepoints,
    MetadataFields,
    Diagnostics,
}
const COUNT: usize = 22;
const MIB: u64 = 1 << 20;
const DEFAULTS: [u64; COUNT] = [
    MIB,
    MIB,
    MIB / 4,
    MIB / 4,
    1024,
    1024,
    32,
    64,
    256,
    65536,
    MIB,
    MIB,
    16 * MIB,
    32 * MIB,
    64,
    100000,
    64,
    64 * MIB,
    256 * MIB,
    1024,
    1024,
    64,
];
const ABSOLUTE: [u64; COUNT] = [
    16 * MIB,
    16 * MIB,
    2 * MIB,
    2 * MIB,
    4096,
    4096,
    256,
    512,
    4096,
    MIB,
    16 * MIB,
    16 * MIB,
    64 * MIB,
    128 * MIB,
    64,
    1000000,
    512,
    512 * MIB,
    2048 * MIB,
    1024,
    1024,
    64,
];

/// Mutable proposal; it has no admission authority until DatabaseLimits::new validates it.
#[derive(Clone, Debug)]
pub struct LimitSettings {
    values: [u64; COUNT],
}
impl Default for LimitSettings {
    fn default() -> Self {
        Self { values: DEFAULTS }
    }
}
impl LimitSettings {
    /// Set one proposal, allowing mutually dependent changes to be validated together.
    pub fn set(&mut self, resource: Resource, value: u64) {
        self.values[resource as usize] = value;
    }
}
/// Immutable validated policy, independent of transport or Program limits.
#[derive(Clone, Debug)]
pub struct DatabaseLimits {
    values: [u64; COUNT],
}
impl Default for DatabaseLimits {
    fn default() -> Self {
        Self { values: DEFAULTS }
    }
}
impl DatabaseLimits {
    /// Validate every nonzero cap, checked native-width conversion, and required containment.
    pub fn new(settings: LimitSettings) -> Result<Self> {
        for (value, absolute) in settings.values.iter().zip(ABSOLUTE) {
            usize::try_from(*value).map_err(|_| Kind::Overflow)?;
            if *value == 0 || *value > absolute {
                return Err(Kind::InvalidInput.into());
            }
        }
        let limits = Self {
            values: settings.values,
        };
        use Resource::*;
        for (small, large) in [
            (ValueBytes, RowBytes),
            (RowBytes, ExpandedBytes),
            (ExpandedBytes, RetainedBytes),
            (FrameBytes, RetainedBytes),
            (SqlUtf8Bytes, RetainedBytes),
            (SqlHostBytes, RetainedBytes),
            (ChunkBytes, ValueBytes),
            (OperationWork, ExecutionWork),
            (ExecutionWork, SessionWork),
            (ExecutionResults, Results),
        ] {
            if limits.get(small) > limits.get(large) {
                return Err(Kind::InvalidInput.into());
            }
        }
        if limits.get(RetainedBytes) < LEDGER_BYTES + ENTRY_BYTES {
            return Err(Kind::InvalidInput.into());
        }
        Ok(limits)
    }
    /// Copy policy into a proposal for explicit increases or decreases within absolute caps.
    pub fn settings(&self) -> LimitSettings {
        LimitSettings {
            values: self.values,
        }
    }
    /// Inspect a validated count or byte cap.
    pub fn get(&self, resource: Resource) -> u64 {
        self.values[resource as usize]
    }
    /// Inspect the immutable implementation cap, not a negotiated host capability.
    pub const fn absolute(resource: Resource) -> u64 {
        ABSOLUTE[resource as usize]
    }
    /// Reject an observed size before allocation or wire consumption.
    pub fn check(&self, resource: Resource, amount: usize) -> Result<()> {
        let amount = u64::try_from(amount).map_err(|_| Kind::Overflow)?;
        if amount > self.get(resource) {
            return Err(Kind::Limit.into());
        }
        Ok(())
    }
}

/// Fixed accounting cost for the shared ledger/control block, charged once per ledger.
/// These are accounting constants, not a measurement of allocator metadata or physical RSS.
pub const LEDGER_BYTES: u64 = 128;
/// Fixed accounting cost per entry/lease, additional to payload and element capacities.
pub const ENTRY_BYTES: u64 = 64;
struct RetainedState {
    used: u64,
    entries: u64,
    failed: bool,
}
struct LedgerInner {
    cap: u64,
    state: Mutex<RetainedState>,
}
/// Clones share one ledger; a returned owner can outlive every handle used to create it.
#[derive(Clone)]
pub struct RetainedLedger {
    inner: Arc<LedgerInner>,
}
impl RetainedLedger {
    /// The client registry must use the same retention policy as its session work owner.
    #[cfg(feature = "client")]
    pub(crate) fn capacity_limit(&self) -> u64 {
        self.inner.cap
    }

    /// Sealed domain owners cannot move charged payloads into a different ledger's container.
    pub(crate) fn same_domain(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
    }
    /// Create one independently charged retention domain.
    pub fn new(limits: &DatabaseLimits) -> Self {
        Self {
            inner: Arc::new(LedgerInner {
                cap: limits.get(Resource::RetainedBytes),
                state: Mutex::new(RetainedState {
                    used: LEDGER_BYTES,
                    entries: 0,
                    failed: false,
                }),
            }),
        }
    }
    /// Inspect accounting totals, refusing poisoned or inconsistent state.
    pub fn used(&self) -> Result<(u64, u64)> {
        let state = self.lock()?;
        Ok((state.used, state.entries))
    }
    /// Reserve explicit payload/container bytes and nonzero entries before allocation.
    /// The consuming crate must move this lease into the same owner as that storage.
    /// Public users must retain the lease while their separately owned storage remains live.
    /// Prefer bytes/text/allocate_bytes when this module can enforce both lifetimes itself.
    pub fn lease(&self, bytes: usize, entries: usize) -> Result<RetentionLease> {
        if entries == 0 {
            return Err(Kind::InvalidInput.into());
        }
        let bytes = u64::try_from(bytes).map_err(|_| Kind::Overflow)?;
        let entries = u64::try_from(entries).map_err(|_| Kind::Overflow)?;
        let charged = bytes
            .checked_add(entries.checked_mul(ENTRY_BYTES).ok_or(Kind::Overflow)?)
            .ok_or(Kind::Overflow)?;
        let mut state = self.lock()?;
        let used = state.used.checked_add(charged).ok_or(Kind::Overflow)?;
        let next_entries = state.entries.checked_add(entries).ok_or(Kind::Overflow)?;
        if used > self.inner.cap {
            return Err(Kind::Limit.into());
        }
        state.used = used;
        state.entries = next_entries;
        Ok(RetentionLease {
            ledger: self.clone(),
            charged,
            entries,
        })
    }
    /// Consume caller byte storage, counting spare capacity and erasing it on rejection.
    pub fn bytes(&self, bytes: Vec<u8>) -> Result<Retained<SecretBytes>> {
        let bytes = SecretBytes::new(bytes);
        let lease = self.lease(bytes.capacity(), 1)?;
        Ok(Retained {
            value: bytes,
            lease,
        })
    }
    /// Consume UTF8 storage without copying or exposing it through Debug/Display.
    pub fn text(&self, text: String) -> Result<Retained<Zeroizing<String>>> {
        let text = Zeroizing::new(text);
        let lease = self.lease(text.capacity(), 1)?;
        Ok(Retained { value: text, lease })
    }
    /// Precharge, reserve, then admit actual capacity before returning initialized bytes.
    /// An allocator may transiently reserve more than requested; rejected storage is erased/dropped.
    pub fn allocate_bytes(&self, length: usize) -> Result<Retained<Zeroizing<Vec<u8>>>> {
        let mut lease = self.lease(length, 1)?;
        let mut value = Zeroizing::new(Vec::new());
        value
            .try_reserve_exact(length)
            .map_err(|_| Kind::Allocation)?;
        lease.admit_capacity(length, value.capacity())?;
        value.resize(length, 0);
        Ok(Retained { value, lease })
    }
    /// Reserve element backing capacity as bytes, separately from each element's own retained payload.
    /// Empty containers still consume one entry. ZST capacity consumes no backing bytes.
    pub fn allocate_container<T: Zeroize>(
        &self,
        capacity: usize,
    ) -> Result<Retained<Zeroizing<Vec<T>>>> {
        let requested = capacity.checked_mul(size_of::<T>()).ok_or(Kind::Overflow)?;
        let mut lease = self.lease(requested, 1)?;
        let mut value = Zeroizing::new(Vec::new());
        value
            .try_reserve_exact(capacity)
            .map_err(|_| Kind::Allocation)?;
        let actual = value
            .capacity()
            .checked_mul(size_of::<T>())
            .ok_or(Kind::Overflow)?;
        lease.admit_capacity(requested, actual)?;
        Ok(Retained { value, lease })
    }
    /// Lock briefly; poisoning never resets the counters or reopens admission.
    fn lock(&self) -> Result<MutexGuard<'_, RetainedState>> {
        let state = self.inner.state.lock().map_err(|_| Kind::Internal)?;
        if state.failed {
            return Err(Kind::Internal.into());
        }
        Ok(state)
    }
}
/// NonClone reservation; only Drop releases its charge.
/// ```compile_fail
/// use ts5250_hostserver::database::limits::{DatabaseLimits, RetainedLedger};
/// let ledger = RetainedLedger::new(&DatabaseLimits::default());
/// let lease = ledger.lease(1, 1).unwrap();
/// let duplicate = lease.clone();
/// ```
pub struct RetentionLease {
    ledger: RetainedLedger,
    charged: u64,
    entries: u64,
}
impl RetentionLease {
    /// Compare a consuming target with the allocation's existing charge without cloning its ledger.
    #[cfg(feature = "client")]
    pub(crate) fn same_domain(&self, ledger: &RetainedLedger) -> bool {
        self.ledger.same_domain(ledger)
    }
    /// Inspect admitted bytes including entry overhead without permitting early release.
    pub(crate) const fn charged_bytes(&self) -> u64 {
        self.charged
    }
    /// Admit extra retained storage only; the charge never decreases before Drop.
    /// Caller must already have precharged requested capacity before invoking an allocator.
    pub fn grow(&mut self, additional: usize) -> Result<()> {
        let additional = u64::try_from(additional).map_err(|_| Kind::Overflow)?;
        let charged = self.charged.checked_add(additional).ok_or(Kind::Overflow)?;
        let mut state = self.ledger.lock()?;
        let used = state.used.checked_add(additional).ok_or(Kind::Overflow)?;
        if used > self.ledger.inner.cap {
            return Err(Kind::Limit.into());
        }
        state.used = used;
        self.charged = charged;
        Ok(())
    }
    /// Reconcile the allocator's actual capacity without crediting unowned storage.
    fn admit_capacity(&mut self, requested: usize, actual: usize) -> Result<()> {
        self.grow(actual.checked_sub(requested).ok_or(Kind::Internal)?)
    }
}
impl Drop for RetentionLease {
    fn drop(&mut self) {
        if let Ok(mut state) = self.ledger.inner.state.lock() {
            match (
                state.used.checked_sub(self.charged),
                state.entries.checked_sub(self.entries),
            ) {
                (Some(used), Some(entries)) if used >= LEDGER_BYTES => {
                    state.used = used;
                    state.entries = entries;
                }
                _ => state.failed = true,
            }
        }
    }
}
/// Storage and its lease move together. Field order drops/erases storage before returning the charge.
/// Sharing this owner via Arc charges backing storage once until the last Arc is dropped.
/// No extraction, Clone, Serialize, or public capacity-changing mutable borrow is provided.
/// ```compile_fail
/// use ts5250_hostserver::database::limits::{DatabaseLimits, RetainedLedger};
/// let owner = RetainedLedger::new(&DatabaseLimits::default()).bytes(vec![1]).unwrap();
/// let copy = owner.clone();
/// ```
/// ```compile_fail
/// use ts5250_hostserver::database::limits::{DatabaseLimits, RetainedLedger};
/// let owner = RetainedLedger::new(&DatabaseLimits::default()).bytes(vec![1]).unwrap();
/// let detached_storage = owner.value;
/// ```
pub struct Retained<T> {
    value: T,
    lease: RetentionLease,
}
impl<T> Retained<T> {
    /// Explicitly borrow storage; caller copies are outside this ledger's accounting guarantee.
    pub fn expose(&self) -> &T {
        &self.value
    }
    /// Inspect charged bytes, including the per-entry accounting cost.
    pub fn charged_bytes(&self) -> u64 {
        self.lease.charged
    }
}
impl<T: Zeroize> Retained<Zeroizing<Vec<T>>> {
    /// Insert into admitted element capacity without allocating. The caller separately admits
    /// any payload owned by an element; this container only accounts for its inline element storage.
    pub fn push(&mut self, mut value: T) -> Result<()> {
        if self.value.len() == self.value.capacity() {
            value.zeroize();
            return Err(Kind::Limit.into());
        }
        self.value.push(value);
        Ok(())
    }
}
impl Retained<Zeroizing<Vec<u8>>> {
    /// Fill existing initialized bytes without permitting capacity changes or lease extraction.
    pub fn expose_mut(&mut self) -> &mut [u8] {
        self.value.as_mut_slice()
    }
}
impl<T> fmt::Debug for Retained<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Retained { redacted }")
    }
}
impl<T> fmt::Display for Retained<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Retained { redacted }")
    }
}

/// Immutable session affinity, shared by independently owned execution counters.
struct WorkIdentity {
    limits: DatabaseLimits,
}
/// Sealed identity witness for registry admission; it contains no mutable work counters.
#[cfg(feature = "client")]
#[derive(Clone)]
pub(crate) struct WorkAffinity {
    identity: Arc<WorkIdentity>,
}
#[cfg(feature = "client")]
impl WorkAffinity {
    /// Create the actual counter owner for a new execution, never a replacement for an old one.
    pub(crate) fn execution(&self) -> ExecutionWork {
        ExecutionWork::fresh(self.identity.clone())
    }
}
/// Session work only increases. Executions own counters without borrowing this owner,
/// allowing a Database to store several executions in its registry without self references.
pub struct WorkBudget {
    identity: Arc<WorkIdentity>,
    used: u64,
}
impl WorkBudget {
    /// Start a fresh accounting identity; identical policy does not imply the same session.
    pub fn new(limits: DatabaseLimits) -> Self {
        Self {
            identity: Arc::new(WorkIdentity { limits }),
            used: 0,
        }
    }
    /// Fixed identity/control accounting excludes allocator internals and is shared by all counters.
    #[cfg(feature = "client")]
    pub(crate) const fn retained_control_bytes() -> usize {
        std::mem::size_of::<WorkIdentity>() + 2 * std::mem::size_of::<usize>()
    }
    /// Inspect cumulative session work, including failed attempts already admitted.
    pub const fn used(&self) -> u64 {
        self.used
    }
    /// Create independently owned execution counters, permanently bound to this session.
    /// Dropping an execution does not credit session work; no rebinding or cloning is provided.
    pub fn execution(&self) -> ExecutionWork {
        ExecutionWork::fresh(self.identity.clone())
    }
    /// Preserve session affinity while its mutable budget is borrowed by an operation.
    #[cfg(feature = "client")]
    pub(crate) fn affinity(&self) -> WorkAffinity {
        WorkAffinity {
            identity: self.identity.clone(),
        }
    }
}
/// Execution work/rows/results survive fetch operations and registry moves.
/// Only a short operation borrow joins this execution to its matching session budget.
pub struct ExecutionWork {
    identity: Arc<WorkIdentity>,
    used: u64,
    rows: u64,
    results: u64,
}
impl ExecutionWork {
    /// All fresh execution counters use the same constructor and immutable session identity.
    fn fresh(identity: Arc<WorkIdentity>) -> Self {
        Self {
            identity,
            used: 0,
            rows: 0,
            results: 0,
        }
    }
    /// Inspect execution work, rows, and results.
    pub const fn used(&self) -> (u64, u64, u64) {
        (self.used, self.rows, self.results)
    }
    /// Count admitted rows monotonically, even if their retained owners are later dropped.
    pub fn rows(&mut self, count: u64) -> Result<()> {
        self.rows = bounded_add(
            self.rows,
            count,
            self.identity.limits.get(Resource::ExecutionRows),
        )?;
        Ok(())
    }
    /// Count result transitions without treating a dropped result as a work credit.
    pub fn results(&mut self, count: u64) -> Result<()> {
        self.results = bounded_add(
            self.results,
            count,
            self.identity.limits.get(Resource::ExecutionResults),
        )?;
        Ok(())
    }
    /// Check permanent session affinity before charging the nonzero operation cost.
    /// A wrong session cannot reset, rebind, or advance either accounting domain.
    pub fn operation<'a>(&'a mut self, session: &'a mut WorkBudget) -> Result<OperationWork<'a>> {
        if !Arc::ptr_eq(&self.identity, &session.identity) {
            return Err(Kind::WrongOwner.into());
        }
        let mut operation = OperationWork {
            execution: self,
            session,
            used: 0,
            frames: 0,
        };
        operation.charge(1)?;
        Ok(operation)
    }
}
/// A frame also consumes one work unit in addition to its declared header/frame bytes.
pub struct OperationWork<'a> {
    execution: &'a mut ExecutionWork,
    session: &'a mut WorkBudget,
    used: u64,
    frames: u64,
}
impl OperationWork<'_> {
    /// Validate a sealed registry witness without borrowing the already borrowed session again.
    #[cfg(feature = "client")]
    pub(crate) fn check_affinity(&self, affinity: &WorkAffinity) -> Result<()> {
        if !Arc::ptr_eq(&self.session.identity, &affinity.identity) {
            return Err(Kind::WrongOwner.into());
        }
        Ok(())
    }
    /// Read the actual execution counter owned by this operation, without a second scope.
    #[cfg(feature = "client")]
    pub(crate) fn execution_used(&self) -> (u64, u64, u64) {
        self.execution.used()
    }
    /// Admit a result transition to the actual execution counter in this same operation scope.
    #[cfg(feature = "client")]
    pub(crate) fn results(&mut self, count: u64) -> Result<()> {
        self.execution.results(count)
    }
    /// Wire row admission advances the same execution counter while this operation owns its borrow.
    /// Failed later conversion or dropped batches do not refund rows already admitted here.
    pub(crate) fn rows(&mut self, count: u64) -> Result<()> {
        self.execution.rows(count)
    }
    /// Borrow immutable policy for pure value admission without constructing a second work domain.
    pub fn limits(&self) -> &DatabaseLimits {
        &self.session.identity.limits
    }
    /// Inspect operation work and admitted frame count.
    pub const fn used(&self) -> (u64, u64) {
        (self.used, self.frames)
    }
    /// Atomically charge all three work scopes; count and emit passes must each call this.
    pub fn charge(&mut self, amount: u64) -> Result<()> {
        let limits = &self.session.identity.limits;
        let operation = bounded_add(self.used, amount, limits.get(Resource::OperationWork))?;
        let execution = bounded_add(
            self.execution.used,
            amount,
            limits.get(Resource::ExecutionWork),
        )?;
        let session = bounded_add(self.session.used, amount, limits.get(Resource::SessionWork))?;
        self.used = operation;
        self.execution.used = execution;
        self.session.used = session;
        Ok(())
    }
    /// Admit a physical frame before reading its body, including a nonzero per-frame cost.
    pub fn frame(&mut self, declared_bytes: usize) -> Result<()> {
        self.session
            .identity
            .limits
            .check(Resource::FrameBytes, declared_bytes)?;
        let frames = bounded_add(
            self.frames,
            1,
            self.session.identity.limits.get(Resource::OperationFrames),
        )?;
        let amount = u64::try_from(declared_bytes)
            .map_err(|_| Kind::Overflow)?
            .checked_add(1)
            .ok_or(Kind::Overflow)?;
        self.charge(amount)?;
        self.frames = frames;
        Ok(())
    }
}
/// Compute before committing so a failed hierarchical admission changes no scope.
fn bounded_add(used: u64, amount: u64, limit: u64) -> Result<u64> {
    let next = used.checked_add(amount).ok_or(Kind::Overflow)?;
    if next > limit {
        return Err(Kind::Limit.into());
    }
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn poisoned_ledger_never_reopens_after_lease_drop() {
        let ledger = RetainedLedger::new(&DatabaseLimits::default());
        let lease = ledger.lease(1, 1).unwrap();
        let inner = ledger.inner.clone();
        assert!(
            std::thread::spawn(move || {
                let _guard = inner.state.lock().unwrap();
                panic!("synthetic poison");
            })
            .join()
            .is_err()
        );
        drop(lease);
        assert_eq!(ledger.used().unwrap_err().kind(), Kind::Internal);
        assert!(matches!(ledger.lease(1, 1), Err(e) if e.kind() == Kind::Internal));
    }
    #[test]
    fn actual_capacity_reconciliation_is_atomic_and_cannot_shrink_a_lease() {
        let ledger = RetainedLedger::new(&DatabaseLimits::default());
        let mut lease = ledger.lease(3, 1).unwrap();
        let before = ledger.used().unwrap();
        lease.admit_capacity(3, 11).unwrap();
        assert_eq!(ledger.used().unwrap(), (before.0 + 8, before.1));
        assert_eq!(
            lease.admit_capacity(11, 3).unwrap_err().kind(),
            Kind::Internal
        );
        let admitted = ledger.used().unwrap();
        assert_eq!(
            lease.admit_capacity(11, 16 << 20).unwrap_err().kind(),
            Kind::Limit
        );
        assert_eq!(ledger.used().unwrap(), admitted);
        drop(lease);
        assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
    }
    #[test]
    fn inconsistent_drop_marks_the_shared_domain_failed_without_panicking() {
        let ledger = RetainedLedger::new(&DatabaseLimits::default());
        let lease = ledger.lease(1, 1).unwrap();
        ledger.inner.state.lock().unwrap().entries = 0;
        drop(lease);
        assert_eq!(ledger.used().unwrap_err().kind(), Kind::Internal);
        assert!(matches!(ledger.lease(1, 1), Err(e) if e.kind() == Kind::Internal));
    }
}
