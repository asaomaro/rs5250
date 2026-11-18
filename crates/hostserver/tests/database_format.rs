//! Literal synthetic metadata fixtures; no Java, Node, ACS, transport or live host is required.
use ts5250_hostserver::database::{
    cell::{CellDescriptor, RawBackingKind, RawRegion},
    error::DatabaseErrorKind as Error,
    format::{
        DescriptorRole, FieldClass, FormatShape, LocatorKind, MarkerDirection, MetadataContext,
        MetadataRecordRef, MetadataReply, TemporalPolicy,
    },
    limits::{DatabaseLimits, LimitSettings, OperationWork, Resource, RetainedLedger, WorkBudget},
    value::ScalarType,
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
fn settings(resource: Resource, amount: u64) -> DatabaseLimits {
    let mut limits = LimitSettings::default();
    limits.set(resource, amount);
    if resource == Resource::ValueBytes {
        limits.set(Resource::ChunkBytes, amount.min(65536));
    }
    if resource == Resource::RowBytes {
        limits.set(Resource::ValueBytes, amount.min(1048576));
        limits.set(Resource::ChunkBytes, amount.min(65536));
    }
    if resource == Resource::ExpandedBytes {
        limits.set(Resource::RowBytes, amount.min(1048576));
        limits.set(Resource::ValueBytes, amount.min(1048576));
        limits.set(Resource::ChunkBytes, amount.min(65536));
    }
    DatabaseLimits::new(limits).unwrap()
}
fn frame(parameters: &[(u16, &[u8])]) -> Vec<u8> {
    let mut bytes = vec![0; 40];
    bytes[6..8].copy_from_slice(&[0xe0, 4]);
    bytes[16..20].copy_from_slice(&[0, 20, 0x28, 0]);
    for (cp, payload) in parameters {
        bytes.extend_from_slice(&u32::try_from(payload.len() + 6).unwrap().to_be_bytes());
        bytes.extend_from_slice(&cp.to_be_bytes());
        bytes.extend_from_slice(payload);
    }
    let length = u32::try_from(bytes.len()).unwrap();
    bytes[..4].copy_from_slice(&length.to_be_bytes());
    bytes
}
fn envelope(bytes: &[u8], ledger: &RetainedLedger, work: &mut OperationWork<'_>) -> ReplyEnvelope {
    let raw = RawRegion::copy(RawBackingKind::Frame, bytes, ledger, work).unwrap();
    ReplyEnvelope::parse(&raw, work).unwrap()
}
fn parse(
    parameters: &[(u16, &[u8])],
    ledger: &RetainedLedger,
    work: &mut OperationWork<'_>,
) -> ts5250_hostserver::database::error::Result<MetadataReply> {
    MetadataReply::parse(
        envelope(&frame(parameters), ledger, work),
        MetadataContext {
            server_ccsid: 37,
            temporal: TemporalPolicy::Iso,
        },
        work,
    )
}
fn i16put(bytes: &mut [u8], at: usize, value: i16) {
    bytes[at..at + 2].copy_from_slice(&value.to_be_bytes());
}
fn i32put(bytes: &mut [u8], at: usize, value: i32) {
    bytes[at..at + 4].copy_from_slice(&value.to_be_bytes());
}
fn shape_bytes(
    shape: FormatShape,
    fields: &[(u16, i32, i16, i16, u16, u8)],
    tail: usize,
) -> Vec<u8> {
    let (base, stride) = match shape {
        FormatShape::Original => (8, 54),
        FormatShape::Extended => (16, 64),
        FormatShape::Super => (16, 48),
    };
    let mut bytes = vec![0; base + fields.len() * stride + tail];
    i32put(&mut bytes, 0, 0x1234_5678);
    let width: i32 = fields.iter().map(|field| field.1).sum();
    if shape == FormatShape::Original {
        i16put(&mut bytes, 4, i16::try_from(fields.len()).unwrap());
        i16put(&mut bytes, 6, i16::try_from(width).unwrap());
    } else {
        i32put(&mut bytes, 4, i32::try_from(fields.len()).unwrap());
        i32put(&mut bytes, 12, width);
    }
    for (index, &(kind, width, precision, scale, ccsid, direction)) in fields.iter().enumerate() {
        let at = base + index * stride;
        // Opaque zero description word deliberately differs from nominal family stride.
        i16put(&mut bytes, at + 2, kind as i16);
        if shape == FormatShape::Original {
            i16put(&mut bytes, at + 4, i16::try_from(width).unwrap());
            i16put(&mut bytes, at + 6, scale);
            i16put(&mut bytes, at + 8, precision);
            i16put(&mut bytes, at + 10, ccsid as i16);
            bytes[at + 12] = direction;
            i16put(&mut bytes, at + 22, 1208);
        } else {
            i32put(&mut bytes, at + 4, width);
            i16put(&mut bytes, at + 8, scale);
            i16put(&mut bytes, at + 10, precision);
            i16put(&mut bytes, at + 12, ccsid as i16);
            bytes[at + 14] = direction;
            if shape == FormatShape::Extended {
                i16put(&mut bytes, at + 32, 1208);
            }
        }
    }
    bytes
}
fn cp(shape: FormatShape, markers: bool) -> u16 {
    match (shape, markers) {
        (FormatShape::Original, false) => 0x3805,
        (FormatShape::Original, true) => 0x3808,
        (FormatShape::Extended, false) => 0x380c,
        (FormatShape::Extended, true) => 0x380d,
        (FormatShape::Super, false) => 0x3812,
        (FormatShape::Super, true) => 0x3813,
    }
}
fn descriptor(
    reply: &MetadataReply,
    index: usize,
) -> &ts5250_hostserver::database::format::DescriptorSet {
    let MetadataRecordRef::Descriptors(set) = reply.record(index).unwrap() else {
        panic!("expected valid descriptor header")
    };
    set
}
fn known(class: FieldClass) -> ts5250_hostserver::database::value::ValueDescriptor {
    let FieldClass::Scalar(CellDescriptor::Known(value)) = class else {
        panic!("expected known scalar")
    };
    value
}
fn nested(code: u16, ccsid: Option<i16>, text: &[u8]) -> Vec<u8> {
    let mut bytes = vec![];
    bytes.extend_from_slice(
        &u32::try_from(6 + usize::from(ccsid.is_some()) * 2 + text.len())
            .unwrap()
            .to_be_bytes(),
    );
    bytes.extend_from_slice(&code.to_be_bytes());
    if let Some(ccsid) = ccsid {
        bytes.extend_from_slice(&ccsid.to_be_bytes());
    }
    bytes.extend_from_slice(text);
    bytes
}
fn super_region(bytes: &mut [u8], column: usize, start: usize, length: usize) {
    let at = 16 + column * 48;
    i32put(bytes, at + 32, i32::try_from(start - at).unwrap());
    i32put(bytes, at + 36, i32::try_from(length).unwrap());
}

#[test]
fn all_six_dispatches_use_fixed_strides_signed_metadata_and_cumulative_physical_offsets() {
    context(DatabaseLimits::default(), |ledger, work| {
        for shape in [
            FormatShape::Original,
            FormatShape::Extended,
            FormatShape::Super,
        ] {
            for markers in [false, true] {
                let mut payload = shape_bytes(
                    shape,
                    &[(497, 4, -1, -2, 65535, 0xf0), (500, 2, 4, 0, 0, 0xf2)],
                    3,
                );
                let record_at = if shape == FormatShape::Original {
                    6
                } else {
                    12
                };
                if shape == FormatShape::Original {
                    i16put(&mut payload, record_at, 9);
                } else {
                    i32put(&mut payload, record_at, 9);
                }
                let reply = parse(&[(cp(shape, markers), &payload)], ledger, work).unwrap();
                let set = descriptor(&reply, 0);
                assert_eq!(set.shape(), shape);
                assert_eq!(set.len(), 2);
                assert_eq!(set.token(), 0x1234_5678);
                assert_eq!(
                    set.role(),
                    if markers {
                        DescriptorRole::Markers
                    } else {
                        DescriptorRole::Columns
                    }
                );
                assert_eq!(set.record_stride(), 9);
                assert_eq!(set.physical_width(), 6);
                let first = set.field(0).unwrap();
                let second = set.field(1).unwrap();
                assert!(first.nullable());
                assert!(!second.nullable());
                assert_eq!(first.description_word(), 0);
                assert_eq!(first.data_offset(), 0);
                assert_eq!(second.data_offset(), 4);
                assert_eq!(first.native().ccsid(), 65535);
                assert_eq!(first.native().precision(), -1);
                assert_eq!(first.native().scale(), -2);
                let value = known(first.class());
                assert_eq!(value.scalar_type(), ScalarType::Signed32);
                assert_eq!(value.precision(), -1);
                assert_eq!(value.scale(), -2);
                assert_eq!(
                    set.marker_direction(0),
                    markers.then_some(MarkerDirection::Input)
                );
                assert_eq!(
                    set.marker_direction(1),
                    markers.then_some(MarkerDirection::InputOutput)
                );
                assert_eq!(set.raw().expose(), payload);
                set.check_scalar_row(work).unwrap();
            }
        }
    });
}

#[test]
fn absence_no_data_and_valid_count_zero_are_distinct_and_ordered() {
    context(DatabaseLimits::default(), |ledger, work| {
        let zero = shape_bytes(FormatShape::Extended, &[], 0);
        let reply = parse(
            &[
                (0x7fff, b"opaque"),
                (0x3805, b""),
                (0x380c, &zero),
                (0x380b, b"package"),
                (0x3811, b""),
                (0x3901, b"variable"),
            ],
            ledger,
            work,
        )
        .unwrap();
        assert_eq!(reply.record_count(), 4);
        assert_eq!(reply.envelope().parameter_count(), 6);
        assert!(matches!(
            reply.record(0),
            Some(MetadataRecordRef::NoData {
                shape: FormatShape::Original,
                role: DescriptorRole::Columns,
                ..
            })
        ));
        assert!(descriptor(&reply, 1).is_empty());
        assert!(
            matches!(reply.record(2), Some(MetadataRecordRef::UnsupportedPackage { raw }) if raw.expose() == b"package")
        );
        let MetadataRecordRef::Supplemental(extra) = reply.record(3).unwrap() else {
            panic!()
        };
        assert!(!extra.has_data());
        assert_eq!(extra.column_count(), None);
        assert!(reply.record(4).is_none());
        assert_eq!(parse(&[], ledger, work).unwrap().record_count(), 0);
    });
}

#[test]
fn unknown_marker_direction_stays_unsupported_and_column_bytes_stay_opaque() {
    context(DatabaseLimits::default(), |ledger, work| {
        let payload = shape_bytes(
            FormatShape::Original,
            &[(496, 4, 9, 0, 0, 0x7f), (496, 4, 9, 0, 0, 0xf1)],
            0,
        );
        let reply = parse(&[(0x3808, &payload), (0x3805, &payload)], ledger, work).unwrap();
        assert_eq!(
            descriptor(&reply, 0).marker_direction(0),
            Some(MarkerDirection::Unsupported(0x7f))
        );
        assert_eq!(
            descriptor(&reply, 0).marker_direction(1),
            Some(MarkerDirection::Output)
        );
        assert_eq!(descriptor(&reply, 1).marker_direction(0), None);
        assert_eq!(
            descriptor(&reply, 1).field(0).unwrap().parameter_type_raw(),
            0x7f
        );
    });
}

#[test]
fn fixed_name_offsets_and_signed_ccsid_aliases_use_explicit_server_context() {
    context(DatabaseLimits::default(), |ledger, work| {
        for shape in [FormatShape::Original, FormatShape::Extended] {
            for alias in [0, 1, -1, 37] {
                let mut payload = shape_bytes(shape, &[(496, 4, 9, 0, 0, 0)], 0);
                let at = if shape == FormatShape::Original {
                    28
                } else {
                    46
                };
                i16put(&mut payload, at, 2);
                i16put(&mut payload, at + 2, alias);
                payload[at + 4..at + 6].copy_from_slice(&[0xc1, 0xc2]);
                let reply = parse(&[(cp(shape, false), &payload)], ledger, work).unwrap();
                let name = descriptor(&reply, 0).text_record(0, 0).unwrap();
                assert_eq!(name.declared_ccsid(), Some(alias));
                assert_eq!(name.conversion_ccsid(), Some(37));
                let mut out = [0xa5; 4];
                assert_eq!(name.decode_into(&mut out, work).unwrap(), 2);
                assert_eq!(&out, b"AB\xa5\xa5");
            }
        }
    });
}

#[test]
fn super_nested_names_use_their_own_lengths_keep_duplicates_unknowns_and_signed_header_bits() {
    context(DatabaseLimits::default(), |ledger, work| {
        let unknown = nested(0x7fff, None, b"xyz");
        let name = nested(0x3840, Some(1208), b"AB");
        let udt = nested(0x3841, Some(1208), b"TYPE");
        let variable = [unknown.clone(), name.clone(), udt.clone(), name.clone()].concat();
        let mut payload = shape_bytes(FormatShape::Super, &[(496, 4, 9, 0, 0, 0)], variable.len());
        payload[8..12].copy_from_slice(&[5, 2, 255, 128]);
        payload[64..].copy_from_slice(&variable);
        super_region(&mut payload, 0, 64, variable.len());
        let reply = parse(&[(0x3812, &payload)], ledger, work).unwrap();
        let set = descriptor(&reply, 0);
        assert_eq!(set.temporal_header_raw(), Some(&[5, 2, 255, 128][..]));
        assert_eq!(set.text_record_count(0), Some(4));
        let opaque = set.text_record(0, 0).unwrap();
        assert_eq!(opaque.raw(), unknown);
        assert_eq!(opaque.text_raw(), None);
        assert_eq!(
            opaque.decoded_len(work).unwrap_err().kind(),
            Error::UnsupportedType
        );
        assert_eq!(set.text_record(0, 1).unwrap().text_raw(), Some(&b"AB"[..]));
        assert_eq!(set.text_record(0, 2).unwrap().code_point(), Some(0x3841));
        assert_eq!(set.text_record(0, 3).unwrap().text_raw(), Some(&b"AB"[..]));
    });
}

#[test]
fn immutable_super_name_aliases_subregions_and_inline_empty_name_are_valid_and_charged_per_reference()
 {
    context(DatabaseLimits::default(), |ledger, work| {
        let ab = nested(0x3840, Some(1208), b"AB");
        let cd = nested(0x3840, Some(1208), b"CD");
        for subregion in [false, true] {
            let mut payload = shape_bytes(
                FormatShape::Super,
                &[(496, 4, 9, 0, 0, 0), (496, 4, 9, 0, 0, 0)],
                20,
            );
            payload[112..].copy_from_slice(&[ab.clone(), cd.clone()].concat());
            super_region(&mut payload, 0, 112, if subregion { 20 } else { 10 });
            super_region(&mut payload, 1, if subregion { 122 } else { 112 }, 10);
            let reply = parse(&[(0x3812, &payload)], ledger, work).unwrap();
            let set = descriptor(&reply, 0);
            assert_eq!(
                set.text_record_count(0),
                Some(if subregion { 2 } else { 1 })
            );
            assert_eq!(
                set.text_record(1, 0).unwrap().text_raw(),
                Some(if subregion { &b"CD"[..] } else { &b"AB"[..] })
            );
        }
        let mut payload = shape_bytes(FormatShape::Super, &[(496, 4, 9, 0, 0, 0)], 0);
        payload[56..64].copy_from_slice(&nested(0x3840, Some(1208), b""));
        super_region(&mut payload, 0, 56, 8);
        let reply = parse(&[(0x3812, &payload)], ledger, work).unwrap();
        assert_eq!(
            descriptor(&reply, 0).text_record(0, 0).unwrap().text_raw(),
            Some(&b""[..])
        );
    });
}

#[test]
fn known_scalar_mapping_preserves_native_metadata_and_uses_value_descriptor_validation() {
    context(DatabaseLimits::default(), |ledger, work| {
        let cases = [
            (500, 2, 4, 0, 0, ScalarType::Signed16),
            (496, 4, 9, -2, 0, ScalarType::Signed32),
            (492, 8, 19, 0, 0, ScalarType::Signed64),
            (480, 4, 24, 0, 0, ScalarType::F32Bits),
            (480, 8, 53, 0, 0, ScalarType::F64Bits),
            (484, 5, 9, 3, 0, ScalarType::Packed),
            (488, 9, 9, 3, 0, ScalarType::Zoned),
            (452, 4, 0, 0, 1208, ScalarType::Char),
            (448, 6, 0, 0, 1208, ScalarType::Varchar),
            (456, 6, 0, 0, 1208, ScalarType::LongVarchar),
            (468, 4, 0, 0, 1200, ScalarType::Graphic),
            (464, 6, 0, 0, 1200, ScalarType::Vargraphic),
            (472, 6, 0, 0, 1200, ScalarType::LongVargraphic),
            (912, 4, 0, 0, 0, ScalarType::Binary),
            (908, 6, 0, 0, 0, ScalarType::Varbinary),
            (2436, 1, 0, 0, 0, ScalarType::Boolean),
            (404, 8, 0, 0, 0, ScalarType::Blob),
            (408, 8, 0, 0, 1208, ScalarType::Clob),
            (412, 8, 0, 0, 1200, ScalarType::Dbclob),
            (384, 10, 0, 0, 37, ScalarType::Date),
            (388, 8, 0, 0, 37, ScalarType::Time),
            (392, 32, 0, 12, 37, ScalarType::Timestamp),
        ];
        for (kind, width, precision, scale, ccsid, expected) in cases {
            let payload = shape_bytes(
                FormatShape::Extended,
                &[(kind, width, precision, scale, ccsid, 0)],
                0,
            );
            let reply = parse(&[(0x380c, &payload)], ledger, work).unwrap();
            let field = descriptor(&reply, 0).field(0).unwrap();
            assert_eq!(known(field.class()).scalar_type(), expected);
            assert_eq!(field.native().precision(), precision);
            assert_eq!(field.native().scale(), scale);
        }
    });
}

#[test]
fn bitdata_precedes_conversion_and_unsupported_graphic_keeps_two_byte_units() {
    context(DatabaseLimits::default(), |ledger, work| {
        for (kind, width, expected) in [
            (452, 4, ScalarType::Binary),
            (448, 6, ScalarType::Varbinary),
            (456, 6, ScalarType::Varbinary),
            (408, 8, ScalarType::Blob),
        ] {
            let payload = shape_bytes(FormatShape::Extended, &[(kind, width, 0, 0, 65535, 0)], 0);
            let reply = parse(&[(0x380c, &payload)], ledger, work).unwrap();
            assert_eq!(
                known(descriptor(&reply, 0).field(0).unwrap().class()).scalar_type(),
                expected
            );
        }
        for kind in [468, 464, 472] {
            let payload = shape_bytes(FormatShape::Extended, &[(kind, 6, 0, 0, 65535, 0)], 0);
            let reply = parse(&[(0x380c, &payload)], ledger, work).unwrap();
            assert!(
                matches!(descriptor(&reply,0).field(0).unwrap().class(),FieldClass::Scalar(CellDescriptor::Unsupported(native)) if native.ccsid()==65535 && native.width()==6)
            );
        }
        for ccsid in [0, 1] {
            let payload = shape_bytes(FormatShape::Original, &[(452, 4, 0, 0, ccsid, 0)], 0);
            let reply = parse(&[(0x3805, &payload)], ledger, work).unwrap();
            let value = known(descriptor(&reply, 0).field(0).unwrap().class());
            assert_eq!(value.ccsid(), Some(37));
            assert_eq!(
                descriptor(&reply, 0).field(0).unwrap().native().ccsid(),
                ccsid
            );
        }
    });
}

#[test]
fn unknown_ids_bad_known_dimensions_and_unknown_codec_stay_bounded_unsupported() {
    context(DatabaseLimits::default(), |ledger, work| {
        for (kind, width, precision, scale, ccsid) in [
            (480, 6, 0, 0, 0),
            (496, 3, 0, 0, 0),
            (484, 5, -1, 3, 0),
            (488, 9, 9, -1, 0),
            (452, 4, 0, 0, 65400),
            (996, 8, -32768, 32767, 65535),
            (904, 8, 0, 0, 0),
            (988, 4, 0, 0, 0),
            (2452, 4, 0, 0, 0),
            (60000, 0, 0, 0, 0),
        ] {
            let payload = shape_bytes(
                FormatShape::Super,
                &[(kind, width, precision, scale, ccsid, 0)],
                0,
            );
            let reply = parse(&[(0x3812, &payload)], ledger, work).unwrap();
            let field = descriptor(&reply, 0).field(0).unwrap();
            assert!(matches!(
                field.class(),
                FieldClass::Scalar(CellDescriptor::Unsupported(_))
            ));
            assert_eq!(field.width(), usize::try_from(width).unwrap());
        }
    });
}

#[test]
fn locator_metadata_is_not_a_scalar_and_array_flag_requires_explicit_row_rejection() {
    context(DatabaseLimits::default(), |ledger, work| {
        for (kind, expected) in [
            (960, LocatorKind::Blob),
            (964, LocatorKind::Clob),
            (968, LocatorKind::Dbclob),
        ] {
            let mut payload = shape_bytes(FormatShape::Super, &[(kind, 4, 0, 0, 1208, 0)], 0);
            i32put(&mut payload, 33, -1);
            i32put(&mut payload, 42, i32::MAX);
            let reply = parse(&[(0x3812, &payload)], ledger, work).unwrap();
            assert_eq!(
                descriptor(&reply, 0).field(0).unwrap().class(),
                FieldClass::Locator(expected)
            );
        }
        for flag in [0x4000_0000, 0x4800_0000] {
            let mut payload = shape_bytes(FormatShape::Super, &[(496, 4, 9, 0, 0, 0)], 0);
            i32put(&mut payload, 37, flag);
            let reply = parse(&[(0x3812, &payload)], ledger, work).unwrap();
            let set = descriptor(&reply, 0);
            assert_eq!(set.field(0).unwrap().class(), FieldClass::Array);
            assert_eq!(
                set.check_scalar_row(work).unwrap_err().kind(),
                Error::UnsupportedType
            );
        }
        let mut payload = shape_bytes(FormatShape::Super, &[(496, 4, 9, 0, 0, 0)], 0);
        i32put(&mut payload, 37, 0x0800_0000);
        let reply = parse(&[(0x3812, &payload)], ledger, work).unwrap();
        assert_eq!(
            known(descriptor(&reply, 0).field(0).unwrap().class()).scalar_type(),
            ScalarType::Signed32
        );
        let payload = shape_bytes(FormatShape::Extended, &[(10000, 4, 0, 0, 0, 0)], 0);
        let reply = parse(&[(0x380c, &payload)], ledger, work).unwrap();
        assert_eq!(
            descriptor(&reply, 0).field(0).unwrap().class(),
            FieldClass::Array
        );
    });
}

#[test]
fn temporal_iso_policy_is_explicit_and_super_header_is_not_a_query_wide_format_switch() {
    context(DatabaseLimits::default(), |ledger, work| {
        let mut payload = shape_bytes(FormatShape::Super, &[(384, 10, 0, 0, 37, 0)], 0);
        payload[8..12].copy_from_slice(&[255, 128, 1, 2]);
        let reply = parse(&[(0x3812, &payload)], ledger, work).unwrap();
        assert_eq!(
            known(descriptor(&reply, 0).field(0).unwrap().class()).scalar_type(),
            ScalarType::Date
        );
        let reply = MetadataReply::parse(
            envelope(&frame(&[(0x3812, &payload)]), ledger, work),
            MetadataContext {
                server_ccsid: 37,
                temporal: TemporalPolicy::Unsupported,
            },
            work,
        )
        .unwrap();
        assert!(matches!(
            descriptor(&reply, 0).field(0).unwrap().class(),
            FieldClass::Scalar(CellDescriptor::Unsupported(_))
        ));
    });
}

fn supplemental_bytes(records: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = vec![0; 26];
    i32put(&mut bytes, 0, 1);
    bytes[10..14].copy_from_slice(&[255, 128, 0, 1]);
    let variable = records.concat();
    i32put(&mut bytes, 14, 32);
    i32put(&mut bytes, 18, i32::try_from(variable.len()).unwrap());
    bytes.extend_from_slice(&variable);
    bytes
}

#[test]
fn supplemental_offsets_are_outer_cp_relative_and_labels_keep_duplicates_with_server_sentinel() {
    context(DatabaseLimits::default(), |ledger, work| {
        let payload = supplemental_bytes(&[
            nested(0x3900, None, &[0xc1]),
            nested(0x3901, None, &[0xc2]),
            nested(0x3904, None, &[0xc3]),
            nested(0x3902, Some(-1), &[0xc4]),
            nested(0x7fff, None, b"opaque"),
            nested(0x3902, Some(1208), b"NEW"),
        ]);
        let reply = parse(
            &[
                (0x7fff, &[0x5a; 91]),
                (0x3811, &payload),
                (0x3811, &payload),
            ],
            ledger,
            work,
        )
        .unwrap();
        assert_eq!(reply.record_count(), 2);
        let MetadataRecordRef::Supplemental(extra) = reply.record(0).unwrap() else {
            panic!()
        };
        assert_eq!(extra.column_count(), Some(1));
        let column = extra.column(0).unwrap();
        assert_eq!(column.index(), 0);
        assert_eq!(column.bitmap_raw(), &[255, 128, 0, 1]);
        assert_eq!(column.record_count(), 6);
        for index in 0..4 {
            let name = column.record(index).unwrap();
            let mut out = [0; 1];
            assert_eq!(name.decode_into(&mut out, work).unwrap(), 1);
            assert_eq!(out, [b'A' + u8::try_from(index).unwrap()]);
        }
        assert_eq!(column.record(3).unwrap().declared_ccsid(), Some(-1));
        assert_eq!(column.record(4).unwrap().text_raw(), None);
        assert_eq!(column.record(5).unwrap().text_raw(), Some(&b"NEW"[..]));
        assert!(column.record(6).is_none());
        assert_eq!(extra.raw().expose(), payload);
    });
}

#[test]
fn supplemental_label_unknown_ccsid_and_unconfirmed_zero_one_aliases_never_fallback() {
    context(DatabaseLimits::default(), |ledger, work| {
        for ccsid in [0, 1, -136] {
            let payload = supplemental_bytes(&[nested(0x3902, Some(ccsid), b"AB")]);
            let reply = parse(&[(0x3811, &payload)], ledger, work).unwrap();
            let MetadataRecordRef::Supplemental(extra) = reply.record(0).unwrap() else {
                panic!()
            };
            let column = extra.column(0).unwrap();
            let label = column.record(0).unwrap();
            let mut output = [0xa5; 5];
            assert_eq!(
                label.decode_into(&mut output, work).unwrap_err().kind(),
                Error::UnsupportedCcsid
            );
            assert_eq!(output, [0xa5; 5]);
            assert_eq!(label.text_raw(), Some(&b"AB"[..]));
        }
    });
}

#[test]
fn every_fixed_header_and_record_truncation_is_rejected_except_explicit_no_data() {
    context(DatabaseLimits::default(), |ledger, work| {
        for shape in [
            FormatShape::Original,
            FormatShape::Extended,
            FormatShape::Super,
        ] {
            let payload = shape_bytes(shape, &[(496, 4, 9, 0, 0, 0)], 0);
            for length in 1..payload.len() {
                assert_eq!(
                    parse(&[(cp(shape, false), &payload[..length])], ledger, work)
                        .unwrap_err()
                        .kind(),
                    Error::InvalidLength
                );
            }
        }
        let payload = supplemental_bytes(&[nested(0x3902, Some(1208), b"AB")]);
        for length in 1..payload.len() {
            assert_eq!(
                parse(&[(0x3811, &payload[..length])], ledger, work)
                    .unwrap_err()
                    .kind(),
                Error::InvalidLength
            );
        }
    });
}

#[test]
fn signed_negative_counts_widths_strides_and_name_lengths_do_not_wrap_or_normalize() {
    context(DatabaseLimits::default(), |ledger, work| {
        for shape in [
            FormatShape::Original,
            FormatShape::Extended,
            FormatShape::Super,
        ] {
            let original = shape == FormatShape::Original;
            let base = if original { 8 } else { 16 };
            for offset in [4, if original { 6 } else { 12 }, base + 4] {
                let mut payload = shape_bytes(shape, &[(496, 4, 9, 0, 0, 0)], 0);
                if original {
                    i16put(&mut payload, offset, -1);
                } else {
                    i32put(&mut payload, offset, -1);
                }
                assert_eq!(
                    parse(&[(cp(shape, false), &payload)], ledger, work)
                        .unwrap_err()
                        .kind(),
                    Error::InvalidLength
                );
            }
            if !matches!(shape, FormatShape::Super) {
                let at = if original { 28 } else { 46 };
                for length in [-1, 31] {
                    let mut payload = shape_bytes(shape, &[(496, 4, 9, 0, 0, 0)], 0);
                    i16put(&mut payload, at, length);
                    assert_eq!(
                        parse(&[(cp(shape, false), &payload)], ledger, work)
                            .unwrap_err()
                            .kind(),
                        Error::InvalidLength
                    );
                }
            }
        }
    });
}

#[test]
fn cumulative_width_must_fit_record_even_for_unknown_scalar_or_array() {
    context(DatabaseLimits::default(), |ledger, work| {
        for kind in [496, 60000, 10000] {
            let mut payload = shape_bytes(
                FormatShape::Extended,
                &[(kind, 4, 0, 0, 0, 0), (kind, 4, 0, 0, 0, 0)],
                0,
            );
            i32put(&mut payload, 12, 7);
            assert_eq!(
                parse(&[(0x380c, &payload)], ledger, work)
                    .unwrap_err()
                    .kind(),
                Error::InvalidLength
            );
        }
    });
}

#[test]
fn super_nested_short_overlong_negative_pointer_and_nonempty_oob_are_rejected_before_mapping() {
    context(DatabaseLimits::default(), |ledger, work| {
        for (offset, length, variable) in [
            (48, -1, vec![]),
            (-1, 8, vec![]),
            (48, 8, vec![]),
            (48, 5, vec![0; 5]),
            (48, 6, vec![0, 0, 0, 5, 0x38, 0x40]),
            (48, 8, vec![0, 0, 0, 9, 0x38, 0x40, 4, 184]),
            (48, 6, vec![0, 0, 0, 6, 0x38, 0x40]),
        ] {
            let mut payload = shape_bytes(
                FormatShape::Super,
                &[(60000, 4, 0, 0, 0, 0)],
                variable.len(),
            );
            payload[64..].copy_from_slice(&variable);
            i32put(&mut payload, 48, offset);
            i32put(&mut payload, 52, length);
            assert_eq!(
                parse(&[(0x3812, &payload)], ledger, work)
                    .unwrap_err()
                    .kind(),
                Error::InvalidLength
            );
        }
        let mut payload = shape_bytes(FormatShape::Super, &[(496, 4, 9, 0, 0, 0)], 0);
        i32put(&mut payload, 48, -1);
        assert!(parse(&[(0x3812, &payload)], ledger, work).is_ok());
    });
}

#[test]
fn supplemental_outer_offsets_check_subtraction_and_nested_bounds() {
    context(DatabaseLimits::default(), |ledger, work| {
        for outer in [-1, 0, 5, 33, i32::MAX] {
            let mut payload = supplemental_bytes(&[nested(0x3902, Some(1208), b"AB")]);
            i32put(&mut payload, 14, outer);
            assert_eq!(
                parse(&[(0x3811, &payload)], ledger, work)
                    .unwrap_err()
                    .kind(),
                Error::InvalidLength
            );
        }
        let mut payload = supplemental_bytes(&[]);
        i32put(&mut payload, 14, -1);
        assert!(parse(&[(0x3811, &payload)], ledger, work).is_ok());
        for at in [0, 18] {
            let mut payload = supplemental_bytes(&[]);
            i32put(&mut payload, at, -1);
            assert_eq!(
                parse(&[(0x3811, &payload)], ledger, work)
                    .unwrap_err()
                    .kind(),
                Error::InvalidLength
            );
        }
    });
}

#[test]
fn aggregate_metadata_columns_markers_and_alias_walks_cannot_bypass_limits() {
    for (resource, maximum, code) in [
        (Resource::Columns, 1, 0x3805),
        (Resource::Markers, 1, 0x3808),
        (Resource::MetadataFields, 4, 0x3805),
    ] {
        context(settings(resource, maximum), |ledger, work| {
            let payload = shape_bytes(FormatShape::Original, &[(496, 4, 9, 0, 0, 0)], 0);
            assert_eq!(
                parse(&[(code, &payload), (code, &payload)], ledger, work)
                    .unwrap_err()
                    .kind(),
                Error::Limit
            );
        });
    }
    context(settings(Resource::MetadataFields, 4), |ledger, work| {
        let name = nested(0x3840, Some(1208), b"AB");
        let mut payload = shape_bytes(
            FormatShape::Super,
            &[(496, 4, 9, 0, 0, 0), (496, 4, 9, 0, 0, 0)],
            10,
        );
        payload[112..].copy_from_slice(&name);
        super_region(&mut payload, 0, 112, 10);
        super_region(&mut payload, 1, 112, 10);
        assert_eq!(
            parse(&[(0x3812, &payload)], ledger, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
    });
}

#[test]
fn metadata_payload_and_lob_maximum_do_not_consume_scalar_value_cap_but_field_width_does() {
    context(settings(Resource::ValueBytes, 4), |ledger, work| {
        let mut payload = shape_bytes(FormatShape::Extended, &[(960, 4, 0, 0, 0, 0)], 0);
        i32put(&mut payload, 42, i32::MAX);
        assert!(parse(&[(0x380c, &payload)], ledger, work).is_ok());
        let payload = shape_bytes(FormatShape::Extended, &[(60000, 5, 0, 0, 0, 0)], 0);
        assert_eq!(
            parse(&[(0x380c, &payload)], ledger, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
    });
}

#[test]
fn locator_physical_width_uses_the_same_initial_and_current_value_cap() {
    for kind in [960, 964, 968] {
        let mut payload = shape_bytes(FormatShape::Extended, &[(kind, 4, 0, 0, 0, 0)], 0);
        // These opaque remote hints do not enlarge the four-byte physical LOC field.
        i32put(&mut payload, 33, i32::MIN);
        i32put(&mut payload, 42, i32::MAX);
        let reply = context(settings(Resource::ValueBytes, 4), |ledger, work| {
            parse(&[(0x380c, &payload)], ledger, work).unwrap()
        });
        context(settings(Resource::ValueBytes, 4), |_, work| {
            descriptor(&reply, 0).check_current_limits(work).unwrap();
            reply.check_current_limits(work).unwrap();
        });
        context(settings(Resource::ValueBytes, 3), |_, work| {
            assert_eq!(
                descriptor(&reply, 0)
                    .check_current_limits(work)
                    .unwrap_err()
                    .kind(),
                Error::Limit
            );
            assert_eq!(
                reply.check_current_limits(work).unwrap_err().kind(),
                Error::Limit
            );
        });
        context(settings(Resource::ValueBytes, 3), |ledger, work| {
            assert_eq!(
                parse(&[(0x380c, &payload)], ledger, work)
                    .unwrap_err()
                    .kind(),
                Error::Limit
            );
        });
    }
}

#[test]
fn child_owner_is_same_ledger_redacted_and_all_charges_release_on_success_or_failure() {
    context(DatabaseLimits::default(), |ledger, work| {
        let before = ledger.used().unwrap();
        {
            let payload = shape_bytes(FormatShape::Original, &[(496, 4, 9, 0, 0, 0)], 0);
            let reply = parse(&[(0x3805, &payload)], ledger, work).unwrap();
            assert!(ledger.used().unwrap().0 > before.0);
            assert!(reply.metadata_charge() > 0);
            let set = descriptor(&reply, 0);
            let text = set.text_record(0, 0).unwrap();
            assert_eq!(format!("{reply:?}"), "SQL metadata { redacted }");
            assert_eq!(format!("{set}"), "SQL metadata { redacted }");
            assert_eq!(format!("{text:?}"), "SQL metadata { redacted }");
            reply.check_current_limits(work).unwrap();
        }
        assert_eq!(ledger.used().unwrap(), before);
        let mut bad = shape_bytes(FormatShape::Original, &[(496, 4, 9, 0, 0, 0)], 0);
        i16put(&mut bad, 28, 31);
        assert!(parse(&[(0x3805, &bad)], ledger, work).is_err());
        assert_eq!(ledger.used().unwrap(), before);
    });
}

#[test]
fn retaining_a_raw_child_after_reply_drop_keeps_backing_and_releases_at_last_owner() {
    context(DatabaseLimits::default(), |ledger, work| {
        let before = ledger.used().unwrap();
        let child = {
            let payload = shape_bytes(FormatShape::Original, &[(496, 4, 9, 0, 0, 0)], 0);
            let reply = parse(&[(0x3805, &payload)], ledger, work).unwrap();
            descriptor(&reply, 0).raw().slice(0, 4, work).unwrap()
        };
        assert_eq!(child.expose(), &[0x12, 0x34, 0x56, 0x78]);
        assert!(ledger.used().unwrap().0 > before.0);
        drop(child);
        assert_eq!(ledger.used().unwrap(), before);
    });
}

#[test]
fn explicit_text_conversion_is_atomic_for_invalid_text_and_small_output() {
    context(DatabaseLimits::default(), |ledger, work| {
        for bytes in [&b"AB"[..], &[255][..]] {
            let mut payload = shape_bytes(FormatShape::Original, &[(496, 4, 9, 0, 0, 0)], 0);
            i16put(&mut payload, 28, i16::try_from(bytes.len()).unwrap());
            payload[32..32 + bytes.len()].copy_from_slice(bytes);
            let reply = parse(&[(0x3805, &payload)], ledger, work).unwrap();
            let name = descriptor(&reply, 0).text_record(0, 0).unwrap();
            let mut out = [0xa5; 1];
            assert_eq!(
                name.decode_into(&mut out, work).unwrap_err().kind(),
                if bytes.len() == 2 {
                    Error::OutputTooSmall
                } else {
                    Error::InvalidValue
                }
            );
            assert_eq!(out, [0xa5]);
        }
    });
}

#[test]
fn operation_work_exhaustion_during_conversion_keeps_caller_output_unchanged() {
    let reply = context(DatabaseLimits::default(), |ledger, work| {
        let mut payload = shape_bytes(FormatShape::Original, &[(496, 4, 9, 0, 0, 0)], 0);
        i16put(&mut payload, 28, 2);
        payload[32..34].copy_from_slice(b"AB");
        parse(&[(0x3805, &payload)], ledger, work).unwrap()
    });
    for cap in [3, 5, 7, 8] {
        context(settings(Resource::OperationWork, cap), |_, work| {
            let name = descriptor(&reply, 0).text_record(0, 0).unwrap();
            let mut out = [0xa5; 8];
            assert_eq!(
                name.decode_into(&mut out, work).unwrap_err().kind(),
                Error::Limit
            );
            assert_eq!(out, [0xa5; 8]);
        });
    }
    context(settings(Resource::OperationWork, 9), |_, work| {
        let name = descriptor(&reply, 0).text_record(0, 0).unwrap();
        let mut out = [0xa5; 8];
        assert_eq!(name.decode_into(&mut out, work).unwrap(), 2);
        assert_eq!(&out, b"AB\xa5\xa5\xa5\xa5\xa5\xa5");
    });
}

#[test]
fn lower_current_limits_recheck_retained_physical_metadata_and_scalar_policies() {
    let reply = context(DatabaseLimits::default(), |ledger, work| {
        let payload = shape_bytes(
            FormatShape::Original,
            &[(496, 4, 9, 0, 0, 0), (496, 4, 9, 0, 0, 0)],
            0,
        );
        parse(&[(0x3805, &payload)], ledger, work).unwrap()
    });
    for (resource, maximum) in [
        (Resource::Columns, 1),
        (Resource::MetadataFields, 4),
        (Resource::ValueBytes, 3),
        (Resource::RowBytes, 7),
    ] {
        context(settings(resource, maximum), |_, work| {
            assert_eq!(
                reply.check_current_limits(work).unwrap_err().kind(),
                Error::Limit
            );
        });
    }
    context(settings(Resource::MetadataFields, 3), |_, work| {
        assert_eq!(
            descriptor(&reply, 0)
                .check_current_limits(work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
    });
}

#[test]
fn descriptor_checks_full_physical_and_expanded_frame_policies_not_only_its_payload() {
    use ts5250_hostserver::database::rle::ReplyCompression;
    let (reply, physical_len, logical_len) = context(DatabaseLimits::default(), |ledger, work| {
        let payload = shape_bytes(FormatShape::Original, &[(496, 4, 9, 0, 0, 0)], 0);
        let logical = frame(&[(0x7fff, &[0x5a; 64]), (0x3805, &payload)]);
        // Independent literal-only RLE wrapper; escaping does not require compression to save space.
        let mut encoded = vec![];
        for byte in &logical[40..] {
            encoded.push(*byte);
            if *byte == 0x1b {
                encoded.push(*byte);
            }
        }
        let mut wrapper = u32::try_from(logical.len() - 40)
            .unwrap()
            .to_be_bytes()
            .to_vec();
        wrapper.extend_from_slice(&encoded);
        let mut physical = frame(&[(0x3832, &wrapper)]);
        physical[24..28].copy_from_slice(&0x8000_0000u32.to_be_bytes());
        let raw = RawRegion::copy(RawBackingKind::Frame, &physical, ledger, work).unwrap();
        let env = ReplyEnvelope::parse_with_compression(&raw, ReplyCompression::Rle, work).unwrap();
        let reply = MetadataReply::parse(
            env,
            MetadataContext {
                server_ccsid: 37,
                temporal: TemporalPolicy::Iso,
            },
            work,
        )
        .unwrap();
        (reply, physical.len(), logical.len())
    });
    for (resource, amount) in [
        (Resource::FrameBytes, physical_len - 1),
        (Resource::ExpandedBytes, logical_len - 1),
    ] {
        context(
            settings(resource, u64::try_from(amount).unwrap()),
            |_, work| {
                assert_eq!(
                    descriptor(&reply, 0)
                        .check_current_limits(work)
                        .unwrap_err()
                        .kind(),
                    Error::Limit
                );
                assert_eq!(
                    reply.check_current_limits(work).unwrap_err().kind(),
                    Error::Limit
                );
            },
        );
    }
}

#[test]
fn format_consumer_rechecks_envelope_policy_before_retaining_or_mapping() {
    let (env, length) = context(DatabaseLimits::default(), |ledger, work| {
        let payload = shape_bytes(FormatShape::Original, &[(496, 4, 9, 0, 0, 0)], 0);
        let bytes = frame(&[(0x3805, &payload)]);
        (envelope(&bytes, ledger, work), bytes.len())
    });
    context(
        settings(Resource::FrameBytes, u64::try_from(length - 1).unwrap()),
        |_, work| {
            assert_eq!(
                MetadataReply::parse(
                    env,
                    MetadataContext {
                        server_ccsid: 37,
                        temporal: TemporalPolicy::Iso
                    },
                    work
                )
                .unwrap_err()
                .kind(),
                Error::Limit
            );
        },
    );
}

#[test]
fn global_metadata_count_includes_supplemental_columns_and_each_duplicate_label() {
    context(settings(Resource::MetadataFields, 4), |ledger, work| {
        let payload = supplemental_bytes(&[
            nested(0x3902, Some(1208), b"A"),
            nested(0x3902, Some(1208), b"B"),
            nested(0x3902, Some(1208), b"C"),
        ]);
        assert_eq!(
            parse(&[(0x3811, &payload)], ledger, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
    });
}

#[test]
fn fixed_name_exact_thirty_byte_limit_and_noncanonical_description_word_preserve_all_bytes() {
    context(DatabaseLimits::default(), |ledger, work| {
        for shape in [FormatShape::Original, FormatShape::Extended] {
            let mut payload = shape_bytes(shape, &[(496, 4, i16::MIN, i16::MAX, 0, 0)], 0);
            let (field, name) = if shape == FormatShape::Original {
                (8, 28)
            } else {
                (16, 46)
            };
            i16put(&mut payload, field, -1);
            i16put(&mut payload, name, 30);
            payload[name + 4..name + 34].fill(b'X');
            let reply = parse(&[(cp(shape, false), &payload)], ledger, work).unwrap();
            let set = descriptor(&reply, 0);
            assert_eq!(set.field(0).unwrap().description_word(), 65535);
            assert_eq!(known(set.field(0).unwrap().class()).precision(), i16::MIN);
            assert_eq!(known(set.field(0).unwrap().class()).scale(), i16::MAX);
            assert_eq!(
                set.text_record(0, 0).unwrap().text_raw(),
                Some(&[b'X'; 30][..])
            );
        }
    });
}

#[test]
fn valid_empty_supplemental_header_is_present_and_keeps_opaque_header_tail() {
    context(DatabaseLimits::default(), |ledger, work| {
        let mut payload = vec![0; 14];
        payload[4..].fill(0x5a);
        let reply = parse(&[(0x3811, &payload)], ledger, work).unwrap();
        let MetadataRecordRef::Supplemental(extra) = reply.record(0).unwrap() else {
            panic!()
        };
        assert!(extra.has_data());
        assert_eq!(extra.column_count(), Some(0));
        assert!(extra.column(0).is_none());
        assert_eq!(extra.raw().expose(), payload);
    });
}
