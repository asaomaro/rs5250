//! Policy/ownership oracles use synthetic capacities and counters, with no transport or external runtime.
use std::sync::Arc;
use ts5250_hostserver::{
    database::{
        error::{DatabaseError, DatabaseErrorKind as Kind},
        limits::{
            DatabaseLimits, ENTRY_BYTES, LEDGER_BYTES, LimitSettings, Resource, RetainedLedger,
            WorkBudget,
        },
    },
    numeric::NumericError,
};
const ALL: [Resource; 22] = [
    Resource::FrameBytes,
    Resource::ExpandedBytes,
    Resource::SqlUtf8Bytes,
    Resource::SqlHostBytes,
    Resource::Columns,
    Resource::Markers,
    Resource::Statements,
    Resource::Results,
    Resource::Locators,
    Resource::ChunkBytes,
    Resource::ValueBytes,
    Resource::RowBytes,
    Resource::RetainedBytes,
    Resource::OperationWork,
    Resource::OperationFrames,
    Resource::ExecutionRows,
    Resource::ExecutionResults,
    Resource::ExecutionWork,
    Resource::SessionWork,
    Resource::LogicalCodepoints,
    Resource::MetadataFields,
    Resource::Diagnostics,
];
/// Lower all related sizes together, retaining room for one ledger and several tiny owners.
fn small_limits() -> DatabaseLimits {
    let mut settings = LimitSettings::default();
    for r in [
        Resource::FrameBytes,
        Resource::ExpandedBytes,
        Resource::SqlUtf8Bytes,
        Resource::SqlHostBytes,
        Resource::ChunkBytes,
        Resource::ValueBytes,
        Resource::RowBytes,
    ] {
        settings.set(r, 128);
    }
    settings.set(Resource::RetainedBytes, 512);
    DatabaseLimits::new(settings).unwrap()
}

#[test]
fn every_cap_rejects_zero_and_excess_and_all_absolute_caps_coexist() {
    for resource in ALL {
        let mut settings = LimitSettings::default();
        settings.set(resource, 0);
        assert_eq!(
            DatabaseLimits::new(settings).unwrap_err().kind(),
            Kind::InvalidInput
        );
        let mut settings = LimitSettings::default();
        settings.set(resource, DatabaseLimits::absolute(resource) + 1);
        assert_eq!(
            DatabaseLimits::new(settings).unwrap_err().kind(),
            Kind::InvalidInput
        );
    }
    let mut settings = LimitSettings::default();
    for resource in ALL {
        settings.set(resource, DatabaseLimits::absolute(resource));
    }
    let largest = DatabaseLimits::new(settings).unwrap();
    assert!(largest.check(Resource::FrameBytes, 16 << 20).is_ok());
    assert_eq!(
        largest
            .check(Resource::FrameBytes, (16 << 20) + 1)
            .unwrap_err()
            .kind(),
        Kind::Limit
    );
    assert!(largest.check(Resource::Columns, 4096).is_ok());
    assert_eq!(
        largest.check(Resource::Columns, 4097).unwrap_err().kind(),
        Kind::Limit
    );
    let original = small_limits();
    let mut candidate = original.settings();
    candidate.set(Resource::RowBytes, 129);
    assert!(DatabaseLimits::new(candidate).is_err());
    assert!(original.check(Resource::RowBytes, 128).is_ok());
    let mut settings = LimitSettings::default();
    settings.set(Resource::SessionWork, u64::MAX);
    assert_eq!(
        DatabaseLimits::new(settings).unwrap_err().kind(),
        if usize::BITS == 32 {
            Kind::Overflow
        } else {
            Kind::InvalidInput
        }
    );
}

