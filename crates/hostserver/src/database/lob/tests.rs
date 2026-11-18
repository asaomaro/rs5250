use super::*;
use crate::database::{
    limits::{DatabaseLimits, WorkBudget},
    request::WireHandle,
};

fn context(f: impl FnOnce(&RetainedLedger, &mut OperationWork<'_>)) {
    let limits = DatabaseLimits::default();
    let ledger = RetainedLedger::new(&limits);
    let mut session = WorkBudget::new(limits);
    let mut execution = session.execution();
    let mut work = execution.operation(&mut session).unwrap();
    f(&ledger, &mut work);
}
fn target(handle: &i32, column: Option<(DescriptorRole, usize)>) -> LobTarget<'_> {
    LobTarget {
        statement: StatementTarget {
            instance: 0x10203040,
            handle: WireHandle::new(0x1234),
        },
        handle,
        column,
    }
}

#[test]
fn literal_read_length_and_free_preserve_handle_bits_and_column_ordinal() {
    context(|ledger, work| {
        let handle = -0x1234568;
        let request = LobRequest::new(
            target(&handle, Some((DescriptorRole::Columns, 2))),
            LobOperation::Read(
                LobRange::new(
                    LobOffset::new(LobUnit::GraphicUnits, 7).unwrap(),
                    LobLength::new(LobUnit::GraphicUnits, 9).unwrap(),
                )
                .unwrap(),
            ),
            work,
        )
        .unwrap();
        let expected = [
            0, 0, 0, 0x5e, 0, 0, 0xe0, 4, 0x10, 0x20, 0x30, 0x40, 0, 0, 0, 0, 0, 20, 0x18, 0x16,
            0x84, 0, 0, 0, 0, 0, 0, 0, 0x12, 0x34, 0x12, 0x34, 0, 0, 0x12, 0x34, 0, 0, 0, 6, 0, 0,
            0, 10, 0x38, 0x18, 0xfe, 0xdc, 0xba, 0x98, 0, 0, 0, 10, 0x38, 0x19, 0, 0, 0, 9, 0, 0,
            0, 10, 0x38, 0x1a, 0, 0, 0, 7, 0, 0, 0, 7, 0x38, 0x1b, 0xf0, 0, 0, 0, 7, 0x38, 0x21,
            0xf1, 0, 0, 0, 10, 0x38, 0x28, 0, 0, 0, 3,
        ];
        assert_eq!(
            request.encode_owned(ledger, work).unwrap().expose(),
            expected
        );
        let length = LobRequest::new(
            target(&handle, None),
            LobOperation::Length(LobUnit::Bytes),
            work,
        )
        .unwrap();
        let mut out = [0x55; 84];
        assert_eq!(length.encode_into(&mut out, work).unwrap(), 84);
        assert_eq!(&out[56..60], &[0, 0, 0, 0]);
        assert_eq!(&out[66..70], &[0, 0, 0, 0]);
        let free = LobRequest::new(target(&handle, None), LobOperation::Free, work).unwrap();
        assert_eq!(
            free.encode_owned(ledger, work).unwrap().expose(),
            [
                0, 0, 0, 50, 0, 0, 0xe0, 4, 0x10, 0x20, 0x30, 0x40, 0, 0, 0, 0, 0, 20, 0x18, 0x19,
                0x80, 0, 0, 0, 0, 0, 0, 0, 0x12, 0x34, 0x12, 0x34, 0, 0, 0x12, 0x34, 0, 0, 0, 1, 0,
                0, 0, 10, 0x38, 0x18, 0xfe, 0xdc, 0xba, 0x98,
            ]
        );
    });
}

