//! Native owned-loopback fetch/next-result consumers use no vendor or real host.
use super::execute_tests::{data, fields, integer, prepared, sqlca};
use super::open_tests::{closed, deadline, options, request};
use super::statement_tests::{full_sqlca, response};
use super::*;
use crate::{
    client::{ClientErrorKind, Delivery},
    database::{
        attributes::CommitmentControl,
        cell::CellRef,
        error::DatabaseErrorKind as Kind,
        format::{DescriptorRole, MetadataRecordRef},
        limits::{DatabaseLimits, Resource},
        request::StatementKind,
        row::{LocatorState, RowCellRef},
    },
};
use std::{num::NonZeroU32, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};
fn count(value: u32) -> NonZeroU32 {
    NonZeroU32::new(value).unwrap()
}
pub(super) async fn query(
    options: DatabaseOptions,
    columns: Vec<u8>,
) -> (Database, StatementToken, Execution, TcpStream) {
    let (mut database, statement, mut peer) =
        prepared(options, 0x0007_0500, StatementKind::Query, vec![], true).await;
    let host = tokio::spawn(async move {
        request(&mut peer, 5, 0x1804).await;
        peer.write_all(&response(
            5,
            0,
            0,
            &[(0x3807, &sqlca(0, 0)), (0x380c, &columns)],
        ))
        .await
        .unwrap();
        peer
    });
    let execution = database
        .start_execute(&statement, &[])
        .unwrap()
        .run(deadline())
        .await
        .unwrap();
    (database, statement, execution, host.await.unwrap())
}
pub(super) async fn call(
    options: DatabaseOptions,
    version: u32,
    total: i32,
) -> (Database, StatementToken, Execution, TcpStream) {
    let (mut database, statement, mut peer) =
        prepared(options, version, StatementKind::Call, vec![], false).await;
    let host = tokio::spawn(async move {
        request(&mut peer, 5, 0x1805).await;
        peer.write_all(&response(5, 0, 0, &[(0x3807, &sqlca(total, 0))]))
            .await
            .unwrap();
        let first = request(&mut peer, 6, 0x1804).await;
        assert_eq!(&first[20..24], &0x8a000000u32.to_be_bytes());
        peer.write_all(&response(6, 0, 0, &[(0x380c, &fields(&[0xf0]))]))
            .await
            .unwrap();
        peer
    });
    let execution = database
        .start_execute(&statement, &[])
        .unwrap()
        .run(deadline())
        .await
        .unwrap();
    (database, statement, execution, host.await.unwrap())
}
/// Exercise public cleanup through an owned peer acknowledgement; T8 now supplies the wire path.
async fn acknowledged_close(
    database: &mut Database,
    result: &ResultToken,
    peer: &mut TcpStream,
    correlation: u32,
    reuse: u8,
) {
    let host = async {
        let frame = request(peer, correlation, 0x180a).await;
        super::cleanup_tests::close_wire(&frame, reuse);
        peer.write_all(&response(correlation, 0, 0, &[]))
            .await
            .unwrap();
    };
    let (report, ()) = tokio::join!(database.close_result(result, deadline()), host);
    report.unwrap();
}
fn original(indicators: &[i16], values: &[i32]) -> Vec<u8> {
    let extended = data(indicators, values);
    let mut bytes = vec![0; 14];
    bytes[..12].copy_from_slice(&extended[..12]);
    bytes[12..14].copy_from_slice(&((values.len() * 4) as i16).to_be_bytes());
    bytes.extend_from_slice(&extended[20..]);
    bytes
}
fn batch_integer(batch: &FetchBatch, row: usize, column: usize) -> i32 {
    let RowCellRef::Scalar(cell) = batch
        .rows()
        .unwrap()
        .row(row)
        .unwrap()
        .cell(column)
        .unwrap()
    else {
        panic!("scalar expected")
    };
    integer(cell)
}

