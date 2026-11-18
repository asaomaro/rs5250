//! Independent mixed-CP fixtures exercise composition from one validation, without host or encoder.
use std::mem::size_of;
use ts5250_hostserver::database::{
    attributes::AttributeReply,
    cell::{CellRef, RawBackingKind, RawRegion},
    diagnostic::{DiagnosticRef, DiagnosticReply},
    error::DatabaseErrorKind as Error,
    format::{MetadataContext, MetadataRecordRef, MetadataReply, TemporalPolicy},
    limits::{
        DatabaseLimits, ENTRY_BYTES, LEDGER_BYTES, OperationWork, Resource, RetainedLedger,
        WorkBudget,
    },
    lob::{LobReply, LobUnit},
    rle::ReplyCompression,
    row::{RowBatch, RowCellRef},
    value::ValueRef,
    wire::ReplyEnvelope,
};

fn operation<T>(limits: DatabaseLimits, run: impl FnOnce(&mut OperationWork<'_>) -> T) -> T {
    let mut session = WorkBudget::new(limits);
    let mut execution = session.execution();
    run(&mut execution.operation(&mut session).unwrap())
}

fn cp(out: &mut Vec<u8>, code: u16, payload: &[u8]) {
    out.extend_from_slice(&u32::try_from(payload.len() + 6).unwrap().to_be_bytes());
    out.extend_from_slice(&code.to_be_bytes());
    out.extend_from_slice(payload);
}

fn fixture(compressed: bool, spare: usize) -> Vec<u8> {
    let mut body = Vec::new();
    cp(&mut body, 0x3807, &[0xa5, 0x5a]); // Explicit short SQLCA, retained independently.
    let mut attr = vec![0; 118];
    attr[21..23].copy_from_slice(&37u16.to_be_bytes());
    attr[52..62].copy_from_slice(&[0xe5, 0xf7, 0xd9, 0xf5, 0xd4, 0xf0, 0xf0, 0xf0, 0xf0, 0xf5]);
    cp(&mut body, 0x3804, &attr);
    let mut format = vec![0; 80];
    format[4..8].copy_from_slice(&1i32.to_be_bytes());
    format[12..16].copy_from_slice(&4i32.to_be_bytes());
    format[18..20].copy_from_slice(&496u16.to_be_bytes());
    format[20..24].copy_from_slice(&4i32.to_be_bytes());
    format[30] = 0xf1;
    format[48..50].copy_from_slice(&1208u16.to_be_bytes());
    cp(&mut body, 0x380c, &format);
    let mut row = vec![0; 22];
    row[4..8].copy_from_slice(&1i32.to_be_bytes());
    row[8..10].copy_from_slice(&1i16.to_be_bytes());
    row[10..12].copy_from_slice(&2i16.to_be_bytes());
    row[16..20].copy_from_slice(&4i32.to_be_bytes());
    row.extend_from_slice(&73i32.to_be_bytes());
    cp(&mut body, 0x380e, &row);
    cp(&mut body, 0x380f, &[0xff, 0xff, 0, 0, 0, 2, 0xa1, 0xb2]);
    cp(&mut body, 0x7ffe, &[0x1b, 0, 0x7f]);
    let mut bytes = Vec::with_capacity(4096.max(spare));
    bytes.resize(40, 0);
    bytes[6..8].copy_from_slice(&[0xe0, 4]);
    bytes[16..20].copy_from_slice(&[0, 20, 0x28, 0]);
    if compressed {
        bytes[24] = 0x80;
        let mut encoded = Vec::new();
        let mut at = 0;
        while at < body.len() {
            // Independent pair-run fixture writer; it also escapes literal ESC bytes.
            if body[at..].starts_with(&[0, 0, 0, 0]) {
                let pairs = body[at..].iter().take_while(|&&b| b == 0).count() / 2;
                encoded.extend_from_slice(&[0x1b, 0, 0]);
                encoded.extend_from_slice(&u16::try_from(pairs).unwrap().to_be_bytes());
                at += pairs * 2;
            } else {
                encoded.push(body[at]);
                if body[at] == 0x1b {
                    encoded.push(0x1b);
                }
                at += 1;
            }
        }
        let mut wrapper = u32::try_from(body.len()).unwrap().to_be_bytes().to_vec();
        wrapper.extend_from_slice(&encoded);
        cp(&mut bytes, 0x3832, &wrapper);
    } else {
        bytes.extend_from_slice(&body);
    }
    let length = u32::try_from(bytes.len()).unwrap();
    bytes[..4].copy_from_slice(&length.to_be_bytes());
    if spare == 0 {
        bytes.shrink_to_fit();
    }
    bytes
}

fn parse(
    compressed: bool,
    spare: usize,
    ledger: &RetainedLedger,
    work: &mut OperationWork<'_>,
) -> ReplyEnvelope {
    let raw = RawRegion::from_owned(
        RawBackingKind::Frame,
        fixture(compressed, spare),
        ledger,
        work,
    )
    .unwrap();
    ReplyEnvelope::parse_with_compression(
        &raw,
        if compressed {
            ReplyCompression::Rle
        } else {
            ReplyCompression::None
        },
        work,
    )
    .unwrap()
}

#[test]
fn mixed_plain_and_rle_typed_owners_coexist_after_original_drops() {
    for compressed in [false, true] {
        let limits = DatabaseLimits::default();
        let ledger = RetainedLedger::new(&limits);
        operation(limits, |work| {
            let original = parse(compressed, 0, &ledger, work);
            let physical = original.raw().expose().as_ptr();
            let logical = original.logical_raw().expose().as_ptr();
            if compressed {
                assert_ne!(physical, logical);
            } else {
                assert_eq!(physical, logical);
            }
            let diagnostic =
                DiagnosticReply::parse(original.try_share(work).unwrap(), 37, work).unwrap();
            let attributes =
                AttributeReply::parse(original.try_share(work).unwrap(), work).unwrap();
            let metadata = MetadataReply::parse(
                original.try_share(work).unwrap(),
                MetadataContext {
                    server_ccsid: 37,
                    temporal: TemporalPolicy::Iso,
                },
                work,
            )
            .unwrap();
            let MetadataRecordRef::Descriptors(set) = metadata.record(0).unwrap() else {
                panic!()
            };
            let rows = RowBatch::parse(original.try_share(work).unwrap(), set, work).unwrap();
            let lob =
                LobReply::parse(original.try_share(work).unwrap(), LobUnit::Bytes, work).unwrap();
            drop(original);
            for envelope in [
                diagnostic.envelope(),
                attributes.envelope(),
                metadata.envelope(),
                rows.envelope(),
                lob.envelope(),
            ] {
                assert_eq!(envelope.raw().expose().as_ptr(), physical);
                assert_eq!(envelope.logical_raw().expose().as_ptr(), logical);
                assert_eq!(envelope.parameter(5).unwrap().expose(), &[0x1b, 0, 0x7f]);
            }
            let DiagnosticRef::Sqlca(ca) = diagnostic.record(0).unwrap() else {
                panic!()
            };
            assert_eq!(ca.raw(), &[0xa5, 0x5a]);
            assert_eq!(attributes.record_count(), 1);
            assert_eq!(rows.row_count(), 1);
            let RowCellRef::Scalar(cell) = rows.row(0).unwrap().cell(0).unwrap() else {
                panic!()
            };
            let CellRef::Value { value, .. } = cell.expose() else {
                panic!()
            };
            let ValueRef::I32 { unscaled, .. } = value.expose() else {
                panic!()
            };
            assert_eq!(*unscaled, 73);
            assert_eq!(lob.record(4).unwrap().body(), Some(&[0xa1, 0xb2][..]));
            drop(diagnostic);
            drop(attributes);
            drop(metadata);
            drop(rows);
            assert_eq!(lob.envelope().raw().expose().as_ptr(), physical);
            assert_eq!(lob.envelope().logical_raw().expose().as_ptr(), logical);
            assert!(ledger.used().unwrap().0 > LEDGER_BYTES);
            drop(lob);
            assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
        });
    }
}

#[test]
fn share_cost_is_only_one_handle_and_never_reexpands_or_reindexes() {
    for compressed in [false, true] {
        let limits = DatabaseLimits::default();
        let ledger = RetainedLedger::new(&limits);
        let original = operation(limits.clone(), |work| parse(compressed, 0, &ledger, work));
        let before = ledger.used().unwrap();
        let mut settings = limits.settings();
        settings.set(
            Resource::OperationWork,
            1 + size_of::<ReplyEnvelope>() as u64,
        );
        let share = operation(DatabaseLimits::new(settings).unwrap(), |work| {
            let share = original.try_share(work).unwrap();
            assert_eq!(work.used(), (1 + size_of::<ReplyEnvelope>() as u64, 0));
            share
        });
        assert_eq!(
            ledger.used().unwrap(),
            (before.0 + share.handle_charge(), before.1 + 1)
        );
        assert_eq!(
            share.handle_charge(),
            size_of::<ReplyEnvelope>() as u64 + ENTRY_BYTES
        );
        assert_eq!(share.index_charge(), original.index_charge());
        let mut settings = limits.settings();
        settings.set(Resource::OperationWork, size_of::<ReplyEnvelope>() as u64);
        operation(DatabaseLimits::new(settings).unwrap(), |work| {
            let before = ledger.used().unwrap();
            assert_eq!(original.try_share(work).unwrap_err().kind(), Error::Limit);
            assert_eq!(ledger.used().unwrap(), before);
        });
        drop(original);
        assert_eq!(share.parameter_count(), 6);
        assert!(ledger.used().unwrap().0 >= before.0);
        drop(share);
        assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
    }
}

fn cap(resource: Resource, amount: u64) -> DatabaseLimits {
    let mut settings = DatabaseLimits::default().settings();
    settings.set(resource, amount);
    if resource == Resource::ExpandedBytes {
        for dependent in [
            Resource::RowBytes,
            Resource::ValueBytes,
            Resource::ChunkBytes,
        ] {
            settings.set(dependent, amount);
        }
    }
    DatabaseLimits::new(settings).unwrap()
}

#[test]
fn sharing_checks_current_actual_physical_expanded_and_index_caps_before_admission() {
    for compressed in [false, true] {
        let limits = DatabaseLimits::default();
        let ledger = RetainedLedger::new(&limits);
        let original = operation(limits, |work| parse(compressed, 4096, &ledger, work));
        let before = ledger.used().unwrap();
        // Region length fits: only the retained allocation's spare capacity exceeds this cap.
        let mut policies = vec![
            cap(Resource::FrameBytes, original.raw().len() as u64),
            cap(Resource::LogicalCodepoints, 5),
        ];
        if compressed {
            policies.push(cap(
                Resource::ExpandedBytes,
                original.logical_raw().len() as u64 - 1,
            ));
        }
        for policy in policies {
            operation(policy, |work| {
                assert_eq!(original.try_share(work).unwrap_err().kind(), Error::Limit);
                assert_eq!(work.used(), (1, 0));
            });
            assert_eq!(ledger.used().unwrap(), before);
        }
        drop(original);
        assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
    }
}

#[test]
fn shares_and_typed_indexes_charge_original_ledger_and_failure_preserves_storage() {
    let limits = DatabaseLimits::default();
    let ledger = RetainedLedger::new(&limits);
    let unrelated = RetainedLedger::new(&limits);
    let original = operation(limits.clone(), |work| parse(true, 0, &ledger, work));
    let before = ledger.used().unwrap();
    let attributes = operation(limits.clone(), |work| {
        AttributeReply::parse(original.try_share(work).unwrap(), work).unwrap()
    });
    assert!(ledger.used().unwrap().0 > before.0 + attributes.envelope().handle_charge());
    assert_eq!(unrelated.used().unwrap(), (LEDGER_BYTES, 0));
    drop(attributes);
    assert_eq!(ledger.used().unwrap(), before);
    let free = limits.get(Resource::RetainedBytes) - before.0;
    let blocker = ledger
        .lease(usize::try_from(free - ENTRY_BYTES).unwrap(), 1)
        .unwrap();
    operation(limits.clone(), |work| {
        assert_eq!(original.try_share(work).unwrap_err().kind(), Error::Limit);
    });
    drop(blocker);
    assert_eq!(ledger.used().unwrap(), before);
    let share = operation(limits, |work| original.try_share(work).unwrap());
    drop(original);
    assert_eq!(share.parameter(5).unwrap().expose(), &[0x1b, 0, 0x7f]);
    drop(share);
    assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
}
