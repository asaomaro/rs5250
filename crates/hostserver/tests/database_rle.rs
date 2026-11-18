//! Independent synthetic RLE records and SQL wrapper boundaries; no host, ACS, Java or Node is needed.
use std::{mem::size_of, num::NonZeroU32};
use ts5250_hostserver::database::{
    attributes::AttributeReply,
    cell::{RawBackingKind, RawRegion},
    diagnostic::{DiagnosticRef, DiagnosticReply},
    error::DatabaseErrorKind as Error,
    limits::{
        DatabaseLimits, ENTRY_BYTES, LEDGER_BYTES, OperationWork, Resource, RetainedLedger,
        WorkBudget,
    },
    rle::{self, ReplyCompression, RequestCompression, RequestPolicy},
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
fn policy() -> RequestPolicy {
    RequestPolicy {
        request: RequestCompression::Rle,
        reply: ReplyCompression::None,
    }
}
fn cp(code: u16, payload: &[u8]) -> Vec<u8> {
    let mut bytes = ((payload.len() + 6) as u32).to_be_bytes().to_vec();
    bytes.extend_from_slice(&code.to_be_bytes());
    bytes.extend_from_slice(payload);
    bytes
}
fn header(length: usize) -> Vec<u8> {
    let mut bytes = vec![0; 40];
    bytes[..4].copy_from_slice(&(length as u32).to_be_bytes());
    bytes[4..8].copy_from_slice(&[0xab, 0xcd, 0xe0, 4]);
    bytes[8..16].copy_from_slice(&[1, 2, 3, 4, 0x11, 0x22, 0x33, 0x44]);
    bytes[16..20].copy_from_slice(&[0, 20, 0x28, 0]);
    bytes[20..22].copy_from_slice(&0x4002u16.to_be_bytes());
    bytes[24..28].copy_from_slice(&0x8000_1234u32.to_be_bytes());
    bytes[30..32].copy_from_slice(&0xaabbu16.to_be_bytes());
    bytes[34..36].copy_from_slice(&2u16.to_be_bytes());
    bytes[36..40].copy_from_slice(&(-701i32).to_be_bytes());
    bytes
}
fn compressed(declared: usize, encoded: &[u8]) -> Vec<u8> {
    let mut payload = (declared as u32).to_be_bytes().to_vec();
    payload.extend_from_slice(encoded);
    let body = cp(0x3832, &payload);
    let mut bytes = header(40 + body.len());
    bytes.extend_from_slice(&body);
    bytes
}
fn literal_stream(bytes: &[u8]) -> Vec<u8> {
    let mut encoded = Vec::new();
    for &byte in bytes {
        encoded.push(byte);
        if byte == 0x1b {
            encoded.push(byte);
        }
    }
    encoded
}
fn parsed(bytes: &[u8], ledger: &RetainedLedger, work: &mut OperationWork<'_>) -> ReplyEnvelope {
    let raw = RawRegion::copy(RawBackingKind::Frame, bytes, ledger, work).unwrap();
    ReplyEnvelope::parse_with_compression(&raw, ReplyCompression::Rle, work).unwrap()
}
fn canonical(
    payload: &[u8],
    ledger: &RetainedLedger,
    work: &mut OperationWork<'_>,
) -> OwnedRequest {
    let fields = RequestFields {
        attributes: 0xabcd,
        instance: 0x01020304,
        function_id: 0x1803,
        bitmap: 0x8a5c_1234,
        rpb: 7,
        based_on_ors: 9,
        descriptor: 11,
    };
    RequestPlan::new(fields, &[(0x7ffe, payload)], work)
        .unwrap()
        .encode_owned(ledger, work)
        .unwrap()
}
fn selected(
    request: &OwnedRequest,
    policy: RequestPolicy,
    work: &mut OperationWork<'_>,
) -> Vec<u8> {
    let encoding = request.encoding(policy, work).unwrap();
    let length = encoding.encoded_len(work).unwrap();
    let mut bytes = vec![0xa5; length + 1];
    assert_eq!(encoding.encode_into(&mut bytes, work).unwrap(), length);
    assert_eq!(bytes.pop(), Some(0xa5));
    bytes
}

#[test]
fn literal_escape_pair_boundaries_and_maximum_run_have_literal_oracles() {
    context(DatabaseLimits::default(), |_ledger, work| {
        for (input, expected) in [
            (vec![], vec![]),
            (vec![0x1b], vec![0x1b, 0x1b]),
            (vec![0x11, 0x1b, 0x22], vec![0x11, 0x1b, 0x1b, 0x22]),
            ([0x11, 0x22].repeat(4), [0x11, 0x22].repeat(4)),
            ([0x11, 0x22].repeat(5), vec![0x1b, 0x11, 0x22, 0, 5]),
            (
                [0x11, 0x22].repeat(65536),
                vec![0x1b, 0x11, 0x22, 0xff, 0xff, 0x11, 0x22],
            ),
        ] {
            assert_eq!(rle::encoded_len(&input, work).unwrap(), expected.len());
            let mut out = vec![0xa5; expected.len() + 1];
            assert_eq!(
                rle::encode_into(&input, &mut out, work).unwrap(),
                expected.len()
            );
            assert_eq!(&out[..expected.len()], expected.as_slice());
            assert_eq!(out[expected.len()], 0xa5);
            let mut decoded = vec![0xa5; input.len() + 1];
            assert_eq!(
                rle::decode_into(&expected, input.len(), &mut decoded, work).unwrap(),
                input.len()
            );
            assert_eq!(&decoded[..input.len()], input.as_slice());
            assert_eq!(decoded[input.len()], 0xa5);
        }
        let mut output = [0xa5; 7];
        assert_eq!(
            rle::decode_into(&[0x1b, 0x11, 0x1b, 0, 3], 6, &mut output, work).unwrap(),
            6
        );
        assert_eq!(output, [0x11, 0x1b, 0x11, 0x1b, 0x11, 0x1b, 0xa5]);
        assert_eq!(
            rle::decoded_len(&[0x1b, 0x11, 0x22, 0, 0], work).unwrap(),
            0
        );
        assert_eq!(
            rle::decode_into(&[0x1b, 0x11, 0x22, 0, 0], 0, &mut output, work).unwrap(),
            0
        );
    });
}

#[test]
fn truncated_underfilled_overfilled_and_short_outputs_are_atomic() {
    context(DatabaseLimits::default(), |_ledger, work| {
        for input in [
            &[0x1b][..],
            &[0x1b, 0x11],
            &[0x1b, 0x11, 0x22],
            &[0x1b, 0x11, 0x22, 0],
        ] {
            let mut out = [0xa5; 16];
            assert_eq!(
                rle::decode_into(input, 10, &mut out, work)
                    .unwrap_err()
                    .kind(),
                Error::InvalidLength
            );
            assert_eq!(out, [0xa5; 16]);
        }
        for declared in [9, 11] {
            let mut out = [0xa5; 16];
            assert_eq!(
                rle::decode_into(&[0x1b, 0x11, 0x22, 0, 5], declared, &mut out, work)
                    .unwrap_err()
                    .kind(),
                Error::InvalidLength
            );
            assert_eq!(out, [0xa5; 16]);
        }
        let mut short = [0xa5; 9];
        assert_eq!(
            rle::decode_into(&[0x1b, 0x11, 0x22, 0, 5], 10, &mut short, work)
                .unwrap_err()
                .kind(),
            Error::OutputTooSmall
        );
        assert_eq!(short, [0xa5; 9]);
        let mut encoded_short = [0xa5; 4];
        assert_eq!(
            rle::encode_into(&[0x11, 0x22].repeat(5), &mut encoded_short, work)
                .unwrap_err()
                .kind(),
            Error::OutputTooSmall
        );
        assert_eq!(encoded_short, [0xa5; 4]);
    });
}

#[test]
fn codec_remaining_emit_work_is_admitted_before_output() {
    for (limit, encode) in [(22, true), (17, false)] {
        let mut settings = DatabaseLimits::default().settings();
        settings.set(Resource::OperationWork, limit);
        context(DatabaseLimits::new(settings).unwrap(), |_ledger, work| {
            let mut out = [0xa5; 10];
            let error = if encode {
                rle::encode_into(&[0x11, 0x22].repeat(5), &mut out, work).unwrap_err()
            } else {
                rle::decode_into(&[0x1b, 0x11, 0x22, 0, 5], 10, &mut out, work).unwrap_err()
            };
            assert_eq!(error.kind(), Error::Limit);
            assert_eq!(out, [0xa5; 10]);
            assert!(work.used().0 > 1);
        });
    }
}

fn savings_payload(logical: usize, gain: usize) -> Vec<u8> {
    let repeated = if gain == 511 { 516 } else { 518 };
    let mut payload = vec![0x41; repeated];
    let filler = logical - 6 - repeated;
    payload.extend((0..filler).map(|i| 0x80 + (i % 64) as u8));
    if gain == 512 {
        payload[repeated + 1] = 0x1b;
    }
    payload
}

#[test]
fn request_threshold_savings_percentage_and_independent_reply_bit_are_exact() {
    context(DatabaseLimits::default(), |ledger, work| {
        for (payload, compressed_expected, gain) in [
            (vec![0x41; 1018], false, None),
            (vec![0x41; 1019], true, None),
            (vec![0x1b; 2048], false, None),
            (savings_payload(2000, 511), false, Some(511)),
            (savings_payload(2000, 512), true, Some(512)),
            (savings_payload(5120, 512), true, Some(512)),
            (savings_payload(5121, 512), false, Some(512)),
        ] {
            let source = canonical(&payload, ledger, work);
            if let Some(gain) = gain {
                let body = &source.expose()[40..];
                assert_eq!(rle::encoded_len(body, work).unwrap(), body.len() - gain);
            }
            for reply in [ReplyCompression::None, ReplyCompression::Rle] {
                let bytes = selected(
                    &source,
                    RequestPolicy {
                        request: RequestCompression::Rle,
                        reply,
                    },
                    work,
                );
                let bitmap = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
                assert_eq!(bitmap & 0x80000 != 0, compressed_expected);
                assert_eq!(bitmap & 0x40000 != 0, reply == ReplyCompression::Rle);
                assert_eq!(bitmap & !0xc0000, 0x8a5c1234 & !0xc0000);
                assert_eq!(&bytes[4..20], &source.expose()[4..20]);
                assert_eq!(&bytes[24..40], &source.expose()[24..40]);
                assert_eq!(&bytes[38..40], &[0, 1]);
                assert_eq!(
                    u32::from_be_bytes(bytes[..4].try_into().unwrap()) as usize,
                    bytes.len()
                );
                if compressed_expected {
                    assert_eq!(&bytes[44..46], &[0x38, 0x32]);
                    assert_eq!(
                        u32::from_be_bytes(bytes[40..44].try_into().unwrap()) as usize,
                        bytes.len() - 40
                    );
                    let declared = u32::from_be_bytes(bytes[46..50].try_into().unwrap()) as usize;
                    assert_eq!(declared, source.expose().len() - 40);
                    let mut expanded = vec![0; declared];
                    rle::decode_into(&bytes[50..], declared, &mut expanded, work).unwrap();
                    assert_eq!(expanded.as_slice(), &source.expose()[40..]);
                } else {
                    assert_eq!(&bytes[40..], &source.expose()[40..]);
                }
            }
            let plain = selected(&source, RequestPolicy::default(), work);
            assert_eq!(plain.len(), source.expose().len());
            assert_eq!(
                u32::from_be_bytes(plain[20..24].try_into().unwrap()) & 0xc0000,
                0
            );
        }
    });
}

#[test]
fn request_original_cap_bound_state_and_caller_output_failures_remain_closed() {
    let source = context(DatabaseLimits::default(), |ledger, work| {
        canonical(&[0x41; 1024], ledger, work)
    });
    context(DatabaseLimits::default(), |_ledger, work| {
        let encoding = source.encoding(policy(), work).unwrap();
        let length = encoding.encoded_len(work).unwrap();
        assert!(length < 100);
        let mut out = vec![0xa5; length - 1];
        assert_eq!(
            encoding.encode_into(&mut out, work).unwrap_err().kind(),
            Error::OutputTooSmall
        );
        assert!(out.iter().all(|&byte| byte == 0xa5));
        for resource in [Resource::FrameBytes, Resource::OperationWork] {
            let mut settings = DatabaseLimits::default().settings();
            settings.set(
                resource,
                if resource == Resource::FrameBytes {
                    100
                } else {
                    3 * (source.expose().len() - 40) as u64
                },
            );
            context(
                DatabaseLimits::new(settings).unwrap(),
                |_ledger, small_work| {
                    let mut out = [0xa5; 100];
                    assert_eq!(
                        encoding
                            .encode_into(&mut out, small_work)
                            .unwrap_err()
                            .kind(),
                        Error::Limit
                    );
                    assert_eq!(out, [0xa5; 100]);
                    if resource == Resource::OperationWork {
                        assert!(small_work.used().0 > 40);
                    }
                },
            );
        }
    });
    context(DatabaseLimits::default(), |ledger, work| {
        let mut source = canonical(&[0x41; 1024], ledger, work);
        let mut packed = source
            .encoding(policy(), work)
            .unwrap()
            .encode_owned(work)
            .unwrap();
        assert!(packed.is_compressed());
        assert_eq!(
            packed.encoding(policy(), work).unwrap_err().kind(),
            Error::UnsupportedCompression
        );
        packed
            .bind_correlation(NonZeroU32::new(9).unwrap(), work)
            .unwrap();
        assert_eq!(
            packed.encoding(policy(), work).unwrap_err().kind(),
            Error::Busy
        );
        source
            .bind_correlation(NonZeroU32::new(7).unwrap(), work)
            .unwrap();
        assert_eq!(
            source.encoding(policy(), work).unwrap_err().kind(),
            Error::Busy
        );
    });
}

#[test]
fn compressed_request_keeps_two_logical_parameters_instead_of_physical_wrapper_count() {
    context(DatabaseLimits::default(), |ledger, work| {
        let first = [0x41; 2048];
        let second = [4, 5];
        let parameters: [(u16, &[u8]); 2] = [(0x7ffe, &first), (0x7ffd, &second)];
        let fields = RequestFields {
            function_id: 0x1803,
            bitmap: 0x8208_0000,
            ..RequestFields::default()
        };
        let source = RequestPlan::new(fields, &parameters, work)
            .unwrap()
            .encode_owned(ledger, work)
            .unwrap();
        let bytes = selected(&source, policy(), work);
        assert_eq!(&bytes[38..40], &[0, 2]);
        assert_eq!(&bytes[44..46], &[0x38, 0x32]);
        assert_eq!(
            u32::from_be_bytes(bytes[40..44].try_into().unwrap()) as usize,
            bytes.len() - 40
        );
        let declared = u32::from_be_bytes(bytes[46..50].try_into().unwrap()) as usize;
        let mut logical = vec![0; declared];
        rle::decode_into(&bytes[50..], declared, &mut logical, work).unwrap();
        assert_eq!(logical, [cp(0x7ffe, &first), cp(0x7ffd, &second)].concat());
    });
}

#[test]
fn request_policy_rechecks_current_logical_count_for_count_emit_and_owned_output() {
    context(DatabaseLimits::default(), |ledger, work| {
        let first = [0x41; 2048];
        let second = [4, 5];
        let parameters: [(u16, &[u8]); 2] = [(0x7ffe, &first), (0x7ffd, &second)];
        let fields = RequestFields {
            function_id: 0x1803,
            bitmap: 0x8208_0000,
            ..RequestFields::default()
        };
        let source = RequestPlan::new(fields, &parameters, work)
            .unwrap()
            .encode_owned(ledger, work)
            .unwrap();
        assert_eq!(&source.expose()[38..40], &[0, 2]);
        for selected_policy in [RequestPolicy::default(), policy()] {
            let encoding = source.encoding(selected_policy, work).unwrap();
            for (cap, small_expanded) in [(1, false), (2, false), (2, true)] {
                let mut settings = DatabaseLimits::default().settings();
                settings.set(Resource::LogicalCodepoints, cap);
                if small_expanded {
                    settings.set(
                        Resource::FrameBytes,
                        source.storage_capacity().max(source.expose().len()) as u64,
                    );
                    settings.set(Resource::ExpandedBytes, 1);
                    settings.set(Resource::RowBytes, 1);
                    settings.set(Resource::ValueBytes, 1);
                    settings.set(Resource::ChunkBytes, 1);
                }
                context(
                    DatabaseLimits::new(settings).unwrap(),
                    |_other_ledger, current_work| {
                        let before = ledger.used().unwrap();
                        let mut out = vec![0xa5; source.expose().len() + 1];
                        if cap == 1 {
                            assert_eq!(
                                source
                                    .encoding(selected_policy, current_work)
                                    .unwrap_err()
                                    .kind(),
                                Error::Limit
                            );
                            assert_eq!(
                                encoding.encoded_len(current_work).unwrap_err().kind(),
                                Error::Limit
                            );
                            assert_eq!(
                                encoding
                                    .encode_into(&mut out, current_work)
                                    .unwrap_err()
                                    .kind(),
                                Error::Limit
                            );
                            assert!(out.iter().all(|&byte| byte == 0xa5));
                            assert_eq!(
                                encoding.encode_owned(current_work).unwrap_err().kind(),
                                Error::Limit
                            );
                            assert_eq!(current_work.used(), (1, 0));
                        } else {
                            let length = encoding.encoded_len(current_work).unwrap();
                            assert_eq!(
                                encoding.encode_into(&mut out, current_work).unwrap(),
                                length
                            );
                            assert!(out[length..].iter().all(|&byte| byte == 0xa5));
                            let owner = encoding.encode_owned(current_work).unwrap();
                            assert_eq!(owner.expose(), &out[..length]);
                            assert_eq!(&owner.expose()[38..40], &[0, 2]);
                            assert_eq!(
                                owner.is_compressed(),
                                selected_policy.request == RequestCompression::Rle
                            );
                            drop(owner);
                        }
                        assert_eq!(ledger.used().unwrap(), before);
                    },
                );
            }
        }
    });
}

#[test]
fn policy_owners_share_retention_and_failed_admission_keeps_canonical_storage() {
    context(DatabaseLimits::default(), |ledger, work| {
        let source = canonical(&[0x41; 1024], ledger, work);
        let expected =
            size_of::<OwnedRequest>() as u64 + source.storage_capacity() as u64 + ENTRY_BYTES;
        assert_eq!(source.charge(), expected);
        assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES + expected, 1));
        let final_owner = source
            .encoding(policy(), work)
            .unwrap()
            .encode_owned(work)
            .unwrap();
        let final_charge =
            size_of::<OwnedRequest>() as u64 + final_owner.storage_capacity() as u64 + ENTRY_BYTES;
        assert_eq!(final_owner.charge(), final_charge);
        assert_eq!(
            ledger.used().unwrap(),
            (LEDGER_BYTES + expected + final_charge, 2)
        );
        drop(final_owner);
        let before = ledger.used().unwrap();
        let cap = work.limits().get(Resource::RetainedBytes);
        let occupied = ledger
            .lease((cap - before.0 - ENTRY_BYTES - 1) as usize, 1)
            .unwrap();
        let full = ledger.used().unwrap();
        assert_eq!(
            source
                .encoding(policy(), work)
                .unwrap()
                .encode_owned(work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        assert_eq!(ledger.used().unwrap(), full);
        assert_eq!(source.expose().len(), 1070);
        drop(occupied);
        drop(source);
        assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
    });
}

#[test]
fn reply_preserves_physical_header_and_expanded_cp_storage_without_recursive_dispatch() {
    context(DatabaseLimits::default(), |ledger, work| {
        // One logical CP has six literal header bytes plus 512 bytes represented by one pair record.
        let encoded = [0, 0, 2, 6, 0x7f, 0xfe, 0x1b, 0x41, 0x41, 1, 0];
        let bytes = compressed(518, &encoded);
        let owner = parsed(&bytes, ledger, work);
        assert_eq!(owner.raw().expose(), bytes);
        assert_eq!(owner.header().total_length(), 61);
        assert_eq!(owner.logical_raw().len(), 558);
        assert_eq!(owner.logical_raw().backing_kind(), RawBackingKind::Expanded);
        assert_eq!(
            u32::from_be_bytes(owner.logical_raw().expose()[..4].try_into().unwrap()),
            558
        );
        assert_eq!(&owner.logical_raw().expose()[4..40], &bytes[4..40]);
        assert_eq!(owner.flags(), 0x4002);
        assert_eq!(owner.compression_word(), 0x80001234);
        assert_eq!(owner.return_data_function_id_opaque(), 0xaabb);
        assert_eq!(owner.return_code(), -701);
        assert_eq!(owner.parameter_count(), 1);
        assert_eq!(owner.parameter(0).unwrap().code_point(), 0x7ffe);
        assert_eq!(owner.parameter(0).unwrap().expose(), &[0x41; 512]);
        assert!(!format!("{owner:?} {owner}").contains("AAAA"));
        let retained = owner.retain_parameter(0, work).unwrap().unwrap();
        assert_eq!(retained.backing_kind(), RawBackingKind::Expanded);
        drop(owner);
        assert_eq!(retained.expose(), &[0x41; 512]);
        assert!(ledger.used().unwrap().0 > LEDGER_BYTES);
        drop(retained);
        assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
    });
}

#[test]
fn explicit_mode_flags_wrapper_and_declared_output_failures_never_guess_a_format() {
    context(DatabaseLimits::default(), |ledger, work| {
        assert_eq!(
            ReplyCompression::from_negotiated(0).unwrap(),
            ReplyCompression::None
        );
        assert_eq!(
            ReplyCompression::from_negotiated(0x3832).unwrap(),
            ReplyCompression::Rle
        );
        for mode in [1, 2, 0xffff] {
            assert_eq!(
                ReplyCompression::from_negotiated(mode).unwrap_err().kind(),
                Error::UnsupportedCompression
            );
        }
        let encoded = [0, 0, 0, 6, 0x7f, 0xfe];
        let bytes = compressed(6, &encoded);
        let raw = RawRegion::copy(RawBackingKind::Frame, &bytes, ledger, work).unwrap();
        assert_eq!(
            ReplyEnvelope::parse(&raw, work).unwrap_err().kind(),
            Error::UnsupportedCompression
        );
        for mut invalid in [
            compressed(0, &[0x1b, 0x11, 0x22, 0, 0]),
            compressed(5, &encoded),
            compressed(7, &encoded),
            compressed(6, &[0x1b]),
        ] {
            let raw = RawRegion::copy(RawBackingKind::Frame, &invalid, ledger, work).unwrap();
            assert_eq!(
                ReplyEnvelope::parse_with_compression(&raw, ReplyCompression::Rle, work)
                    .unwrap_err()
                    .kind(),
                Error::InvalidLength
            );
            invalid.fill(0);
        }
        let mut vlf = bytes.clone();
        vlf[21] |= 1;
        let raw = RawRegion::copy(RawBackingKind::Frame, &vlf, ledger, work).unwrap();
        assert_eq!(
            ReplyEnvelope::parse_with_compression(&raw, ReplyCompression::Rle, work)
                .unwrap_err()
                .kind(),
            Error::UnsupportedCompression
        );
        let mut wrong = bytes.clone();
        wrong[45] = 0x31;
        let raw = RawRegion::copy(RawBackingKind::Frame, &wrong, ledger, work).unwrap();
        assert_eq!(
            ReplyEnvelope::parse_with_compression(&raw, ReplyCompression::Rle, work)
                .unwrap_err()
                .kind(),
            Error::InvalidFrame
        );
        let mut two = bytes.clone();
        two.extend_from_slice(&cp(0x7fff, &[]));
        let length = two.len() as u32;
        two[..4].copy_from_slice(&length.to_be_bytes());
        let raw = RawRegion::copy(RawBackingKind::Frame, &two, ledger, work).unwrap();
        assert_eq!(
            ReplyEnvelope::parse_with_compression(&raw, ReplyCompression::Rle, work)
                .unwrap_err()
                .kind(),
            Error::InvalidFrame
        );
        let mut bad_length = bytes.clone();
        bad_length[40..44].copy_from_slice(&17u32.to_be_bytes());
        let raw = RawRegion::copy(RawBackingKind::Frame, &bad_length, ledger, work).unwrap();
        assert_eq!(
            ReplyEnvelope::parse_with_compression(&raw, ReplyCompression::Rle, work)
                .unwrap_err()
                .kind(),
            Error::InvalidFrame
        );
        let broken_logical = compressed(6, &[0, 0, 0, 7, 0x7f, 0xfe]);
        let raw = RawRegion::copy(RawBackingKind::Frame, &broken_logical, ledger, work).unwrap();
        let before = ledger.used().unwrap();
        assert_eq!(
            ReplyEnvelope::parse_with_compression(&raw, ReplyCompression::Rle, work)
                .unwrap_err()
                .kind(),
            Error::InvalidFrame
        );
        assert_eq!(ledger.used().unwrap(), before);
        let mut plain = bytes;
        plain[24] &= 0x7f;
        let raw = RawRegion::copy(RawBackingKind::Frame, &plain, ledger, work).unwrap();
        let owner =
            ReplyEnvelope::parse_with_compression(&raw, ReplyCompression::Rle, work).unwrap();
        assert_eq!(owner.parameter(0).unwrap().code_point(), 0x3832);
        assert_eq!(owner.logical_raw().backing_kind(), RawBackingKind::Frame);
    });
}

#[test]
fn expanded_limits_count_limits_and_failed_retention_release_partial_reply_ownership() {
    let encoded = [0, 0, 2, 6, 0x7f, 0xfe, 0x1b, 0x41, 0x41, 1, 0];
    let bytes = compressed(518, &encoded);
    for (limit, admitted) in [(557, false), (558, true)] {
        let mut settings = DatabaseLimits::default().settings();
        settings.set(Resource::ExpandedBytes, limit);
        settings.set(Resource::RowBytes, 1);
        settings.set(Resource::ValueBytes, 1);
        settings.set(Resource::ChunkBytes, 1);
        context(DatabaseLimits::new(settings).unwrap(), |ledger, work| {
            let raw = RawRegion::copy(RawBackingKind::Frame, &bytes, ledger, work).unwrap();
            let before = ledger.used().unwrap();
            let result = ReplyEnvelope::parse_with_compression(&raw, ReplyCompression::Rle, work);
            if admitted {
                let envelope = result.unwrap();
                assert_eq!(envelope.parameter_count(), 1);
                assert_eq!(envelope.logical_raw().len(), 558);
                drop(envelope);
            } else {
                assert_eq!(result.unwrap_err().kind(), Error::Limit);
            }
            assert_eq!(ledger.used().unwrap(), before);
        });
    }
    let mut settings = DatabaseLimits::default().settings();
    settings.set(Resource::LogicalCodepoints, 1);
    context(DatabaseLimits::new(settings).unwrap(), |ledger, work| {
        let logical = [cp(0x7ffe, &[]), cp(0x7ffe, &[])].concat();
        let bytes = compressed(logical.len(), &literal_stream(&logical));
        let raw = RawRegion::copy(RawBackingKind::Frame, &bytes, ledger, work).unwrap();
        let before = ledger.used().unwrap();
        assert_eq!(
            ReplyEnvelope::parse_with_compression(&raw, ReplyCompression::Rle, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        assert_eq!(ledger.used().unwrap(), before);
    });
    context(DatabaseLimits::default(), |ledger, work| {
        let raw = RawRegion::copy(RawBackingKind::Frame, &bytes, ledger, work).unwrap();
        let before = ledger.used().unwrap();
        let cap = work.limits().get(Resource::RetainedBytes);
        let occupied = ledger
            .lease((cap - before.0 - ENTRY_BYTES - 200) as usize, 1)
            .unwrap();
        let full = ledger.used().unwrap();
        assert_eq!(
            ReplyEnvelope::parse_with_compression(&raw, ReplyCompression::Rle, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        assert_eq!(ledger.used().unwrap(), full);
        drop(occupied);
        assert_eq!(ledger.used().unwrap(), before);
        let excessive = compressed(u32::MAX as usize, &encoded);
        let raw = RawRegion::copy(RawBackingKind::Frame, &excessive, ledger, work).unwrap();
        let before = ledger.used().unwrap();
        assert_eq!(
            ReplyEnvelope::parse_with_compression(&raw, ReplyCompression::Rle, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        assert_eq!(ledger.used().unwrap(), before);
    });
}

#[test]
fn coupled_consumers_recheck_both_original_and_expanded_current_caps() {
    let logical = cp(0x7ffe, &[]);
    let bytes = compressed(logical.len(), &literal_stream(&logical));
    for consumer in [false, true] {
        for admitted in [false, true] {
            for resource in [Resource::FrameBytes, Resource::ExpandedBytes] {
                let owner = context(DatabaseLimits::default(), |ledger, work| {
                    parsed(&bytes, ledger, work)
                });
                let mut settings = DatabaseLimits::default().settings();
                settings.set(Resource::FrameBytes, bytes.len() as u64);
                settings.set(Resource::ExpandedBytes, (40 + logical.len()) as u64);
                settings.set(Resource::ValueBytes, 1);
                settings.set(Resource::ChunkBytes, 1);
                settings.set(Resource::RowBytes, 1);
                let full = if resource == Resource::FrameBytes {
                    bytes.len()
                } else {
                    40 + logical.len()
                };
                settings.set(resource, full as u64 - u64::from(!admitted));
                context(DatabaseLimits::new(settings).unwrap(), |_ledger, work| {
                    let result = if consumer {
                        DiagnosticReply::parse(owner, 37, work).map(|r| r.record_count())
                    } else {
                        AttributeReply::parse(owner, work).map(|r| r.record_count())
                    };
                    if admitted {
                        assert_eq!(result.unwrap(), 0);
                    } else {
                        assert_eq!(result.unwrap_err().kind(), Error::Limit);
                        assert_eq!(work.used(), (1, 0));
                    }
                });
            }
        }
    }
}

#[test]
fn compressed_attribute_and_diagnostic_views_use_logical_backing_and_keep_main_data() {
    context(DatabaseLimits::default(), |ledger, work| {
        let mut attributes = [0u8; 118];
        attributes[..2].copy_from_slice(&[0xfe, 0xdc]);
        attributes[21..23].copy_from_slice(&37u16.to_be_bytes());
        attributes[52..62]
            .copy_from_slice(&[0xe5, 0xf7, 0xd9, 0xf5, 0xd4, 0xf0, 0xf0, 0xf0, 0xf0, 0xf5]);
        let logical = [
            cp(0x3804, &attributes),
            cp(0x7ffe, &[9, 8, 7]),
            cp(0x3804, &attributes),
        ]
        .concat();
        let bytes = compressed(logical.len(), &literal_stream(&logical));
        let reply = AttributeReply::parse(parsed(&bytes, ledger, work), work).unwrap();
        assert_eq!(reply.record_count(), 2);
        assert_eq!(reply.record(1).unwrap().functional_level(), 5);
        assert_eq!(reply.record(0).unwrap().prefix_opaque(), &[0xfe, 0xdc]);
        assert_eq!(reply.envelope().parameter(1).unwrap().expose(), &[9, 8, 7]);
        let mut ca = [0u8; 136];
        ca[12..16].copy_from_slice(&(-204i32).to_be_bytes());
        ca[131..136].copy_from_slice(&[0xf0, 0xf1, 0xf0, 0xf0, 0xf4]);
        let logical = [
            cp(0x3807, &ca),
            cp(0x3802, &[4, 0xb8, 0xaa, 0xbb, b'h', b'e', b'l', b'l', b'o']),
            cp(0x380e, &[9, 8, 7]),
        ]
        .concat();
        let bytes = compressed(logical.len(), &literal_stream(&logical));
        let reply = DiagnosticReply::parse(parsed(&bytes, ledger, work), 37, work).unwrap();
        assert_eq!(reply.record_count(), 2);
        assert_eq!(reply.envelope().parameter(2).unwrap().expose(), &[9, 8, 7]);
        let DiagnosticRef::Sqlca(ca) = reply.record(0).unwrap() else {
            panic!()
        };
        assert_eq!(ca.sql_code(), Some(-204));
        let DiagnosticRef::Message(message) = reply.record(1).unwrap() else {
            panic!()
        };
        let text = message.text().unwrap();
        let mut settings = DatabaseLimits::default().settings();
        settings.set(Resource::FrameBytes, 1);
        context(
            DatabaseLimits::new(settings).unwrap(),
            |_ledger, small_work| {
                let mut out = [0xa5; 6];
                assert_eq!(text.decode_into(&mut out, small_work).unwrap(), 5);
                assert_eq!(&out, b"hello\xa5");
            },
        );
    });
}