#[tokio::test]
async fn every_terminal_pair_retains_final_rows_null_mapping_unsupported_and_raw_locator() {
    for (class, rc, state) in [
        (0, 0, FetchState::More),
        (1, 100, FetchState::End),
        (2, 701, FetchState::End),
        (2, 700, FetchState::CursorClosed),
    ] {
        for original_shape in [false, true] {
            let mut columns = fields(&[0xf0; 5]);
            columns[16 + 3 * 64 + 2..16 + 3 * 64 + 4].copy_from_slice(&0x7ffeu16.to_be_bytes());
            columns[16 + 4 * 64 + 2..16 + 4 * 64 + 4].copy_from_slice(&965u16.to_be_bytes());
            let (mut database, _statement, execution, mut peer) = query(options(), columns).await;
            let host = tokio::spawn(async move {
                let fetch = request(&mut peer, 6, 0x180b).await;
                assert_eq!(fetch.len(), 58);
                assert_eq!(&fetch[20..24], &0x86000000u32.to_be_bytes());
                assert_eq!(
                    &fetch[40..],
                    &[
                        0, 0, 0, 8, 0x38, 0x0e, 0, 0, 0, 0, 0, 10, 0x38, 0x0c, 0, 0, 0, 1
                    ]
                );
                let row = if original_shape {
                    original(&[0, -1, -2, 0, 0], &[42, 0, 0, 19, i32::MIN])
                } else {
                    data(&[0, -1, -2, 0, 0], &[42, 0, 0, 19, i32::MIN])
                };
                let ca = full_sqlca(if rc > 0 { rc } else { 0 });
                peer.write_all(&response(
                    6,
                    class,
                    rc,
                    &[
                        (0x3807, &ca),
                        (if original_shape { 0x3806 } else { 0x380e }, &row),
                    ],
                ))
                .await
                .unwrap();
                closed(&mut peer).await;
            });
            let result = execution.current_result().unwrap();
            let batch = database
                .start_fetch(result, count(1))
                .unwrap()
                .run(deadline())
                .await
                .unwrap();
            assert_eq!(batch.state(), state);
            assert_eq!(batch.row_count(), 1);
            assert_eq!(batch_integer(&batch, 0, 0), 42);
            assert!(
                matches!(batch.cell(0, 0), Some(ResultCell::Scalar(cell)) if integer(cell) == 42)
            );
            let row = batch.rows().unwrap().row(0).unwrap();
            assert!(
                matches!(row.cell(1),Some(RowCellRef::Scalar(cell))if matches!(cell.expose(),CellRef::Null{..}))
            );
            assert!(
                matches!(row.cell(2),Some(RowCellRef::Scalar(cell))if matches!(cell.expose(),CellRef::MappingError{..}))
            );
            assert!(
                matches!(row.cell(3),Some(RowCellRef::Scalar(cell))if matches!(cell.expose(),CellRef::Unsupported{..}))
            );
            assert!(
                matches!(row.cell(4),Some(RowCellRef::Locator{state:LocatorState::Value,raw,..})if raw==i32::MIN.to_be_bytes())
            );
            if state == FetchState::CursorClosed {
                assert!(matches!(
                    batch.cell(0, 4),
                    Some(ResultCell::UnavailableLocator(LocatorState::Value))
                ));
                assert_eq!(
                    database.registry.resources.retained_locators_for_test(),
                    None
                );
            } else {
                assert!(matches!(batch.cell(0, 4), Some(ResultCell::Lob(_))));
                assert_eq!(
                    database.registry.resources.retained_locators_for_test(),
                    Some(1)
                );
            }
            assert_eq!(batch.diagnostics().return_code(), rc);
            if state != FetchState::More {
                let failure = database.start_fetch(result, count(1)).unwrap_err();
                assert_eq!(failure.delivery(), Delivery::NotSent);
                assert_eq!(failure.connection_state(), ConversationState::Ready);
                assert_eq!(
                    failure.cause(),
                    DatabaseFailureCause::Local(if state == FetchState::CursorClosed {
                        Kind::StaleResource
                    } else {
                        Kind::Busy
                    })
                );
            }
            drop(database);
            host.await.unwrap();
            assert_eq!(batch_integer(&batch, 0, 0), 42);
        }
    }
}

