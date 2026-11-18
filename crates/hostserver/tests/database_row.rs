//! Independent fixed DATA fixtures. Metadata and rows are generated separately; no host/Java/Node.
use ts5250_hostserver::database::{
    cell::{CellDescriptor, CellRef, RawBackingKind, RawRegion, SqlCell},
    error::DatabaseErrorKind as Error,
    format::{
        DescriptorRole, DescriptorSet, MetadataContext, MetadataRecordRef, MetadataReply,
        TemporalPolicy,
    },
    limits::{DatabaseLimits, LimitSettings, OperationWork, Resource, RetainedLedger, WorkBudget},
    rle::{self, ReplyCompression},
    row::{LocatorState, RowBatch, RowCellRef, RowShape, TerminalHint},
    value::{ScalarType, ValueDescriptor, ValueRef},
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
fn limits(resource: Resource, amount: u64) -> DatabaseLimits {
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
fn i16put(bytes: &mut [u8], at: usize, value: i16) {
    bytes[at..at + 2].copy_from_slice(&value.to_be_bytes());
}
fn i32put(bytes: &mut [u8], at: usize, value: i32) {
    bytes[at..at + 4].copy_from_slice(&value.to_be_bytes());
}
fn frame(parameters: &[(u16, &[u8])], class: u16, code: i32) -> Vec<u8> {
    let mut bytes = vec![0; 40];
    bytes[6..8].copy_from_slice(&[0xe0, 4]);
    bytes[16..20].copy_from_slice(&[0, 20, 0x28, 0]);
    bytes[34..36].copy_from_slice(&class.to_be_bytes());
    i32put(&mut bytes, 36, code);
    for (code, payload) in parameters {
        bytes.extend_from_slice(&u32::try_from(payload.len() + 6).unwrap().to_be_bytes());
        bytes.extend_from_slice(&code.to_be_bytes());
        bytes.extend_from_slice(payload);
    }
    let length = i32::try_from(bytes.len()).unwrap();
    i32put(&mut bytes, 0, length);
    bytes
}
fn envelope(bytes: &[u8], ledger: &RetainedLedger, work: &mut OperationWork<'_>) -> ReplyEnvelope {
    let raw = RawRegion::copy(RawBackingKind::Frame, bytes, ledger, work).unwrap();
    ReplyEnvelope::parse(&raw, work).unwrap()
}
fn metadata_payload(fields: &[(u16, i32, u16)]) -> Vec<u8> {
    let mut bytes = vec![0; 16 + 64 * fields.len()];
    i32put(&mut bytes, 0, 0x12345678);
    i32put(&mut bytes, 4, i32::try_from(fields.len()).unwrap());
    i32put(&mut bytes, 12, fields.iter().map(|field| field.1).sum());
    for (index, &(kind, width, ccsid)) in fields.iter().enumerate() {
        let at = 16 + index * 64;
        i16put(&mut bytes, at + 2, kind as i16);
        i32put(&mut bytes, at + 4, width);
        i16put(&mut bytes, at + 12, ccsid as i16);
        bytes[at + 14] = 0xf1;
        i16put(&mut bytes, at + 32, 1208);
    }
    bytes
}
fn metadata(
    fields: &[(u16, i32, u16)],
    role: DescriptorRole,
    ledger: &RetainedLedger,
    work: &mut OperationWork<'_>,
) -> MetadataReply {
    let bytes = metadata_payload(fields);
    let cp = if role == DescriptorRole::Columns {
        0x380c
    } else {
        0x380d
    };
    MetadataReply::parse(
        envelope(&frame(&[(cp, &bytes)], 0, 0), ledger, work),
        MetadataContext {
            server_ccsid: 37,
            temporal: TemporalPolicy::Iso,
        },
        work,
    )
    .unwrap()
}
fn descriptors(metadata: &MetadataReply) -> &DescriptorSet {
    let MetadataRecordRef::Descriptors(set) = metadata.record(0).unwrap() else {
        panic!("metadata header")
    };
    set
}
fn data(
    shape: RowShape,
    columns: usize,
    step: usize,
    indicators: &[Vec<i16>],
    rows: &[Vec<u8>],
    tail: &[u8],
) -> Vec<u8> {
    assert_eq!(indicators.len(), rows.len());
    let base = if shape == RowShape::Original { 14 } else { 20 };
    let width = rows.first().map_or(0, Vec::len);
    assert!(rows.iter().all(|row| row.len() == width));
    let mut bytes = vec![0; base + rows.len() * columns * step];
    i32put(&mut bytes, 0, 0x01020304);
    i32put(&mut bytes, 4, i32::try_from(rows.len()).unwrap());
    i16put(&mut bytes, 8, i16::try_from(columns).unwrap());
    i16put(&mut bytes, 10, i16::try_from(step).unwrap());
    if shape == RowShape::Original {
        i16put(&mut bytes, 12, i16::try_from(width).unwrap());
    } else {
        bytes[12..16].copy_from_slice(&[1, 2, 3, 4]);
        i32put(&mut bytes, 16, i32::try_from(width).unwrap());
    }
    for (row, values) in indicators.iter().enumerate() {
        assert_eq!(values.len(), columns);
        for (column, &indicator) in values.iter().enumerate() {
            if step != 0 {
                let at = base + (row * columns + column) * step;
                bytes[at..at + step].fill(0xa6);
                i16put(&mut bytes, at, indicator);
            }
        }
    }
    for row in rows {
        bytes.extend_from_slice(row);
    }
    bytes.extend_from_slice(tail);
    bytes
}
fn parse(
    metadata: &MetadataReply,
    parameters: &[(u16, &[u8])],
    class: u16,
    code: i32,
    ledger: &RetainedLedger,
    work: &mut OperationWork<'_>,
) -> ts5250_hostserver::database::error::Result<RowBatch> {
    RowBatch::parse(
        envelope(&frame(parameters, class, code), ledger, work),
        descriptors(metadata),
        work,
    )
}
fn scalar(
    batch: &RowBatch,
    row: usize,
    column: usize,
) -> &ts5250_hostserver::database::cell::SqlCell {
    let RowCellRef::Scalar(cell) = batch.row(row).unwrap().cell(column).unwrap() else {
        panic!("scalar")
    };
    cell
}
fn integer(batch: &RowBatch, row: usize, column: usize) -> i32 {
    let CellRef::Value { value, .. } = scalar(batch, row, column).expose() else {
        panic!("value")
    };
    let ValueRef::I32 { unscaled, .. } = value.expose() else {
        panic!("integer")
    };
    *unscaled
}

#[test]
fn both_data_families_use_all_indicators_before_all_rows_and_keep_padding_token_and_tail() {
    context(DatabaseLimits::default(), |ledger, work| {
        let meta = metadata(
            &[(496, 4, 0), (496, 4, 0)],
            DescriptorRole::Columns,
            ledger,
            work,
        );
        for shape in [RowShape::Original, RowShape::Extended] {
            let payload = data(
                shape,
                2,
                4,
                &[vec![-1, -2], vec![-5, 32767]],
                &[
                    vec![0, 0, 0, 42, 0xff, 0xff, 0xff, 0xff, 0xaa],
                    vec![0, 0, 0, 17, 0, 0, 0, 18, 0xbb],
                ],
                b"tail",
            );
            let code = if shape == RowShape::Original {
                0x3806
            } else {
                0x380e
            };
            let batch = parse(
                &meta,
                &[(0x7fff, &[0x55; 91]), (code, &payload)],
                0,
                0,
                ledger,
                work,
            )
            .unwrap();
            assert_eq!(batch.row_count(), 2);
            assert_eq!(integer(&batch, 1, 0), 17);
            assert_eq!(integer(&batch, 1, 1), 18);
            assert!(matches!(scalar(&batch,0,0).expose(),CellRef::Null{raw,..} if raw==[0,0,0,42]));
            assert!(matches!(
                scalar(&batch, 0, 1).expose(),
                CellRef::MappingError { .. }
            ));
            let block = batch.block(0).unwrap();
            assert_eq!(block.shape(), shape);
            assert_eq!(block.row_count(), Some(2));
            assert_eq!(block.token(), Some(0x01020304));
            assert_eq!(block.indicator_stride(), Some(4));
            assert_eq!(block.row_stride(), Some(9));
            assert_eq!(block.tail_raw(), Some(&b"tail"[..]));
            assert_eq!(block.raw().expose(), payload);
            assert!(block.row(2).is_none());
            assert_eq!(
                batch.row(0).unwrap().indicators_raw(),
                &[0xff, 0xff, 0xa6, 0xa6, 0xff, 0xfe, 0xa6, 0xa6]
            );
            assert_eq!(
                batch.row(1).unwrap().raw().expose(),
                &[0, 0, 0, 17, 0, 0, 0, 18, 0xbb]
            );
            assert_eq!(
                block.reserved_raw(),
                if shape == RowShape::Extended {
                    Some(&[1, 2, 3, 4][..])
                } else {
                    None
                }
            );
        }
    });
}

#[test]
fn only_negative_one_and_two_are_special_and_all_other_signed_indicators_decode() {
    context(DatabaseLimits::default(), |ledger, work| {
        let meta = metadata(&[(496, 4, 0)], DescriptorRole::Columns, ledger, work);
        let indicators = [i16::MIN, -7, -5, -3, -2, -1, 0, 1, i16::MAX];
        let payload = data(
            RowShape::Extended,
            1,
            2,
            &indicators.iter().map(|&v| vec![v]).collect::<Vec<_>>(),
            &vec![vec![0, 0, 0, 42]; indicators.len()],
            &[],
        );
        let batch = parse(&meta, &[(0x380e, &payload)], 0, 0, ledger, work).unwrap();
        for (row, indicator) in indicators.into_iter().enumerate() {
            let cell = scalar(&batch, row, 0);
            assert_eq!(cell.indicator(), indicator);
            match indicator {
                -1 => assert!(matches!(cell.expose(), CellRef::Null { .. })),
                -2 => assert!(matches!(cell.expose(), CellRef::MappingError { .. })),
                _ => assert_eq!(integer(&batch, row, 0), 42),
            }
        }
    });
}

#[test]
fn absent_indicators_are_zero_and_null_mapping_bytes_are_not_typed_decoded() {
    context(DatabaseLimits::default(), |ledger, work| {
        let meta = metadata(&[(2436, 1, 0)], DescriptorRole::Columns, ledger, work);
        let payload = data(
            RowShape::Original,
            1,
            2,
            &[vec![-1], vec![-2]],
            &[vec![0xff], vec![0xff]],
            &[],
        );
        let batch = parse(&meta, &[(0x3806, &payload)], 0, 0, ledger, work).unwrap();
        assert!(matches!(scalar(&batch,0,0).expose(),CellRef::Null{raw,..} if raw==[0xff]));
        assert!(matches!(scalar(&batch,1,0).expose(),CellRef::MappingError{raw,..} if raw==[0xff]));
        let payload = data(
            RowShape::Original,
            1,
            0,
            &[vec![i16::MIN]],
            &[vec![0xf1]],
            &[],
        );
        let batch = parse(&meta, &[(0x3806, &payload)], 0, 0, ledger, work).unwrap();
        assert_eq!(scalar(&batch, 0, 0).indicator(), 0);
        assert!(batch.row(0).unwrap().indicators_raw().is_empty());
    });
}

#[test]
fn unknown_scalars_keep_exact_cumulative_region_relative_spans_and_zero_based_columns() {
    context(DatabaseLimits::default(), |ledger, work| {
        let meta = metadata(
            &[(496, 4, 0), (60000, 3, 65535)],
            DescriptorRole::Columns,
            ledger,
            work,
        );
        let payload = data(
            RowShape::Extended,
            2,
            2,
            &[vec![0, 9]],
            &[vec![0, 0, 0, 42, 0xaa, 0xbb, 0xcc, 0xdd]],
            &[],
        );
        let batch = parse(
            &meta,
            &[(0x7fff, b"prefix"), (0x380e, &payload)],
            0,
            0,
            ledger,
            work,
        )
        .unwrap();
        assert_eq!(integer(&batch, 0, 0), 42);
        assert!(
            matches!(scalar(&batch,0,1).expose(),CellRef::Unsupported{column:1,descriptor,raw} if descriptor.sql_type()==60000&&raw==[0xaa,0xbb,0xcc])
        );
        assert_eq!(scalar(&batch, 0, 1).indicator(), 9);
        assert!(batch.row(0).unwrap().cell(2).is_none());
        assert_eq!(batch.native(1).unwrap().width(), 3);
        assert!(batch.native(2).is_none());
    });
}

#[test]
fn no_data_count_zero_absence_and_duplicate_blocks_remain_distinct_in_wire_order() {
    context(DatabaseLimits::default(), |ledger, work| {
        let meta = metadata(&[], DescriptorRole::Columns, ledger, work);
        let zero = data(RowShape::Extended, 0, 0, &[], &[], b"tail");
        let one = data(RowShape::Original, 0, 0, &[vec![]], &[vec![]], &[]);
        let batch = parse(
            &meta,
            &[
                (0x3806, b""),
                (0x380e, &zero),
                (0x3806, &one),
                (0x7fff, b"opaque"),
                (0x3806, &one),
            ],
            0,
            0,
            ledger,
            work,
        )
        .unwrap();
        assert_eq!(batch.block_count(), 4);
        assert_eq!(batch.row_count(), 2);
        assert_eq!(batch.envelope().parameter_count(), 5);
        assert!(!batch.block(0).unwrap().has_data());
        assert_eq!(batch.block(0).unwrap().row_count(), None);
        assert_eq!(batch.block(0).unwrap().token(), None);
        assert!(batch.block(1).unwrap().has_data());
        assert_eq!(batch.block(1).unwrap().row_count(), Some(0));
        assert_eq!(batch.block(1).unwrap().tail_raw(), Some(&b"tail"[..]));
        assert!(batch.row(0).unwrap().is_empty());
        assert!(batch.row(1).unwrap().is_empty());
        assert_eq!(
            parse(&meta, &[], 0, 0, ledger, work).unwrap().block_count(),
            0
        );
        let nonempty_metadata = metadata(&[(496, 4, 0)], DescriptorRole::Columns, ledger, work);
        for shape in [RowShape::Original, RowShape::Extended] {
            for step in [0, 1] {
                let empty = data(shape, 0, step, &[], &[], &[]);
                let code = if shape == RowShape::Original {
                    0x3806
                } else {
                    0x380e
                };
                let batch =
                    parse(&nonempty_metadata, &[(code, &empty)], 0, 0, ledger, work).unwrap();
                assert_eq!(batch.row_count(), 0);
                assert_eq!(batch.block(0).unwrap().row_count(), Some(0));
                assert_eq!(batch.block(0).unwrap().column_count(), Some(0));
                assert_eq!(batch.block(0).unwrap().row_stride(), Some(0));
                assert_eq!(batch.block(0).unwrap().indicator_stride(), Some(step));
            }
        }
    });
}

#[test]
fn eof_and_cursor_closed_hints_keep_rows_sqlca_unknowns_and_host_codes() {
    context(DatabaseLimits::default(), |ledger, work| {
        let meta = metadata(&[(496, 4, 0)], DescriptorRole::Columns, ledger, work);
        let payload = data(
            RowShape::Extended,
            1,
            2,
            &[vec![0]],
            &[vec![0, 0, 0, 42]],
            &[],
        );
        for (class, code, hint) in [
            (0, 0, TerminalHint::More),
            (1, 100, TerminalHint::End),
            (2, 701, TerminalHint::End),
            (2, 700, TerminalHint::CursorClosed),
            (3, -7, TerminalHint::Unclassified),
        ] {
            let batch = parse(
                &meta,
                &[
                    (0x3807, b"opaque diagnostic"),
                    (0x380e, &payload),
                    (0x7fff, b"unknown"),
                    (0x3807, b""),
                ],
                class,
                code,
                ledger,
                work,
            )
            .unwrap();
            assert_eq!(batch.terminal_hint(), hint);
            assert_eq!(batch.row_count(), 1);
            assert_eq!(batch.block(0).unwrap().row_count(), Some(1));
            assert_eq!(integer(&batch, 0, 0), 42);
            assert_eq!(batch.envelope().error_class(), class);
            assert_eq!(batch.envelope().return_code(), code);
            assert_eq!(batch.envelope().parameter_count(), 4);
            assert_eq!(
                batch.envelope().parameter(0).unwrap().expose(),
                b"opaque diagnostic"
            );
        }
    });
}

#[test]
fn locators_are_separate_private_wire_values_and_null_mapping_states_do_not_coerce_handles() {
    context(DatabaseLimits::default(), |ledger, work| {
        for kind in [960, 964, 968] {
            let meta = metadata(&[(kind, 4, 37)], DescriptorRole::Columns, ledger, work);
            let payload = data(
                RowShape::Extended,
                1,
                2,
                &[vec![0], vec![-1], vec![-2], vec![-7]],
                &[
                    vec![0x80, 0xff, 0, 1],
                    vec![0xff; 4],
                    vec![0xff; 4],
                    vec![0; 4],
                ],
                &[],
            );
            let batch = parse(&meta, &[(0x380e, &payload)], 0, 0, ledger, work).unwrap();
            for (row, state) in [
                LocatorState::Value,
                LocatorState::Null,
                LocatorState::MappingError,
                LocatorState::Value,
            ]
            .into_iter()
            .enumerate()
            {
                assert!(
                    matches!(batch.row(row).unwrap().cell(0).unwrap(),RowCellRef::Locator{column:0,native,state:actual,raw,..} if native.sql_type()==kind&&actual==state&&raw.len()==4)
                );
            }
            context(limits(Resource::ValueBytes, 3), |_, work| {
                assert_eq!(
                    batch.check_current_limits(work).unwrap_err().kind(),
                    Error::Limit
                )
            });
        }
    });
}

#[test]
fn markers_use_marker_caps_instead_of_columns_and_marker_locators_are_explicitly_unsupported() {
    context(limits(Resource::Columns, 1), |ledger, work| {
        let meta = metadata(
            &[(496, 4, 0), (496, 4, 0)],
            DescriptorRole::Markers,
            ledger,
            work,
        );
        let payload = data(
            RowShape::Extended,
            2,
            2,
            &[vec![0, 0]],
            &[vec![0, 0, 0, 1, 0, 0, 0, 2]],
            &[],
        );
        let batch = parse(&meta, &[(0x380e, &payload)], 0, 0, ledger, work).unwrap();
        assert_eq!(batch.role(), DescriptorRole::Markers);
        assert_eq!(integer(&batch, 0, 0), 1);
        assert_eq!(integer(&batch, 0, 1), 2);
        batch.check_current_limits(work).unwrap();
        for kind in [960, 964, 968] {
            let meta = metadata(&[(kind, 4, 37)], DescriptorRole::Markers, ledger, work);
            let payload = data(
                RowShape::Extended,
                1,
                2,
                &[vec![0]],
                &[vec![0, 0, 0, 1]],
                &[],
            );
            assert_eq!(
                parse(&meta, &[(0x380e, &payload)], 0, 0, ledger, work)
                    .unwrap_err()
                    .kind(),
                Error::UnsupportedType
            );
            let meta = metadata(&[(kind | 1, 8, 37)], DescriptorRole::Markers, ledger, work);
            let payload = data(RowShape::Extended, 1, 2, &[vec![0]], &[vec![0; 8]], &[]);
            assert_eq!(
                parse(&meta, &[(0x380e, &payload)], 0, 0, ledger, work)
                    .unwrap_err()
                    .kind(),
                Error::UnsupportedType
            );
        }
    });
}

#[test]
fn all_header_and_declared_body_truncations_reject_without_exposing_partial_rows() {
    context(DatabaseLimits::default(), |ledger, work| {
        let meta = metadata(&[(496, 4, 0)], DescriptorRole::Columns, ledger, work);
        for shape in [RowShape::Original, RowShape::Extended] {
            let payload = data(shape, 1, 2, &[vec![0]], &[vec![0, 0, 0, 42]], &[]);
            let code = if shape == RowShape::Original {
                0x3806
            } else {
                0x380e
            };
            for cut in 1..payload.len() {
                assert_eq!(
                    parse(&meta, &[(code, &payload[..cut])], 0, 0, ledger, work)
                        .unwrap_err()
                        .kind(),
                    Error::InvalidLength
                );
            }
        }
    });
}

#[test]
fn negative_counts_dimensions_step_one_and_metadata_mismatches_reject() {
    context(DatabaseLimits::default(), |ledger, work| {
        let meta = metadata(&[(496, 4, 0)], DescriptorRole::Columns, ledger, work);
        for shape in [RowShape::Original, RowShape::Extended] {
            let payload = data(shape, 1, 2, &[vec![0]], &[vec![0, 0, 0, 42]], &[]);
            let code = if shape == RowShape::Original {
                0x3806
            } else {
                0x380e
            };
            for (at, value, wide) in [
                (4, -1, true),
                (8, -1, false),
                (10, -1, false),
                (10, 1, false),
                (8, 0, false),
                (
                    if shape == RowShape::Original { 12 } else { 16 },
                    -1,
                    shape == RowShape::Extended,
                ),
                (
                    if shape == RowShape::Original { 12 } else { 16 },
                    3,
                    shape == RowShape::Extended,
                ),
            ] {
                let mut invalid = payload.clone();
                if wide {
                    i32put(&mut invalid, at, value);
                } else {
                    i16put(&mut invalid, at, i16::try_from(value).unwrap());
                }
                assert_eq!(
                    parse(&meta, &[(code, &invalid)], 0, 0, ledger, work)
                        .unwrap_err()
                        .kind(),
                    Error::InvalidLength
                );
            }
        }
    });
}

#[test]
fn every_structure_is_checked_before_first_scalar_decode_or_row_counter_admission() {
    let limits = DatabaseLimits::default();
    let ledger = RetainedLedger::new(&limits);
    let mut session = WorkBudget::new(limits);
    let mut execution = session.execution();
    let meta = {
        let mut work = execution.operation(&mut session).unwrap();
        metadata(&[(2436, 1, 0)], DescriptorRole::Columns, &ledger, &mut work)
    };
    let invalid_value = data(RowShape::Extended, 1, 2, &[vec![0]], &[vec![0xff]], &[]);
    let complete_second = data(RowShape::Extended, 1, 2, &[vec![0]], &[vec![0xf1]], &[]);
    let truncated_second = &complete_second[..complete_second.len() - 1];
    assert_eq!(truncated_second.len(), 22);
    for second in [&[0][..], truncated_second] {
        {
            let mut work = execution.operation(&mut session).unwrap();
            let before = ledger.used().unwrap();
            assert_eq!(
                parse(
                    &meta,
                    &[(0x380e, &invalid_value), (0x380e, second)],
                    0,
                    0,
                    &ledger,
                    &mut work
                )
                .unwrap_err()
                .kind(),
                Error::InvalidLength
            );
            assert_eq!(ledger.used().unwrap(), before);
        }
        assert_eq!(execution.used().1, 0);
        {
            let mut work = execution.operation(&mut session).unwrap();
            let before = ledger.used().unwrap();
            let env = envelope(
                &frame(&[(0x380e, &invalid_value), (0x380e, second)], 0, 0),
                &ledger,
                &mut work,
            );
            let available = usize::try_from(
                work.limits().get(Resource::RetainedBytes) - ledger.used().unwrap().0,
            )
            .unwrap();
            let occupied = ledger.allocate_bytes(available - 64).unwrap();
            assert_eq!(
                RowBatch::parse(env, descriptors(&meta), &mut work)
                    .unwrap_err()
                    .kind(),
                Error::InvalidLength
            );
            drop(occupied);
            assert_eq!(ledger.used().unwrap(), before);
        }
        assert_eq!(execution.used().1, 0);
    }
}

#[test]
fn variable_data_and_array_metadata_never_enter_fixed_scalar_rows() {
    context(DatabaseLimits::default(), |ledger, work| {
        let meta = metadata(&[(496, 4, 0)], DescriptorRole::Columns, ledger, work);
        for payload in [&b""[..], &b"variable"[..]] {
            assert_eq!(
                parse(&meta, &[(0x3901, payload)], 0, 0, ledger, work)
                    .unwrap_err()
                    .kind(),
                Error::UnsupportedType
            );
        }
        let meta = metadata(&[(10000, 4, 0)], DescriptorRole::Columns, ledger, work);
        let payload = data(RowShape::Extended, 1, 2, &[vec![0]], &[vec![0; 4]], &[]);
        assert_eq!(
            parse(&meta, &[(0x380e, &payload)], 0, 0, ledger, work)
                .unwrap_err()
                .kind(),
            Error::UnsupportedType
        );
    });
}

#[test]
fn execution_rows_accumulate_across_operations_and_are_not_refunded_by_batch_drop() {
    let limits = limits(Resource::ExecutionRows, 2);
    let ledger = RetainedLedger::new(&limits);
    let mut session = WorkBudget::new(limits);
    let mut execution = session.execution();
    let meta = {
        let mut work = execution.operation(&mut session).unwrap();
        metadata(&[(496, 4, 0)], DescriptorRole::Columns, &ledger, &mut work)
    };
    let payload = data(
        RowShape::Extended,
        1,
        2,
        &[vec![0]],
        &[vec![0, 0, 0, 42]],
        &[],
    );
    for count in 1..=2 {
        {
            let mut work = execution.operation(&mut session).unwrap();
            let batch = parse(&meta, &[(0x380e, &payload)], 0, 0, &ledger, &mut work).unwrap();
            drop(batch);
        }
        assert_eq!(execution.used().1, count);
    }
    {
        let mut work = execution.operation(&mut session).unwrap();
        assert_eq!(
            parse(&meta, &[(0x380e, &payload)], 0, 0, &ledger, &mut work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
    }
    assert_eq!(execution.used().1, 2);
}

#[test]
fn failed_typed_conversion_keeps_admitted_rows_monotonic_but_releases_retention() {
    let limits = limits(Resource::ExecutionRows, 1);
    let ledger = RetainedLedger::new(&limits);
    let mut session = WorkBudget::new(limits);
    let mut execution = session.execution();
    let meta = {
        let mut work = execution.operation(&mut session).unwrap();
        metadata(&[(2436, 1, 0)], DescriptorRole::Columns, &ledger, &mut work)
    };
    let before = ledger.used().unwrap();
    {
        let mut work = execution.operation(&mut session).unwrap();
        let payload = data(RowShape::Extended, 1, 2, &[vec![0]], &[vec![0xff]], &[]);
        assert_eq!(
            parse(&meta, &[(0x380e, &payload)], 0, 0, &ledger, &mut work)
                .unwrap_err()
                .kind(),
            Error::InvalidValue
        );
    }
    assert_eq!(execution.used().1, 1);
    assert_eq!(ledger.used().unwrap(), before);
}

#[test]
fn copied_layout_and_new_owners_use_row_envelope_ledger_without_borrowing_metadata() {
    let meta = context(DatabaseLimits::default(), |ledger, work| {
        metadata(&[(496, 4, 0)], DescriptorRole::Columns, ledger, work)
    });
    let batch = context(DatabaseLimits::default(), |ledger, work| {
        let payload = data(
            RowShape::Extended,
            1,
            2,
            &[vec![0]],
            &[vec![0, 0, 0, 42]],
            &[],
        );
        parse(&meta, &[(0x380e, &payload)], 0, 0, ledger, work).unwrap()
    });
    drop(meta);
    assert_eq!(integer(&batch, 0, 0), 42);
}

#[test]
fn raw_child_outlives_batch_and_all_charges_return_after_last_owner_drops() {
    context(DatabaseLimits::default(), |ledger, work| {
        let meta = metadata(&[(496, 4, 0)], DescriptorRole::Columns, ledger, work);
        let before = ledger.used().unwrap();
        let child = {
            let payload = data(
                RowShape::Extended,
                1,
                2,
                &[vec![0]],
                &[vec![0, 0, 0, 42]],
                &[],
            );
            let batch = parse(&meta, &[(0x380e, &payload)], 0, 0, ledger, work).unwrap();
            assert!(batch.index_charge() > 0);
            batch.row(0).unwrap().raw().slice(0, 4, work).unwrap()
        };
        assert_eq!(child.expose(), [0, 0, 0, 42]);
        assert!(ledger.used().unwrap().0 > before.0);
        drop(child);
        assert_eq!(ledger.used().unwrap(), before);
    });
}

#[test]
fn current_policy_rechecks_full_frames_columns_rows_and_locator_physical_width() {
    let batch = context(DatabaseLimits::default(), |ledger, work| {
        let meta = metadata(
            &[(496, 4, 0), (960, 4, 37)],
            DescriptorRole::Columns,
            ledger,
            work,
        );
        let payload = data(
            RowShape::Extended,
            2,
            2,
            &[vec![0, 0]],
            &[vec![0, 0, 0, 42, 0, 0, 0, 1]],
            &[],
        );
        parse(&meta, &[(0x380e, &payload)], 0, 0, ledger, work).unwrap()
    });
    let length = batch.envelope().raw().len();
    for (resource, cap) in [
        (Resource::FrameBytes, (length - 1) as u64),
        (Resource::Columns, 1),
        (Resource::MetadataFields, 2),
        (Resource::RowBytes, 7),
        (Resource::ValueBytes, 3),
    ] {
        context(limits(resource, cap), |_, work| {
            assert_eq!(
                batch.check_current_limits(work).unwrap_err().kind(),
                Error::Limit
            )
        });
    }
    context(DatabaseLimits::default(), |_, work| {
        batch.check_current_limits(work).unwrap()
    });
}

#[test]
fn current_marker_policy_uses_markers_and_keeps_columns_independent() {
    let batch = context(DatabaseLimits::default(), |ledger, work| {
        let meta = metadata(
            &[(496, 4, 0), (496, 4, 0)],
            DescriptorRole::Markers,
            ledger,
            work,
        );
        let payload = data(
            RowShape::Extended,
            2,
            2,
            &[vec![0, 0]],
            &[vec![0, 0, 0, 1, 0, 0, 0, 2]],
            &[],
        );
        parse(&meta, &[(0x380e, &payload)], 0, 0, ledger, work).unwrap()
    });
    context(limits(Resource::Columns, 1), |_, work| {
        batch.check_current_limits(work).unwrap()
    });
    context(limits(Resource::Markers, 1), |_, work| {
        assert_eq!(
            batch.check_current_limits(work).unwrap_err().kind(),
            Error::Limit
        )
    });
}

#[test]
fn current_value_cap_includes_decoded_utf8_expansion_in_addition_to_wire_span() {
    let batch = context(DatabaseLimits::default(), |ledger, work| {
        let meta = metadata(&[(452, 1, 290)], DescriptorRole::Columns, ledger, work);
        let payload = data(RowShape::Extended, 1, 2, &[vec![0]], &[vec![0x81]], &[]);
        parse(&meta, &[(0x380e, &payload)], 0, 0, ledger, work).unwrap()
    });
    let CellRef::Value { value, .. } = scalar(&batch, 0, 0).expose() else {
        panic!()
    };
    let ValueRef::Text(text) = value.expose() else {
        panic!()
    };
    assert_eq!(text, "ｱ");
    assert_eq!(text.len(), 3);
    context(limits(Resource::ValueBytes, 2), |_, work| {
        assert_eq!(
            batch.check_current_limits(work).unwrap_err().kind(),
            Error::Limit
        )
    });
    context(limits(Resource::ValueBytes, 3), |_, work| {
        batch.check_current_limits(work).unwrap()
    });
}

#[test]
fn rle_logical_rows_are_not_rejected_by_copied_physical_compression_bit() {
    let batch = context(DatabaseLimits::default(), |ledger, work| {
        let meta = metadata(&[(496, 4, 0)], DescriptorRole::Columns, ledger, work);
        let payload = data(
            RowShape::Extended,
            1,
            2,
            &[vec![0]],
            &[vec![0, 0, 0, 42]],
            &[],
        );
        let logical = frame(&[(0x380e, &payload)], 2, 701);
        let compressed_length = rle::encoded_len(&logical[40..], work).unwrap();
        let mut encoded = vec![0; compressed_length];
        rle::encode_into(&logical[40..], &mut encoded, work).unwrap();
        let mut wrapper = Vec::new();
        wrapper.extend_from_slice(&u32::try_from(logical.len() - 40).unwrap().to_be_bytes());
        wrapper.extend_from_slice(&encoded);
        let mut physical = frame(&[(0x3832, &wrapper)], 2, 701);
        physical[24] = 0x80;
        let raw = RawRegion::copy(RawBackingKind::Frame, &physical, ledger, work).unwrap();
        let env = ReplyEnvelope::parse_with_compression(&raw, ReplyCompression::Rle, work).unwrap();
        let batch = RowBatch::parse(env, descriptors(&meta), work).unwrap();
        assert_eq!(batch.row_count(), 1);
        assert_eq!(integer(&batch, 0, 0), 42);
        assert_eq!(batch.terminal_hint(), TerminalHint::End);
        batch
    });
    let expanded = batch.envelope().logical_raw().len();
    context(
        limits(Resource::ExpandedBytes, (expanded - 1) as u64),
        |_, work| {
            assert_eq!(
                batch.check_current_limits(work).unwrap_err().kind(),
                Error::Limit
            )
        },
    );
}

#[test]
fn consumer_rechecks_old_envelope_policy_before_owning_rows() {
    let (meta, env, length) = context(DatabaseLimits::default(), |ledger, work| {
        let meta = metadata(&[(496, 4, 0)], DescriptorRole::Columns, ledger, work);
        let payload = data(
            RowShape::Extended,
            1,
            2,
            &[vec![0]],
            &[vec![0, 0, 0, 42]],
            &[],
        );
        let bytes = frame(&[(0x380e, &payload)], 0, 0);
        (meta, envelope(&bytes, ledger, work), bytes.len())
    });
    context(
        limits(Resource::FrameBytes, (length - 1) as u64),
        |_, work| {
            assert_eq!(
                RowBatch::parse(env, descriptors(&meta), work)
                    .unwrap_err()
                    .kind(),
                Error::Limit
            )
        },
    );
}

#[test]
fn retained_batch_owners_exhaust_shared_budget_until_their_payloads_are_dropped() {
    context(DatabaseLimits::default(), |ledger, work| {
        let meta = metadata(&[(496, 4, 0)], DescriptorRole::Columns, ledger, work);
        let payload = data(
            RowShape::Extended,
            1,
            2,
            &[vec![0]],
            &[vec![0, 0, 0, 42]],
            &[],
        );
        let first = parse(&meta, &[(0x380e, &payload)], 0, 0, ledger, work).unwrap();
        let held = ledger.used().unwrap();
        let env = envelope(&frame(&[(0x380e, &payload)], 0, 0), ledger, work);
        let available =
            usize::try_from(work.limits().get(Resource::RetainedBytes) - ledger.used().unwrap().0)
                .unwrap();
        let occupied = ledger.allocate_bytes(available - 64).unwrap();
        assert_eq!(
            RowBatch::parse(env, descriptors(&meta), work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        drop(occupied);
        assert_eq!(ledger.used().unwrap(), held);
        let second = parse(&meta, &[(0x380e, &payload)], 0, 0, ledger, work).unwrap();
        assert_eq!(integer(&first, 0, 0), 42);
        assert_eq!(integer(&second, 0, 0), 42);
    });
}

#[test]
fn every_public_owner_and_view_is_redacted_without_changing_explicit_bytes() {
    context(DatabaseLimits::default(), |ledger, work| {
        let meta = metadata(&[(960, 4, 37)], DescriptorRole::Columns, ledger, work);
        let payload = data(
            RowShape::Extended,
            1,
            2,
            &[vec![0]],
            &[vec![0xde, 0xad, 0xbe, 0xef]],
            &[],
        );
        let batch = parse(&meta, &[(0x380e, &payload)], 0, 0, ledger, work).unwrap();
        let row = batch.row(0).unwrap();
        let block = batch.block(0).unwrap();
        let cell = row.cell(0).unwrap();
        for printed in [
            format!("{batch:?} {batch}"),
            format!("{row:?} {row}"),
            format!("{block:?} {block}"),
            format!("{cell:?} {cell}"),
        ] {
            assert_eq!(printed, "SQL row { redacted } SQL row { redacted }");
        }
        assert_eq!(row.raw().expose(), [0xde, 0xad, 0xbe, 0xef]);
    });
}

#[test]
fn whole_batch_can_exceed_row_byte_cap_while_each_physical_row_fits_exactly() {
    context(limits(Resource::RowBytes, 4), |ledger, work| {
        let meta = metadata(&[(496, 4, 0)], DescriptorRole::Columns, ledger, work);
        let payload = data(
            RowShape::Extended,
            1,
            2,
            &[vec![0], vec![0], vec![0]],
            &[vec![0, 0, 0, 1], vec![0, 0, 0, 2], vec![0, 0, 0, 3]],
            &[],
        );
        assert!(payload.len() > 4);
        let batch = parse(&meta, &[(0x380e, &payload)], 0, 0, ledger, work).unwrap();
        assert_eq!(batch.row_count(), 3);
        for index in 0..3 {
            assert_eq!(integer(&batch, index, 0), i32::try_from(index + 1).unwrap());
        }
        batch.check_current_limits(work).unwrap();
    });
}

#[test]
fn count_zero_header_still_caps_declared_columns_and_stride_under_current_role() {
    let batch = context(DatabaseLimits::default(), |ledger, work| {
        let meta = metadata(&[(496, 4, 0)], DescriptorRole::Columns, ledger, work);
        let payload = data(RowShape::Extended, 3, 0, &[], &[], &[]);
        let batch = parse(&meta, &[(0x380e, &payload)], 0, 0, ledger, work).unwrap();
        assert_eq!(batch.block(0).unwrap().column_count(), Some(3));
        batch
    });
    context(limits(Resource::Columns, 2), |_, work| {
        assert_eq!(
            batch.check_current_limits(work).unwrap_err().kind(),
            Error::Limit
        )
    });
    context(limits(Resource::Columns, 2), |ledger, work| {
        let meta = metadata(&[(496, 4, 0)], DescriptorRole::Columns, ledger, work);
        let payload = data(RowShape::Extended, 3, 0, &[], &[], &[]);
        assert_eq!(
            parse(&meta, &[(0x380e, &payload)], 0, 0, ledger, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
    });
}

#[test]
fn retained_row_count_is_rechecked_without_refunding_or_readmitting_execution_rows() {
    let batch = context(DatabaseLimits::default(), |ledger, work| {
        let meta = metadata(&[(496, 4, 0)], DescriptorRole::Columns, ledger, work);
        let payload = data(
            RowShape::Extended,
            1,
            2,
            &[vec![0], vec![0]],
            &[vec![0, 0, 0, 1], vec![0, 0, 0, 2]],
            &[],
        );
        parse(&meta, &[(0x380e, &payload)], 0, 0, ledger, work).unwrap()
    });
    context(limits(Resource::ExecutionRows, 1), |_, work| {
        assert_eq!(
            batch.check_current_limits(work).unwrap_err().kind(),
            Error::Limit
        )
    });
}

#[test]
fn oversized_backing_capacity_is_rejected_at_envelope_admission_and_retained_batch_recheck() {
    let (meta, raw, cap) = context(DatabaseLimits::default(), |ledger, work| {
        let meta = metadata(&[(496, 4, 0)], DescriptorRole::Columns, ledger, work);
        let payload = data(
            RowShape::Extended,
            1,
            2,
            &[vec![0]],
            &[vec![0, 0, 0, 42]],
            &[],
        );
        let bytes = frame(&[(0x380e, &payload)], 0, 0);
        let cap = meta.envelope().raw().len().max(bytes.len());
        let mut storage = Vec::with_capacity(cap + 256);
        storage.extend_from_slice(&bytes);
        let raw = RawRegion::from_owned(RawBackingKind::Frame, storage, ledger, work).unwrap();
        (meta, raw, cap)
    });
    context(limits(Resource::FrameBytes, cap as u64), |_, work| {
        assert_eq!(
            ReplyEnvelope::parse(&raw, work).unwrap_err().kind(),
            Error::Limit
        )
    });
    let env = context(DatabaseLimits::default(), |_, work| {
        ReplyEnvelope::parse(&raw, work).unwrap()
    });
    context(limits(Resource::FrameBytes, cap as u64), |_, work| {
        assert_eq!(
            RowBatch::parse(env, descriptors(&meta), work)
                .unwrap_err()
                .kind(),
            Error::Limit
        )
    });
    let batch = context(DatabaseLimits::default(), |_, work| {
        RowBatch::parse(
            ReplyEnvelope::parse(&raw, work).unwrap(),
            descriptors(&meta),
            work,
        )
        .unwrap()
    });
    context(limits(Resource::FrameBytes, cap as u64), |_, work| {
        assert_eq!(
            batch.check_current_limits(work).unwrap_err().kind(),
            Error::Limit
        )
    });
}

#[test]
fn direct_descriptor_snapshot_rechecks_shared_backing_capacity_and_full_unknown_cp_index() {
    let (meta, length) = context(DatabaseLimits::default(), |ledger, work| {
        let format = metadata_payload(&[(496, 4, 0)]);
        let bytes = frame(&[(0x7fff, b"A"), (0x380c, &format), (0x7ffe, b"B")], 0, 0);
        let length = bytes.len();
        let mut storage = Vec::with_capacity(length + 256);
        storage.extend_from_slice(&bytes);
        let raw = RawRegion::from_owned(RawBackingKind::Frame, storage, ledger, work).unwrap();
        let env = ReplyEnvelope::parse(&raw, work).unwrap();
        let meta = MetadataReply::parse(
            env,
            MetadataContext {
                server_ccsid: 37,
                temporal: TemporalPolicy::Iso,
            },
            work,
        )
        .unwrap();
        (meta, length)
    });
    for (resource, cap) in [
        (Resource::FrameBytes, length as u64),
        (Resource::LogicalCodepoints, 2),
    ] {
        context(limits(resource, cap), |_, work| {
            assert_eq!(
                descriptors(&meta)
                    .check_current_limits(work)
                    .unwrap_err()
                    .kind(),
                Error::Limit
            )
        });
        context(limits(resource, cap), |_, work| {
            assert_eq!(
                meta.check_current_limits(work).unwrap_err().kind(),
                Error::Limit
            )
        });
    }
}

#[test]
fn row_consumer_caps_all_retained_codepoints_not_only_data_blocks() {
    let (meta, env, batch) = context(DatabaseLimits::default(), |ledger, work| {
        let meta = metadata(&[(496, 4, 0)], DescriptorRole::Columns, ledger, work);
        let payload = data(
            RowShape::Extended,
            1,
            2,
            &[vec![0]],
            &[vec![0, 0, 0, 42]],
            &[],
        );
        let bytes = frame(&[(0x7fff, b"A"), (0x380e, &payload), (0x7ffe, b"B")], 0, 0);
        let env = envelope(&bytes, ledger, work);
        let batch =
            RowBatch::parse(envelope(&bytes, ledger, work), descriptors(&meta), work).unwrap();
        (meta, env, batch)
    });
    context(limits(Resource::LogicalCodepoints, 1), |_, work| {
        assert_eq!(
            RowBatch::parse(env, descriptors(&meta), work)
                .unwrap_err()
                .kind(),
            Error::Limit
        )
    });
    context(limits(Resource::LogicalCodepoints, 1), |_, work| {
        assert_eq!(
            batch.check_current_limits(work).unwrap_err().kind(),
            Error::Limit
        )
    });
}

#[test]
fn signed_zero_extent_headers_reject_negative_dimensions_even_when_unsigned_spans_would_fit() {
    context(DatabaseLimits::default(), |ledger, work| {
        let meta = metadata(&[], DescriptorRole::Columns, ledger, work);
        for shape in [RowShape::Original, RowShape::Extended] {
            let empty = data(shape, 0, 0, &[], &[], &[]);
            let code = if shape == RowShape::Original {
                0x3806
            } else {
                0x380e
            };
            for value in [-1, i32::MIN] {
                let mut invalid = empty.clone();
                i32put(&mut invalid, 4, value);
                assert_eq!(
                    parse(&meta, &[(code, &invalid)], 0, 0, ledger, work)
                        .unwrap_err()
                        .kind(),
                    Error::InvalidLength
                );
            }
            for at in [8, 10, if shape == RowShape::Original { 12 } else { 16 }] {
                let mut invalid = empty.clone();
                if at == 16 {
                    i32put(&mut invalid, at, -1);
                } else {
                    i16put(&mut invalid, at, -1);
                }
                assert_eq!(
                    parse(&meta, &[(code, &invalid)], 0, 0, ledger, work)
                        .unwrap_err()
                        .kind(),
                    Error::InvalidLength
                );
            }
        }
    });
}

#[test]
fn public_scalar_decoder_keeps_column_cap_independent_of_marker_cap() {
    for (columns, markers, accepted) in [(1, 2, false), (2, 1, true)] {
        let mut settings = LimitSettings::default();
        settings.set(Resource::Columns, columns);
        settings.set(Resource::Markers, markers);
        context(DatabaseLimits::new(settings).unwrap(), |ledger, work| {
            let raw = RawRegion::copy(RawBackingKind::Row, &[0, 0, 0, 42], ledger, work).unwrap();
            let descriptor =
                CellDescriptor::Known(ValueDescriptor::new(ScalarType::Signed32, 4, 9, 0).unwrap());
            let before = ledger.used().unwrap();
            let result = SqlCell::decode(1, descriptor, 0, &raw, 0, work);
            if accepted {
                let cell = result.unwrap();
                let CellRef::Value { column, value, .. } = cell.expose() else {
                    panic!("exact signed32 scalar")
                };
                assert_eq!(column, 1);
                assert!(
                    matches!(value.expose(), ValueRef::I32 { unscaled, .. } if *unscaled == 42)
                );
                drop(cell);
            } else {
                assert_eq!(result.unwrap_err().kind(), Error::Limit);
            }
            assert_eq!(ledger.used().unwrap(), before);
        });
    }
}

#[test]
fn data_stride_cap_is_checked_independently_of_the_metadata_record_stride() {
    let meta = context(DatabaseLimits::default(), |ledger, work| {
        metadata(&[(496, 4, 0)], DescriptorRole::Columns, ledger, work)
    });
    assert_eq!(descriptors(&meta).record_stride(), 4);
    context(limits(Resource::RowBytes, 4), |ledger, work| {
        for shape in [RowShape::Original, RowShape::Extended] {
            let code = if shape == RowShape::Original {
                0x3806
            } else {
                0x380e
            };
            let before = ledger.used().unwrap();
            let exact = data(shape, 1, 2, &[vec![0]], &[vec![0, 0, 0, 42]], &[]);
            {
                let batch = parse(&meta, &[(code, &exact)], 0, 0, ledger, work).unwrap();
                assert_eq!(batch.block(0).unwrap().row_stride(), Some(4));
                assert_eq!(integer(&batch, 0, 0), 42);
            }
            assert_eq!(ledger.used().unwrap(), before);
            let padded = data(shape, 1, 2, &[vec![0]], &[vec![0, 0, 0, 42, 0xa5]], &[]);
            assert_eq!(
                parse(&meta, &[(code, &padded)], 0, 0, ledger, work)
                    .unwrap_err()
                    .kind(),
                Error::Limit
            );
            assert_eq!(ledger.used().unwrap(), before);
        }
    });
}