#[test]
fn literal_graphic_write_and_empty_truncate_keep_byte_prefix_and_unit_count_separate() {
    context(|ledger, work| {
        let handle = 42;
        let chunk = WriteChunk::new(
            LobUnit::GraphicUnits,
            &[0x12, 0x34, 0x56, 0x78],
            ledger,
            work,
        )
        .unwrap();
        let request = LobRequest::new(
            target(&handle, None),
            LobOperation::Write {
                offset: LobOffset::new(LobUnit::GraphicUnits, 3).unwrap(),
                chunk: &chunk,
                truncate: false,
            },
            work,
        )
        .unwrap();
        let expected = [
            0, 0, 0, 100, 0, 0, 0xe0, 4, 0x10, 0x20, 0x30, 0x40, 0, 0, 0, 0, 0, 20, 0x18, 0x17,
            0x84, 0, 0, 0, 0, 0, 0, 0, 0x12, 0x34, 0x12, 0x34, 0, 0, 0x12, 0x34, 0, 0, 0, 6, 0, 0,
            0, 7, 0x38, 0x22, 0xf1, 0, 0, 0, 10, 0x38, 0x18, 0, 0, 0, 42, 0, 0, 0, 10, 0x38, 0x19,
            0, 0, 0, 2, 0, 0, 0, 10, 0x38, 0x1a, 0, 0, 0, 3, 0, 0, 0, 7, 0x38, 0x1b, 0xf0, 0, 0, 0,
            16, 0x38, 0x1d, 0xff, 0xff, 0, 0, 0, 4, 0x12, 0x34, 0x56, 0x78,
        ];
        let used_chunk = ledger.used().unwrap();
        let owned = request.encode_owned(ledger, work).unwrap();
        assert_eq!(owned.expose(), expected);
        assert!(ledger.used().unwrap().0 > used_chunk.0);
        drop(owned);
        assert_eq!(ledger.used().unwrap(), used_chunk);
        let empty = WriteChunk::new(LobUnit::Bytes, &[], ledger, work).unwrap();
        let request = LobRequest::new(
            target(&handle, None),
            LobOperation::Write {
                offset: LobOffset::new(LobUnit::Bytes, 0).unwrap(),
                chunk: &empty,
                truncate: true,
            },
            work,
        )
        .unwrap();
        let out = request.encode_owned(ledger, work).unwrap();
        assert_eq!(out.expose().len(), 96);
        assert_eq!(out.expose()[46], 0xf0);
        assert_eq!(
            &out.expose()[84..],
            &[0, 0, 0, 12, 0x38, 0x1d, 0xff, 0xff, 0, 0, 0, 0]
        );
        let mut short = [0x55; 95];
        assert_eq!(
            request.encode_into(&mut short, work).unwrap_err().kind(),
            Kind::OutputTooSmall
        );
        assert!(short.iter().all(|b| *b == 0x55));
    });
}

#[test]
fn request_only_narrows_individual_dimensions_and_checks_units_and_column_cap() {
    context(|ledger, work| {
        let handle = 0;
        let max = i32::MAX as u64;
        let range = LobRange::new(
            LobOffset::new(LobUnit::Bytes, max).unwrap(),
            LobLength::new(LobUnit::Bytes, 1).unwrap(),
        )
        .unwrap();
        assert_eq!(range.end().units(), max + 1);
        LobRequest::new(target(&handle, None), LobOperation::Read(range), work).unwrap();
        let range = LobRange::new(
            LobOffset::new(LobUnit::Bytes, max + 1).unwrap(),
            LobLength::new(LobUnit::Bytes, 0).unwrap(),
        )
        .unwrap();
        assert_eq!(
            LobRequest::new(target(&handle, None), LobOperation::Read(range), work)
                .err()
                .unwrap()
                .kind(),
            Kind::Overflow
        );
        assert_eq!(
            LobRequest::new(
                target(&handle, Some((DescriptorRole::Markers, 1024))),
                LobOperation::Length(LobUnit::Bytes),
                work
            )
            .err()
            .unwrap()
            .kind(),
            Kind::Limit
        );
        LobRequest::new(
            target(&handle, Some((DescriptorRole::Markers, usize::MAX))),
            LobOperation::Free,
            work,
        )
        .unwrap();
        let chunk = WriteChunk::new(LobUnit::Bytes, &[], ledger, work).unwrap();
        assert_eq!(
            LobRequest::new(
                target(&handle, None),
                LobOperation::Write {
                    offset: LobOffset::new(LobUnit::GraphicUnits, 0).unwrap(),
                    chunk: &chunk,
                    truncate: false
                },
                work
            )
            .err()
            .unwrap()
            .kind(),
            Kind::InvalidInput
        );
    });
}

