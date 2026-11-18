//! Independent fixed-frame/LLCP fixtures; no Java, host, transport, or operation-specific SQL interpretation.
use std::{mem::size_of, num::NonZeroU32};
use ts5250_hostserver::database::{
    cell::{RawBackingKind as Backing, RawRegion},
    error::DatabaseErrorKind as Error,
    limits::{
        DatabaseLimits, ENTRY_BYTES, LEDGER_BYTES, OperationWork, Resource, RetainedLedger,
        WorkBudget,
    },
    wire::{OwnedRequest, ReplyEnvelope, RequestFields, RequestPlan},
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
fn fields() -> RequestFields {
    RequestFields {
        attributes: 0x1234,
        instance: 0x0102_0304,
        function_id: 0x180B,
        bitmap: 0x0102_0304,
        rpb: 0x1122,
        based_on_ors: 0x3344,
        descriptor: 0x5566,
    }
}
fn hex(text: &str) -> Vec<u8> {
    text.split_ascii_whitespace()
        .map(|byte| u8::from_str_radix(byte, 16).unwrap())
        .collect()
}
/// A fixture-only frame writer independent from both common and SQL production emitters.
fn reply(parameters: &[(u16, &[u8])]) -> Vec<u8> {
    let mut frame = vec![0; 40];
    frame[4..8].copy_from_slice(&[0xAB, 0xCD, 0xE0, 0x04]);
    frame[8..16].copy_from_slice(&[0x11, 0x22, 0x33, 0x44, 0xAA, 0xBB, 0xCC, 0xDD]);
    frame[16..20].copy_from_slice(&[0, 20, 0x28, 0]);
    frame[20..40].copy_from_slice(&[
        0x80, 2, 0xAA, 0xBB, 0x12, 0x34, 0x56, 0x78, 0xCC, 0xDD, 0x43, 0x21, 0xEE, 0xFF, 0, 2,
        0xFF, 0xFF, 0xFC, 0xD1,
    ]);
    for &(code, payload) in parameters {
        frame.extend_from_slice(&((payload.len() + 6) as u32).to_be_bytes());
        frame.extend_from_slice(&code.to_be_bytes());
        frame.extend_from_slice(payload);
    }
    let length = frame.len() as u32;
    frame[..4].copy_from_slice(&length.to_be_bytes());
    frame
}
fn frame_with_body(body: &[u8]) -> Vec<u8> {
    let mut frame = reply(&[]);
    frame.extend_from_slice(body);
    let length = frame.len() as u32;
    frame[..4].copy_from_slice(&length.to_be_bytes());
    frame
}

#[test]
fn request_literal_oracle_fixes_common20_sql20_bitmap_reserved_rpb_and_ordered_cp() {
    let expected = hex("00 00 00 3D 12 34 E0 04 01 02 03 04 00 00 00 00 00 14 18 0B
        01 02 03 04 00 00 00 00 11 22 11 22 33 44 11 22 55 66 00 03
        00 00 00 08 38 07 A1 B2 00 00 00 06 FE ED 00 00 00 07 38 07 C3");
    context(DatabaseLimits::default(), |ledger, work| {
        let parameters: [(u16, &[u8]); 3] =
            [(0x3807, &[0xA1, 0xB2]), (0xFEED, &[]), (0x3807, &[0xC3])];
        let plan = RequestPlan::new(fields(), &parameters, work).unwrap();
        assert_eq!(plan.encoded_len(work).unwrap(), 61);
        let mut out = [0xA5; 65];
        assert_eq!(plan.encode_into(&mut out, work).unwrap(), 61);
        assert_eq!(&out[..61], expected);
        assert_eq!(&out[61..], &[0xA5; 4]);
        let owned = plan.encode_owned(ledger, work).unwrap();
        assert_eq!(owned.expose(), expected);
        assert_eq!(owned.correlation(), 0);
        assert_eq!(
            owned.charge(),
            (size_of::<OwnedRequest>() + owned.storage_capacity()) as u64 + ENTRY_BYTES
        );
        assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES + owned.charge(), 1));
    });
    context(DatabaseLimits::default(), |_ledger, work| {
        let fields = RequestFields {
            bitmap: u32::MAX,
            rpb: u16::MAX,
            ..RequestFields::default()
        };
        let plan = RequestPlan::new(fields, &[], work).unwrap();
        let mut out = [0xA5; 42];
        plan.encode_into(&mut out, work).unwrap();
        assert_eq!(&out[..4], &[0, 0, 0, 40]);
        assert_eq!(&out[16..18], &[0, 20]);
        assert_eq!(&out[20..28], &[0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0]);
        assert_eq!(&out[28..32], &[0xFF; 4]);
        assert_eq!(&out[34..36], &[0xFF; 2]);
        assert_eq!(&out[38..40], &[0, 0]);
        assert_eq!(&out[40..], &[0xA5; 2]);
    });
}