#[tokio::test]
async fn output_locators_follow_their_rows_through_later_fetch_eof_and_close() {
    let mut columns = fields(&[0xf0; 3]);
    for column in 0..3 {
        let at = 16 + column * 64;
        columns[at + 2..at + 4].copy_from_slice(&965u16.to_be_bytes());
    }
    let (mut database, _statement, execution, mut peer) = query(options(), columns).await;
    let host = tokio::spawn(async move {
        request(&mut peer, 6, 0x180b).await;
        let row = data(&[0, -1, -2], &[-83, 33, 45]);
        let extra = data(&[0, -1, -2], &[-84, 46, 27]);
        peer.write_all(&response(6, 0, 0, &[(0x380e, &row), (0x380e, &extra)]))
            .await
            .unwrap();
        request(&mut peer, 7, 0x180b).await;
        let row = data(&[0, -1, -2], &[17, 90, 56]);
        peer.write_all(&response(7, 1, 100, &[(0x380e, &row)]))
            .await
            .unwrap();
        peer
    });
    let result = execution.current_result().unwrap();
    let first = database
        .start_fetch(result, count(2))
        .unwrap()
        .run(deadline())
        .await
        .unwrap();
    let second = database
        .start_fetch(result, count(1))
        .unwrap()
        .run(deadline())
        .await
        .unwrap();
    assert_eq!(second.state(), FetchState::End);
    for (batch, row, expected) in [(&first, 0, -83), (&first, 1, -84), (&second, 0, 17)] {
        let Some(ResultCell::Lob(token)) = batch.cell(row, 0) else {
            panic!("admitted output locator")
        };
        assert!(matches!(
            batch.cell(row, 1),
            Some(ResultCell::UnavailableLocator(LocatorState::Null))
        ));
        assert!(matches!(
            batch.cell(row, 2),
            Some(ResultCell::UnavailableLocator(LocatorState::MappingError))
        ));
        let mut lease = database.registry.counters.control.lease().unwrap();
        let mut operation = lease.operation(&mut database.session).unwrap();
        let wire = database
            .registry
            .resources
            .locator_context(LobTokenRef::Output(token), &mut operation)
            .unwrap();
        assert_eq!(*wire.target.handle, expected);
        assert_eq!(wire.target.statement.handle.get(), 1);
        assert_eq!(wire.target.column, Some((DescriptorRole::Columns, 0)));
    }
    assert_eq!(
        database.registry.resources.retained_locators_for_test(),
        Some(3)
    );
    let mut peer = host.await.unwrap();
    let close = async {
        for (correlation, handle) in [(8, -83), (9, -84), (10, 17)] {
            super::lob_tests::free_request(&request(&mut peer, correlation, 0x1819).await, handle);
            peer.write_all(&response(correlation, 0, 0, &[]))
                .await
                .unwrap();
        }
        let frame = request(&mut peer, 11, 0x180a).await;
        super::cleanup_tests::close_wire(&frame, 0xf0);
        peer.write_all(&response(11, 0, 0, &[])).await.unwrap();
    };
    let (report, ()) = tokio::join!(database.close_result(result, deadline()), close);
    let report = report.unwrap();
    assert_eq!(report.released_locators(), 3);
    assert_eq!(report.acknowledged_exchanges(), 4);
    let Some(ResultCell::Lob(token)) = first.cell(0, 0) else {
        panic!()
    };
    {
        let mut lease = database.registry.counters.control.lease().unwrap();
        let mut operation = lease.operation(&mut database.session).unwrap();
        let error = database
            .registry
            .resources
            .locator_context(LobTokenRef::Output(token), &mut operation)
            .err()
            .expect("result close invalidated its token");
        assert_eq!(error.kind(), Kind::StaleResource);
    }
    drop(database);
    closed(&mut peer).await;
}

