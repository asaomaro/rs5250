//! Pure scalar cell/owner oracles. Synthetic indicators do not claim every code is emitted by a host.
use std::{mem::size_of, sync::Arc};
use ts5250_hostserver::database::{
    cell::{
        CellDescriptor, CellRef, NativeScalarMetadata, RawBackingKind as Backing, RawRegion,
        SqlCell, SqlCells,
    },
    error::DatabaseErrorKind as Error,
    limits::{
        DatabaseLimits, ENTRY_BYTES, LEDGER_BYTES, OperationWork, Resource, RetainedLedger,
        WorkBudget,
    },
    value::{ScalarType as Type, SqlValue, ValueDescriptor, ValueRef},
};
fn context<T>(
    limits: DatabaseLimits,
    run: impl FnOnce(&RetainedLedger, &mut OperationWork<'_>) -> T,
) -> T {
    let ledger = RetainedLedger::new(&limits);
    let mut session = WorkBudget::new(limits);
    let mut execution = session.execution();
    let mut work = execution.operation(&mut session).unwrap();
    run(&ledger, &mut work)
}
fn policy(retained: u64) -> DatabaseLimits {
    let mut settings = DatabaseLimits::default().settings();
    for (resource, amount) in [
        (Resource::FrameBytes, 512),
        (Resource::ExpandedBytes, 256),
        (Resource::RowBytes, 128),
        (Resource::ValueBytes, 64),
        (Resource::ChunkBytes, 64),
        (Resource::SqlUtf8Bytes, 128),
        (Resource::SqlHostBytes, 128),
        (Resource::RetainedBytes, retained),
    ] {
        settings.set(resource, amount);
    }
    DatabaseLimits::new(settings).unwrap()
}
fn known() -> CellDescriptor {
    CellDescriptor::Known(ValueDescriptor::new(Type::Signed16, 2, 4, 2).unwrap())
}
fn unknown(width: usize) -> CellDescriptor {
    CellDescriptor::Unsupported(NativeScalarMetadata::new(
        0xFFFF,
        65534,
        width,
        -1,
        i16::MIN,
    ))
}

#[test]
fn input_null_is_explicit_charged_and_never_fabricates_a_scalar_payload() {
    context(DatabaseLimits::default(), |ledger, work| {
        let null = SqlValue::null(ledger, work).unwrap();
        assert!(matches!(null.expose(), ValueRef::Null));
        assert_eq!(null.retained_bytes(), size_of::<SqlValue>());
        assert_eq!(
            ledger.used().unwrap(),
            (LEDGER_BYTES + null.retained_bytes() as u64 + ENTRY_BYTES, 1)
        );
        for descriptor in [
            ValueDescriptor::new(Type::Signed16, 2, 4, 0).unwrap(),
            ValueDescriptor::new(Type::Binary, 0, 0, 0).unwrap(),
            ValueDescriptor::text(Type::Char, 2, 0, 0, 1208).unwrap(),
            ValueDescriptor::temporal(Type::Date, 10, 0, 0, 1208).unwrap(),
        ] {
            let mut out = [0xA5; 12];
            assert_eq!(
                descriptor.encoded_len(&null, work).unwrap_err().kind(),
                Error::InvalidValue
            );
            assert_eq!(
                descriptor
                    .encode_into(&null, &mut out, work)
                    .unwrap_err()
                    .kind(),
                Error::InvalidValue
            );
            assert_eq!(out, [0xA5; 12]);
        }
        drop(null);
        assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
    });
}

#[test]
fn all_signed_output_indicators_preserve_bits_and_only_two_have_special_meaning() {
    // Groups keep each default operation bounded; together they cover the complete i16 domain.
    for group in 0..16 {
        context(DatabaseLimits::default(), |ledger, work| {
            let raw = RawRegion::from_owned(Backing::Row, vec![0x30, 0x39], ledger, work).unwrap();
            let baseline = ledger.used().unwrap();
            for unsigned in group * 4096..(group + 1) * 4096 {
                let indicator = (unsigned as u16) as i16;
                for descriptor in [known(), unknown(2)] {
                    let cell = SqlCell::decode(3, descriptor, indicator, &raw, 0, work).unwrap();
                    assert_eq!(cell.indicator(), indicator);
                    match (indicator, descriptor, cell.expose()) {
                        (-1, _, CellRef::Null { column, raw, .. }) => {
                            assert_eq!(column, 3);
                            assert_eq!(raw, &[0x30, 0x39]);
                        }
                        (-2, _, CellRef::MappingError { column, raw, .. }) => {
                            assert_eq!(column, 3);
                            assert_eq!(raw, &[0x30, 0x39]);
                        }
                        (_, CellDescriptor::Known(_), CellRef::Value { value, .. }) => {
                            assert!(
                                matches!(value.expose(), ValueRef::I16 { unscaled, scale } if *unscaled == 12345 && scale == 2)
                            );
                        }
                        (_, CellDescriptor::Unsupported(_), CellRef::Unsupported { raw, .. }) => {
                            assert_eq!(raw, &[0x30, 0x39])
                        }
                        _ => panic!("indicator classification"),
                    }
                    drop(cell);
                    assert_eq!(ledger.used().unwrap(), baseline);
                }
            }
            assert!(work.used().0 > 4096);
        });
    }
}

#[test]
fn unsupported_metadata_and_mapping_preserve_exact_fixed_information_and_raw() {
    context(policy(8192), |ledger, work| {
        let raw = RawRegion::copy(Backing::Frame, &[0xA5, 0xFF, 0xFE, 0xA5], ledger, work).unwrap();
        for indicator in [0, 1, -5, -7, i16::MIN, i16::MAX] {
            let cell = SqlCell::decode(7, unknown(2), indicator, &raw, 1, work).unwrap();
            let CellRef::Unsupported {
                column,
                descriptor,
                raw: bytes,
            } = cell.expose()
            else {
                panic!("unsupported fixture")
            };
            assert_eq!(column, 7);
            assert_eq!(
                (
                    descriptor.sql_type(),
                    descriptor.ccsid(),
                    descriptor.width(),
                    descriptor.precision(),
                    descriptor.scale()
                ),
                (0xFFFF, 65534, 2, -1, i16::MIN)
            );
            assert_eq!(bytes, &[0xFF, 0xFE]);
            assert_eq!(cell.indicator(), indicator);
        }
        let mapping = SqlCell::decode(8, unknown(2), -2, &raw, 1, work).unwrap();
        assert!(matches!(
            mapping.expose(),
            CellRef::MappingError {
                column: 8,
                descriptor: CellDescriptor::Unsupported(_),
                raw: &[0xFF, 0xFE]
            }
        ));
        let null = SqlCell::decode(8, unknown(2), -1, &raw, 1, work).unwrap();
        assert!(matches!(null.expose(), CellRef::Null { column: 8, .. }));
        let unsupported_codec =
            CellDescriptor::Unsupported(NativeScalarMetadata::new(452, 65534, 2, 0, 0));
        let cell = SqlCell::decode(0, unsupported_codec, 0, &raw, 1, work).unwrap();
        assert!(
            matches!(cell.expose(), CellRef::Unsupported { descriptor, raw: &[0xFF, 0xFE], .. }
            if descriptor.sql_type() == 452 && descriptor.ccsid() == 65534)
        );
    });
}

#[test]
fn invalid_known_conversions_propagate_errors_and_leave_raw_ownership_unchanged() {
    context(policy(8192), |ledger, work| {
        for (descriptor, bytes) in [
            (
                ValueDescriptor::new(Type::Boolean, 1, 0, 0).unwrap(),
                &[0xA5][..],
            ),
            (
                ValueDescriptor::new(Type::Packed, 2, 3, 0).unwrap(),
                &[0x1A, 0x2F][..],
            ),
            (
                ValueDescriptor::text(Type::Char, 1, 0, 0, 1208).unwrap(),
                &[0xC3][..],
            ),
            (
                ValueDescriptor::temporal(Type::Date, 10, 0, 0, 1208).unwrap(),
                b"0000-01-01".as_slice(),
            ),
        ] {
            let raw = RawRegion::copy(Backing::Row, bytes, ledger, work).unwrap();
            let before = ledger.used().unwrap();
            for indicator in [0, 1, -5, -7] {
                assert_eq!(
                    SqlCell::decode(
                        0,
                        CellDescriptor::Known(descriptor),
                        indicator,
                        &raw,
                        0,
                        work
                    )
                    .unwrap_err()
                    .kind(),
                    Error::InvalidValue
                );
                assert_eq!(ledger.used().unwrap(), before);
                assert_eq!(raw.expose(), bytes);
            }
            let null =
                SqlCell::decode(0, CellDescriptor::Known(descriptor), -1, &raw, 0, work).unwrap();
            assert!(matches!(null.expose(), CellRef::Null { .. }));
            let mapping =
                SqlCell::decode(0, CellDescriptor::Known(descriptor), -2, &raw, 0, work).unwrap();
            assert!(matches!(mapping.expose(), CellRef::MappingError { .. }));
        }
    });
}

#[test]
fn every_indicator_requires_exact_checked_span_and_bounded_column_before_owning_a_view() {
    context(policy(8192), |ledger, work| {
        let raw = RawRegion::from_owned(Backing::Row, vec![1, 2, 3, 4], ledger, work).unwrap();
        let before = ledger.used().unwrap();
        for indicator in [-1, -2, 0, i16::MIN, i16::MAX] {
            assert_eq!(
                SqlCell::decode(0, unknown(2), indicator, &raw, usize::MAX, work)
                    .unwrap_err()
                    .kind(),
                Error::Overflow
            );
            assert_eq!(
                SqlCell::decode(0, unknown(usize::MAX), indicator, &raw, 1, work)
                    .unwrap_err()
                    .kind(),
                Error::Overflow
            );
            assert_eq!(
                SqlCell::decode(0, unknown(2), indicator, &raw, 3, work)
                    .unwrap_err()
                    .kind(),
                Error::InvalidLength
            );
            assert_eq!(
                SqlCell::decode(usize::MAX, unknown(1), indicator, &raw, 0, work)
                    .unwrap_err()
                    .kind(),
                Error::Overflow
            );
            assert_eq!(
                SqlCell::decode(1024, unknown(1), indicator, &raw, 0, work)
                    .unwrap_err()
                    .kind(),
                Error::Limit
            );
            assert_eq!(ledger.used().unwrap(), before);
        }
        let nested = raw.slice(1, 2, work).unwrap();
        assert_eq!(nested.expose(), &[2, 3]);
        let child = nested.slice(1, 1, work).unwrap();
        assert_eq!(child.expose(), &[3]);
        let cell = SqlCell::decode(0, unknown(1), -2, &nested, 0, work).unwrap();
        assert!(matches!(
            cell.expose(),
            CellRef::MappingError { raw: &[2], .. }
        ));
        assert_eq!(
            nested.slice(2, 1, work).unwrap_err().kind(),
            Error::InvalidLength
        );
        assert_eq!(
            nested.slice(usize::MAX, 1, work).unwrap_err().kind(),
            Error::Overflow
        );
        let empty = nested.slice(2, 0, work).unwrap();
        assert!(empty.is_empty());
        assert!(empty.charges().1 >= ENTRY_BYTES);
    });
}

#[test]
fn backing_kind_keeps_multirow_frames_separate_from_per_row_limits_and_view_caps() {
    context(policy(8192), |ledger, work| {
        let bytes = vec![0xA5; 300];
        let frame = RawRegion::copy(Backing::Frame, &bytes, ledger, work).unwrap();
        assert_eq!(frame.backing_kind(), Backing::Frame);
        assert_eq!(frame.len(), 300);
        let field = frame.slice(256, 32, work).unwrap();
        assert_eq!(field.expose(), &[0xA5; 32]);
        assert_eq!(frame.slice(0, 65, work).unwrap_err().kind(), Error::Limit);
        assert_eq!(
            RawRegion::copy(Backing::Expanded, &bytes, ledger, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        assert_eq!(
            RawRegion::copy(Backing::Row, &bytes, ledger, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        assert!(RawRegion::copy(Backing::Expanded, &bytes[..256], ledger, work).is_ok());
        assert!(RawRegion::copy(Backing::Row, &bytes[..128], ledger, work).is_ok());
        let mut spare = Vec::with_capacity(1024);
        spare.push(1);
        assert_eq!(
            RawRegion::from_owned(Backing::Frame, spare, ledger, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        assert_eq!(bytes, vec![0xA5; 300]);
    });
}

#[test]
fn shared_backing_is_charged_once_and_every_owned_view_including_empty_views_is_bounded() {
    context(policy(1024), |ledger, work| {
        let raw = RawRegion::from_owned(Backing::Row, vec![0xA5], ledger, work).unwrap();
        let (backing, root) = raw.charges();
        assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES + backing + root, 2));
        let view = raw.slice(0, 1, work).unwrap();
        assert_eq!(view.charges().0, backing);
        assert_eq!(raw.expose().as_ptr(), view.expose().as_ptr());
        assert_eq!(
            ledger.used().unwrap(),
            (LEDGER_BYTES + backing + root + view.charges().1, 3)
        );
        drop(view);
        let baseline = ledger.used().unwrap();
        let mut views = Vec::new();
        while let Ok(view) = raw.slice(0, 0, work) {
            views.push(view);
        }
        assert!(!views.is_empty());
        let each = views[0].charges().1;
        assert_eq!(
            ledger.used().unwrap(),
            (
                baseline.0 + each * views.len() as u64,
                baseline.1 + views.len() as u64
            )
        );
        assert!(ledger.used().unwrap().0 + each > 1024);
        drop(raw);
        assert_eq!(
            ledger.used().unwrap().0,
            LEDGER_BYTES + backing + each * views.len() as u64
        );
        drop(views);
        assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
    });
}

#[test]
fn raw_view_inline_and_owned_spare_capacity_have_independent_admission_oracles() {
    context(policy(8192), |ledger, work| {
        let mut bytes = Vec::with_capacity(257);
        bytes.push(0xA5);
        let capacity = bytes.capacity();
        let raw = RawRegion::from_owned(Backing::Frame, bytes, ledger, work).unwrap();
        let view = raw.slice(0, 0, work).unwrap();
        assert_eq!(
            view.charges().1,
            size_of::<RawRegion>() as u64 + ENTRY_BYTES
        );
        // This lower bound does not reuse the private backing charge calculator.
        assert!(
            raw.charges().0
                >= capacity as u64
                    + ts5250_hostserver::database::cell::RAW_ARC_CONTROL_BYTES as u64
                    + size_of::<ts5250_hostserver::secret::SecretBytes>() as u64
                    + ENTRY_BYTES
        );
    });
    context(policy(1024), |ledger, work| {
        let empty = RawRegion::from_owned(Backing::Frame, Vec::new(), ledger, work).unwrap();
        let fixed_overhead = ledger.used().unwrap().0 - LEDGER_BYTES;
        drop(empty);
        let mut bytes = Vec::with_capacity(257);
        bytes.push(0xA5);
        let allowance = fixed_overhead + bytes.capacity() as u64 - 1;
        let occupied = ledger
            .lease((1024 - LEDGER_BYTES - ENTRY_BYTES - allowance) as usize, 1)
            .unwrap();
        let before = ledger.used().unwrap();
        assert_eq!(
            RawRegion::from_owned(Backing::Frame, bytes, ledger, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        assert_eq!(ledger.used().unwrap(), before);
        drop(occupied);
        assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
    });
}

#[test]
fn typed_raw_and_cell_charges_survive_last_shared_owner_and_cell_can_outlive_its_source() {
    context(policy(8192), |ledger, work| {
        let raw = RawRegion::copy(Backing::Row, &[0x30, 0x39], ledger, work).unwrap();
        let cell = Arc::new(SqlCell::decode(0, known(), 7, &raw, 0, work).unwrap());
        let typed = match cell.expose() {
            CellRef::Value { value, .. } => value.retained_bytes() as u64 + ENTRY_BYTES,
            _ => panic!("value fixture"),
        };
        let expected = LEDGER_BYTES
            + raw.charges().0
            + raw.charges().1
            + cell.raw().charges().1
            + cell.header_charge()
            + typed;
        assert_eq!(ledger.used().unwrap(), (expected, 5));
        let shared = cell.clone();
        drop(cell);
        assert_eq!(ledger.used().unwrap().0, expected);
        let root_charge = raw.charges().1;
        drop(raw);
        assert_eq!(ledger.used().unwrap(), (expected - root_charge, 4));
        assert!(matches!(
            shared.expose(),
            CellRef::Value {
                raw: &[0x30, 0x39],
                ..
            }
        ));
        drop(shared);
        assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
    });
    let cell = context(DatabaseLimits::default(), |ledger, work| {
        let raw = RawRegion::copy(Backing::Row, &[0xA5], ledger, work).unwrap();
        SqlCell::decode(1, unknown(1), -2, &raw, 0, work).unwrap()
    });
    assert!(matches!(
        cell.expose(),
        CellRef::MappingError {
            column: 1,
            raw: &[0xA5],
            ..
        }
    ));
}

#[test]
fn bounded_cell_container_accounts_actual_capacity_and_rejects_domain_or_growth_escape() {
    context(policy(8192), |ledger, work| {
        let raw = RawRegion::copy(Backing::Row, &[0x30, 0x39], ledger, work).unwrap();
        let mut cells = SqlCells::with_capacity(1, ledger, work).unwrap();
        assert!(cells.is_empty());
        assert_eq!(
            cells.charge(),
            (size_of::<SqlCells>() + cells.capacity() * size_of::<SqlCell>()) as u64 + ENTRY_BYTES
        );
        let capacity = cells.capacity();
        for _ in 0..capacity {
            cells
                .push(SqlCell::decode(0, known(), 0, &raw, 0, work).unwrap(), work)
                .unwrap();
        }
        assert_eq!(cells.len(), capacity);
        let before = ledger.used().unwrap();
        let extra = SqlCell::decode(0, known(), 0, &raw, 0, work).unwrap();
        assert_eq!(cells.push(extra, work).unwrap_err().kind(), Error::Limit);
        assert_eq!(ledger.used().unwrap(), before);
        assert!(matches!(
            cells.get(0).unwrap().expose(),
            CellRef::Value { .. }
        ));
        assert!(cells.get(capacity).is_none());
        assert_eq!(
            SqlCells::with_capacity(usize::MAX, ledger, work)
                .unwrap_err()
                .kind(),
            Error::Overflow
        );
        let foreign = RetainedLedger::new(&policy(8192));
        let foreign_raw = RawRegion::copy(Backing::Row, &[0x30, 0x39], &foreign, work).unwrap();
        let foreign_cell = SqlCell::decode(0, known(), 0, &foreign_raw, 0, work).unwrap();
        assert_eq!(
            cells.push(foreign_cell, work).unwrap_err().kind(),
            Error::WrongOwner
        );
        assert_eq!(foreign.used().unwrap().1, 2);
        drop(foreign_raw);
        assert_eq!(foreign.used().unwrap(), (LEDGER_BYTES, 0));
        drop(cells);
        let baseline = raw.charges();
        assert_eq!(
            ledger.used().unwrap(),
            (LEDGER_BYTES + baseline.0 + baseline.1, 2)
        );
    });
}

#[test]
fn failed_copies_views_cells_and_container_reservations_preserve_original_input_and_live_charges() {
    context(policy(1024), |ledger, work| {
        let source = [0xA5; 64];
        let raw = RawRegion::copy(Backing::Row, &source, ledger, work).unwrap();
        let baseline = ledger.used().unwrap();
        assert_eq!(
            SqlCells::with_capacity(10, ledger, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        assert_eq!(ledger.used().unwrap(), baseline);
        let occupied = ledger
            .lease(1024 - baseline.0 as usize - ENTRY_BYTES as usize, 1)
            .unwrap();
        let occupied_count = ledger.used().unwrap();
        assert_eq!(
            RawRegion::copy(Backing::Row, &source, ledger, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        assert_eq!(raw.slice(0, 1, work).unwrap_err().kind(), Error::Limit);
        assert_eq!(
            SqlCell::decode(0, unknown(1), -1, &raw, 0, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        assert_eq!(ledger.used().unwrap(), occupied_count);
        assert_eq!(raw.expose(), &source);
        assert_eq!(source, [0xA5; 64]);
        drop(occupied);
        assert_eq!(ledger.used().unwrap(), baseline);
    });
    let mut settings = DatabaseLimits::default().settings();
    settings.set(Resource::OperationWork, 32);
    context(DatabaseLimits::new(settings).unwrap(), |ledger, work| {
        let source = [0xA5; 4];
        assert_eq!(
            RawRegion::copy(Backing::Row, &source, ledger, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
        assert_eq!(source, [0xA5; 4]);
        assert_eq!(
            SqlValue::null(ledger, work).unwrap_err().kind(),
            Error::Limit
        );
        assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
    });
}

#[test]
fn formatting_secret_cells_regions_and_borrows_is_redacted_and_dependencies_stay_pure() {
    context(DatabaseLimits::default(), |ledger, work| {
        let raw = RawRegion::copy(Backing::Row, b"PRIVATE_CANARY", ledger, work).unwrap();
        assert_eq!(
            format!("{raw:?} {raw}"),
            "RawRegion { redacted } RawRegion { redacted }"
        );
        for indicator in [-1, -2, 0] {
            let cell = SqlCell::decode(0, unknown(14), indicator, &raw, 0, work).unwrap();
            assert_eq!(
                format!("{cell:?} {cell}"),
                "SqlCell { redacted } SqlCell { redacted }"
            );
            assert_eq!(
                format!("{:?} {}", cell.expose(), cell.expose()),
                "CellRef { redacted } CellRef { redacted }"
            );
        }
        let cells = SqlCells::with_capacity(1, ledger, work).unwrap();
        assert_eq!(
            format!("{cells:?} {cells}"),
            "SqlCells { redacted } SqlCells { redacted }"
        );
    });
    for source in [
        include_str!("../src/database/cell.rs"),
        include_str!("../src/database/value.rs"),
        include_str!("../src/database/value/layout.rs"),
        include_str!("../src/database/temporal.rs"),
    ] {
        for forbidden in [
            "crate::program",
            "crate::client",
            "tokio::",
            "std::net",
            "std::process",
            "std::fs",
            "unsafe {",
        ] {
            assert!(!source.contains(forbidden));
        }
    }
    assert!(include_str!("../src/database/value.rs").contains("numeric::{Decimal, DecimalType}"));
    assert!(!include_str!("../src/program/values.rs").contains("pub struct Decimal"));
    assert!(include_str!("../Cargo.toml").contains("default = []"));
}

#[test]
fn scalar_and_empty_views_recheck_actual_backing_without_weakening_the_scalar_limit() {
    for (kind, resource) in [
        (Backing::Frame, Resource::FrameBytes),
        (Backing::Expanded, Resource::ExpandedBytes),
        (Backing::Row, Resource::RowBytes),
    ] {
        let (raw, ledger, capacity) = context(DatabaseLimits::default(), |ledger, work| {
            let mut storage = Vec::with_capacity(256);
            storage.extend_from_slice(&[0x5a; 16]);
            let capacity = storage.capacity() as u64;
            (
                RawRegion::from_owned(kind, storage, ledger, work).unwrap(),
                ledger.clone(),
                capacity,
            )
        });
        for cap in [32, capacity] {
            let mut settings = DatabaseLimits::default().settings();
            settings.set(resource, cap);
            if resource == Resource::ExpandedBytes {
                settings.set(Resource::RowBytes, cap);
            }
            settings.set(Resource::ValueBytes, 2);
            settings.set(Resource::ChunkBytes, 2);
            context(DatabaseLimits::new(settings).unwrap(), |_, work| {
                for length in [0, 2] {
                    let baseline = ledger.used().unwrap();
                    if cap < capacity {
                        assert_eq!(raw.slice(0, length, work).unwrap_err().kind(), Error::Limit);
                    } else {
                        let view = raw.slice(0, length, work).unwrap();
                        assert_eq!(view.len(), length);
                        drop(view);
                    }
                    assert_eq!(ledger.used().unwrap(), baseline);
                }
                assert_eq!(raw.slice(0, 3, work).unwrap_err().kind(), Error::Limit);
            });
        }
    }
}