#[test]
fn request_correlation_patch_is_nonzero_once_and_cannot_modify_any_other_byte() {
    let mut owned = context(DatabaseLimits::default(), |ledger, work| {
        RequestPlan::new(fields(), &[], work)
            .unwrap()
            .encode_owned(ledger, work)
            .unwrap()
    });
    let before = owned.expose().to_vec();
    let mut settings = DatabaseLimits::default().settings();
    settings.set(Resource::OperationWork, 4);
    context(DatabaseLimits::new(settings).unwrap(), |_ledger, work| {
        assert_eq!(
            owned
                .bind_correlation(NonZeroU32::new(1).unwrap(), work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        assert_eq!(owned.expose(), before);
        assert_eq!(owned.correlation(), 0);
    });
    context(DatabaseLimits::default(), |_ledger, work| {
        owned
            .bind_correlation(NonZeroU32::new(0x89AB_CDEF).unwrap(), work)
            .unwrap();
        assert_eq!(&owned.expose()[..12], &before[..12]);
        assert_eq!(&owned.expose()[12..16], &[0x89, 0xAB, 0xCD, 0xEF]);
        assert_eq!(&owned.expose()[16..], &before[16..]);
        let bound = owned.expose().to_vec();
        assert_eq!(
            owned
                .bind_correlation(NonZeroU32::new(2).unwrap(), work)
                .unwrap_err()
                .kind(),
            Error::Busy
        );
        assert_eq!(owned.expose(), bound);
    });
}

#[test]
fn request_count_frame_output_work_and_retention_fail_before_mutating_output() {
    context(DatabaseLimits::default(), |_ledger, work| {
        let plan = RequestPlan::new(fields(), &[], work).unwrap();
        for short in 0..40 {
            let mut out = [0xA5; 44];
            assert_eq!(
                plan.encode_into(&mut out[..short], work)
                    .unwrap_err()
                    .kind(),
                Error::OutputTooSmall
            );
            assert_eq!(out, [0xA5; 44]);
        }
    });
    let mut settings = DatabaseLimits::default().settings();
    settings.set(Resource::OperationWork, 90);
    context(DatabaseLimits::new(settings).unwrap(), |_ledger, work| {
        let plan = RequestPlan::new(fields(), &[], work).unwrap();
        let mut out = [0xA5; 44];
        assert_eq!(
            plan.encode_into(&mut out, work).unwrap_err().kind(),
            Error::Limit
        );
        assert_eq!(out, [0xA5; 44]);
    });
    context(policy(1024), |ledger, work| {
        let plan = RequestPlan::new(fields(), &[], work).unwrap();
        let occupied = ledger
            .lease(1024 - LEDGER_BYTES as usize - ENTRY_BYTES as usize, 1)
            .unwrap();
        let before = ledger.used().unwrap();
        assert_eq!(
            plan.encode_owned(ledger, work).unwrap_err().kind(),
            Error::Limit
        );
        assert_eq!(ledger.used().unwrap(), before);
        drop(occupied);
    });
    let mut settings = policy(8192).settings();
    settings.set(Resource::LogicalCodepoints, 2);
    context(DatabaseLimits::new(settings).unwrap(), |_ledger, work| {
        let parameters: [(u16, &[u8]); 3] = [(1, &[]), (1, &[]), (1, &[])];
        assert_eq!(
            RequestPlan::new(fields(), &parameters, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
    });
    context(policy(8192), |_ledger, work| {
        let data = [0; 467];
        assert_eq!(
            RequestPlan::new(fields(), &[(1, &data)], work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
    });
    let mut settings = DatabaseLimits::default().settings();
    settings.set(Resource::OperationWork, 240);
    context(DatabaseLimits::new(settings).unwrap(), |ledger, work| {
        let plan = RequestPlan::new(fields(), &[], work).unwrap();
        assert_eq!(
            plan.encode_owned(ledger, work).unwrap_err().kind(),
            Error::Limit
        );
        assert!(work.used().0 > 160);
        assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
    });
}

#[test]
fn reply_keeps_all_cp_entries_unknown_bits_signed_rc_and_opaque_return_function() {
    context(policy(8192), |ledger, work| {
        let payload = [0xA5; 200];
        let bytes = reply(&[(0x3807, &payload), (0x3807, &[]), (0xFFFF, &[0xFF])]);
        let raw = RawRegion::copy(Backing::Frame, &bytes, ledger, work).unwrap();
        let envelope = ReplyEnvelope::parse(&raw, work).unwrap();
        assert_eq!(envelope.header().server_id(), 0xE004);
        assert_eq!(envelope.header().request_id(), 0x2800);
        assert_eq!(envelope.header().template_length(), 20);
        assert_eq!(envelope.header().attributes(), 0xABCD);
        assert_eq!(envelope.header().correlation(), 0xAABB_CCDD);
        assert_eq!(envelope.flags(), 0x8002);
        assert_eq!(envelope.compression_word(), 0x1234_5678);
        assert_eq!(envelope.return_data_function_id_opaque(), 0x4321);
        assert_eq!(envelope.error_class(), 2);
        assert_eq!(envelope.return_code_bits(), 0xFFFF_FCD1);
        assert_eq!(envelope.return_code(), -815);
        assert_eq!(envelope.template(), &bytes[20..40]);
        assert_eq!(envelope.raw().expose(), bytes);
        assert_eq!(envelope.parameter_count(), 3);
        let minimum_index_entry = size_of::<u16>() + 2 * size_of::<usize>();
        assert!(
            envelope.index_charge()
                >= (size_of::<ReplyEnvelope>() + 3 * minimum_index_entry) as u64 + ENTRY_BYTES
        );
        let codes: Vec<_> = envelope.parameters().map(|cp| cp.code_point()).collect();
        assert_eq!(codes, [0x3807, 0x3807, 0xFFFF]);
        assert_eq!(envelope.parameter(0).unwrap().expose(), &payload);
        assert!(envelope.parameter(1).unwrap().expose().is_empty());
        assert_eq!(envelope.parameter(2).unwrap().expose(), &[0xFF]);
        assert!(envelope.parameter(3).is_none());
        let record = envelope.retain_parameter(0, work).unwrap().unwrap();
        assert_eq!(record.expose(), &payload);
        assert_eq!(record.slice(0, 200, work).unwrap_err().kind(), Error::Limit);
        assert!(envelope.retain_parameter(3, work).unwrap().is_none());
    });
}

#[test]
fn reply_rejects_all_structural_tails_identity_template_and_llcp_boundaries() {
    context(DatabaseLimits::default(), |ledger, work| {
        let empty = reply(&[]);
        for end in 0..40 {
            let raw = RawRegion::copy(Backing::Frame, &empty[..end], ledger, work).unwrap();
            let before = ledger.used().unwrap();
            assert_eq!(
                ReplyEnvelope::parse(&raw, work).unwrap_err().kind(),
                Error::InvalidFrame
            );
            assert_eq!(ledger.used().unwrap(), before);
        }
        let mut cases = Vec::new();
        let mut extra = empty.clone();
        extra.push(0);
        cases.push((extra, Error::InvalidFrame));
        let mut service = empty.clone();
        service[7] = 8;
        cases.push((service, Error::UnexpectedReply));
        let mut identity = empty.clone();
        identity[19] = 1;
        cases.push((identity, Error::UnexpectedReply));
        let mut template = empty.clone();
        template[17] = 0;
        cases.push((template, Error::InvalidFrame));
        let mut template21 = frame_with_body(&[0]);
        template21[17] = 21;
        cases.push((template21, Error::InvalidFrame));
        for size in 1..6 {
            cases.push((frame_with_body(&[0; 5][..size]), Error::InvalidFrame));
        }
        for ll in [0u32, 1, 5, 7, u32::MAX] {
            let mut cp = [0; 6];
            cp[..4].copy_from_slice(&ll.to_be_bytes());
            cases.push((frame_with_body(&cp), Error::InvalidFrame));
        }
        cases.push((
            frame_with_body(&[0, 0, 0, 6, 0xFE, 0xED, 0xA5]),
            Error::InvalidFrame,
        ));
        for (bytes, expected) in cases {
            let raw = RawRegion::copy(Backing::Frame, &bytes, ledger, work).unwrap();
            let before = ledger.used().unwrap();
            assert_eq!(
                ReplyEnvelope::parse(&raw, work).unwrap_err().kind(),
                expected
            );
            assert_eq!(ledger.used().unwrap(), before);
            assert_eq!(raw.expose(), bytes);
        }
    });
}

#[test]
fn all_compressed_or_vlf_headers_are_explicitly_unsupported_without_guessing_algorithm() {
    context(DatabaseLimits::default(), |ledger, work| {
        for (flags, compression) in [
            (1u16, 0u32),
            (0x8003, 0x12345678),
            (0, 0x80000000),
            (2, u32::MAX),
        ] {
            let mut bytes = reply(&[]);
            bytes[20..22].copy_from_slice(&flags.to_be_bytes());
            bytes[24..28].copy_from_slice(&compression.to_be_bytes());
            let raw = RawRegion::copy(Backing::Frame, &bytes, ledger, work).unwrap();
            assert_eq!(
                ReplyEnvelope::parse(&raw, work).unwrap_err().kind(),
                Error::UnsupportedCompression
            );
        }
        // A CP number by itself is not a negotiated compression algorithm.
        let bytes = reply(&[(0x3832, &[0xA5])]);
        let raw = RawRegion::copy(Backing::Frame, &bytes, ledger, work).unwrap();
        let envelope = ReplyEnvelope::parse(&raw, work).unwrap();
        assert_eq!(envelope.parameter(0).unwrap().expose(), &[0xA5]);
    });
}

#[test]
fn envelope_index_raw_and_retained_records_drop_independently_and_do_not_count_receive_frames() {
    context(policy(8192), |ledger, work| {
        work.frame(1).unwrap();
        let raw = RawRegion::copy(
            Backing::Frame,
            &reply(&[(1, b"PRIVATE_CANARY")]),
            ledger,
            work,
        )
        .unwrap();
        let (backing, root) = raw.charges();
        let envelope = ReplyEnvelope::parse(&raw, work).unwrap();
        let view = envelope.raw().charges().1;
        let index = envelope.index_charge();
        let handle = envelope.handle_charge();
        assert_eq!(handle, size_of::<ReplyEnvelope>() as u64 + ENTRY_BYTES);
        assert_eq!(work.used().1, 1);
        assert_eq!(
            ledger.used().unwrap(),
            (LEDGER_BYTES + backing + root + view + index + handle, 5)
        );
        let record = envelope.retain_parameter(0, work).unwrap().unwrap();
        let retained = record.charges().1;
        drop(raw);
        assert_eq!(
            ledger.used().unwrap(),
            (LEDGER_BYTES + backing + view + index + handle + retained, 5)
        );
        drop(envelope);
        assert_eq!(
            ledger.used().unwrap(),
            (LEDGER_BYTES + backing + retained, 2)
        );
        assert_eq!(record.expose(), b"PRIVATE_CANARY");
        drop(record);
        assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
    });
}

#[test]
fn cp_count_index_retention_and_parse_work_failures_leave_original_raw_alive() {
    let bytes = reply(&[(1, &[]), (1, &[]), (0xFFFF, &[])]);
    let mut settings = DatabaseLimits::default().settings();
    settings.set(Resource::LogicalCodepoints, 2);
    context(DatabaseLimits::new(settings).unwrap(), |ledger, work| {
        let raw = RawRegion::copy(Backing::Frame, &bytes, ledger, work).unwrap();
        let before = ledger.used().unwrap();
        assert_eq!(
            ReplyEnvelope::parse(&raw, work).unwrap_err().kind(),
            Error::Limit
        );
        assert_eq!(ledger.used().unwrap(), before);
    });
    context(policy(1024), |ledger, work| {
        let raw = RawRegion::copy(Backing::Frame, &bytes, ledger, work).unwrap();
        let baseline = ledger.used().unwrap();
        let occupied = ledger
            .lease(1024 - baseline.0 as usize - ENTRY_BYTES as usize, 1)
            .unwrap();
        let before = ledger.used().unwrap();
        assert_eq!(
            ReplyEnvelope::parse(&raw, work).unwrap_err().kind(),
            Error::Limit
        );
        assert_eq!(ledger.used().unwrap(), before);
        assert_eq!(raw.expose(), bytes);
        drop(occupied);
        assert!(ReplyEnvelope::parse(&raw, work).is_ok());
    });
    let (ledger, raw) = context(DatabaseLimits::default(), |ledger, work| {
        (
            ledger.clone(),
            RawRegion::copy(Backing::Frame, &bytes, ledger, work).unwrap(),
        )
    });
    let before = ledger.used().unwrap();
    let mut settings = DatabaseLimits::default().settings();
    settings.set(Resource::OperationWork, 64);
    context(DatabaseLimits::new(settings).unwrap(), |_ledger, work| {
        assert_eq!(
            ReplyEnvelope::parse(&raw, work).unwrap_err().kind(),
            Error::Limit
        );
        assert_eq!(raw.expose(), bytes);
    });
    assert_eq!(ledger.used().unwrap(), before);
    let (ledger, raw, native_index_work, record_header_work) =
        context(DatabaseLimits::default(), |ledger, work| {
            let raw = RawRegion::copy(Backing::Frame, &bytes, ledger, work).unwrap();
            let envelope = ReplyEnvelope::parse(&raw, work).unwrap();
            let native_index = envelope.index_charge() - ENTRY_BYTES;
            let record_header = raw.charges().1 - ENTRY_BYTES;
            drop(envelope);
            (ledger.clone(), raw, native_index, record_header)
        });
    // Admit both parse traversals and the actual native index, then fail exactly before retaining its raw view.
    let budget = 1 + 2 * bytes.len() as u64 + native_index_work + record_header_work - 1;
    let mut settings = DatabaseLimits::default().settings();
    settings.set(Resource::OperationWork, budget);
    let before = ledger.used().unwrap();
    context(DatabaseLimits::new(settings).unwrap(), |_ledger, work| {
        assert_eq!(
            ReplyEnvelope::parse(&raw, work).unwrap_err().kind(),
            Error::Limit
        );
        assert_eq!(raw.expose(), bytes);
    });
    assert_eq!(ledger.used().unwrap(), before);
}

#[test]
fn empty_frame_and_wire_owner_formatting_are_explicit_and_non_leaking() {
    context(DatabaseLimits::default(), |ledger, work| {
        let empty = RawRegion::copy(Backing::Frame, &reply(&[]), ledger, work).unwrap();
        let envelope = ReplyEnvelope::parse(&empty, work).unwrap();
        assert_eq!(envelope.parameter_count(), 0);
        assert!(envelope.parameters().next().is_none());
        let parameters: [(u16, &[u8]); 1] = [(0x3807, b"PRIVATE_CANARY")];
        let plan = RequestPlan::new(fields(), &parameters, work).unwrap();
        let request = plan.encode_owned(ledger, work).unwrap();
        let raw = RawRegion::copy(Backing::Frame, &reply(&parameters), ledger, work).unwrap();
        let envelope = ReplyEnvelope::parse(&raw, work).unwrap();
        let cp = envelope.parameter(0).unwrap();
        for printed in [
            format!("{plan:?} {plan}"),
            format!("{request:?} {request}"),
            format!("{envelope:?} {envelope}"),
            format!("{cp:?} {cp}"),
        ] {
            assert!(!printed.contains("PRIVATE_CANARY"));
            assert!(printed.contains("redacted"));
        }
        assert_eq!(Error::InvalidFrame.code(), "invalid_frame");
        assert_eq!(Error::UnexpectedReply.code(), "unexpected_reply");
        assert_eq!(
            Error::UnsupportedCompression.code(),
            "unsupported_compression"
        );
    });
}

#[test]
fn frame_subregion_origins_and_all_signed_rc_bits_preserve_exact_boundaries() {
    context(policy(8192), |ledger, work| {
        let frame = reply(&[(0xFFFF, &[1, 2, 3, 4])]);
        let mut container = vec![0xA5; 3];
        container.extend_from_slice(&frame);
        container.extend_from_slice(&[0xCC; 2]);
        let original = RawRegion::copy(Backing::Frame, &container, ledger, work).unwrap();
        let frame_view = original.slice(3, frame.len(), work).unwrap();
        let envelope = ReplyEnvelope::parse(&frame_view, work).unwrap();
        assert_eq!(envelope.parameter(0).unwrap().expose(), &[1, 2, 3, 4]);
        let retained = envelope.retain_parameter(0, work).unwrap().unwrap();
        assert_eq!(retained.expose(), &[1, 2, 3, 4]);
        assert_eq!(original.expose(), container);
        for (bits, signed) in [
            (0u32, 0i32),
            (0x7FFF_FFFF, i32::MAX),
            (0x8000_0000, i32::MIN),
            (u32::MAX, -1),
        ] {
            let mut bytes = reply(&[]);
            bytes[34..36].copy_from_slice(&u16::MAX.to_be_bytes());
            bytes[36..40].copy_from_slice(&bits.to_be_bytes());
            let raw = RawRegion::copy(Backing::Frame, &bytes, ledger, work).unwrap();
            let envelope = ReplyEnvelope::parse(&raw, work).unwrap();
            assert_eq!(envelope.error_class(), u16::MAX);
            assert_eq!(
                (envelope.return_code_bits(), envelope.return_code()),
                (bits, signed)
            );
        }
    });
}

#[test]
fn retained_parameter_admits_complete_actual_backing_under_the_current_kind_policy() {
    for (kind, resource) in [
        (Backing::Frame, Resource::FrameBytes),
        (Backing::Expanded, Resource::ExpandedBytes),
    ] {
        let (envelope, ledger, capacity) = context(DatabaseLimits::default(), |ledger, work| {
            let bytes = reply(&[(0xffff, &[0x5a; 50])]);
            assert_eq!(bytes.len(), 96);
            let mut storage = Vec::with_capacity(256);
            storage.extend_from_slice(&bytes);
            let capacity = storage.capacity() as u64;
            let raw = RawRegion::from_owned(kind, storage, ledger, work).unwrap();
            (
                ReplyEnvelope::parse(&raw, work).unwrap(),
                ledger.clone(),
                capacity,
            )
        });
        for cap in [64, 128, capacity] {
            let mut settings = DatabaseLimits::default().settings();
            settings.set(resource, cap);
            settings.set(Resource::RowBytes, 64);
            settings.set(Resource::ValueBytes, 2);
            settings.set(Resource::ChunkBytes, 2);
            context(DatabaseLimits::new(settings).unwrap(), |_, work| {
                let baseline = ledger.used().unwrap();
                if cap < capacity {
                    assert_eq!(
                        envelope.retain_parameter(0, work).unwrap_err().kind(),
                        Error::Limit
                    );
                    assert_eq!(ledger.used().unwrap(), baseline);
                } else {
                    let record = envelope.retain_parameter(0, work).unwrap().unwrap();
                    assert_eq!(record.expose(), &[0x5a; 50]);
                    drop(record);
                    assert_eq!(ledger.used().unwrap(), baseline);
                }
                assert!(envelope.retain_parameter(1, work).unwrap().is_none());
            });
        }
    }
}