#[tokio::test]
async fn rejected_output_batches_keep_data_and_diagnostics_with_no_partial_registration() {
    for (cap, first_fetch, duplicate, expected) in [
        (1, false, false, Kind::Limit),
        (2, false, true, Kind::Busy),
        (2, true, false, Kind::Limit),
    ] {
        let mut settings = DatabaseLimits::default().settings();
        settings.set(Resource::Locators, cap);
        let options = DatabaseOptions::new(
            1208,
            DatabaseLimits::new(settings).unwrap(),
            CommitmentControl::ReadCommitted,
        )
        .unwrap();
        let mut columns = fields(&[0xf0]);
        columns[18..20].copy_from_slice(&965u16.to_be_bytes());
        let (mut database, _statement, execution, mut peer) = query(options, columns).await;
        let host = tokio::spawn(async move {
            let mut correlation = 6;
            if first_fetch {
                request(&mut peer, correlation, 0x180b).await;
                let row = data(&[0], &[23]);
                peer.write_all(&response(correlation, 0, 0, &[(0x380e, &row)]))
                    .await
                    .unwrap();
                correlation += 1;
            }
            request(&mut peer, correlation, 0x180b).await;
            let first = data(&[0], &[13]);
            let second = data(&[0], &[if duplicate { 13 } else { 41 }]);
            peer.write_all(&response(
                correlation,
                0,
                0,
                &[
                    (0x3807, &full_sqlca(0)),
                    (0x380e, &first),
                    (0x380e, &second),
                ],
            ))
            .await
            .unwrap();
            closed(&mut peer).await;
        });
        let result = execution.current_result().unwrap();
        if first_fetch {
            let batch = database
                .start_fetch(result, count(1))
                .unwrap()
                .run(deadline())
                .await
                .unwrap();
            assert!(matches!(batch.cell(0, 0), Some(ResultCell::Lob(_))));
        }
        let failure = database
            .start_fetch(result, count(2))
            .unwrap()
            .run(deadline())
            .await
            .unwrap_err();
        assert_eq!(
            failure.failure().cause(),
            DatabaseFailureCause::Local(expected)
        );
        assert_eq!(failure.failure().delivery(), Delivery::ReplyReceived);
        assert_eq!(
            failure.failure().connection_state(),
            ConversationState::Closed
        );
        assert_eq!(failure.failure().diagnostics().unwrap().record_count(), 1);
        assert_eq!(failure.rows().unwrap().row_count(), 2);
        assert_eq!(
            database.registry.resources.retained_locators_for_test(),
            first_fetch.then_some(1)
        );
        host.await.unwrap();
    }
}

#[tokio::test]
async fn null_data_and_valid_zero_row_blocks_remain_distinct_and_trailing_empty_does_not_erase_rows()
 {
    for case in 0..5 {
        let (mut database, _statement, execution, mut peer) =
            query(options(), fields(&[0xf0])).await;
        let host = tokio::spawn(async move {
            request(&mut peer, 6, 0x180b).await;
            let mut zero = data(&[0], &[0]);
            zero[4..8].fill(0);
            zero.truncate(20);
            let actual = data(&[0], &[42]);
            let parameters = match case {
                0 => vec![],
                1 => vec![(0x3806, &[][..])],
                2 => vec![(0x3806, &[][..]), (0x380e, &[][..])],
                3 => vec![(0x380e, zero.as_slice())],
                _ => vec![(0x380e, actual.as_slice()), (0x3806, &[][..])],
            };
            peer.write_all(&response(6, 0, 0, &parameters))
                .await
                .unwrap();
            closed(&mut peer).await;
        });
        let batch = database
            .start_fetch(execution.current_result().unwrap(), count(1))
            .unwrap()
            .run(deadline())
            .await
            .unwrap();
        assert_eq!(
            batch.state(),
            if case < 3 {
                FetchState::End
            } else {
                FetchState::More
            }
        );
        assert_eq!(batch.row_count(), if case == 4 { 1 } else { 0 });
        assert_eq!(
            batch.rows().unwrap().block_count(),
            match case {
                0 => 0,
                1 | 3 => 1,
                _ => 2,
            }
        );
        if case == 4 {
            assert_eq!(batch_integer(&batch, 0, 0), 42);
        }
        drop(database);
        host.await.unwrap();
    }
    for real_data in [false, true] {
        let (mut database, _statement, execution, mut peer) = query(options(), vec![]).await;
        assert!(matches!(
            database
                .result_metadata(execution.current_result().unwrap())
                .unwrap()
                .unwrap()
                .record(0),
            Some(MetadataRecordRef::NoData {
                role: DescriptorRole::Columns,
                ..
            })
        ));
        let host = tokio::spawn(async move {
            request(&mut peer, 6, 0x180b).await;
            let row = data(&[0], &[42]);
            peer.write_all(&response(
                6,
                0,
                0,
                &[(0x380e, if real_data { row.as_slice() } else { &[] })],
            ))
            .await
            .unwrap();
            closed(&mut peer).await;
        });
        let result = database
            .start_fetch(execution.current_result().unwrap(), count(1))
            .unwrap()
            .run(deadline())
            .await;
        if real_data {
            assert_eq!(
                result.unwrap_err().failure().cause(),
                DatabaseFailureCause::Local(Kind::UnsupportedCapability)
            );
        } else {
            let batch = result.unwrap();
            assert!(batch.rows().is_none());
            assert_eq!(batch.state(), FetchState::End);
        }
        drop(database);
        host.await.unwrap();
    }
}