#[test]
fn borrowed_requests_recheck_current_chunk_and_column_policy_before_atomic_emit() {
    context(|ledger, original_work| {
        let handle = 1;
        let range = LobRange::new(
            LobOffset::new(LobUnit::GraphicUnits, 0).unwrap(),
            LobLength::new(LobUnit::GraphicUnits, 2).unwrap(),
        )
        .unwrap();
        let read = LobRequest::new(
            target(&handle, None),
            LobOperation::Read(range),
            original_work,
        )
        .unwrap();
        let column = LobRequest::new(
            target(&handle, Some((DescriptorRole::Columns, 1))),
            LobOperation::Length(LobUnit::Bytes),
            original_work,
        )
        .unwrap();
        let chunk = WriteChunk::new(LobUnit::Bytes, &[1, 2, 3, 4], ledger, original_work).unwrap();
        let write = LobRequest::new(
            target(&handle, Some((DescriptorRole::Markers, usize::MAX))),
            LobOperation::Write {
                offset: LobOffset::new(LobUnit::Bytes, 0).unwrap(),
                chunk: &chunk,
                truncate: false,
            },
            original_work,
        )
        .unwrap();
        let mut settings = crate::database::limits::LimitSettings::default();
        settings.set(Resource::ChunkBytes, 3);
        settings.set(Resource::Columns, 1);
        let mut session = WorkBudget::new(DatabaseLimits::new(settings).unwrap());
        let mut execution = session.execution();
        let mut work = execution.operation(&mut session).unwrap();
        // The same ordinal is allowed for Markers when only the Columns policy is smaller.
        let marker_column = LobRequest::new(
            target(&handle, Some((DescriptorRole::Markers, 1))),
            LobOperation::Length(LobUnit::Bytes),
            original_work,
        )
        .unwrap();
        marker_column.encoded_len(&mut work).unwrap();
        for request in [&read, &column, &write] {
            assert_eq!(
                request.encoded_len(&mut work).unwrap_err().kind(),
                Kind::Limit
            );
            let mut out = [0x55; 128];
            assert_eq!(
                request.encode_into(&mut out, &mut work).unwrap_err().kind(),
                Kind::Limit
            );
            assert!(out.iter().all(|b| *b == 0x55));
        }
    });
}

#[test]
fn final_work_admission_failure_leaves_caller_output_untouched() {
    context(|_, work| {
        let handle = 0;
        let request = LobRequest::new(target(&handle, None), LobOperation::Free, work).unwrap();
        let mut out = [0x55; 50];
        let before = work.used().0;
        request.encode_into(&mut out, work).unwrap();
        let cost = work.used().0 - before;
        // Builder and seven initialized CP slots, plus four passes over the 50-byte free frame.
        assert_eq!(
            cost,
            (size_of::<LobRequest<'_>>() + size_of::<[(u16, &[u8]); 7]>()) as u64 + 200
        );

        let mut settings = crate::database::limits::LimitSettings::default();
        // A fresh operation starts with one charged unit; cap=cost fails the final admission.
        settings.set(Resource::OperationWork, cost);
        let mut session = WorkBudget::new(DatabaseLimits::new(settings).unwrap());
        let mut execution = session.execution();
        let mut current = execution.operation(&mut session).unwrap();
        out.fill(0x55);
        assert_eq!(
            request
                .encode_into(&mut out, &mut current)
                .unwrap_err()
                .kind(),
            Kind::Limit
        );
        assert!(out.iter().all(|b| *b == 0x55));
    });
}

#[test]
fn native_owner_and_index_header_charges_include_actual_storage_until_last_drop() {
    use crate::database::limits::ENTRY_BYTES;
    context(|ledger, work| {
        let baseline = ledger.used().unwrap();
        {
            let chunk = WriteChunk::new(LobUnit::Bytes, &[1, 2], ledger, work).unwrap();
            assert_eq!(
                chunk.header_charge(),
                size_of::<WriteChunk>() as u64 + ENTRY_BYTES
            );
            let mut frame = [0u8; 46];
            frame[..4].copy_from_slice(&46u32.to_be_bytes());
            frame[6..8].copy_from_slice(&[0xe0, 4]);
            frame[16..20].copy_from_slice(&[0, 20, 0x28, 0]);
            frame[40..44].copy_from_slice(&6u32.to_be_bytes());
            frame[44..46].copy_from_slice(&[0x99, 0x99]);
            let raw = RawRegion::copy(RawBackingKind::Frame, &frame, ledger, work).unwrap();
            let envelope = ReplyEnvelope::parse(&raw, work).unwrap();
            let reply = LobReply::parse(envelope, LobUnit::Bytes, work).unwrap();
            let native =
                size_of::<LobReply>() + reply.records.capacity() * size_of::<RecordIndex>();
            assert_eq!(reply.metadata_charge(), native as u64 + ENTRY_BYTES);
        }
        assert_eq!(ledger.used().unwrap(), baseline);
    });
}
