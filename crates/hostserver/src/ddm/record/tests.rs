use super::*;

fn format() -> ObjectName {
    ObjectName::new("FORMATTEST").unwrap()
}

fn column(field_type: DdmFieldType) -> DdmColumn {
    DdmColumn {
        field_type,
        nullable: false,
    }
}

fn text(bytes: u16, ccsid: u32) -> DdmColumn {
    column(DdmFieldType::Character { bytes, ccsid })
}

fn packed(digits: u8, scale: u8) -> DdmColumn {
    column(DdmFieldType::Decimal(DecimalType::Packed { digits, scale }))
}

fn zoned(digits: u8, scale: u8) -> DdmColumn {
    column(DdmFieldType::Decimal(DecimalType::Zoned { digits, scale }))
}

fn decimal(value: &str) -> Decimal {
    Decimal::parse(value.to_owned()).unwrap()
}

#[test]
fn declaration_order_matches_acs_for_every_field_encoding() {
    let layout = DdmRecordLayout::new(
        format(),
        &[
            text(3, 273),
            text(3, 37),
            text(8, 939),
            column(DdmFieldType::Int16),
            column(DdmFieldType::Int32),
            column(DdmFieldType::Int64),
            packed(4, 2),
            packed(5, 2),
            zoned(5, 2),
        ],
    )
    .unwrap();
    let positive = decimal("12.34");
    let negative = decimal("-12.34");
    let record = layout
        .encode(&[
            DdmFieldValue::Text("@"),
            DdmFieldValue::Text("@"),
            DdmFieldValue::Text("日本"),
            DdmFieldValue::Integer(-123),
            DdmFieldValue::Integer(-123456),
            DdmFieldValue::Integer(i64::MIN),
            DdmFieldValue::Decimal(&positive),
            DdmFieldValue::Decimal(&negative),
            DdmFieldValue::Decimal(&negative),
        ])
        .unwrap();
    // Numeric and character bytes are independent ACS synthetic projections in research F5.
    let expected = [
        &[0xb5, 0x40, 0x40][..],
        &[0x7c, 0x40, 0x40],
        &[0x0e, 0x45, 0x62, 0x45, 0x66, 0x0f, 0x40, 0x40],
        &[0xff, 0x85],
        &[0xff, 0xfe, 0x1d, 0xc0],
        &[0x80, 0, 0, 0, 0, 0, 0, 0],
        &[1, 0x23, 0x4f],
        &[1, 0x23, 0x4d],
        &[0xf0, 0xf1, 0xf2, 0xf3, 0xd4],
    ]
    .concat();
    assert_eq!(layout.record_bytes(), expected.len());
    assert_eq!(layout.column_count(), 9);
    assert_eq!(record.expose_body(), expected);
    assert_eq!(record.expose_null_map(), &[0xf0; 9]);
    assert!(std::ptr::eq(record.layout(), &layout));
}

#[test]
fn typed_nulls_use_defaults_and_raw_null_flags_preserve_caller_bytes() {
    let columns = [
        text(2, 273),
        text(3, 273),
        DdmColumn {
            nullable: true,
            ..text(4, 273)
        },
        DdmColumn {
            nullable: true,
            ..packed(4, 2)
        },
        DdmColumn {
            nullable: true,
            ..zoned(3, 2)
        },
        DdmColumn {
            nullable: true,
            ..column(DdmFieldType::Int32)
        },
    ];
    let layout = DdmRecordLayout::new(format(), &columns).unwrap();
    let typed = layout
        .encode(&[
            DdmFieldValue::Text("X"),
            DdmFieldValue::Text("Y"),
            DdmFieldValue::Null,
            DdmFieldValue::Null,
            DdmFieldValue::Null,
            DdmFieldValue::Null,
        ])
        .unwrap();
    assert_eq!(
        typed.expose_body(),
        &[
            0xe7, 0x40, 0xe8, 0x40, 0x40, 0x40, 0x40, 0x40, 0x40, 0, 0, 0x0f, 0xf0, 0xf0, 0xf0, 0,
            0, 0, 0
        ]
    );
    assert_eq!(
        typed.expose_null_map(),
        &[0xf0, 0xf0, 0xf1, 0xf1, 0xf1, 0xf1]
    );
    let unmodified = vec![0x62; layout.record_bytes()];
    let raw = layout
        .raw(
            SecretBytes::new(unmodified.clone()),
            &[false, false, true, false, true, false],
        )
        .unwrap();
    assert_eq!(raw.expose_body(), unmodified);
    assert_eq!(raw.expose_null_map(), &[0xf0, 0xf0, 0xf1, 0xf0, 0xf1, 0xf0]);
}