#[tokio::test]
async fn requested_and_remaining_row_limits_are_independent_and_unrun_drop_sends_nothing() {
    let mut settings = DatabaseLimits::default().settings();
    settings.set(Resource::ExecutionRows, 2);
    let options = DatabaseOptions::new(
        1208,
        DatabaseLimits::new(settings).unwrap(),
        CommitmentControl::ReadCommitted,
    )
    .unwrap();
    let (mut database, _statement, execution, mut peer) = query(options, fields(&[0xf0])).await;
    let result = execution.current_result().unwrap();
    drop(database.start_fetch(result, count(1)).unwrap());
    assert_eq!(
        database.start_fetch(result, count(3)).unwrap_err().cause(),
        DatabaseFailureCause::Local(Kind::Limit)
    );
    let host = tokio::spawn(async move {
        for correlation in [6, 7] {
            request(&mut peer, correlation, 0x180b).await;
            peer.write_all(&response(
                correlation,
                0,
                0,
                &[(0x380e, &data(&[0], &[42]))],
            ))
            .await
            .unwrap();
        }
        closed(&mut peer).await;
    });
    let first = database
        .start_fetch(result, count(2))
        .unwrap()
        .run(deadline())
        .await
        .unwrap();
    assert_eq!(first.row_count(), 1);
    let failure = database.start_fetch(result, count(2)).unwrap_err();
    assert_eq!(failure.cause(), DatabaseFailureCause::Local(Kind::Limit));
    assert_eq!(failure.connection_state(), ConversationState::Ready);
    database
        .start_fetch(result, count(1))
        .unwrap()
        .run(deadline())
        .await
        .unwrap();
    assert_eq!(
        database.start_fetch(result, count(1)).unwrap_err().cause(),
        DatabaseFailureCause::Local(Kind::Limit)
    );
    drop(database);
    host.await.unwrap();
}

#[tokio::test]
async fn complete_reply_cannot_exceed_requested_rows_across_multiple_data_blocks() {
    let (mut database, _statement, execution, mut peer) = query(options(), fields(&[0xf0])).await;
    let host = tokio::spawn(async move {
        request(&mut peer, 6, 0x180b).await;
        let row = data(&[0], &[42]);
        peer.write_all(&response(
            6,
            1,
            100,
            &[(0x3807, &full_sqlca(100)), (0x380e, &row), (0x380e, &row)],
        ))
        .await
        .unwrap();
        closed(&mut peer).await;
    });
    let failure = database
        .start_fetch(execution.current_result().unwrap(), count(1))
        .unwrap()
        .run(deadline())
        .await
        .unwrap_err();
    assert_eq!(
        failure.failure().cause(),
        DatabaseFailureCause::Local(Kind::Limit)
    );
    assert_eq!(failure.failure().delivery(), Delivery::ReplyReceived);
    assert!(failure.failure().diagnostics().is_some());
    assert!(failure.rows().is_none());
    assert_eq!(
        database
            .start_fetch(execution.current_result().unwrap(), count(1))
            .unwrap_err()
            .connection_state(),
        ConversationState::Closed
    );
    drop(database);
    host.await.unwrap();
}

#[tokio::test]
async fn unknown_and_negative_fetch_status_keep_safely_admitted_rows_and_close() {
    for case in 0..5 {
        let (mut database, _statement, execution, mut peer) =
            query(options(), fields(&[0xf0])).await;
        let host = tokio::spawn(async move {
            request(&mut peer, 6, 0x180b).await;
            let row = data(&[0], &[42]);
            let positive = full_sqlca(100);
            let negative = full_sqlca(-104);
            let parameters = match case {
                0 | 1 => vec![(0x3807, negative.as_slice()), (0x380e, row.as_slice())],
                2 => vec![(0x3807, &[0; 4][..]), (0x380e, row.as_slice())],
                3 => vec![(0x380e, row.as_slice())],
                _ => vec![
                    (0x3807, positive.as_slice()),
                    (0x3807, negative.as_slice()),
                    (0x380e, row.as_slice()),
                ],
            };
            peer.write_all(&response(
                6,
                if case == 3 {
                    9
                } else if case == 1 {
                    7
                } else {
                    1
                },
                if case == 1 { -104 } else { 100 },
                &parameters,
            ))
            .await
            .unwrap();
            closed(&mut peer).await;
        });
        let failure = database
            .start_fetch(execution.current_result().unwrap(), count(1))
            .unwrap()
            .run(deadline())
            .await
            .unwrap_err();
        assert_eq!(
            failure.failure().connection_state(),
            ConversationState::Closed
        );
        assert!(failure.failure().diagnostics().is_some());
        let RowCellRef::Scalar(cell) = failure.rows().unwrap().row(0).unwrap().cell(0).unwrap()
        else {
            panic!()
        };
        assert_eq!(integer(cell), 42);
        drop(database);
        host.await.unwrap();
    }
}

