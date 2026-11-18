//! Literal outbound fixtures and independent policy oracles; no host, Java, Node or transport.
use ts5250_hostserver::database::{
    binding::{Binding, BindingPlan, ParameterShape},
    cell::{RawBackingKind, RawRegion},
    error::DatabaseErrorKind as Error,
    format::{
        DescriptorRole, DescriptorSet, FormatShape, LocatorKind, MarkerDirection, MetadataContext,
        MetadataRecordRef, MetadataReply, TemporalPolicy,
    },
    limits::{DatabaseLimits, LimitSettings, OperationWork, Resource, RetainedLedger, WorkBudget},
    row::{LocatorState, RowBatch, RowCellRef},
    temporal::Date,
    value::{SqlValue, ValueRef},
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
fn policy(resource: Resource, amount: u64) -> DatabaseLimits {
    let mut limits = LimitSettings::default();
    limits.set(resource, amount);
    if resource == Resource::ValueBytes {
        limits.set(Resource::ChunkBytes, amount.min(65536));
    }
    if resource == Resource::RowBytes {
        limits.set(Resource::ValueBytes, amount.min(1048576));
        limits.set(Resource::ChunkBytes, amount.min(65536));
    }
    DatabaseLimits::new(limits).unwrap()
}
fn i16put(out: &mut [u8], at: usize, value: i16) {
    out[at..at + 2].copy_from_slice(&value.to_be_bytes());
}
fn i32put(out: &mut [u8], at: usize, value: i32) {
    out[at..at + 4].copy_from_slice(&value.to_be_bytes());
}
fn frame(cp: u16, payload: &[u8]) -> Vec<u8> {
    let mut out = vec![0; 46 + payload.len()];
    i32put(&mut out, 0, i32::try_from(46 + payload.len()).unwrap());
    out[6..8].copy_from_slice(&[0xe0, 4]);
    out[16..20].copy_from_slice(&[0, 20, 0x28, 0]);
    i32put(&mut out, 40, i32::try_from(payload.len() + 6).unwrap());
    out[44..46].copy_from_slice(&cp.to_be_bytes());
    out[46..].copy_from_slice(payload);
    out
}
fn envelope(
    cp: u16,
    payload: &[u8],
    ledger: &RetainedLedger,
    work: &mut OperationWork<'_>,
) -> ReplyEnvelope {
    let raw = RawRegion::copy(RawBackingKind::Frame, &frame(cp, payload), ledger, work).unwrap();
    ReplyEnvelope::parse(&raw, work).unwrap()
}
#[derive(Clone, Copy)]
struct Meta {
    ty: u16,
    width: i32,
    precision: i16,
    scale: i16,
    ccsid: u16,
    direction: u8,
    maximum: i32,
}
fn meta(ty: u16, width: i32) -> Meta {
    Meta {
        ty,
        width,
        precision: -7,
        scale: 0,
        ccsid: 0,
        direction: 0xf0,
        maximum: -1,
    }
}
fn metadata_fixture(
    fields: &[Meta],
    shape: FormatShape,
    role: DescriptorRole,
    ledger: &RetainedLedger,
    work: &mut OperationWork<'_>,
) -> MetadataReply {
    let (head, step, cp) = match (shape, role) {
        (FormatShape::Original, DescriptorRole::Markers) => (8, 54, 0x3808),
        (FormatShape::Extended, DescriptorRole::Markers) => (16, 64, 0x380d),
        (FormatShape::Super, DescriptorRole::Markers) => (16, 48, 0x3813),
        (FormatShape::Original, DescriptorRole::Columns) => (8, 54, 0x3805),
        (FormatShape::Extended, DescriptorRole::Columns) => (16, 64, 0x380c),
        (FormatShape::Super, DescriptorRole::Columns) => (16, 48, 0x3812),
    };
    let mut out = vec![0; head + fields.len() * step];
    i32put(&mut out, 0, 0x55551234);
    let stride: i32 = fields.iter().map(|f| f.width).sum();
    if shape == FormatShape::Original {
        i16put(&mut out, 4, fields.len() as i16);
        i16put(&mut out, 6, stride as i16);
    } else {
        i32put(&mut out, 4, fields.len() as i32);
        i32put(&mut out, 12, stride);
    }
    for (index, field) in fields.iter().enumerate() {
        let at = head + index * step;
        i16put(&mut out, at + 2, field.ty as i16);
        let scale = if shape == FormatShape::Original {
            i16put(&mut out, at + 4, field.width as i16);
            at + 6
        } else {
            i32put(&mut out, at + 4, field.width);
            at + 8
        };
        i16put(&mut out, scale, field.scale);
        i16put(&mut out, scale + 2, field.precision);
        i16put(&mut out, scale + 4, field.ccsid as i16);
        out[scale + 6] = field.direction;
        if shape != FormatShape::Original {
            i32put(&mut out, at + 17, -17);
            i32put(&mut out, at + 26, field.maximum);
        }
        if shape != FormatShape::Super {
            let name = at
                + if shape == FormatShape::Original {
                    20
                } else {
                    30
                };
            i16put(&mut out, name, 2);
            i16put(&mut out, name + 2, 1208);
            out[name + 4..name + 6].copy_from_slice(b"AB");
        }
    }
    MetadataReply::parse(
        envelope(cp, &out, ledger, work),
        MetadataContext {
            server_ccsid: 37,
            temporal: TemporalPolicy::Iso,
        },
        work,
    )
    .unwrap()
}
fn set(metadata: &MetadataReply) -> &DescriptorSet {
    let MetadataRecordRef::Descriptors(set) = metadata.record(0).unwrap() else {
        panic!("descriptors")
    };
    set
}
fn both(plan: &BindingPlan<'_>, work: &mut OperationWork<'_>) -> (Vec<u8>, Vec<u8>) {
    let (a, b) = plan.encoded_lengths(work).unwrap();
    let mut descriptor = vec![0xa5; a + 3];
    let mut row = vec![0xa6; b + 3];
    assert_eq!(
        plan.encode_pair_into(&mut descriptor, &mut row, work)
            .unwrap(),
        (a, b)
    );
    assert_eq!(&descriptor[a..], &[0xa5; 3]);
    assert_eq!(&row[b..], &[0xa6; 3]);
    descriptor.truncate(a);
    row.truncate(b);
    (descriptor, row)
}
fn source_packet(shape: ParameterShape) -> (Vec<u8>, Vec<u8>) {
    let (head, step, rowhead) = if shape == ParameterShape::Original {
        (8, 54, 14)
    } else {
        (16, 64, 20)
    };
    let mut descriptor = vec![0; head + 5 * step];
    i32put(&mut descriptor, 0, 1);
    if shape == ParameterShape::Original {
        i16put(&mut descriptor, 4, 5);
        i16put(&mut descriptor, 6, 20);
    } else {
        i32put(&mut descriptor, 4, 5);
        i32put(&mut descriptor, 12, 20);
    }
    for i in 0..5 {
        let at = head + i * step;
        i16put(&mut descriptor, at, step as i16);
        i16put(&mut descriptor, at + 2, 497);
        let scale = if shape == ParameterShape::Original {
            i16put(&mut descriptor, at + 4, 4);
            at + 6
        } else {
            i32put(&mut descriptor, at + 4, 4);
            at + 8
        };
        i16put(&mut descriptor, scale + 2, 10);
    }
    let mut row = vec![0; rowhead + 10 + 20];
    i32put(&mut row, 0, 1);
    i32put(&mut row, 4, 1);
    i16put(&mut row, 8, 5);
    i16put(&mut row, 10, 2);
    if shape == ParameterShape::Original {
        i16put(&mut row, 12, 20);
    } else {
        i32put(&mut row, 16, 20);
    }
    for (i, v) in [0, -1, -5, -7, 0].into_iter().enumerate() {
        i16put(&mut row, rowhead + i * 2, v);
    }
    i32put(&mut row, rowhead + 10, 42);
    (descriptor, row)
}
#[test]
fn fresh_original_and_extended_payloads_match_complete_literal_packets_without_echoing_super() {
    context(DatabaseLimits::default(), |ledger, work| {
        let mut fields = [meta(497, 4); 5];
        fields[4].direction = 0xf1;
        let metadata = metadata_fixture(
            &fields,
            FormatShape::Super,
            DescriptorRole::Markers,
            ledger,
            work,
        );
        let value = SqlValue::signed32(42, 0, ledger, work).unwrap();
        let input = [
            Binding::Value(&value),
            Binding::Null,
            Binding::Default,
            Binding::Unassigned,
            Binding::Output,
        ];
        for shape in [ParameterShape::Original, ParameterShape::Extended] {
            let plan = BindingPlan::new(set(&metadata), shape, &input, ledger, work).unwrap();
            assert!(plan.output_expected());
            assert_eq!(plan.physical_stride(), 20);
            assert_eq!(plan.direction(4), Some(MarkerDirection::Output));
            assert_eq!(plan.indicator(4), Some(0));
            assert_eq!(both(&plan, work), source_packet(shape));
            let owned = plan.encode_owned(work).unwrap();
            assert_eq!(owned.descriptor_raw().expose(), source_packet(shape).0);
            assert_eq!(owned.row_raw().expose(), source_packet(shape).1);
        }
    });
}
#[test]
fn scalar_canonical_precision_scale_and_raw_ccsid_are_distinct_from_received_metadata() {
    context(DatabaseLimits::default(), |ledger, work| {
        for (ty, width, expected_p, expected_s) in [
            (500, 2, 5, -2),
            (496, 4, 10, -2),
            (492, 8, 19, 0),
            (480, 4, 24, 0),
            (480, 8, 53, 0),
            (2436, 1, 1, 0),
            (452, 4, 4, 0),
            (448, 8, 6, 0),
            (456, 8, 6, 0),
            (912, 4, 4, 0),
            (908, 8, 6, 0),
            (468, 4, 2, 0),
            (464, 8, 3, 0),
            (472, 8, 3, 0),
            (404, 8, 4, 0),
            (408, 8, 4, 0),
            (412, 8, 2, 0),
            (384, 10, 10, 0),
            (388, 8, 8, 0),
            (392, 26, 26, 6),
        ] {
            let mut field = meta(ty, width);
            field.direction = 0xf1;
            field.scale = if ty == 392 { 6 } else { -2 };
            field.ccsid = if matches!(ty, 468 | 464 | 472 | 412) {
                1200
            } else if matches!(ty, 452 | 448 | 456 | 408 | 384 | 388 | 392) {
                1
            } else {
                0
            };
            let metadata = metadata_fixture(
                &[field],
                FormatShape::Extended,
                DescriptorRole::Markers,
                ledger,
                work,
            );
            let plan = BindingPlan::new(
                set(&metadata),
                ParameterShape::Extended,
                &[Binding::Output],
                ledger,
                work,
            )
            .unwrap();
            let out = plan.outbound_native(0).unwrap();
            assert_eq!(
                (out.precision(), out.scale()),
                (expected_p, expected_s),
                "type {ty}"
            );
            assert_eq!(out.ccsid(), field.ccsid);
            assert_eq!(plan.source_native(0).unwrap().precision(), -7);
            let (descriptor, _) = both(&plan, work);
            assert_eq!(&descriptor[28..30], &field.ccsid.to_be_bytes());
            assert_eq!(descriptor[30], 0);
        }
    });
}
#[test]
fn output_reservations_have_source_pristine_patterns_and_are_not_normal_empty_inputs() {
    context(DatabaseLimits::default(), |ledger, work| {
        type ReservationCase = (u16, i32, i16, i16, u16, &'static [u8]);
        let cases: [ReservationCase; 10] = [
            (452, 3, 0, 0, 37, &[0, 0, 0]),
            (468, 4, 0, 0, 1200, &[0; 4]),
            (2436, 1, 0, 0, 0, &[0xf0]),
            (484, 3, 5, 2, 0, &[0, 0, 0x0f]),
            (488, 5, 5, 2, 0, &[0xf0; 5]),
            (384, 10, 0, 0, 1208, b"0000-01-00"),
            (388, 8, 0, 0, 1208, b"00.00.00"),
            (392, 19, 0, 0, 1208, b"0000-01-00-00.00.00"),
            (392, 23, 0, 3, 1208, b"0000-01-00-00.00.00.000"),
            (404, 7, 0, 0, 0, &[0; 7]),
        ];
        for (ty, width, p, s, ccsid, expected) in cases {
            let mut f = meta(ty, width);
            f.precision = p;
            f.scale = s;
            f.ccsid = ccsid;
            f.direction = 0xf1;
            let metadata = metadata_fixture(
                &[f],
                FormatShape::Extended,
                DescriptorRole::Markers,
                ledger,
                work,
            );
            let plan = BindingPlan::new(
                set(&metadata),
                ParameterShape::Extended,
                &[Binding::Output],
                ledger,
                work,
            )
            .unwrap();
            let (_, row) = both(&plan, work);
            assert_eq!(&row[20..22], &[0, 0]);
            assert_eq!(&row[22..], expected, "type {ty}");
        }
        let mut f = meta(452, 3);
        f.ccsid = 37;
        let metadata = metadata_fixture(
            &[f],
            FormatShape::Extended,
            DescriptorRole::Markers,
            ledger,
            work,
        );
        let empty = SqlValue::text(String::new(), ledger, work).unwrap();
        let plan = BindingPlan::new(
            set(&metadata),
            ParameterShape::Extended,
            &[Binding::Value(&empty)],
            ledger,
            work,
        )
        .unwrap();
        assert_eq!(&both(&plan, work).1[22..], &[0x40; 3]);
        assert!(Date::new(0, 1, 0).is_err());
    });
}
#[test]
fn null_default_and_unassigned_zero_the_full_slot_and_native_null_owner_is_normalized() {
    context(DatabaseLimits::default(), |ledger, work| {
        let metadata = metadata_fixture(
            &[meta(497, 4)],
            FormatShape::Extended,
            DescriptorRole::Markers,
            ledger,
            work,
        );
        let null = SqlValue::null(ledger, work).unwrap();
        for (input, indicator) in [
            (Binding::Null, -1),
            (Binding::Value(&null), -1),
            (Binding::Default, -5),
            (Binding::Unassigned, -7),
        ] {
            let plan = BindingPlan::new(
                set(&metadata),
                ParameterShape::Extended,
                &[input],
                ledger,
                work,
            )
            .unwrap();
            assert_eq!(plan.indicator(0), Some(indicator));
            assert!(!plan.output_expected());
            let (_, row) = both(&plan, work);
            assert_eq!(&row[20..22], &indicator.to_be_bytes());
            assert_eq!(&row[22..], &[0; 4]);
        }
    });
}
#[test]
fn original_nullability_direction_and_missing_bindings_are_checked_before_output() {
    context(DatabaseLimits::default(), |ledger, work| {
        let value = SqlValue::signed32(42, 0, ledger, work).unwrap();
        let inputs = [
            Binding::Value(&value),
            Binding::Null,
            Binding::Default,
            Binding::Unassigned,
            Binding::Output,
        ];
        for direction in [0xf0, 0xf1, 0xf2, 0x7f] {
            let mut f = meta(496, 4);
            f.direction = direction;
            let metadata = metadata_fixture(
                &[f],
                FormatShape::Extended,
                DescriptorRole::Markers,
                ledger,
                work,
            );
            for input in inputs {
                let result = BindingPlan::new(
                    set(&metadata),
                    ParameterShape::Extended,
                    &[input],
                    ledger,
                    work,
                );
                let valid = match direction {
                    0xf0 | 0xf2 => matches!(
                        input,
                        Binding::Value(_) | Binding::Default | Binding::Unassigned
                    ),
                    0xf1 => matches!(input, Binding::Output),
                    _ => false,
                };
                assert_eq!(result.is_ok(), valid);
            }
            assert!(
                BindingPlan::new(set(&metadata), ParameterShape::Extended, &[], ledger, work)
                    .is_err()
            );
        }
        let metadata = metadata_fixture(
            &[meta(497, 4)],
            FormatShape::Extended,
            DescriptorRole::Columns,
            ledger,
            work,
        );
        assert_eq!(
            BindingPlan::new(
                set(&metadata),
                ParameterShape::Extended,
                &[Binding::Value(&value)],
                ledger,
                work
            )
            .unwrap_err()
            .kind(),
            Error::InvalidInput
        );
    });
}
#[test]
fn every_output_direction_requests_output_even_for_input_output_null_default_or_unassigned() {
    context(DatabaseLimits::default(), |ledger, work| {
        let mut f = meta(497, 4);
        f.direction = 0xf2;
        let metadata = metadata_fixture(
            &[f],
            FormatShape::Extended,
            DescriptorRole::Markers,
            ledger,
            work,
        );
        let value = SqlValue::signed32(42, 0, ledger, work).unwrap();
        for input in [
            Binding::Value(&value),
            Binding::Null,
            Binding::Default,
            Binding::Unassigned,
        ] {
            let plan = BindingPlan::new(
                set(&metadata),
                ParameterShape::Extended,
                &[input],
                ledger,
                work,
            )
            .unwrap();
            assert!(plan.output_expected());
            assert_eq!(plan.direction(0), Some(MarkerDirection::InputOutput));
        }
    });
}
#[test]
fn bitdata_keeps_char_codes_but_clob_changes_fresh_class_without_rewriting_raw_metadata() {
    context(DatabaseLimits::default(), |ledger, work| {
        for (ty, width, expected_ty, p) in [
            (452, 4, 453, 4),
            (448, 8, 449, 6),
            (456, 8, 457, 6),
            (408, 8, 405, 4),
        ] {
            let mut f = meta(ty, width);
            f.ccsid = 65535;
            f.direction = 0xf1;
            let metadata = metadata_fixture(
                &[f],
                FormatShape::Extended,
                DescriptorRole::Markers,
                ledger,
                work,
            );
            let plan = BindingPlan::new(
                set(&metadata),
                ParameterShape::Extended,
                &[Binding::Output],
                ledger,
                work,
            )
            .unwrap();
            let out = plan.outbound_native(0).unwrap();
            assert_eq!(out.sql_type(), expected_ty);
            assert_eq!(out.precision(), p);
            assert_eq!(out.ccsid(), 65535);
            assert_eq!(plan.source_native(0).unwrap().sql_type(), ty);
        }
    });
}
#[test]
fn nonzero_bigint_value_scale_and_scalar_type_mismatches_are_not_silently_converted() {
    context(DatabaseLimits::default(), |ledger, work| {
        let metadata = metadata_fixture(
            &[meta(492, 8)],
            FormatShape::Extended,
            DescriptorRole::Markers,
            ledger,
            work,
        );
        let bad = SqlValue::signed64(42, 2, ledger, work).unwrap();
        assert_eq!(
            BindingPlan::new(
                set(&metadata),
                ParameterShape::Extended,
                &[Binding::Value(&bad)],
                ledger,
                work
            )
            .unwrap_err()
            .kind(),
            Error::UnsupportedType
        );
        let bad = SqlValue::signed32(42, 0, ledger, work).unwrap();
        assert_eq!(
            BindingPlan::new(
                set(&metadata),
                ParameterShape::Extended,
                &[Binding::Value(&bad)],
                ledger,
                work
            )
            .unwrap_err()
            .kind(),
            Error::InvalidValue
        );
    });
}
#[test]
fn original_signed_stride_rejects_large_values_while_extended_keeps_wide_width_and_precision_bits()
{
    context(DatabaseLimits::default(), |ledger, work| {
        let mut f = meta(452, 40000);
        f.ccsid = 37;
        let metadata = metadata_fixture(
            &[f],
            FormatShape::Extended,
            DescriptorRole::Markers,
            ledger,
            work,
        );
        let value = SqlValue::text(String::new(), ledger, work).unwrap();
        assert_eq!(
            BindingPlan::new(
                set(&metadata),
                ParameterShape::Original,
                &[Binding::Value(&value)],
                ledger,
                work
            )
            .unwrap_err()
            .kind(),
            Error::InvalidLength
        );
        let plan = BindingPlan::new(
            set(&metadata),
            ParameterShape::Extended,
            &[Binding::Value(&value)],
            ledger,
            work,
        )
        .unwrap();
        let (descriptor, row) = both(&plan, work);
        assert_eq!(&descriptor[20..24], &40000i32.to_be_bytes());
        assert_eq!(&descriptor[26..28], &(40000u16).to_be_bytes());
        assert_eq!(row.len(), 40022);
        assert!(row[22..].iter().all(|&byte| byte == 0x40));
    });
}
#[test]
fn caller_pair_is_unchanged_for_short_second_output_or_a_lower_current_cap() {
    let (metadata, value, ledger) = context(DatabaseLimits::default(), |ledger, work| {
        (
            metadata_fixture(
                &[meta(497, 4)],
                FormatShape::Extended,
                DescriptorRole::Markers,
                ledger,
                work,
            ),
            SqlValue::signed32(42, 0, ledger, work).unwrap(),
            ledger.clone(),
        )
    });
    context(DatabaseLimits::default(), |_, work| {
        let plan = BindingPlan::new(
            set(&metadata),
            ParameterShape::Extended,
            &[Binding::Value(&value)],
            &ledger,
            work,
        )
        .unwrap();
        let mut descriptor = [0xa5; 80];
        let mut row = [0xa6; 25];
        assert_eq!(
            plan.encode_pair_into(&mut descriptor, &mut row, work)
                .unwrap_err()
                .kind(),
            Error::OutputTooSmall
        );
        assert_eq!(descriptor, [0xa5; 80]);
        assert_eq!(row, [0xa6; 25]);
        context(policy(Resource::ValueBytes, 3), |_, work| {
            let mut descriptor = [0xa5; 80];
            let mut row = [0xa6; 26];
            assert_eq!(
                plan.encode_pair_into(&mut descriptor, &mut row, work)
                    .unwrap_err()
                    .kind(),
                Error::Limit
            );
            assert_eq!(descriptor, [0xa5; 80]);
            assert_eq!(row, [0xa6; 26]);
        });
    });
}
#[test]
fn all_scalar_validation_precedes_any_output_and_rejected_plan_releases_all_retention() {
    context(DatabaseLimits::default(), |ledger, work| {
        let metadata = metadata_fixture(
            &[meta(497, 4), meta(497, 4)],
            FormatShape::Extended,
            DescriptorRole::Markers,
            ledger,
            work,
        );
        let first = SqlValue::signed32(42, 0, ledger, work).unwrap();
        let bad = SqlValue::text("not an integer".into(), ledger, work).unwrap();
        let before = ledger.used().unwrap();
        assert_eq!(
            BindingPlan::new(
                set(&metadata),
                ParameterShape::Extended,
                &[Binding::Value(&first), Binding::Value(&bad)],
                ledger,
                work
            )
            .unwrap_err()
            .kind(),
            Error::InvalidValue
        );
        assert_eq!(ledger.used().unwrap(), before);
    });
}
#[test]
fn plan_can_outlive_source_metadata_and_rechecks_its_retained_inputs_instead_of_old_frames() {
    let value = context(DatabaseLimits::default(), |ledger, work| {
        SqlValue::signed32(42, 0, ledger, work).unwrap()
    });
    context(DatabaseLimits::default(), |ledger, work| {
        let plan = {
            let metadata = metadata_fixture(
                &[meta(497, 4)],
                FormatShape::Extended,
                DescriptorRole::Markers,
                ledger,
                work,
            );
            BindingPlan::new(
                set(&metadata),
                ParameterShape::Extended,
                &[Binding::Value(&value)],
                ledger,
                work,
            )
            .unwrap()
        };
        context(policy(Resource::FrameBytes, 80), |_, work| {
            let (descriptor, row) = both(&plan, work);
            assert_eq!((descriptor.len(), row.len()), (80, 26));
        });
    });
}
#[test]
fn actual_typed_input_capacity_is_rechecked_even_when_its_wire_field_is_small() {
    let value = context(DatabaseLimits::default(), |ledger, work| {
        let mut text = String::with_capacity(128);
        text.push('A');
        SqlValue::text(text, ledger, work).unwrap()
    });
    context(DatabaseLimits::default(), |ledger, work| {
        let mut f = meta(452, 1);
        f.ccsid = 37;
        let metadata = metadata_fixture(
            &[f],
            FormatShape::Extended,
            DescriptorRole::Markers,
            ledger,
            work,
        );
        let plan = BindingPlan::new(
            set(&metadata),
            ParameterShape::Extended,
            &[Binding::Value(&value)],
            ledger,
            work,
        )
        .unwrap();
        context(policy(Resource::ValueBytes, 1), |_, work| {
            let mut descriptor = [0xa5; 80];
            let mut row = [0xa6; 23];
            assert_eq!(
                plan.encode_pair_into(&mut descriptor, &mut row, work)
                    .unwrap_err()
                    .kind(),
                Error::Limit
            );
            assert_eq!(descriptor, [0xa5; 80]);
            assert_eq!(row, [0xa6; 23]);
        });
    });
}
#[test]
fn row_cap_is_physical_stride_and_does_not_incorrectly_limit_headers_or_indicator_bytes() {
    let metadata = context(DatabaseLimits::default(), |ledger, work| {
        metadata_fixture(
            &[meta(497, 4)],
            FormatShape::Extended,
            DescriptorRole::Markers,
            ledger,
            work,
        )
    });
    context(policy(Resource::RowBytes, 4), |ledger, work| {
        let value = SqlValue::signed32(42, 0, ledger, work).unwrap();
        for shape in [ParameterShape::Original, ParameterShape::Extended] {
            let plan = BindingPlan::new(
                set(&metadata),
                shape,
                &[Binding::Value(&value)],
                ledger,
                work,
            )
            .unwrap();
            assert_eq!(plan.physical_stride(), 4);
            let (_, row) = both(&plan, work);
            assert!(row.len() > 4);
        }
    });
}
#[test]
fn marker_and_metadata_count_policies_are_independent_of_column_policy() {
    let metadata = context(DatabaseLimits::default(), |ledger, work| {
        metadata_fixture(
            &[meta(497, 4), meta(497, 4)],
            FormatShape::Extended,
            DescriptorRole::Markers,
            ledger,
            work,
        )
    });
    context(policy(Resource::Columns, 1), |ledger, work| {
        let first = SqlValue::signed32(1, 0, ledger, work).unwrap();
        let second = SqlValue::signed32(2, 0, ledger, work).unwrap();
        let plan = BindingPlan::new(
            set(&metadata),
            ParameterShape::Extended,
            &[Binding::Value(&first), Binding::Value(&second)],
            ledger,
            work,
        )
        .unwrap();
        both(&plan, work);
        for (resource, cap) in [(Resource::Markers, 1), (Resource::MetadataFields, 1)] {
            context(policy(resource, cap), |_, work| {
                let mut descriptor = [0xa5; 144];
                let mut row = [0xa6; 32];
                assert_eq!(
                    plan.encode_pair_into(&mut descriptor, &mut row, work)
                        .unwrap_err()
                        .kind(),
                    Error::Limit
                );
                assert_eq!(descriptor, [0xa5; 144]);
                assert_eq!(row, [0xa6; 32]);
            });
        }
    });
}
#[test]
fn unknown_scalar_and_codec_never_receive_a_guessed_value_or_reservation() {
    context(DatabaseLimits::default(), |ledger, work| {
        for mut field in [meta(60001, 4), meta(452, 4)] {
            if field.ty == 452 {
                field.ccsid = 65400;
            }
            for direction in [0xf0, 0xf1] {
                field.direction = direction;
                let metadata = metadata_fixture(
                    &[field],
                    FormatShape::Extended,
                    DescriptorRole::Markers,
                    ledger,
                    work,
                );
                let input = if direction == 0xf1 {
                    Binding::Output
                } else {
                    Binding::Unassigned
                };
                assert_eq!(
                    BindingPlan::new(
                        set(&metadata),
                        ParameterShape::Extended,
                        &[input],
                        ledger,
                        work
                    )
                    .unwrap_err()
                    .kind(),
                    Error::UnsupportedType
                );
            }
        }
    });
}
#[test]
fn original_absent_locator_max_and_extended_max_are_wire_precision_bits_not_allocation_lengths() {
    context(DatabaseLimits::default(), |ledger, work| {
        let mut f = meta(961, 4);
        f.maximum = 0x12345678;
        for (shape, p) in [(FormatShape::Original, -1), (FormatShape::Extended, 0x5678)] {
            let metadata = metadata_fixture(&[f], shape, DescriptorRole::Markers, ledger, work);
            let plan = BindingPlan::new(
                set(&metadata),
                ParameterShape::Extended,
                &[Binding::Null],
                ledger,
                work,
            )
            .unwrap();
            let out = plan.outbound_native(0).unwrap();
            assert_eq!(out.width(), 4);
            assert_eq!(out.precision(), p);
            assert_eq!(out.sql_type(), 961);
            assert_eq!(&both(&plan, work).1[22..], &[0; 4]);
        }
    });
}
#[test]
fn input_locator_states_need_no_handle_but_output_inout_unknown_and_bad_width_locators_are_unsupported()
 {
    context(DatabaseLimits::default(), |ledger, work| {
        for kind in [961, 965, 969] {
            let mut f = meta(kind, 4);
            f.ccsid = 65535;
            if kind == 969 {
                f.ccsid = 1200;
            }
            let metadata = metadata_fixture(
                &[f],
                FormatShape::Extended,
                DescriptorRole::Markers,
                ledger,
                work,
            );
            for input in [Binding::Null, Binding::Default, Binding::Unassigned] {
                let plan = BindingPlan::new(
                    set(&metadata),
                    ParameterShape::Extended,
                    &[input],
                    ledger,
                    work,
                )
                .unwrap();
                assert_eq!(&both(&plan, work).1[22..], &[0; 4]);
            }
            let value = SqlValue::signed32(7, 0, ledger, work).unwrap();
            assert_eq!(
                BindingPlan::new(
                    set(&metadata),
                    ParameterShape::Extended,
                    &[Binding::Value(&value)],
                    ledger,
                    work
                )
                .unwrap_err()
                .kind(),
                Error::UnsupportedType
            );
            for direction in [0xf1, 0xf2, 0x7f] {
                f.direction = direction;
                let metadata = metadata_fixture(
                    &[f],
                    FormatShape::Extended,
                    DescriptorRole::Markers,
                    ledger,
                    work,
                );
                assert_eq!(
                    BindingPlan::new(
                        set(&metadata),
                        ParameterShape::Extended,
                        &[Binding::Output],
                        ledger,
                        work
                    )
                    .unwrap_err()
                    .kind(),
                    Error::UnsupportedType
                );
            }
        }
        let mut f = meta(961, 8);
        f.direction = 0xf0;
        let metadata = metadata_fixture(
            &[f],
            FormatShape::Extended,
            DescriptorRole::Markers,
            ledger,
            work,
        );
        assert_eq!(
            BindingPlan::new(
                set(&metadata),
                ParameterShape::Extended,
                &[Binding::Null],
                ledger,
                work
            )
            .unwrap_err()
            .kind(),
            Error::UnsupportedType
        );
    });
}
#[test]
fn input_locator_echo_and_scalar_output_can_coexist_without_turning_echo_into_output_authority() {
    context(DatabaseLimits::default(), |ledger, work| {
        let mut first = meta(964, 4);
        first.ccsid = 65535;
        first.direction = 0xf0;
        let mut second = meta(496, 4);
        second.direction = 0xf1;
        let metadata = metadata_fixture(
            &[first, second],
            FormatShape::Extended,
            DescriptorRole::Markers,
            ledger,
            work,
        );
        assert_eq!(set(&metadata).field(0).unwrap().native().sql_type(), 964);
        assert_eq!(
            set(&metadata).field(0).unwrap().class(),
            ts5250_hostserver::database::format::FieldClass::Locator(LocatorKind::Blob)
        );
        let mut data = vec![0; 32];
        i32put(&mut data, 0, 1);
        i32put(&mut data, 4, 1);
        i16put(&mut data, 8, 2);
        i16put(&mut data, 10, 2);
        i32put(&mut data, 16, 8);
        data[24..28].copy_from_slice(&[0x80, 0xff, 0, 1]);
        i32put(&mut data, 28, 42);
        let batch =
            RowBatch::parse(envelope(0x380e, &data, ledger, work), set(&metadata), work).unwrap();
        assert_eq!(batch.row_count(), 1);
        assert!(
            matches!(batch.row(0).unwrap().cell(0).unwrap(),RowCellRef::Locator{kind:LocatorKind::Blob,native,state:LocatorState::Value,..} if native.sql_type()==964)
        );
        let RowCellRef::Scalar(cell) = batch.row(0).unwrap().cell(1).unwrap() else {
            panic!("scalar")
        };
        let ts5250_hostserver::database::cell::CellRef::Value { value, .. } = cell.expose() else {
            panic!("value")
        };
        assert!(matches!(value.expose(),ValueRef::I32{unscaled,..}if *unscaled==42));
    });
}
#[test]
fn all_public_owners_and_borrowed_binding_states_remain_redacted() {
    context(DatabaseLimits::default(), |ledger, work| {
        let metadata = metadata_fixture(
            &[meta(497, 4)],
            FormatShape::Extended,
            DescriptorRole::Markers,
            ledger,
            work,
        );
        let value = SqlValue::signed32(42, 0, ledger, work).unwrap();
        let input = Binding::Value(&value);
        let plan = BindingPlan::new(
            set(&metadata),
            ParameterShape::Extended,
            &[input],
            ledger,
            work,
        )
        .unwrap();
        let encoded = plan.encode_owned(work).unwrap();
        assert_eq!(
            format!("{input:?} {input}"),
            "SQL binding { redacted } SQL binding { redacted }"
        );
        assert_eq!(
            format!("{plan:?} {plan}"),
            "SQL binding { redacted } SQL binding { redacted }"
        );
        assert_eq!(
            format!("{encoded:?} {encoded}"),
            "SQL binding { redacted } SQL binding { redacted }"
        );
    });
}
#[test]
fn full_pair_budget_is_admitted_before_any_write_including_later_scalar_emission() {
    let values = context(DatabaseLimits::default(), |ledger, work| {
        (
            SqlValue::signed32(1, 0, ledger, work).unwrap(),
            SqlValue::signed32(2, 0, ledger, work).unwrap(),
        )
    });
    context(DatabaseLimits::default(), |ledger, work| {
        let metadata = metadata_fixture(
            &[meta(497, 4), meta(497, 4)],
            FormatShape::Extended,
            DescriptorRole::Markers,
            ledger,
            work,
        );
        let plan = BindingPlan::new(
            set(&metadata),
            ParameterShape::Extended,
            &[Binding::Value(&values.0), Binding::Value(&values.1)],
            ledger,
            work,
        )
        .unwrap();
        // Independent bytes/work oracle: check2 + descriptor(144fill+12header+28fields)
        // + row(32fill+16header+4indicators+8scalar) + operation-start1 =247.
        for cap in [3, 187, 215, 219, 231, 235, 239, 243, 246] {
            context(policy(Resource::OperationWork, cap), |_, work| {
                let mut descriptor = [0xa5; 144];
                let mut row = [0xa6; 32];
                assert_eq!(
                    plan.encode_pair_into(&mut descriptor, &mut row, work)
                        .unwrap_err()
                        .kind(),
                    Error::Limit
                );
                assert_eq!(descriptor, [0xa5; 144]);
                assert_eq!(row, [0xa6; 32]);
            });
        }
        context(policy(Resource::OperationWork, 247), |_, work| {
            let mut descriptor = [0xa5; 144];
            let mut row = [0xa6; 32];
            assert_eq!(
                plan.encode_pair_into(&mut descriptor, &mut row, work)
                    .unwrap(),
                (144, 32)
            );
            assert_eq!(work.used().0, 247);
            assert_eq!(&row[24..], &[0, 0, 0, 1, 0, 0, 0, 2]);
        });
    });
}
#[test]
fn zero_marker_headers_charge_each_shape_header_fill_and_write_without_input_row_admission() {
    let limits = DatabaseLimits::default();
    let ledger = RetainedLedger::new(&limits);
    let mut session = WorkBudget::new(limits);
    let mut execution = session.execution();
    let metadata = {
        let mut work = execution.operation(&mut session).unwrap();
        metadata_fixture(
            &[],
            FormatShape::Extended,
            DescriptorRole::Markers,
            &ledger,
            &mut work,
        )
    };
    for (shape, descriptor_length, row_length, descriptor_work, row_work, pair_work) in [
        (ParameterShape::Original, 8, 14, 17, 29, 45),
        (ParameterShape::Extended, 16, 20, 29, 37, 65),
    ] {
        let plan = {
            let mut work = execution.operation(&mut session).unwrap();
            BindingPlan::new(set(&metadata), shape, &[], &ledger, &mut work).unwrap()
        };
        for (part, cap) in [(0, descriptor_work), (1, row_work), (2, pair_work)] {
            context(policy(Resource::OperationWork, cap - 1), |_, work| {
                let mut descriptor = [0xa5; 16];
                let mut row = [0xa6; 20];
                let error = match part {
                    0 => plan
                        .encode_descriptor_into(&mut descriptor, work)
                        .map(|_| ()),
                    1 => plan.encode_row_into(&mut row, work).map(|_| ()),
                    _ => plan
                        .encode_pair_into(&mut descriptor, &mut row, work)
                        .map(|_| ()),
                };
                assert_eq!(error.unwrap_err().kind(), Error::Limit);
                assert_eq!(descriptor, [0xa5; 16]);
                assert_eq!(row, [0xa6; 20]);
            });
            context(policy(Resource::OperationWork, cap), |_, work| {
                let mut descriptor = [0xa5; 16];
                let mut row = [0xa6; 20];
                match part {
                    0 => assert_eq!(
                        plan.encode_descriptor_into(&mut descriptor, work).unwrap(),
                        descriptor_length
                    ),
                    1 => assert_eq!(plan.encode_row_into(&mut row, work).unwrap(), row_length),
                    _ => assert_eq!(
                        plan.encode_pair_into(&mut descriptor, &mut row, work)
                            .unwrap(),
                        (descriptor_length, row_length)
                    ),
                };
                assert_eq!(work.used().0, cap);
            });
        }
        {
            let mut work = execution.operation(&mut session).unwrap();
            plan.encode_owned(&mut work).unwrap();
        }
        assert_eq!(execution.used().1, 0);
    }
}

#[test]
fn current_row_stride_limit_is_independent_of_each_scalar_width_and_capacity() {
    context(DatabaseLimits::default(), |ledger, work| {
        let metadata = metadata_fixture(
            &[meta(497, 4), meta(497, 4)],
            FormatShape::Extended,
            DescriptorRole::Markers,
            ledger,
            work,
        );
        let first = SqlValue::signed32(1, 0, ledger, work).unwrap();
        let second = SqlValue::signed32(2, 0, ledger, work).unwrap();
        for shape in [ParameterShape::Original, ParameterShape::Extended] {
            let plan = BindingPlan::new(
                set(&metadata),
                shape,
                &[Binding::Value(&first), Binding::Value(&second)],
                ledger,
                work,
            )
            .unwrap();
            assert_eq!(plan.physical_stride(), 8);
            context(policy(Resource::RowBytes, 4), |_, tiny| {
                assert_eq!(tiny.limits().get(Resource::ValueBytes), 4);
                assert_eq!(plan.encoded_lengths(tiny).unwrap_err().kind(), Error::Limit);
                let mut descriptor = [0xa5; 144];
                let mut row = [0xa6; 32];
                assert_eq!(
                    plan.encode_pair_into(&mut descriptor, &mut row, tiny)
                        .unwrap_err()
                        .kind(),
                    Error::Limit
                );
                assert_eq!(descriptor, [0xa5; 144]);
                assert_eq!(row, [0xa6; 32]);
            });
        }
    });
}