#[test]
fn dependent_caps_are_validated_as_one_immutable_proposal() {
    for (small, large) in [
        (Resource::ValueBytes, Resource::RowBytes),
        (Resource::RowBytes, Resource::ExpandedBytes),
        (Resource::ExpandedBytes, Resource::RetainedBytes),
        (Resource::FrameBytes, Resource::RetainedBytes),
        (Resource::SqlUtf8Bytes, Resource::RetainedBytes),
        (Resource::SqlHostBytes, Resource::RetainedBytes),
        (Resource::ChunkBytes, Resource::ValueBytes),
        (Resource::OperationWork, Resource::ExecutionWork),
        (Resource::ExecutionWork, Resource::SessionWork),
        (Resource::ExecutionResults, Resource::Results),
    ] {
        let mut settings = LimitSettings::default();
        settings.set(large, 1);
        assert!(DatabaseLimits::default().get(small) > 1);
        assert_eq!(
            DatabaseLimits::new(settings).unwrap_err().kind(),
            Kind::InvalidInput
        );
    }
}

#[test]
fn retained_raw_and_typed_owners_remain_charged_through_last_shared_drop() {
    let ledger = RetainedLedger::new(&small_limits());
    let raw = Arc::new(ledger.bytes(vec![0xA5; 100]).unwrap());
    let shared_raw = Arc::clone(&raw);
    let typed = ledger.text("synthetic".to_owned()).unwrap();
    let charged = raw.charged_bytes() + typed.charged_bytes() + LEDGER_BYTES;
    assert_eq!(ledger.used().unwrap(), (charged, 2));
    drop(raw);
    assert_eq!(ledger.used().unwrap(), (charged, 2));
    let before = ledger.used().unwrap();
    assert_eq!(ledger.allocate_bytes(300).unwrap_err().kind(), Kind::Limit);
    assert_eq!(ledger.used().unwrap(), before);
    drop(typed);
    assert_eq!(
        ledger.used().unwrap(),
        (shared_raw.charged_bytes() + LEDGER_BYTES, 1)
    );
    let surviving_ledger = ledger.clone();
    drop(ledger);
    drop(shared_raw);
    assert_eq!(surviving_ledger.used().unwrap(), (LEDGER_BYTES, 0));
    assert!(surviving_ledger.allocate_bytes(300).is_ok());
}

#[test]
fn spare_capacity_container_storage_and_zero_length_entries_are_not_free() {
    let ledger = RetainedLedger::new(&small_limits());
    let mut bytes = Vec::with_capacity(1024);
    bytes.push(1);
    assert_eq!(ledger.bytes(bytes).unwrap_err().kind(), Kind::Limit);
    let mut text = String::with_capacity(1024);
    text.push('a');
    assert_eq!(ledger.text(text).unwrap_err().kind(), Kind::Limit);
    assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
    let mut container = ledger.allocate_container::<u64>(16).unwrap();
    let actual = container.expose().capacity() * std::mem::size_of::<u64>();
    assert_eq!(container.charged_bytes(), actual as u64 + ENTRY_BYTES);
    for _ in 0..container.expose().capacity() {
        container.push(1).unwrap();
    }
    assert_eq!(container.push(1).unwrap_err().kind(), Kind::Limit);
    drop(container);
    assert_eq!(
        ledger
            .allocate_container::<u64>(usize::MAX)
            .unwrap_err()
            .kind(),
        Kind::Overflow
    );
    let mut owners = Vec::new();
    while let Ok(owner) = ledger.bytes(Vec::new()) {
        owners.push(owner);
    }
    assert_eq!(owners.len() as u64, (512 - LEDGER_BYTES) / ENTRY_BYTES);
    assert!(matches!(ledger.lease(0, 0), Err(error) if error.kind() == Kind::InvalidInput));
    drop(owners);
    assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
}