#[tokio::test]
async fn retaining_prior_batches_consumes_real_ledger_capacity_while_dropping_them_does_not_refund_rows()
 {
    for hold in [false, true] {
        let mut settings = DatabaseLimits::default().settings();
        for (resource, value) in [
            (Resource::FrameBytes, 8192),
            (Resource::ExpandedBytes, 8192),
            (Resource::SqlUtf8Bytes, 1024),
            (Resource::SqlHostBytes, 1024),
            (Resource::ValueBytes, 4096),
            (Resource::RowBytes, 4096),
            (Resource::ChunkBytes, 4096),
            (Resource::RetainedBytes, 65536),
        ] {
            settings.set(resource, value);
        }
        let options = DatabaseOptions::new(
            1208,
            DatabaseLimits::new(settings).unwrap(),
            CommitmentControl::ReadCommitted,
        )
        .unwrap();
        let mut columns = fields(&[0xf0]);
        columns[12..16].copy_from_slice(&4096i32.to_be_bytes());
        columns[18..20].copy_from_slice(&0x7ffeu16.to_be_bytes());
        columns[20..24].copy_from_slice(&4096i32.to_be_bytes());
        let (mut database, _statement, execution, mut peer) = query(options, columns).await;
        let ledger = database.ledger.clone();
        let host = tokio::spawn(async move {
            let mut correlation = 6u32;
            loop {
                let mut header = [0; 20];
                if peer.read_exact(&mut header).await.is_err() {
                    break;
                }
                assert_eq!(&header[18..20], &0x180bu16.to_be_bytes());
                assert_eq!(&header[12..16], &correlation.to_be_bytes());
                let length = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
                assert_eq!(length, 58);
                let mut body = [0; 38];
                peer.read_exact(&mut body).await.unwrap();
                let mut row = vec![0; 20 + 2 + 4096];
                row[4..8].copy_from_slice(&1i32.to_be_bytes());
                row[8..10].copy_from_slice(&1i16.to_be_bytes());
                row[10..12].copy_from_slice(&2i16.to_be_bytes());
                row[16..20].copy_from_slice(&4096i32.to_be_bytes());
                row[22..].fill(0xa5);
                if peer
                    .write_all(&response(correlation, 0, 0, &[(0x380e, &row)]))
                    .await
                    .is_err()
                {
                    break;
                }
                correlation += 1;
            }
        });
        let mut batches = Vec::new();
        let mut pressure = false;
        let mut successes = 0;
        for _ in 0..32 {
            let pending = match database.start_fetch(execution.current_result().unwrap(), count(1))
            {
                Ok(pending) => pending,
                Err(failure) => {
                    assert_eq!(failure.cause(), DatabaseFailureCause::Local(Kind::Limit));
                    pressure = true;
                    break;
                }
            };
            match pending.run(deadline()).await {
                Ok(batch) => {
                    successes += 1;
                    if hold {
                        batches.push(batch);
                    }
                }
                Err(failure) => {
                    assert_eq!(
                        failure.failure().cause(),
                        DatabaseFailureCause::Local(Kind::Limit)
                    );
                    pressure = true;
                    break;
                }
            }
        }
        if hold {
            assert!(pressure);
            assert!(successes > 0 && successes < 32);
            assert_eq!(batches[0].row_count(), 1);
        } else {
            assert!(!pressure);
            assert_eq!(successes, 32);
        }
        drop(database);
        host.await.unwrap();
        if hold {
            let before = ledger.used().unwrap().0;
            let RowCellRef::Scalar(cell) =
                batches[0].rows().unwrap().row(0).unwrap().cell(0).unwrap()
            else {
                panic!()
            };
            assert_eq!(cell.raw().len(), 4096);
            drop(batches);
            assert!(ledger.used().unwrap().0 < before);
        }
    }
}