#[test]
fn decimal_can_reduce_only_fractional_zeros_and_normalizes_negative_zero() {
    let layout = DdmRecordLayout::new(format(), &[packed(4, 2), zoned(3, 0)]).unwrap();
    let trailing = decimal("12.34000");
    let negative_zero = decimal("-0.00");
    let record = layout
        .encode(&[
            DdmFieldValue::Decimal(&trailing),
            DdmFieldValue::Decimal(&negative_zero),
        ])
        .unwrap();
    assert_eq!(record.expose_body(), [1, 0x23, 0x4f, 0xf0, 0xf0, 0xf0]);
    for bad in ["12.341", "123.45", "123.4500"] {
        assert_eq!(
            layout
                .encode(&[
                    DdmFieldValue::Decimal(&decimal(bad)),
                    DdmFieldValue::Decimal(&negative_zero),
                ])
                .unwrap_err()
                .kind(),
            E::InvalidField
        );
    }
    let zero_layout = DdmRecordLayout::new(format(), &[packed(2, 2)]).unwrap();
    let record = zero_layout
        .encode(&[DdmFieldValue::Decimal(&negative_zero)])
        .unwrap();
    assert_eq!(record.expose_body(), [0, 0x0f]);
}

#[test]
fn unsupported_encodings_or_unrepresentable_record_dimensions_are_rejected() {
    assert_eq!(
        DdmRecordLayout::new(format(), &[]).unwrap_err().kind(),
        E::InvalidLength
    );
    for ccsid in [0, 300, 1208, 1200, 16684, 65535] {
        assert_eq!(
            DdmRecordLayout::new(format(), &[text(10, ccsid)])
                .unwrap_err()
                .kind(),
            E::UnsupportedLevel
        );
    }
    for bad in [packed(0, 0), packed(64, 0), zoned(4, 5)] {
        assert_eq!(
            DdmRecordLayout::new(format(), &[bad]).unwrap_err().kind(),
            E::InvalidField
        );
    }
    for width in [0, 32_757, u16::MAX] {
        assert_eq!(
            DdmRecordLayout::new(format(), &[text(width, 273)])
                .unwrap_err()
                .kind(),
            E::InvalidLength
        );
    }
    let boundary = DdmRecordLayout::new(format(), &[text(32_756, 273)]).unwrap();
    assert_eq!(boundary.record_bytes(), 32_756);
    let record = boundary.encode(&[DdmFieldValue::Text("X")]).unwrap();
    assert_eq!(record.expose_body().len(), 32_756);
    assert_eq!(record.expose_body()[32_755], 0x40);
    assert_eq!(
        DdmRecordLayout::new(format(), &[text(16_378, 273), text(16_378, 273)])
            .unwrap_err()
            .kind(),
        E::InvalidLength
    );
}

#[test]
fn input_checks_and_debug_do_not_leak_field_or_record_values() {
    let layout = DdmRecordLayout::new(
        format(),
        &[
            text(4, 273),
            column(DdmFieldType::Int16),
            column(DdmFieldType::Int32),
        ],
    )
    .unwrap();
    assert_eq!(layout.encode(&[]).unwrap_err().kind(), E::InvalidLength);
    for values in [
        [
            DdmFieldValue::Text("TOOLONG"),
            DdmFieldValue::Integer(0),
            DdmFieldValue::Integer(0),
        ],
        [
            DdmFieldValue::Text("日本"),
            DdmFieldValue::Integer(0),
            DdmFieldValue::Integer(0),
        ],
        [
            DdmFieldValue::Text("A"),
            DdmFieldValue::Integer(32_768),
            DdmFieldValue::Integer(0),
        ],
        [
            DdmFieldValue::Text("A"),
            DdmFieldValue::Integer(0),
            DdmFieldValue::Integer(i64::from(i32::MIN) - 1),
        ],
        [
            DdmFieldValue::Null,
            DdmFieldValue::Integer(0),
            DdmFieldValue::Integer(0),
        ],
        [
            DdmFieldValue::Integer(0),
            DdmFieldValue::Integer(0),
            DdmFieldValue::Integer(0),
        ],
    ] {
        assert_eq!(layout.encode(&values).unwrap_err().kind(), E::InvalidField);
    }
    for (width, null_fields) in [(9, &[false; 3][..]), (10, &[false; 2]), (11, &[false; 3])] {
        let body = SecretBytes::new(vec![0; width]);
        assert_eq!(
            layout.raw(body, null_fields).unwrap_err().kind(),
            E::InvalidLength
        );
    }
    assert_eq!(
        layout
            .raw(SecretBytes::new(vec![0; 10]), &[false, true, false])
            .unwrap_err()
            .kind(),
        E::InvalidField
    );
    let record = layout
        .raw(SecretBytes::new(b"BODYCANARY".to_vec()), &[false; 3])
        .unwrap();
    assert!(!format!("{record:?}").contains("BODYCANARY"));
    assert!(!format!("{layout:?}").contains("FORMATTEST"));
    assert!(!format!("{:?}", DdmFieldValue::Text("VALUECANARY")).contains("VALUECANARY"));
}