#[test]
fn precharged_storage_tracks_actual_capacity_and_failed_growth_is_atomic() {
    let ledger = RetainedLedger::new(&small_limits());
    let mut owner = ledger.allocate_bytes(3).unwrap();
    owner.expose_mut().copy_from_slice(&[1, 2, 3]);
    assert_eq!(owner.expose().as_slice(), &[1, 2, 3]);
    assert_eq!(
        owner.charged_bytes(),
        owner.expose().capacity() as u64 + ENTRY_BYTES
    );
    let mut lease = ledger.lease(16, 1).unwrap();
    let before = ledger.used().unwrap();
    assert_eq!(lease.grow(512).unwrap_err().kind(), Kind::Limit);
    assert_eq!(ledger.used().unwrap(), before);
    lease.grow(7).unwrap();
    assert_eq!(ledger.used().unwrap(), (before.0 + 7, before.1));
    drop(lease);
    drop(owner);
    assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
    assert!(matches!(ledger.lease(usize::MAX, 1), Err(error) if
        error.kind() == if usize::BITS == 64 { Kind::Overflow } else { Kind::Limit }));
    assert!(matches!(ledger.lease(0, usize::MAX), Err(error) if
        error.kind() == if usize::BITS == 64 { Kind::Overflow } else { Kind::Limit }));
}

#[test]
fn work_is_atomic_hierarchical_and_never_credited_by_scope_drop() {
    let mut settings = LimitSettings::default();
    settings.set(Resource::OperationWork, 10);
    settings.set(Resource::ExecutionWork, 16);
    settings.set(Resource::SessionWork, 20);
    settings.set(Resource::OperationFrames, 2);
    settings.set(Resource::ExecutionRows, 2);
    settings.set(Resource::ExecutionResults, 1);
    let mut session = WorkBudget::new(DatabaseLimits::new(settings).unwrap());
    {
        let mut execution = session.execution();
        execution.rows(2).unwrap();
        assert_eq!(execution.rows(1).unwrap_err().kind(), Kind::Limit);
        execution.results(1).unwrap();
        assert_eq!(execution.results(1).unwrap_err().kind(), Kind::Limit);
        {
            let mut operation = execution.operation(&mut session).unwrap();
            assert_eq!(operation.used(), (1, 0));
            operation.frame(0).unwrap();
            operation.frame(0).unwrap();
            assert_eq!(operation.frame(0).unwrap_err().kind(), Kind::Limit);
            assert_eq!(operation.used(), (3, 2));
            assert_eq!(
                operation.charge(u64::MAX).unwrap_err().kind(),
                Kind::Overflow
            );
            assert_eq!(operation.used(), (3, 2));
            operation.charge(7).unwrap();
        }
        assert_eq!(execution.used(), (10, 2, 1));
        {
            let mut operation = execution.operation(&mut session).unwrap();
            assert_eq!(operation.charge(6).unwrap_err().kind(), Kind::Limit);
            assert_eq!(operation.used(), (1, 0));
            operation.charge(5).unwrap();
        }
        assert_eq!(execution.used(), (16, 2, 1));
        assert!(
            matches!(execution.operation(&mut session), Err(error) if error.kind() == Kind::Limit)
        );
    }
    assert_eq!(session.used(), 16);
    {
        let mut execution = session.execution();
        let mut operation = execution.operation(&mut session).unwrap();
        operation.charge(3).unwrap();
        assert_eq!(operation.charge(1).unwrap_err().kind(), Kind::Limit);
        assert_eq!(operation.used(), (4, 0));
    }
    assert_eq!(session.used(), 20);
    assert!(
        matches!(session.execution().operation(&mut session), Err(error) if error.kind() == Kind::Limit)
    );
}

#[test]
fn errors_and_retained_formatting_have_no_payload_or_external_cause() {
    for (numeric, kind) in [
        (NumericError::InvalidDecimal, Kind::InvalidValue),
        (NumericError::PrecisionOverflow, Kind::PrecisionOverflow),
        (NumericError::InvalidWidth, Kind::InvalidLength),
        (NumericError::OutputTooSmall, Kind::OutputTooSmall),
        (NumericError::Overflow, Kind::Overflow),
        (NumericError::AllocationFailed, Kind::Allocation),
    ] {
        let error = DatabaseError::from(numeric);
        assert_eq!(error.kind(), kind);
        assert_eq!(error.to_string(), kind.code());
        assert!(std::error::Error::source(&error).is_none());
    }
    let owner = RetainedLedger::new(&small_limits())
        .text("PRIVATE_CANARY".to_owned())
        .unwrap();
    assert_eq!(
        format!("{owner} {owner:?}"),
        "Retained { redacted } Retained { redacted }"
    );
}