#[tokio::test]
async fn next_result_requires_acknowledged_reclaim_preserves_counter_ordinal_and_reclaims_known_exhaustion()
 {
    for version in [0x0005_0300, 0x0007_0500] {
        let (mut database, statement, execution, mut peer) = call(options(), version, 2).await;
        let execution_token = execution.token().unwrap();
        let old = execution.current_result().unwrap();
        let failure = database
            .next_result(execution_token, deadline())
            .await
            .unwrap_err();
        assert_eq!(failure.cause(), DatabaseFailureCause::Local(Kind::Busy));
        assert_eq!(failure.delivery(), Delivery::NotSent);
        assert_eq!(failure.connection_state(), ConversationState::Ready);
        acknowledged_close(&mut database, old, &mut peer, 7, 0xf2).await;
        assert_eq!(
            database.start_fetch(old, count(1)).unwrap_err().cause(),
            DatabaseFailureCause::Local(Kind::StaleResource)
        );
        let host = tokio::spawn(async move {
            let next = request(&mut peer, 8, 0x1804).await;
            assert_eq!(next.len(), 55);
            assert_eq!(
                &next[20..24],
                &(if version >= 0x0006_0100 {
                    0x8a008000u32
                } else {
                    0x8a000000
                })
                .to_be_bytes()
            );
            assert_eq!(
                &next[40..],
                &[0, 0, 0, 7, 0x38, 9, 0x80, 0, 0, 0, 8, 0x38, 0x0d, 0, 0]
            );
            let ca = full_sqlca(0);
            let mut zero = fields(&[]);
            zero[..4].copy_from_slice(&7i32.to_be_bytes());
            peer.write_all(&response(8, 0, 0, &[(0x3807, &ca), (0x380c, &zero)]))
                .await
                .unwrap();
            let final_close = request(&mut peer, 9, 0x180a).await;
            super::cleanup_tests::close_wire(&final_close, 0xf0);
            peer.write_all(&response(9, 0, 0, &[])).await.unwrap();
            request(&mut peer, 10, 0x1805).await;
            peer.write_all(&response(10, 0, 0, &[(0x3807, &sqlca(0, 3))]))
                .await
                .unwrap();
            closed(&mut peer).await;
        });
        let next = database
            .next_result(execution_token, deadline())
            .await
            .unwrap()
            .unwrap();
        assert!(
            database
                .result_columns(next.current_result())
                .unwrap()
                .unwrap()
                .is_empty()
        );
        assert!(next.diagnostics().record_count() > 0);
        assert_eq!(
            database
                .next_result(execution_token, deadline())
                .await
                .unwrap_err()
                .cause(),
            DatabaseFailureCause::Local(Kind::Busy)
        );
        database
            .close_result(next.current_result(), deadline())
            .await
            .unwrap();
        assert!(
            database
                .next_result(execution_token, deadline())
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(
            database
                .next_result(execution_token, deadline())
                .await
                .unwrap_err()
                .cause(),
            DatabaseFailureCause::Local(Kind::StaleResource)
        );
        let fresh = database
            .start_execute(&statement, &[])
            .unwrap()
            .run(deadline())
            .await
            .unwrap();
        assert_eq!(
            fresh.outcome(),
            ExecutionOutcome::Update(UpdateCount::Known(3))
        );
        drop(database);
        host.await.unwrap();
    }
}

#[tokio::test]
async fn next_result_never_guesses_unknown_query_total_or_accepts_call_nodata_missing_or_unknown_cp()
 {
    let (mut database, _statement, execution, mut peer) = query(options(), fields(&[0xf0])).await;
    acknowledged_close(
        &mut database,
        execution.current_result().unwrap(),
        &mut peer,
        6,
        0xf0,
    )
    .await;
    assert_eq!(
        database
            .next_result(execution.token().unwrap(), deadline())
            .await
            .unwrap_err()
            .cause(),
        DatabaseFailureCause::Local(Kind::StaleResource)
    );
    drop(database);
    closed(&mut peer).await;
    for case in 0..6 {
        let (mut database, _statement, execution, mut peer) = call(options(), 0x0007_0500, 2).await;
        acknowledged_close(
            &mut database,
            execution.current_result().unwrap(),
            &mut peer,
            7,
            0xf2,
        )
        .await;
        let host = tokio::spawn(async move {
            request(&mut peer, 8, 0x1804).await;
            let columns = fields(&[0xf0]);
            let positive = full_sqlca(0);
            let negative = full_sqlca(-104);
            let parameters = match case {
                0 => vec![(0x3807, positive.as_slice()), (0x380c, &[][..])],
                1 => vec![(0x3807, positive.as_slice())],
                2 => vec![
                    (0x3807, positive.as_slice()),
                    (0x380c, columns.as_slice()),
                    (0x7ffe, &[][..]),
                ],
                3 => vec![
                    (0x3807, positive.as_slice()),
                    (0x380c, columns.as_slice()),
                    (0x3805, &[][..]),
                ],
                4 => vec![(0x3807, negative.as_slice())],
                _ => vec![
                    (0x3807, positive.as_slice()),
                    (0x380d, &[][..]),
                    (0x380c, columns.as_slice()),
                ],
            };
            peer.write_all(&response(
                8,
                if case == 4 { 7 } else { 0 },
                if case == 4 { -104 } else { 0 },
                &parameters,
            ))
            .await
            .unwrap();
            closed(&mut peer).await;
        });
        let failure = database
            .next_result(execution.token().unwrap(), deadline())
            .await
            .unwrap_err();
        assert_eq!(failure.connection_state(), ConversationState::Closed);
        assert_eq!(failure.delivery(), Delivery::ReplyReceived);
        assert!(failure.diagnostics().is_some());
        if case == 4 {
            assert_eq!(failure.cause(), DatabaseFailureCause::SqlRejected);
        }
        assert_eq!(
            database
                .next_result(execution.token().unwrap(), deadline())
                .await
                .unwrap_err()
                .connection_state(),
            ConversationState::Closed
        );
        drop(database);
        host.await.unwrap();
    }
}

#[tokio::test]
async fn owner_and_stale_tokens_are_refused_before_wire_and_dropped_or_expired_fetch_closes_real_socket()
 {
    let (mut database, _statement, execution, mut peer) = query(options(), fields(&[0xf0])).await;
    let (other, _other_statement, foreign, mut other_peer) =
        query(options(), fields(&[0xf0])).await;
    let failure = database
        .start_fetch(foreign.current_result().unwrap(), count(1))
        .unwrap_err();
    assert_eq!(
        failure.cause(),
        DatabaseFailureCause::Local(Kind::WrongOwner)
    );
    assert_eq!(failure.connection_state(), ConversationState::Ready);
    assert_eq!(
        database
            .next_result(foreign.token().unwrap(), deadline())
            .await
            .unwrap_err()
            .cause(),
        DatabaseFailureCause::Local(Kind::WrongOwner)
    );
    acknowledged_close(
        &mut database,
        execution.current_result().unwrap(),
        &mut peer,
        6,
        0xf0,
    )
    .await;
    assert_eq!(
        database
            .start_fetch(execution.current_result().unwrap(), count(1))
            .unwrap_err()
            .cause(),
        DatabaseFailureCause::Local(Kind::StaleResource)
    );
    drop(database);
    closed(&mut peer).await;
    drop(other);
    closed(&mut other_peer).await;
    for cancel in [false, true] {
        let (mut database, _statement, execution, mut peer) =
            query(options(), fields(&[0xf0])).await;
        let (sent_tx, sent_rx) = tokio::sync::oneshot::channel();
        let host = tokio::spawn(async move {
            request(&mut peer, 6, 0x180b).await;
            sent_tx.send(()).unwrap();
            closed(&mut peer).await;
        });
        let pending = database
            .start_fetch(execution.current_result().unwrap(), count(1))
            .unwrap();
        if cancel {
            let future = pending.run(deadline());
            tokio::pin!(future);
            tokio::select! {_=sent_rx=>{},result=&mut future=>panic!("unexpected fetch: {result:?}")}
        } else {
            let failure = pending
                .run(Deadline::after(Duration::from_millis(100)).unwrap())
                .await
                .unwrap_err();
            assert_eq!(
                failure.failure().cause(),
                DatabaseFailureCause::Transport(ClientErrorKind::Timeout)
            );
            assert_eq!(failure.failure().delivery(), Delivery::PossiblySent);
        }
        host.await.unwrap(); // Database is deliberately alive at peer EOF.
        assert_eq!(
            database
                .start_fetch(execution.current_result().unwrap(), count(1))
                .unwrap_err()
                .connection_state(),
            ConversationState::Closed
        );
    }
}
