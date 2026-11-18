//! Independent synthetic SQL attribute bytes. These oracles do not require ACS, Java, or a host.
use std::mem::size_of;
use ts5250_ebcdic::strict::StrictCodec;
use ts5250_hostserver::database::{
    attributes::{
        Attribute, AttributeReply, AttributeRequest, AttributeTarget, CommitmentControl,
        CompressionMode, DecimalLimits, ExtendedFormats, Vrm,
    },
    cell::{RawBackingKind, RawRegion},
    error::DatabaseErrorKind as Error,
    limits::{
        DatabaseLimits, ENTRY_BYTES, LEDGER_BYTES, OperationWork, Resource, RetainedLedger,
        WorkBudget,
    },
    wire::ReplyEnvelope,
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
fn target() -> AttributeTarget {
    AttributeTarget {
        instance: 0x0102_0304,
        rpb: 0x1122,
    }
}
fn hex(text: &str) -> Vec<u8> {
    text.split_ascii_whitespace()
        .map(|byte| u8::from_str_radix(byte, 16).unwrap())
        .collect()
}
fn frame(parameters: &[(u16, &[u8])]) -> Vec<u8> {
    let mut data = vec![0u8; 40];
    data[6..8].copy_from_slice(&[0xE0, 4]);
    data[16..20].copy_from_slice(&[0, 20, 0x28, 0]);
    for (code, payload) in parameters {
        data.extend_from_slice(&((payload.len() + 6) as u32).to_be_bytes());
        data.extend_from_slice(&code.to_be_bytes());
        data.extend_from_slice(payload);
    }
    let length = data.len() as u32;
    data[..4].copy_from_slice(&length.to_be_bytes());
    data
}
fn attributes(level: &str, schema: &[u8], tail: &[u8]) -> Vec<u8> {
    let mut payload = vec![0; 118];
    // This deliberately differs from the server CCSID; treating the opaque prefix as a codec fails.
    payload[..2].copy_from_slice(&[0xFE, 0xDC]);
    for (index, value) in [5i16, -2, 2, -4, 1, 0, -7, 2, 1].into_iter().enumerate() {
        payload[2 + index * 2..4 + index * 2].copy_from_slice(&value.to_be_bytes());
    }
    payload[20] = 0xF0;
    payload[21..23].copy_from_slice(&37u16.to_be_bytes());
    payload[23..25].copy_from_slice(&(-17i16).to_be_bytes());
    let codec = StrictCodec::new(37).unwrap();
    codec.encode_into(level, &mut payload[52..62]).unwrap();
    payload[62..80].copy_from_slice(&[0xA5; 18]);
    payload[80..90].copy_from_slice(&[0xA6; 10]);
    payload[90..116].copy_from_slice(&[0xA7; 26]);
    payload[116..118].copy_from_slice(&(schema.len() as i16).to_be_bytes());
    payload.extend_from_slice(schema);
    payload.extend_from_slice(tail);
    payload
}
fn reply(bytes: &[u8], ledger: &RetainedLedger, work: &mut OperationWork<'_>) -> AttributeReply {
    let raw = RawRegion::copy(RawBackingKind::Frame, bytes, ledger, work).unwrap();
    let envelope = ReplyEnvelope::parse(&raw, work).unwrap();
    AttributeReply::parse(envelope, work).unwrap()
}

#[test]
fn request_has_independent_literal_cp_width_order_and_native_declarations() {
    let expected = hex("00 00 00 87 00 00 E0 04 01 02 03 04 00 00 00 00 00 14 1F 80
        81 00 00 00 00 00 00 00 11 22 11 22 00 00 11 22 00 00 00 0A
        00 00 00 08 38 01 04 B8
        00 00 00 14 38 03 00 25 E5 F7 D9 F2 D4 F0 F1 40 40 40 00 00
        00 00 00 08 38 07 00 05
        00 00 00 08 38 09 00 02
        00 00 00 07 38 24 E8
        00 00 00 0A 38 25 40 00 00 00
        00 00 00 07 38 21 F2
        00 00 00 0C 38 27 00 3F 00 3F 00 00
        00 00 00 07 38 29 D5
        00 00 00 08 38 30 00 01");
    context(DatabaseLimits::default(), |ledger, work| {
        let settings = [
            Attribute::ClientCcsid(1208),
            Attribute::ClientFunctionalLevel("V7R2M01   "),
            Attribute::IsoDate,
            Attribute::IsoTime,
            Attribute::AutoCommit(true),
            Attribute::TrueAutoCommitSupport(true),
            Attribute::ExtendedFormats(ExtendedFormats::SuperExtended),
            Attribute::DecimalLimits(DecimalLimits::new(63, 63, 0).unwrap()),
            Attribute::InputLocatorsNotHeld,
            Attribute::PersistentLocators,
        ];
        let request = AttributeRequest::set(target(), &settings, work).unwrap();
        assert_eq!(request.encoded_len(work).unwrap(), 135);
        let mut out = [0xA5; 140];
        assert_eq!(request.encode_into(&mut out, work).unwrap(), 135);
        assert_eq!(&out[..135], expected);
        assert_eq!(&out[135..], &[0xA5; 5]);
        let owned = request.encode_owned(ledger, work).unwrap();
        assert_eq!(owned.expose(), expected);
    });
}

#[test]
fn retrieve_and_commitment_modes_use_explicit_wire_values_without_defaults() {
    context(DatabaseLimits::default(), |_ledger, work| {
        let request = AttributeRequest::retrieve(target(), work).unwrap();
        let mut out = [0xA5; 42];
        assert_eq!(request.encode_into(&mut out, work).unwrap(), 40);
        assert_eq!(&out[18..28], &[0x1F, 0x81, 0x81, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(&out[38..], &[0, 0, 0xA5, 0xA5]);
        for (mode, value) in [
            (CommitmentControl::None, 0),
            (CommitmentControl::ReadUncommitted, 2),
            (CommitmentControl::ReadCommitted, 1),
            (CommitmentControl::RepeatableRead, 3),
            (CommitmentControl::Serializable, 4),
        ] {
            let settings = [Attribute::CommitmentControl(mode)];
            let request = AttributeRequest::set(target(), &settings, work).unwrap();
            let mut output = [0u8; 48];
            request.encode_into(&mut output, work).unwrap();
            assert_eq!(&output[40..], &[0, 0, 0, 8, 0x38, 0x0E, 0, value]);
        }
        let mut outputs = [[0; 48]; 2];
        for (index, mode) in [CompressionMode::None, CompressionMode::Rle]
            .into_iter()
            .enumerate()
        {
            let settings = [Attribute::Compression(mode)];
            AttributeRequest::set(target(), &settings, work)
                .unwrap()
                .encode_into(&mut outputs[index], work)
                .unwrap();
        }
        assert_eq!(outputs[0], outputs[1]);
        assert_eq!(&outputs[0][40..], &[0, 0, 0, 8, 0x38, 0x23, 0, 0]);
    });
}

#[test]
fn setter_validation_rejects_unsupported_ccsid_duplicate_and_malformed_functional_values() {
    context(DatabaseLimits::default(), |_ledger, work| {
        for ccsid in [0, 65535, 65534] {
            assert_eq!(
                AttributeRequest::set(target(), &[Attribute::ClientCcsid(ccsid)], work)
                    .unwrap_err()
                    .kind(),
                Error::UnsupportedCcsid
            );
        }
        assert_eq!(
            AttributeRequest::set(target(), &[Attribute::IsoDate, Attribute::IsoDate], work)
                .unwrap_err()
                .kind(),
            Error::InvalidInput
        );
        let many = [Attribute::IsoTime; 17];
        assert_eq!(
            AttributeRequest::set(target(), &many, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        for level in [
            "V7R2M01  ",
            "X7R2M01000",
            "VXR2M01000",
            "V7R2M0    ",
            "V7R2M0 001",
            "V7R2M001 1",
            "V7R2M01\t  ",
            "V7R2M01\r  ",
            "V7R2M01\n  ",
            "V7R2M0+001",
            "V7R2M0é  ",
        ] {
            assert!(
                AttributeRequest::set(target(), &[Attribute::ClientFunctionalLevel(level)], work)
                    .is_err()
            );
        }
        for level in ["V7R2M01   ", "V7R2M00001", "V7R2M00000", "V7R2M09999"] {
            assert!(
                AttributeRequest::set(target(), &[Attribute::ClientFunctionalLevel(level)], work)
                    .is_ok()
            );
        }
        assert_eq!(
            AttributeRequest::set(target(), &[Attribute::LobThreshold(0xF0_0001)], work)
                .unwrap_err()
                .kind(),
            Error::InvalidInput
        );
    });
    for dimensions in [(0, 0, 0), (64, 0, 0), (31, 32, 0), (63, 0, 64)] {
        assert!(DecimalLimits::new(dimensions.0, dimensions.1, dimensions.2).is_err());
    }
    assert!(DecimalLimits::new(63, 0, 63).is_ok());
}

#[test]
fn request_output_retention_and_work_fail_atomically() {
    context(DatabaseLimits::default(), |_ledger, work| {
        let request = AttributeRequest::retrieve(target(), work).unwrap();
        for short in 0..40 {
            let mut out = [0xA5; 44];
            assert_eq!(
                request
                    .encode_into(&mut out[..short], work)
                    .unwrap_err()
                    .kind(),
                Error::OutputTooSmall
            );
            assert_eq!(out, [0xA5; 44]);
        }
    });
    let settings = [Attribute::IsoDate];
    let request = context(DatabaseLimits::default(), |_ledger, work| {
        AttributeRequest::set(target(), &settings, work).unwrap()
    });
    let mut low = DatabaseLimits::default().settings();
    low.set(Resource::OperationWork, 1);
    context(DatabaseLimits::new(low).unwrap(), |_ledger, work| {
        let mut out = [0xA5; 64];
        assert_eq!(
            request.encode_into(&mut out, work).unwrap_err().kind(),
            Error::Limit
        );
        assert_eq!(out, [0xA5; 64]);
    });
    context(DatabaseLimits::default(), |ledger, work| {
        let cap = DatabaseLimits::default().get(Resource::RetainedBytes);
        let held = ledger
            .lease((cap - LEDGER_BYTES - ENTRY_BYTES) as usize, 1)
            .unwrap();
        let before = ledger.used().unwrap();
        assert_eq!(
            request.encode_owned(ledger, work).unwrap_err().kind(),
            Error::Limit
        );
        assert_eq!(ledger.used().unwrap(), before);
        drop(held);
    });
}

#[test]
fn server_records_keep_opaque_prefix_unsigned_ccsid_signed_options_and_unknown_cp_order() {
    context(DatabaseLimits::default(), |ledger, work| {
        let first = attributes("V7R5M00005", &[0xC1, 0xC2], &[0xFA, 0xFB]);
        let second = attributes("V9R9M90004", &[], &[]);
        let mut bytes = frame(&[
            (0xFFFF, &[0xCC]),
            (0x3804, &first),
            (0x3807, &[0xDD]),
            (0x3804, &second),
        ]);
        bytes[34..36].copy_from_slice(&7u16.to_be_bytes());
        bytes[36..40].copy_from_slice(&(-704i32).to_be_bytes());
        let response = reply(&bytes, ledger, work);
        assert_eq!(response.record_count(), 2);
        assert!(response.record(2).is_none());
        assert_eq!(
            response
                .envelope()
                .parameters()
                .map(|cp| cp.code_point())
                .collect::<Vec<_>>(),
            [0xFFFF, 0x3804, 0x3807, 0x3804]
        );
        assert_eq!(response.envelope().error_class(), 7);
        assert_eq!(response.envelope().return_code(), -704);
        let record = response.record(0).unwrap();
        assert_eq!(record.raw(), first);
        assert_eq!(record.prefix_opaque(), [0xFE, 0xDC]);
        assert_eq!(record.server_ccsid(), 37);
        assert_eq!(record.parser_options(), [5, -2, 2, -4, 1, 0, -7, 2, 1]);
        assert_eq!(record.nls_value(), -17);
        assert_eq!(record.translation_indicator(), 0xF0);
        assert_eq!(
            record.vrm(),
            Vrm {
                version: 7,
                release: 5,
                modification: 0
            }
        );
        assert_eq!(record.functional_level(), 5);
        assert!(record.has_cancel_job_identifier());
        assert_eq!(record.functional_level_raw(), &first[52..62]);
        assert_eq!(record.relational_database_name(), [0xA5; 18]);
        assert_eq!(record.default_library_name(), [0xA6; 10]);
        assert_eq!(record.job_identifier(), [0xA7; 26]);
        assert_eq!(record.default_schema_name(), [0xC1, 0xC2]);
        assert_eq!(record.unknown_tail(), [0xFA, 0xFB]);
        assert!(!response.record(1).unwrap().has_cancel_job_identifier());
        let minimum_record = size_of::<usize>() * 2 + 18 + 1 + 2 + 2 + 3 + 2;
        assert!(
            response.metadata_charge()
                >= (size_of::<AttributeReply>() + 2 * minimum_record) as u64 + ENTRY_BYTES
        );
    });
}

#[test]
fn short_schema_and_invalid_text_are_never_synthesized_as_valid_attributes() {
    context(DatabaseLimits::default(), |ledger, work| {
        let valid = attributes("V7R5M00005", &[], &[]);
        for end in 0..118 {
            let bytes = frame(&[(0x3804, &valid[..end])]);
            let raw = RawRegion::copy(RawBackingKind::Frame, &bytes, ledger, work).unwrap();
            let before = ledger.used().unwrap();
            let envelope = ReplyEnvelope::parse(&raw, work).unwrap();
            assert_eq!(
                AttributeReply::parse(envelope, work).unwrap_err().kind(),
                Error::InvalidLength
            );
            assert_eq!(ledger.used().unwrap(), before);
            assert_eq!(raw.expose(), bytes);
        }
        for schema in [[0xFF, 0xFF], [0x7F, 0xFF], [0, 1]] {
            let mut data = valid.clone();
            data[116..118].copy_from_slice(&schema);
            let bytes = frame(&[(0x3804, &data)]);
            let raw = RawRegion::copy(RawBackingKind::Frame, &bytes, ledger, work).unwrap();
            assert_eq!(
                AttributeReply::parse(ReplyEnvelope::parse(&raw, work).unwrap(), work)
                    .unwrap_err()
                    .kind(),
                Error::InvalidLength
            );
        }
        // Enough trailing storage prevents a range failure from concealing a signedness regression.
        for negative in [i16::MIN, -1] {
            let mut data = valid.clone();
            data[116..118].copy_from_slice(&negative.to_be_bytes());
            data.resize(118 + usize::from(u16::MAX), 0);
            let bytes = frame(&[(0x3804, &data)]);
            let raw = RawRegion::copy(RawBackingKind::Frame, &bytes, ledger, work).unwrap();
            let before = ledger.used().unwrap();
            assert_eq!(
                AttributeReply::parse(ReplyEnvelope::parse(&raw, work).unwrap(), work)
                    .unwrap_err()
                    .kind(),
                Error::InvalidLength
            );
            assert_eq!(ledger.used().unwrap(), before);
            assert_eq!(raw.expose(), bytes);
        }
        for level in [
            "X7R5M00005",
            "VAR5M00005",
            "V7R5M0 005",
            "V7R5M0+005",
            "V7R5M000X5",
            "V7R2M01   ",
            "V7R2M01\t  ",
            "V7R2M01\r  ",
            "V7R2M01\n  ",
        ] {
            let data = attributes(level, &[], &[]);
            let bytes = frame(&[(0x3804, &data)]);
            let raw = RawRegion::copy(RawBackingKind::Frame, &bytes, ledger, work).unwrap();
            assert_eq!(
                AttributeReply::parse(ReplyEnvelope::parse(&raw, work).unwrap(), work)
                    .unwrap_err()
                    .kind(),
                Error::InvalidValue
            );
        }
        let mut data = valid;
        data[21..23].copy_from_slice(&65535u16.to_be_bytes());
        let bytes = frame(&[(0x3804, &data)]);
        let raw = RawRegion::copy(RawBackingKind::Frame, &bytes, ledger, work).unwrap();
        assert_eq!(
            AttributeReply::parse(ReplyEnvelope::parse(&raw, work).unwrap(), work)
                .unwrap_err()
                .kind(),
            Error::UnsupportedCcsid
        );
    });
}

#[test]
fn records_use_original_ledger_and_non_scalar_cap_and_outlive_the_input_frame() {
    let mut low = DatabaseLimits::default().settings();
    for (resource, value) in [
        (Resource::FrameBytes, 1024),
        (Resource::ExpandedBytes, 512),
        (Resource::RowBytes, 256),
        (Resource::ValueBytes, 32),
        (Resource::ChunkBytes, 32),
        (Resource::SqlUtf8Bytes, 128),
        (Resource::SqlHostBytes, 128),
        (Resource::RetainedBytes, 8192),
    ] {
        low.set(resource, value);
    }
    let (response, ledger) = context(DatabaseLimits::new(low).unwrap(), |ledger, work| {
        let data = attributes("V7R5M00005", &[], &[]);
        let bytes = frame(&[(0x3804, &data)]);
        let response = reply(&bytes, ledger, work);
        assert_eq!(response.record(0).unwrap().raw().len(), 118);
        (response, ledger.clone())
    });
    assert_eq!(response.record(0).unwrap().job_identifier(), [0xA7; 26]);
    assert!(ledger.used().unwrap().0 > LEDGER_BYTES);
    drop(response);
    assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
}

#[test]
fn missing_records_budget_exhaustion_and_redaction_preserve_closed_boundaries() {
    context(DatabaseLimits::default(), |ledger, work| {
        let empty = reply(&frame(&[(0xFFFF, b"PRIVATE_CANARY")]), ledger, work);
        assert_eq!(empty.record_count(), 0);
        let request = AttributeRequest::retrieve(target(), work).unwrap();
        let data = attributes("V7R5M00005", &[], b"PRIVATE_CANARY");
        let response = reply(&frame(&[(0x3804, &data)]), ledger, work);
        let record = response.record(0).unwrap();
        for text in [
            format!("{request:?} {request}"),
            format!("{response:?} {response}"),
            format!("{record:?} {record}"),
            format!("{:?}", Attribute::ClientFunctionalLevel("PRIVATE_CANARY")),
        ] {
            assert!(!text.contains("PRIVATE_CANARY"));
            assert!(text.contains("redacted"));
        }
        let raw = RawRegion::copy(
            RawBackingKind::Frame,
            &frame(&[(0x3804, &data)]),
            ledger,
            work,
        )
        .unwrap();
        let envelope = ReplyEnvelope::parse(&raw, work).unwrap();
        let before = ledger.used().unwrap();
        let held = ledger
            .lease(
                (DatabaseLimits::default().get(Resource::RetainedBytes) - before.0 - ENTRY_BYTES)
                    as usize,
                1,
            )
            .unwrap();
        assert_eq!(
            AttributeReply::parse(envelope, work).unwrap_err().kind(),
            Error::Limit
        );
        drop(held);
    });
    let mut low = DatabaseLimits::default().settings();
    low.set(Resource::MetadataFields, 1);
    context(DatabaseLimits::new(low).unwrap(), |ledger, work| {
        let data = attributes("V7R5M00005", &[], &[]);
        let bytes = frame(&[(0x3804, &data), (0x3804, &data)]);
        let raw = RawRegion::copy(RawBackingKind::Frame, &bytes, ledger, work).unwrap();
        assert_eq!(
            AttributeReply::parse(ReplyEnvelope::parse(&raw, work).unwrap(), work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
    });
}

#[test]
fn canonical_rdb_owner_is_bounded_erased_and_uses_independent_literal_payload() {
    use ts5250_hostserver::database::attributes::RelationalDatabaseName;
    for invalid in ["", "lower", "RDB NAME", "日本", "ABCDEFGHIJKLMNOPQRS"] {
        assert_eq!(
            RelationalDatabaseName::new(invalid).unwrap_err().kind(),
            Error::InvalidInput
        );
    }
    let name = RelationalDatabaseName::new("DB").unwrap();
    assert_eq!(format!("{name:?}"), "RelationalDatabaseName { redacted }");
    context(DatabaseLimits::default(), |ledger, work| {
        let settings = [Attribute::RelationalDatabaseName(&name)];
        let request = AttributeRequest::set(AttributeTarget::default(), &settings, work)
            .unwrap()
            .encode_owned(ledger, work)
            .unwrap();
        assert_eq!(
            &request.expose()[40..],
            &hex("00 00 00 1A 38 26 00 25 C4 C2 40 40 40 40 40 40 40 40 40 40 40 40 40 40 40 40")
        );
        assert_eq!(request.expose().len(), 66);
    });
}

#[test]
fn typed_support_advertises_only_confirmed_native_capabilities_at_version_boundaries() {
    use ts5250_hostserver::database::attributes::ClientSupport;
    for (version, release, modification, bits) in [
        (5, 2, 0, 0u32),
        (5, 2, 1, 0x4000_0000),
        (5, 3, 0, 0x4000_0000),
        (5, 4, 0, 0x6000_0000),
        (7, 1, 0, 0x7200_0000),
        (7, 4, 0, 0x7200_0000),
        (7, 4, 1, 0x7600_0000),
        (7, 5, 0, 0x7600_0000),
    ] {
        let support = ClientSupport::for_version(Vrm {
            version,
            release,
            modification,
        });
        assert_eq!(support.true_auto_commit(), bits & 0x4000_0000 != 0);
        assert_eq!(support.long_column_names(), bits & 0x2000_0000 != 0);
        assert_eq!(support.long_schema_names(), bits & 0x1000_0000 != 0);
        assert_eq!(support.multiple_sqlca(), bits & 0x0200_0000 != 0);
        assert_eq!(support.boolean(), bits & 0x0400_0000 != 0);
        context(DatabaseLimits::default(), |ledger, work| {
            let settings = [Attribute::ClientSupport(support)];
            let request = AttributeRequest::set(AttributeTarget::default(), &settings, work)
                .unwrap()
                .encode_owned(ledger, work)
                .unwrap();
            assert_eq!(&request.expose()[40..46], &[0, 0, 0, 10, 0x38, 0x25]);
            assert_eq!(&request.expose()[46..50], &bits.to_be_bytes());
            assert_eq!(bits & 0x8000_0000, 0);
            let duplicate = [
                Attribute::ClientSupport(support),
                Attribute::TrueAutoCommitSupport(true),
            ];
            assert_eq!(
                AttributeRequest::set(AttributeTarget::default(), &duplicate, work)
                    .err()
                    .unwrap()
                    .kind(),
                Error::InvalidInput
            );
        });
    }
}