#[test]
fn registry_holds_interleaved_executions_without_self_references_or_counter_resets() {
    use ts5250_hostserver::database::limits::ExecutionWork;
    // This owner mirrors the required Database/registry relationship: each field is owned,
    // and only a single operation temporarily borrows both its accounting domains.
    struct Registry {
        session: WorkBudget,
        executions: Vec<ExecutionWork>,
    }
    impl Registry {
        fn fetch(&mut self, index: usize, amount: u64) -> Result<(), DatabaseError> {
            let mut operation = self.executions[index].operation(&mut self.session)?;
            operation.charge(amount)
        }
    }
    let mut settings = LimitSettings::default();
    settings.set(Resource::OperationWork, 10);
    settings.set(Resource::ExecutionWork, 12);
    settings.set(Resource::SessionWork, 20);
    let limits = DatabaseLimits::new(settings).unwrap();
    let session = WorkBudget::new(limits.clone());
    let executions = vec![session.execution(), session.execution()];
    let mut registry = Registry {
        session,
        executions,
    };
    registry.executions[0].rows(2).unwrap();
    registry.executions[1].results(1).unwrap();
    registry.fetch(0, 5).unwrap();
    registry.fetch(1, 3).unwrap();
    registry.fetch(0, 4).unwrap();
    assert_eq!(registry.executions[0].used(), (11, 2, 0));
    assert_eq!(registry.executions[1].used(), (4, 0, 1));
    assert_eq!(registry.session.used(), 15);

    // Equal numeric policy cannot authorize charging another session or rebinding an execution.
    let mut foreign = WorkBudget::new(limits);
    assert!(matches!(registry.executions[0].operation(&mut foreign),
        Err(error) if error.kind() == Kind::WrongOwner));
    assert_eq!(foreign.used(), 0);
    assert_eq!(registry.executions[0].used(), (11, 2, 0));
    assert_eq!(registry.session.used(), 15);
    let original = std::mem::replace(&mut registry.session, foreign);
    assert_eq!(registry.fetch(0, 0).unwrap_err().kind(), Kind::WrongOwner);
    assert_eq!(registry.session.used(), 0);
    assert_eq!(registry.executions[0].used(), (11, 2, 0));
    let _foreign = std::mem::replace(&mut registry.session, original);

    assert_eq!(registry.fetch(0, 1).unwrap_err().kind(), Kind::Limit);
    assert_eq!(registry.executions[0].used(), (12, 2, 0));
    assert_eq!(registry.session.used(), 16);
    assert_eq!(registry.fetch(0, 0).unwrap_err().kind(), Kind::Limit);
    assert_eq!(registry.session.used(), 16);
    registry.fetch(1, 3).unwrap();
    assert_eq!(registry.executions[1].used(), (8, 0, 1));
    assert_eq!(registry.session.used(), 20);
    assert_eq!(registry.fetch(1, 0).unwrap_err().kind(), Kind::Limit);
    assert_eq!(registry.executions[1].used(), (8, 0, 1));
    drop(registry.executions.remove(0));
    assert_eq!(registry.session.used(), 20);
    assert_eq!(registry.fetch(0, 0).unwrap_err().kind(), Kind::Limit);
}

#[test]
fn policy_primitives_do_not_depend_on_program_client_or_external_runtime() {
    for source in [
        include_str!("../src/database/mod.rs"),
        include_str!("../src/database/error.rs"),
        include_str!("../src/database/limits.rs"),
    ] {
        for dependency in [
            "crate::program",
            "crate::client",
            "tokio::",
            "reqwest::",
            "std::net",
            "std::fs",
            "std::process",
        ] {
            assert!(!source.contains(dependency));
        }
    }
}
