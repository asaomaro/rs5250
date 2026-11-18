//! Independent LOB payload fixtures; these tests never create a remote locator capability.
use ts5250_hostserver::database::{
    cell::{RawBackingKind, RawRegion},
    error::DatabaseErrorKind as Error,
    limits::{DatabaseLimits, LimitSettings, OperationWork, Resource, RetainedLedger, WorkBudget},
    lob::{LobLength, LobOffset, LobRange, LobRecordKind as Shape, LobReply, LobUnit, WriteChunk},
    wire::ReplyEnvelope,
};
fn context<T>(
    limits: DatabaseLimits,
    f: impl FnOnce(&RetainedLedger, &mut OperationWork<'_>) -> T,
) -> T {
    let ledger = RetainedLedger::new(&limits);
    let mut session = WorkBudget::new(limits);
    let mut execution = session.execution();
    let mut work = execution.operation(&mut session).unwrap();
    f(&ledger, &mut work)
}
fn policy(resource: Resource, cap: u64) -> DatabaseLimits {
    let mut settings = LimitSettings::default();
    settings.set(resource, cap);
    if resource == Resource::ValueBytes {
        settings.set(Resource::ChunkBytes, cap);
    }
    if resource == Resource::ExpandedBytes {
        settings.set(Resource::RowBytes, cap.min(1048576));
        settings.set(Resource::ValueBytes, cap.min(1048576));
        settings.set(Resource::ChunkBytes, cap.min(65536));
    }
    DatabaseLimits::new(settings).unwrap()
}
fn envelope(
    cps: &[(u16, &[u8])],
    ledger: &RetainedLedger,
    work: &mut OperationWork<'_>,
) -> ReplyEnvelope {
    let length = 40 + cps.iter().map(|(_, p)| p.len() + 6).sum::<usize>();
    let mut frame = vec![0; length];
    frame[..4].copy_from_slice(&(length as u32).to_be_bytes());
    frame[6..8].copy_from_slice(&[0xe0, 4]);
    frame[16..20].copy_from_slice(&[0, 20, 0x28, 0]);
    let mut at = 40;
    for (cp, payload) in cps {
        frame[at..at + 4].copy_from_slice(&((payload.len() + 6) as u32).to_be_bytes());
        frame[at + 4..at + 6].copy_from_slice(&cp.to_be_bytes());
        frame[at + 6..at + 6 + payload.len()].copy_from_slice(payload);
        at += payload.len() + 6;
    }
    let raw = RawRegion::copy(RawBackingKind::Frame, &frame, ledger, work).unwrap();
    ReplyEnvelope::parse(&raw, work).unwrap()
}

#[test]
fn dimensions_check_units_bytes_and_end_without_inventing_request_end_cap() {
    let max = i32::MAX as u64;
    let range = LobRange::new(
        LobOffset::new(LobUnit::Bytes, max).unwrap(),
        LobLength::new(LobUnit::Bytes, max).unwrap(),
    )
    .unwrap();
    assert_eq!(range.end().units(), max * 2);
    assert_eq!(
        LobLength::new(LobUnit::GraphicUnits, i64::MAX as u64)
            .unwrap()
            .bytes(),
        u64::MAX - 1
    );
    assert_eq!(
        LobLength::new(LobUnit::GraphicUnits, u64::MAX)
            .unwrap_err()
            .kind(),
        Error::Overflow
    );
    assert_eq!(
        LobRange::new(
            LobOffset::new(LobUnit::Bytes, u64::MAX).unwrap(),
            LobLength::new(LobUnit::Bytes, 1).unwrap()
        )
        .unwrap_err()
        .kind(),
        Error::Overflow
    );
    assert_eq!(
        LobRange::new(
            LobOffset::new(LobUnit::Bytes, 0).unwrap(),
            LobLength::new(LobUnit::GraphicUnits, 0).unwrap()
        )
        .unwrap_err()
        .kind(),
        Error::InvalidInput
    );
}

#[test]
fn chunks_are_compact_paid_and_distinguish_body_from_prefixed_frame_cap() {
    context(policy(Resource::ValueBytes, 2), |ledger, work| {
        let baseline = ledger.used().unwrap();
        let chunk = WriteChunk::new(LobUnit::GraphicUnits, &[0x12, 0x34], ledger, work).unwrap();
        assert_eq!(chunk.payload(), &[0xff, 0xff, 0, 0, 0, 2, 0x12, 0x34]);
        assert_eq!(chunk.body(), &[0x12, 0x34]);
        assert_eq!(chunk.length().units(), 1);
        assert!(chunk.storage_capacity() >= 8);
        assert!(chunk.header_charge() > 0);
        assert!(ledger.used().unwrap().0 > baseline.0);
        drop(chunk);
        assert_eq!(ledger.used().unwrap(), baseline);
        assert_eq!(
            WriteChunk::new(LobUnit::Bytes, &[1, 2, 3], ledger, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        assert_eq!(
            WriteChunk::new(LobUnit::GraphicUnits, &[1], ledger, work)
                .unwrap_err()
                .kind(),
            Error::InvalidLength
        );
    });
    context(policy(Resource::FrameBytes, 7), |ledger, work| {
        assert_eq!(
            WriteChunk::new(LobUnit::Bytes, &[1, 2], ledger, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        assert_eq!(
            WriteChunk::new(LobUnit::Bytes, &[], ledger, work)
                .unwrap()
                .payload(),
            &[0xff, 0xff, 0, 0, 0, 0]
        );
    });
}

#[test]
fn records_keep_empty_zero_unknown_duplicates_tail_and_other_cp_order() {
    context(DatabaseLimits::default(), |ledger, work| {
        let env = envelope(
            &[
                (0x3810, &[0, 2]),
                (0x380f, &[]),
                (0x9999, &[0xaa]),
                (0x380f, &[0x12, 0x34, 0, 0, 0, 0, 0xbb]),
                (0x3810, &[0, 0, 0xcc]),
                (0x380f, &[0xab, 0xcd, 0, 0, 0, 2, 1, 2, 3, 4, 0xdd]),
                (0x3810, &[0, 4, 0, 0, 0, 7, 0xee]),
            ],
            ledger,
            work,
        );
        let reply = LobReply::parse(env, LobUnit::GraphicUnits, work).unwrap();
        assert_eq!(reply.record_count(), 7);
        assert_eq!(reply.record(0).unwrap().kind(), Shape::UnsupportedLength);
        assert_eq!(reply.record(0).unwrap().length_selector(), Some(2));
        assert_eq!(reply.record(0).unwrap().raw(), &[0, 2]);
        assert_eq!(reply.record(1).unwrap().kind(), Shape::EmptyData);
        assert_eq!(reply.record(1).unwrap().length(), None);
        assert_eq!(reply.record(2).unwrap().code_point(), 0x9999);
        assert_eq!(reply.record(2).unwrap().kind(), Shape::Other);
        let zero = reply.record(3).unwrap();
        assert_eq!(zero.kind(), Shape::Data);
        assert_eq!(zero.length().unwrap().units(), 0);
        assert_eq!(zero.body(), Some(&[][..]));
        assert_eq!(zero.tail(), Some(&[0xbb][..]));
        assert_eq!(reply.record(4).unwrap().length().unwrap().units(), 0);
        assert_eq!(reply.record(4).unwrap().tail(), Some(&[0xcc][..]));
        let data = reply.record(5).unwrap();
        assert_eq!(data.data_prefix(), Some(0xabcd));
        assert_eq!(data.length().unwrap().bytes(), 4);
        assert_eq!(data.body(), Some(&[1, 2, 3, 4][..]));
        assert_eq!(data.tail(), Some(&[0xdd][..]));
        assert_eq!(reply.record(6).unwrap().length().unwrap().units(), 7);
        assert_eq!(reply.record(6).unwrap().tail(), Some(&[0xee][..]));
        assert_eq!(reply.envelope().parameter_count(), 7);
        assert_eq!(reply.envelope().return_code(), 0);
    });
}

#[test]
fn total_length_i64_max_ignores_value_chunk_and_allocation_caps() {
    context(policy(Resource::ValueBytes, 1), |ledger, work| {
        let env = envelope(
            &[(
                0x3810,
                &[0, 8, 0x7f, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x99],
            )],
            ledger,
            work,
        );
        let reply = LobReply::parse(env, LobUnit::GraphicUnits, work).unwrap();
        assert_eq!(
            reply.record(0).unwrap().length().unwrap().units(),
            i64::MAX as u64
        );
        assert_eq!(reply.record(0).unwrap().tail(), Some(&[0x99][..]));
        reply.check_current_limits(work).unwrap();
        let absent = LobReply::parse(envelope(&[], ledger, work), LobUnit::Bytes, work).unwrap();
        assert_eq!(absent.record_count(), 0);
    });
}

#[test]
fn known_negative_and_short_structures_fail_without_inferred_lengths() {
    context(DatabaseLimits::default(), |ledger, work| {
        let cases: &[(u16, &[u8])] = &[
            (0x380f, &[0]),
            (0x380f, &[0, 0, 0, 0, 0]),
            (0x380f, &[0, 0, 0xff, 0xff, 0xff, 0xff]),
            (0x380f, &[0, 0, 0, 0, 0, 2, 1]),
            (0x3810, &[]),
            (0x3810, &[0]),
            (0x3810, &[0, 4, 0, 0, 0]),
            (0x3810, &[0, 8, 0, 0, 0, 0, 0, 0, 0]),
            (0x3810, &[0, 4, 0xff, 0xff, 0xff, 0xff]),
            (
                0x3810,
                &[0, 8, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
            ),
        ];
        for &(cp, payload) in cases {
            let baseline = ledger.used().unwrap();
            let env = envelope(&[(cp, payload)], ledger, work);
            assert_eq!(
                LobReply::parse(env, LobUnit::Bytes, work)
                    .unwrap_err()
                    .kind(),
                Error::InvalidLength
            );
            assert_eq!(ledger.used().unwrap(), baseline);
        }
        // The same physical span is complete in byte units and short in graphic units.
        let payload = [0, 0, 0, 0, 0, 2, 1, 2];
        LobReply::parse(
            envelope(&[(0x380f, &payload)], ledger, work),
            LobUnit::Bytes,
            work,
        )
        .unwrap();
        assert_eq!(
            LobReply::parse(
                envelope(&[(0x380f, &payload)], ledger, work),
                LobUnit::GraphicUnits,
                work
            )
            .unwrap_err()
            .kind(),
            Error::InvalidLength
        );
    });
}

#[test]
fn current_policy_rechecks_chunk_extent_and_complete_frame_not_only_view() {
    let (chunk, reply) = context(DatabaseLimits::default(), |ledger, work| {
        let chunk = WriteChunk::new(LobUnit::Bytes, &[1, 2], ledger, work).unwrap();
        let reply = LobReply::parse(
            envelope(&[(0x380f, &[0, 0, 0, 0, 0, 2, 1, 2])], ledger, work),
            LobUnit::Bytes,
            work,
        )
        .unwrap();
        (chunk, reply)
    });
    context(policy(Resource::ChunkBytes, 1), |_, work| {
        assert_eq!(
            chunk.check_current_limits(work).unwrap_err().kind(),
            Error::Limit
        );
        assert_eq!(
            reply.check_current_limits(work).unwrap_err().kind(),
            Error::Limit
        );
    });
    context(policy(Resource::FrameBytes, 53), |_, work| {
        chunk.check_current_limits(work).unwrap();
        assert_eq!(
            reply.check_current_limits(work).unwrap_err().kind(),
            Error::Limit
        );
    });
}

#[test]
fn retained_reply_owns_original_backing_and_all_debug_display_are_redacted() {
    context(DatabaseLimits::default(), |ledger, work| {
        let baseline = ledger.used().unwrap();
        let chunk = WriteChunk::new(LobUnit::Bytes, b"SECRET", ledger, work).unwrap();
        let reply = LobReply::parse(
            envelope(&[(0x380f, b"\0\0\0\0\0\x06SECRET")], ledger, work),
            LobUnit::Bytes,
            work,
        )
        .unwrap();
        assert!(reply.metadata_charge() > 0);
        let record = reply.record(0).unwrap();
        assert_eq!(record.body(), Some(&b"SECRET"[..]));
        for debug in [
            format!("{chunk:?}"),
            format!("{chunk}"),
            format!("{reply:?}"),
            format!("{reply}"),
            format!("{record:?}"),
            format!("{record}"),
        ] {
            assert!(!debug.contains("SECRET"));
            assert!(debug.contains("REDACTED"));
        }
        drop(reply);
        drop(chunk);
        assert_eq!(ledger.used().unwrap(), baseline);
    });
}

#[test]
fn initial_graphic_data_admission_caps_four_bytes_separately_from_two_units() {
    let payload = [0x12, 0x34, 0, 0, 0, 2, 1, 2, 3, 4];
    context(policy(Resource::ChunkBytes, 3), |ledger, work| {
        let baseline = ledger.used().unwrap();
        let env = envelope(&[(0x380f, &payload)], ledger, work);
        assert_eq!(
            LobReply::parse(env, LobUnit::GraphicUnits, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        assert_eq!(ledger.used().unwrap(), baseline);
    });
    context(policy(Resource::ChunkBytes, 4), |ledger, work| {
        let env = envelope(&[(0x380f, &payload)], ledger, work);
        let reply = LobReply::parse(env, LobUnit::GraphicUnits, work).unwrap();
        assert_eq!(reply.record(0).unwrap().length().unwrap().units(), 2);
        assert_eq!(reply.record(0).unwrap().body(), Some(&[1, 2, 3, 4][..]));
    });
}

#[test]
fn rle_reply_uses_logical_lob_data_and_keeps_expanded_capacity_admission() {
    use ts5250_hostserver::database::rle::{self, ReplyCompression};
    let reply = context(DatabaseLimits::default(), |ledger, work| {
        let plain = envelope(
            &[
                (0x380f, &[0x12, 0x34, 0, 0, 0, 2, 1, 2, 3, 4]),
                (0x3810, &[0, 4, 0, 0, 0, 2]),
            ],
            ledger,
            work,
        );
        let logical = &plain.logical_raw().expose()[40..];
        let mut encoded = vec![0; rle::encoded_len(logical, work).unwrap()];
        rle::encode_into(logical, &mut encoded, work).unwrap();
        let wrapper_length = 4 + encoded.len();
        let length = 46 + wrapper_length;
        let mut physical = vec![0; length];
        physical[..4].copy_from_slice(&(length as u32).to_be_bytes());
        physical[6..8].copy_from_slice(&[0xe0, 4]);
        physical[16..20].copy_from_slice(&[0, 20, 0x28, 0]);
        physical[24] = 0x80;
        physical[40..44].copy_from_slice(&((wrapper_length + 6) as u32).to_be_bytes());
        physical[44..46].copy_from_slice(&[0x38, 0x32]);
        physical[46..50].copy_from_slice(&(logical.len() as u32).to_be_bytes());
        physical[50..].copy_from_slice(&encoded);
        let raw = RawRegion::copy(RawBackingKind::Frame, &physical, ledger, work).unwrap();
        let env = ReplyEnvelope::parse_with_compression(&raw, ReplyCompression::Rle, work).unwrap();
        assert_ne!(env.compression_word() & 0x80000000, 0);
        let reply = LobReply::parse(env, LobUnit::GraphicUnits, work).unwrap();
        assert_eq!(reply.record_count(), 2);
        assert_eq!(reply.record(0).unwrap().body(), Some(&[1, 2, 3, 4][..]));
        assert_eq!(reply.record(1).unwrap().length().unwrap().units(), 2);
        reply
    });
    let expanded = reply.envelope().logical_raw().len();
    context(
        policy(Resource::ExpandedBytes, (expanded - 1) as u64),
        |_, work| {
            assert_eq!(
                reply.check_current_limits(work).unwrap_err().kind(),
                Error::Limit
            );
        },
    );
}
