//! Loopback LOB replies exercise the wire contract without JDBC, Node.js or a real host.
use super::{
    execute_tests::{data, fields, prepared},
    fetch_tests::query,
    open_tests::{closed, deadline, options, request},
    statement_tests::{full_sqlca, opened_database, response},
    *,
};
use crate::{
    client::{ClientErrorKind, Delivery},
    database::{
        error::DatabaseErrorKind as Kind,
        lob::{LobLength, LobOffset, LobRange, LobUnit},
        request::StatementKind,
    },
};
use std::{num::NonZeroU32, time::Duration};
use tokio::{io::AsyncWriteExt, net::TcpStream};

pub(super) fn descriptor(fields_by_type: &[(u16, u16, i32)]) -> Vec<u8> {
    let mut bytes = fields(&vec![0xf0; fields_by_type.len()]);
    for (index, &(sql_type, ccsid, hint)) in fields_by_type.iter().enumerate() {
        let at = 16 + index * 64;
        bytes[at + 2..at + 4].copy_from_slice(&sql_type.to_be_bytes());
        bytes[at + 12..at + 14].copy_from_slice(&ccsid.to_be_bytes());
        bytes[at + 17..at + 21].copy_from_slice(&hint.to_be_bytes());
        bytes[at + 26..at + 30].copy_from_slice(&128i32.to_be_bytes());
    }
    bytes
}

fn range(unit: LobUnit, position: u64, count: u64) -> LobRange {
    LobRange::new(
        LobOffset::new(unit, position).unwrap(),
        LobLength::new(unit, count).unwrap(),
    )
    .unwrap()
}

fn current_length(value: i32) -> [u8; 6] {
    let mut bytes = [0, 4, 0, 0, 0, 0];
    bytes[2..].copy_from_slice(&value.to_be_bytes());
    bytes
}

fn lob_data(units: i32, bytes: &[u8]) -> Vec<u8> {
    let mut record = vec![0xab, 0xcd];
    record.extend(units.to_be_bytes());
    record.extend_from_slice(bytes);
    record
}

fn read_request(frame: &[u8], handle: i32, offset: i32, count: i32, column: Option<i32>) {
    assert_eq!(&frame[20..24], &0x84000000u32.to_be_bytes());
    assert_eq!(&frame[28..32], &[0, 1, 0, 1]);
    assert_eq!(&frame[36..38], &[0, 0]);
    let mut expected = Vec::new();
    for (codepoint, value) in [(0x3818u16, handle), (0x3819, count), (0x381a, offset)] {
        expected.extend(10u32.to_be_bytes());
        expected.extend(codepoint.to_be_bytes());
        expected.extend(value.to_be_bytes());
    }
    expected.extend([0, 0, 0, 7, 0x38, 0x1b, 0xf0, 0, 0, 0, 7, 0x38, 0x21, 0xf1]);
    if let Some(column) = column {
        expected.extend([0, 0, 0, 10, 0x38, 0x28]);
        expected.extend(column.to_be_bytes());
    }
    assert_eq!(&frame[40..], expected);
}

fn cap(batch: &FetchBatch, column: usize) -> LobTokenRef<'_> {
    let Some(ResultCell::Lob(token)) = batch.cell(0, column) else {
        panic!("admitted output locator")
    };
    LobTokenRef::Output(token)
}

pub(super) async fn output_database() -> (Database, Execution, FetchBatch, TcpStream) {
    let columns = descriptor(&[(961, 65535, 0)]);
    let (mut db, _statement, execution, mut peer) = query(options(), columns).await;
    let result = execution.current_result().unwrap();
    let host = async {
        request(&mut peer, 6, 0x180b).await;
        peer.write_all(&response(6, 0, 0, &[(0x380e, &data(&[0], &[-91]))]))
            .await
            .unwrap();
    };
    let fetch = db
        .start_fetch(result, NonZeroU32::MIN)
        .unwrap()
        .run(deadline());
    let (batch, ()) = tokio::join!(fetch, host);
    (db, execution, batch.unwrap(), peer)
}

#[tokio::test]
async fn length_and_chunks_preserve_units_short_reads_and_the_actual_execution_budget() {
    let columns = descriptor(&[(961, 65535, 0), (965, 1208, 0), (969, 13488, 0)]);
    let (mut db, _statement, execution, mut peer) = query(options(), columns).await;
    let host = tokio::spawn(async move {
        request(&mut peer, 6, 0x180b).await;
        peer.write_all(&response(
            6,
            0,
            0,
            &[(0x380e, &data(&[0; 3], &[-9, 27, 15]))],
        ))
        .await
        .unwrap();
        read_request(&request(&mut peer, 7, 0x1816).await, -9, 0, 0, Some(1));
        let mut wide = vec![0, 8];
        wide.extend(4_000_000_000i64.to_be_bytes());
        peer.write_all(&response(
            7,
            0,
            0,
            &[(0x3810, &wide), (0x3807, &full_sqlca(0))],
        ))
        .await
        .unwrap();
        read_request(&request(&mut peer, 8, 0x1816).await, 27, 0, 3, Some(2));
        peer.write_all(&response(
            8,
            0,
            0,
            &[
                (0x380f, &lob_data(2, &[0xe3, 0x81])),
                (0x3810, &current_length(3)),
            ],
        ))
        .await
        .unwrap();
        read_request(&request(&mut peer, 9, 0x1816).await, 27, 2, 3, Some(2));
        peer.write_all(&response(
            9,
            0,
            0,
            &[
                (0x3810, &current_length(3)),
                (0x380f, &lob_data(1, &[0x82])),
            ],
        ))
        .await
        .unwrap();
        read_request(&request(&mut peer, 10, 0x1816).await, 27, 3, 1, Some(2));
        peer.write_all(&response(
            10,
            0,
            0,
            &[(0x380f, &[]), (0x3810, &current_length(3))],
        ))
        .await
        .unwrap();
        read_request(&request(&mut peer, 11, 0x1816).await, 15, 1, 2, Some(3));
        peer.write_all(&response(
            11,
            0,
            0,
            &[
                (0x3810, &current_length(3)),
                (0x380f, &lob_data(2, &[0xd8, 0x3d, 0xde, 0])),
            ],
        ))
        .await
        .unwrap();
        for (correlation, handle) in [(12, -9), (13, 27), (14, 15)] {
            free_request(&request(&mut peer, correlation, 0x1819).await, handle);
            peer.write_all(&response(correlation, 0, 0, &[]))
                .await
                .unwrap();
        }
        request(&mut peer, 15, 0x180a).await;
        peer.write_all(&response(15, 0, 0, &[])).await.unwrap();
        closed(&mut peer).await;
    });
    let batch = db
        .start_fetch(execution.current_result().unwrap(), NonZeroU32::MIN)
        .unwrap()
        .run(deadline())
        .await
        .unwrap();
    let counter = execution.token().unwrap();
    let before = db.registry.counters.executions.work_for_test(counter);
    let (mut other, mut foreign_peer) = opened_database(options(), 0x0007_0500).await;
    let foreign = other
        .lob_length(cap(&batch, 0), deadline())
        .await
        .unwrap_err();
    assert_eq!(
        foreign.cause(),
        DatabaseFailureCause::Local(Kind::WrongOwner)
    );
    assert_eq!(foreign.delivery(), Delivery::NotSent);
    assert_eq!(foreign.connection_state(), ConversationState::Ready);
    drop(other);
    closed(&mut foreign_peer).await;
    for (range, expected) in [
        (range(LobUnit::Bytes, 0, 1), Kind::InvalidInput),
        (range(LobUnit::GraphicUnits, 0, 0), Kind::InvalidInput),
        (
            range(LobUnit::GraphicUnits, i32::MAX as u64 + 1, 1),
            Kind::Overflow,
        ),
        (range(LobUnit::GraphicUnits, 0, 32769), Kind::Limit),
    ] {
        let failure = db
            .read_lob_chunk(cap(&batch, 2), range, deadline())
            .await
            .unwrap_err();
        assert_eq!(failure.cause(), DatabaseFailureCause::Local(expected));
        assert_eq!(failure.delivery(), Delivery::NotSent);
        assert_eq!(failure.connection_state(), ConversationState::Ready);
    }
    let length = db.lob_length(cap(&batch, 0), deadline()).await.unwrap();
    assert_eq!(
        length.length(),
        LobLength::new(LobUnit::Bytes, 4_000_000_000).unwrap()
    );
    assert_eq!(length.diagnostics().record_count(), 1);
    let first = db
        .read_lob_chunk(cap(&batch, 1), range(LobUnit::Bytes, 0, 3), deadline())
        .await
        .unwrap();
    assert_eq!(first.bytes(), &[0xe3, 0x81]);
    assert_eq!(first.position().units(), 0);
    assert_eq!(first.length().units(), 2);
    assert_eq!(first.next_position().units(), 2);
    assert_eq!(first.current_length().units(), 3);
    assert!(!first.end());
    let raw_data = first
        .diagnostics()
        .envelope()
        .parameters()
        .find(|cp| cp.code_point() == 0x380f)
        .unwrap()
        .expose();
    assert_eq!(first.bytes().as_ptr(), raw_data[6..].as_ptr());
    let last = db
        .read_lob_chunk(cap(&batch, 1), range(LobUnit::Bytes, 2, 3), deadline())
        .await
        .unwrap();
    assert!(last.end());
    assert_eq!(last.bytes(), &[0x82]);
    let empty = db
        .read_lob_chunk(cap(&batch, 1), range(LobUnit::Bytes, 3, 1), deadline())
        .await
        .unwrap();
    assert!(empty.end());
    assert!(empty.bytes().is_empty());
    assert_eq!(empty.next_position().units(), 3);
    let graphic = db
        .read_lob_chunk(
            cap(&batch, 2),
            range(LobUnit::GraphicUnits, 1, 2),
            deadline(),
        )
        .await
        .unwrap();
    assert!(graphic.end());
    assert_eq!(graphic.bytes(), &[0xd8, 0x3d, 0xde, 0]);
    assert_eq!(graphic.length().bytes(), 4);
    assert_eq!(graphic.current_length().bytes(), 6);
    assert_eq!(graphic.next_position().units(), 3);
    assert!(db.registry.counters.executions.work_for_test(counter) > before);
    let receipt = db
        .close_result(execution.current_result().unwrap(), deadline())
        .await
        .unwrap();
    assert_eq!(receipt.released_locators(), 3);
    let stale = db.lob_length(cap(&batch, 2), deadline()).await.unwrap_err();
    assert_eq!(
        stale.cause(),
        DatabaseFailureCause::Local(Kind::StaleResource)
    );
    assert_eq!(stale.connection_state(), ConversationState::Ready);
    drop(db);
    host.await.unwrap();
    assert_eq!(first.bytes(), &[0xe3, 0x81]);
}

#[tokio::test]
async fn length_only_rejects_unrequested_data() {
    let (mut db, _execution, batch, mut peer) = output_database().await;
    let host = tokio::spawn(async move {
        read_request(&request(&mut peer, 7, 0x1816).await, -91, 0, 0, Some(1));
        peer.write_all(&response(
            7,
            0,
            0,
            &[
                (0x3810, &current_length(1)),
                (0x380f, &lob_data(1, &[7])),
                (0x3807, &full_sqlca(0)),
            ],
        ))
        .await
        .unwrap();
        closed(&mut peer).await;
    });
    let failure = db.lob_length(cap(&batch, 0), deadline()).await.unwrap_err();
    assert_eq!(
        failure.cause(),
        DatabaseFailureCause::Local(Kind::UnexpectedReply)
    );
    assert_eq!(failure.delivery(), Delivery::ReplyReceived);
    assert_eq!(failure.connection_state(), ConversationState::Closed);
    assert_eq!(failure.diagnostics().unwrap().record_count(), 1);
    host.await.unwrap();
}

#[tokio::test]
async fn input_length_and_read_omit_the_column_and_accept_explicit_empty_end() {
    let (mut db, statement, mut peer) = prepared(
        options(),
        0x0007_0500,
        StatementKind::Change,
        descriptor(&[(961, 65535, -123)]),
        false,
    )
    .await;
    let token = db.create_input_lob(&statement, 0, deadline()).unwrap();
    let reference = LobTokenRef::Input(&token);
    let host = tokio::spawn(async move {
        read_request(&request(&mut peer, 5, 0x1816).await, -123, 0, 0, None);
        peer.write_all(&response(5, 0, 0, &[(0x380f, &[]), (0x3810, &[0, 0])]))
            .await
            .unwrap();
        read_request(&request(&mut peer, 6, 0x1816).await, -123, 0, 4, None);
        peer.write_all(&response(6, 0, 0, &[(0x3810, &[0, 0])]))
            .await
            .unwrap();
        closed(&mut peer).await;
    });
    assert_eq!(
        db.lob_length(reference, deadline())
            .await
            .unwrap()
            .length()
            .units(),
        0
    );
    let data = db
        .read_lob_chunk(reference, range(LobUnit::Bytes, 0, 4), deadline())
        .await
        .unwrap();
    assert!(data.bytes().is_empty());
    assert!(data.end());
    drop(db);
    host.await.unwrap();
}

#[tokio::test]
async fn invalid_or_uncertain_lob_replies_never_return_data_and_keep_diagnostics() {
    use DatabaseFailureCause::{Local, SqlRejected};
    let cases = [
        (
            0,
            0,
            0,
            2,
            vec![(0x380f, lob_data(1, &[1]))],
            Local(Kind::UnexpectedReply),
        ),
        (
            0,
            0,
            0,
            2,
            vec![(0x3810, current_length(4).to_vec()), (0x380f, vec![])],
            Local(Kind::UnexpectedReply),
        ),
        (
            0,
            0,
            2,
            2,
            vec![(0x3810, current_length(1).to_vec())],
            Local(Kind::UnexpectedReply),
        ),
        (
            0,
            0,
            0,
            1,
            vec![
                (0x3810, current_length(4).to_vec()),
                (0x380f, lob_data(2, &[1, 2])),
            ],
            Local(Kind::UnexpectedReply),
        ),
        (
            0,
            0,
            1,
            3,
            vec![
                (0x3810, current_length(2).to_vec()),
                (0x380f, lob_data(2, &[1, 2])),
            ],
            Local(Kind::UnexpectedReply),
        ),
        (
            0,
            0,
            0,
            2,
            vec![
                (0x3810, current_length(4).to_vec()),
                (0x380f, lob_data(2, &[1])),
            ],
            Local(Kind::InvalidLength),
        ),
        (
            0,
            0,
            0,
            2,
            vec![(0x3810, vec![0, 3])],
            Local(Kind::UnsupportedCapability),
        ),
        (
            0,
            0,
            0,
            2,
            vec![
                (0x3810, current_length(0).to_vec()),
                (0x3810, current_length(0).to_vec()),
            ],
            Local(Kind::UnexpectedReply),
        ),
        (
            0,
            0,
            0,
            2,
            vec![
                (0x3810, current_length(0).to_vec()),
                (0x380f, vec![]),
                (0x380f, vec![]),
            ],
            Local(Kind::UnexpectedReply),
        ),
        (
            0,
            0,
            0,
            2,
            vec![(0x3810, current_length(0).to_vec()), (0x7ffe, vec![])],
            Local(Kind::UnsupportedCapability),
        ),
        (7, -104, 0, 2, vec![], SqlRejected),
    ];
    for (class, rc, offset, size, parameters, expected) in cases {
        let (mut db, _execution, batch, mut peer) = output_database().await;
        let host = tokio::spawn(async move {
            read_request(
                &request(&mut peer, 7, 0x1816).await,
                -91,
                offset,
                size,
                Some(1),
            );
            let ca = full_sqlca(rc);
            let mut records = vec![(0x3807, ca.as_slice())];
            records.extend(parameters.iter().map(|(id, body)| (*id, body.as_slice())));
            peer.write_all(&response(7, class, rc, &records))
                .await
                .unwrap();
            closed(&mut peer).await;
        });
        let token = cap(&batch, 0);
        let failure = db
            .read_lob_chunk(
                token,
                range(LobUnit::Bytes, offset as u64, size as u64),
                deadline(),
            )
            .await
            .unwrap_err();
        assert_eq!(failure.cause(), expected);
        assert_eq!(failure.delivery(), Delivery::ReplyReceived);
        assert_eq!(failure.connection_state(), ConversationState::Closed);
        assert_eq!(failure.diagnostics().unwrap().record_count(), 1);
        assert_eq!(
            db.lob_length(token, deadline()).await.unwrap_err().cause(),
            Local(Kind::Closed)
        );
        host.await.unwrap();
    }
}

#[tokio::test]
async fn a_lob_read_timeout_or_abandoned_future_closes_the_owned_socket() {
    for expire in [true, false] {
        let (mut db, _execution, batch, mut peer) = output_database().await;
        let (sent, observed) = tokio::sync::oneshot::channel();
        let host = tokio::spawn(async move {
            read_request(&request(&mut peer, 7, 0x1816).await, -91, 0, 2, Some(1));
            sent.send(()).unwrap();
            closed(&mut peer).await;
        });
        let token = cap(&batch, 0);
        if expire {
            let limit = Deadline::after(Duration::from_millis(150)).unwrap();
            let failure = db
                .read_lob_chunk(token, range(LobUnit::Bytes, 0, 2), limit)
                .await
                .unwrap_err();
            assert_eq!(
                failure.cause(),
                DatabaseFailureCause::Transport(ClientErrorKind::Timeout)
            );
            assert_eq!(failure.delivery(), Delivery::PossiblySent);
            observed.await.unwrap();
        } else {
            let pending = db.read_lob_chunk(token, range(LobUnit::Bytes, 0, 2), deadline());
            tokio::pin!(pending);
            tokio::select! {
                sent = observed => sent.unwrap(),
                reply = &mut pending => panic!("unexpected reply: {reply:?}"),
            }
        }
        assert_eq!(
            db.lob_length(token, deadline()).await.unwrap_err().cause(),
            DatabaseFailureCause::Local(Kind::Closed)
        );
        host.await.unwrap();
    }
}

fn write_request(frame: &[u8], handle: i32, offset: i32, count: i32, flag: u8, body: &[u8]) {
    assert_eq!(&frame[20..24], &0x84000000u32.to_be_bytes());
    assert_eq!(&frame[28..32], &[0, 1, 0, 1]);
    assert_eq!(&frame[36..38], &[0, 0]);
    let mut expected = vec![0, 0, 0, 7, 0x38, 0x22, flag];
    for (point, value) in [(0x3818u16, handle), (0x3819, count), (0x381a, offset)] {
        expected.extend(10u32.to_be_bytes());
        expected.extend(point.to_be_bytes());
        expected.extend(value.to_be_bytes());
    }
    expected.extend([0, 0, 0, 7, 0x38, 0x1b, 0xf0]);
    expected.extend(u32::try_from(12 + body.len()).unwrap().to_be_bytes());
    expected.extend([0x38, 0x1d, 0xff, 0xff]);
    expected.extend(i32::try_from(body.len()).unwrap().to_be_bytes());
    expected.extend(body);
    assert_eq!(&frame[40..], expected);
}

async fn input_database(columns: &[(u16, u16, i32)]) -> (Database, StatementToken, TcpStream) {
    prepared(
        options(),
        0x0007_0500,
        StatementKind::Change,
        descriptor(columns),
        false,
    )
    .await
}

#[tokio::test]
async fn input_lob_writes_confirm_explicit_length_in_the_same_wire_unit() {
    let (mut db, statement, mut peer) =
        input_database(&[(961, 65535, -123), (965, 37, 17), (969, 13488, -21)]).await;
    let blob = db.create_input_lob(&statement, 0, deadline()).unwrap();
    let clob = db.create_input_lob(&statement, 1, deadline()).unwrap();
    let graphic = db.create_input_lob(&statement, 2, deadline()).unwrap();
    let host = tokio::spawn(async move {
        let mut correlation = 5;
        for (handle, offset, count, flag, bytes, total) in [
            (-123, 0, 3, 0xf1, &[0xff, 0, 0xff][..], 3),
            (-123, 1, 1, 0xf1, &[0x9a][..], 3),
            (-123, 2, 0, 0xf0, &[][..], 2),
            (-123, 2, 1, 0xf1, &[0x99][..], 3),
            (17, 0, 3, 0xf1, &[0xc1, 0xc2, 0xc3][..], 3),
            (-21, 1, 2, 0xf1, &[0xd8, 0x3d, 0xde, 0][..], 3),
        ] {
            write_request(
                &request(&mut peer, correlation, 0x1817).await,
                handle,
                offset,
                count,
                flag,
                bytes,
            );
            peer.write_all(&response(correlation, 0, 0, &[(0x3807, &full_sqlca(0))]))
                .await
                .unwrap();
            correlation += 1;
            read_request(
                &request(&mut peer, correlation, 0x1816).await,
                handle,
                0,
                0,
                None,
            );
            peer.write_all(&response(
                correlation,
                0,
                0,
                &[(0x3810, &current_length(total)), (0x3807, &full_sqlca(0))],
            ))
            .await
            .unwrap();
            correlation += 1;
        }
        closed(&mut peer).await;
    });
    let mut append_position = 0;
    for (token, unit, position, bytes, total) in [
        (&blob, LobUnit::Bytes, 0, &[0xff, 0, 0xff][..], 3),
        (&blob, LobUnit::Bytes, 1, &[0x9a][..], 3),
        (&blob, LobUnit::Bytes, 2, &[][..], 2),
        (&blob, LobUnit::Bytes, 2, &[0x99][..], 3),
        (&clob, LobUnit::Bytes, 0, &[0xc1, 0xc2, 0xc3][..], 3),
        (
            &graphic,
            LobUnit::GraphicUnits,
            1,
            &[0xd8, 0x3d, 0xde, 0][..],
            3,
        ),
    ] {
        let result = if bytes.is_empty() {
            let result = db
                .truncate_lob(token, LobLength::new(unit, position).unwrap(), deadline())
                .await
                .unwrap();
            append_position = result.length().units();
            result
        } else {
            let position = if std::ptr::eq(token, &blob) && position == 2 {
                append_position
            } else {
                position
            };
            db.write_lob_chunk(
                token,
                LobOffset::new(unit, position).unwrap(),
                bytes,
                deadline(),
            )
            .await
            .unwrap()
        };
        assert_eq!(result.length(), LobLength::new(unit, total).unwrap());
        assert_eq!(result.write_diagnostics().record_count(), 1);
        assert_eq!(result.length_diagnostics().record_count(), 1);
    }
    drop(db);
    host.await.unwrap();
}

#[tokio::test]
async fn invalid_lob_write_disposition_is_known_before_the_wire() {
    let (mut db, statement, mut peer) = input_database(&[
        (961, 65535, -123),
        (965, 1208, 1),
        (965, 939, 2),
        (969, 13488, 3),
        (969, 300, 4),
    ])
    .await;
    let tokens: Vec<_> = (0..5)
        .map(|index| db.create_input_lob(&statement, index, deadline()).unwrap())
        .collect();
    let huge = vec![0; 65537];
    for (index, unit, offset, body, expected) in [
        (0, LobUnit::Bytes, 0, &[][..], Kind::InvalidInput),
        (0, LobUnit::Bytes, 0, &huge[..], Kind::Limit),
        (
            0,
            LobUnit::Bytes,
            i32::MAX as u64 + 1,
            &[1][..],
            Kind::Overflow,
        ),
        (0, LobUnit::GraphicUnits, 0, &[1, 1][..], Kind::InvalidInput),
        (
            1,
            LobUnit::Bytes,
            0,
            b"hello" as &[u8],
            Kind::UnsupportedCapability,
        ),
        (
            2,
            LobUnit::Bytes,
            0,
            &[0xc1][..],
            Kind::UnsupportedCapability,
        ),
        (
            3,
            LobUnit::GraphicUnits,
            0,
            &[0xd8, 0x3d][..],
            Kind::InvalidValue,
        ),
        (3, LobUnit::GraphicUnits, 0, &[0][..], Kind::InvalidValue),
        (
            4,
            LobUnit::GraphicUnits,
            0,
            &[0, 0][..],
            Kind::UnsupportedCapability,
        ),
    ] {
        let result = db
            .write_lob_chunk(
                &tokens[index],
                LobOffset::new(unit, offset).unwrap(),
                body,
                deadline(),
            )
            .await
            .unwrap_err();
        assert_eq!(
            result.failure().cause(),
            DatabaseFailureCause::Local(expected)
        );
        assert_eq!(result.failure().delivery(), Delivery::NotSent);
        assert_eq!(
            result.failure().connection_state(),
            ConversationState::Ready
        );
        assert!(result.write_diagnostics().is_none());
    }
    let (mut foreign, mut foreign_peer) = opened_database(options(), 0x0007_0500).await;
    let result = foreign
        .write_lob_chunk(
            &tokens[0],
            LobOffset::new(LobUnit::Bytes, 0).unwrap(),
            &[1],
            deadline(),
        )
        .await
        .unwrap_err();
    assert_eq!(
        result.failure().cause(),
        DatabaseFailureCause::Local(Kind::WrongOwner)
    );
    assert_eq!(result.failure().delivery(), Delivery::NotSent);
    drop(foreign);
    closed(&mut foreign_peer).await;
    drop(db);
    closed(&mut peer).await;
}

#[tokio::test]
async fn failed_write_confirmation_keeps_acknowledgment_and_closes_without_replay() {
    for (truncate, reported, expected) in [
        (false, 1, DatabaseFailureCause::Local(Kind::UnexpectedReply)),
        (true, 3, DatabaseFailureCause::Local(Kind::UnexpectedReply)),
        (false, -1, DatabaseFailureCause::SqlRejected),
    ] {
        let (mut db, statement, mut peer) = input_database(&[(961, 65535, -123)]).await;
        let blob = db.create_input_lob(&statement, 0, deadline()).unwrap();
        let host = tokio::spawn(async move {
            let frame = request(&mut peer, 5, 0x1817).await;
            if truncate {
                write_request(&frame, -123, 2, 0, 0xf0, &[]);
            } else {
                write_request(&frame, -123, 1, 1, 0xf1, &[0x99]);
            }
            peer.write_all(&response(5, 0, 0, &[(0x3807, &full_sqlca(0))]))
                .await
                .unwrap();
            read_request(&request(&mut peer, 6, 0x1816).await, -123, 0, 0, None);
            let reply = if reported < 0 {
                response(6, 7, -401, &[(0x3807, &full_sqlca(-401))])
            } else {
                response(
                    6,
                    0,
                    0,
                    &[
                        (0x3810, &current_length(reported)),
                        (0x3807, &full_sqlca(0)),
                    ],
                )
            };
            peer.write_all(&reply).await.unwrap();
            closed(&mut peer).await;
        });
        let failure = if truncate {
            db.truncate_lob(
                &blob,
                LobLength::new(LobUnit::Bytes, 2).unwrap(),
                deadline(),
            )
            .await
            .unwrap_err()
        } else {
            db.write_lob_chunk(
                &blob,
                LobOffset::new(LobUnit::Bytes, 1).unwrap(),
                &[0x99],
                deadline(),
            )
            .await
            .unwrap_err()
        };
        let failure_end = failure.failure();
        assert_eq!(failure_end.cause(), expected);
        assert_eq!(failure_end.stage(), DatabaseStage::LobWriteLength);
        assert_eq!(failure_end.delivery(), Delivery::ReplyReceived);
        assert_eq!(failure_end.completion(), BusinessCompletion::Completed);
        assert_eq!(failure_end.completed_exchanges(), 1);
        assert_eq!(failure_end.connection_state(), ConversationState::Closed);
        assert_eq!(failure_end.diagnostics().unwrap().record_count(), 1);
        assert_eq!(failure.write_diagnostics().unwrap().record_count(), 1);
        host.await.unwrap();
    }
}

#[tokio::test]
async fn write_ack_with_empty_extended_result_confirms_length() {
    let (mut db, statement, mut peer) = input_database(&[(961, 65535, -123)]).await;
    let blob = db.create_input_lob(&statement, 0, deadline()).unwrap();
    let host = tokio::spawn(async move {
        write_request(
            &request(&mut peer, 5, 0x1817).await,
            -123,
            0,
            1,
            0xf1,
            &[0x99],
        );
        peer.write_all(&response(5, 0, 0, &[(0x380e, &[])]))
            .await
            .unwrap();
        read_request(&request(&mut peer, 6, 0x1816).await, -123, 0, 0, None);
        peer.write_all(&response(6, 0, 0, &[(0x3810, &current_length(1))]))
            .await
            .unwrap();
        closed(&mut peer).await;
    });
    let written = db
        .write_lob_chunk(
            &blob,
            LobOffset::new(LobUnit::Bytes, 0).unwrap(),
            &[0x99],
            deadline(),
        )
        .await
        .unwrap();
    assert_eq!(written.length().units(), 1);
    drop(db);
    host.await.unwrap();
}

#[tokio::test]
async fn failed_write_ack_does_not_issue_a_length_request() {
    use DatabaseFailureCause::{Local, SqlRejected};
    type Parameters = &'static [(u16, &'static [u8])];
    let cases: [(u16, i32, Parameters, DatabaseFailureCause); 4] = [
        (7, -401, &[], SqlRejected),
        (
            0,
            0,
            &[(0x38ff, &[1, 2])],
            Local(Kind::UnsupportedCapability),
        ),
        (0, 0, &[(0x380e, &[1])], Local(Kind::UnsupportedCapability)),
        (
            0,
            0,
            &[(0x380e, &[]), (0x380e, &[])],
            Local(Kind::UnexpectedReply),
        ),
    ];
    for (class, code, parameters, expected) in cases {
        let (mut db, statement, mut peer) = input_database(&[(961, 65535, -123)]).await;
        let blob = db.create_input_lob(&statement, 0, deadline()).unwrap();
        let host = tokio::spawn(async move {
            write_request(
                &request(&mut peer, 5, 0x1817).await,
                -123,
                0,
                1,
                0xf1,
                &[0x99],
            );
            let diagnostic = full_sqlca(code);
            let mut parameters = parameters.to_vec();
            parameters.push((0x3807, &diagnostic));
            let reply = response(5, class, code, &parameters);
            peer.write_all(&reply).await.unwrap();
            closed(&mut peer).await;
        });
        let result = db
            .write_lob_chunk(
                &blob,
                LobOffset::new(LobUnit::Bytes, 0).unwrap(),
                &[0x99],
                deadline(),
            )
            .await
            .unwrap_err();
        let failure = result.failure();
        assert_eq!(failure.cause(), expected);
        assert_eq!(failure.stage(), DatabaseStage::LobWrite);
        assert_eq!(failure.delivery(), Delivery::ReplyReceived);
        assert_eq!(
            failure.completion(),
            if code == 0 {
                BusinessCompletion::Unknown
            } else {
                BusinessCompletion::Rejected
            }
        );
        assert_eq!(failure.completed_exchanges(), 0);
        assert_eq!(failure.connection_state(), ConversationState::Closed);
        assert_eq!(failure.diagnostics().unwrap().record_count(), 1);
        assert!(result.write_diagnostics().is_none());
        host.await.unwrap();
    }
}

#[tokio::test]
async fn write_deadline_or_drop_after_ack_closes_the_socket() {
    for abandon in [false, true] {
        let (mut db, statement, mut peer) = input_database(&[(961, 65535, -123)]).await;
        let blob = db.create_input_lob(&statement, 0, deadline()).unwrap();
        let (observed, seen) = tokio::sync::oneshot::channel();
        let host = tokio::spawn(async move {
            write_request(
                &request(&mut peer, 5, 0x1817).await,
                -123,
                0,
                1,
                0xf1,
                &[0x99],
            );
            peer.write_all(&response(5, 0, 0, &[(0x3807, &full_sqlca(0))]))
                .await
                .unwrap();
            read_request(&request(&mut peer, 6, 0x1816).await, -123, 0, 0, None);
            let _ = observed.send(());
            closed(&mut peer).await;
        });
        let limit = if abandon {
            Duration::from_secs(5)
        } else {
            Duration::from_millis(500)
        };
        let mut write = Box::pin(db.write_lob_chunk(
            &blob,
            LobOffset::new(LobUnit::Bytes, 0).unwrap(),
            &[0x99],
            Deadline::after(limit).unwrap(),
        ));
        if abandon {
            tokio::select! {
                result = &mut write => panic!("write completed unexpectedly: {result:?}"),
                observed = seen => observed.unwrap(),
            }
            drop(write);
        } else {
            let (result, observed) = tokio::join!(write, seen);
            observed.unwrap();
            let result = result.unwrap_err();
            assert_eq!(
                result.failure().cause(),
                DatabaseFailureCause::Transport(ClientErrorKind::Timeout)
            );
            assert_eq!(result.failure().stage(), DatabaseStage::LobWriteLength);
            assert_eq!(result.failure().completion(), BusinessCompletion::Completed);
            assert_eq!(result.write_diagnostics().unwrap().record_count(), 1);
        }
        assert!(!db.framed.is_open());
        host.await.unwrap();
    }
}

pub(super) fn free_request(frame: &[u8], handle: i32) {
    assert_eq!(&frame[20..24], &0x80000000u32.to_be_bytes());
    assert_eq!(&frame[28..32], &[0, 1, 0, 1]);
    assert_eq!(&frame[36..38], &[0, 0]);
    assert_eq!(&frame[40..46], &[0, 0, 0, 10, 0x38, 0x18]);
    assert_eq!(&frame[46..], &handle.to_be_bytes());
}

#[tokio::test]
async fn explicit_free_releases_only_the_selected_input_and_seals_the_old_marker() {
    let (mut db, statement, mut peer) =
        input_database(&[(961, 65535, -123), (961, 65535, 17), (961, 65535, -123)]).await;
    let first = db.create_input_lob(&statement, 0, deadline()).unwrap();
    let second = db.create_input_lob(&statement, 1, deadline()).unwrap();
    let host = tokio::spawn(async move {
        free_request(&request(&mut peer, 5, 0x1819).await, -123);
        peer.write_all(&response(5, 0, 0, &[(0x3807, &full_sqlca(0))]))
            .await
            .unwrap();
        read_request(&request(&mut peer, 6, 0x1816).await, 17, 0, 0, None);
        peer.write_all(&response(6, 0, 0, &[(0x3810, &current_length(7))]))
            .await
            .unwrap();
        free_request(&request(&mut peer, 7, 0x1819).await, 17);
        peer.write_all(&response(7, 0, 0, &[])).await.unwrap();
        request(&mut peer, 8, 0x1d02).await;
        peer.write_all(&response(8, 0, 0, &[])).await.unwrap();
        request(&mut peer, 9, 0x1f01).await;
        peer.write_all(&response(9, 0, 0, &[])).await.unwrap();
        closed(&mut peer).await;
    });
    let first_ref = LobTokenRef::Input(&first);
    let (mut foreign, mut foreign_peer) = opened_database(options(), 0x0007_0500).await;
    let failure = foreign.free_lob(first_ref, deadline()).await.unwrap_err();
    assert_eq!(
        failure.failure().cause(),
        DatabaseFailureCause::Local(Kind::WrongOwner)
    );
    assert_eq!(failure.failure().delivery(), Delivery::NotSent);
    drop(foreign);
    closed(&mut foreign_peer).await;

    let receipt = db.free_lob(first_ref, deadline()).await.unwrap();
    assert_eq!(receipt.released(), (0, 0, 0));
    assert_eq!(receipt.released_locators(), 1);
    assert_eq!(receipt.acknowledged_exchanges(), 1);
    let step = receipt.step(0).unwrap();
    assert_eq!(step.kind, CleanupKind::Locator);
    assert_eq!(step.state, CleanupStepState::Acknowledged);
    assert_eq!(step.diagnostics.unwrap().record_count(), 1);

    let stale = db.free_lob(first_ref, deadline()).await.unwrap_err();
    assert_eq!(
        stale.failure().cause(),
        DatabaseFailureCause::Local(Kind::StaleResource)
    );
    assert_eq!(stale.failure().delivery(), Delivery::NotSent);
    for marker in [0, 2] {
        let stale = db
            .create_input_lob(&statement, marker, deadline())
            .unwrap_err();
        assert_eq!(
            stale.cause(),
            DatabaseFailureCause::Local(Kind::StaleResource)
        );
        assert_eq!(stale.delivery(), Delivery::NotSent);
    }
    assert_eq!(
        db.lob_length(LobTokenRef::Input(&second), deadline())
            .await
            .unwrap()
            .length()
            .units(),
        7
    );

    drop(second);
    let all = db.close_all(deadline()).await.unwrap();
    assert_eq!(all.released_locators(), 1);
    assert_eq!(all.released(), (0, 0, 1));
    assert_eq!(
        (0..all.step_count())
            .map(|index| all.step(index).unwrap().kind)
            .collect::<Vec<_>>(),
        [
            CleanupKind::Locator,
            CleanupKind::ParameterBlock,
            CleanupKind::StoredResults
        ]
    );
    assert_eq!(db.close_all(deadline()).await.unwrap().step_count(), 0);
    drop(db);
    host.await.unwrap();
}

#[tokio::test]
async fn a_lost_locator_reply_requires_the_exact_parent_evidence() {
    for (cursor_closed, returned_code, admitted) in [
        (true, -816, true),
        (false, -816, false),
        (true, -401, false),
    ] {
        let (mut db, execution, batch, mut peer) = output_database().await;
        let result = execution.current_result().unwrap();
        let token = cap(&batch, 0);
        let host = tokio::spawn(async move {
            let correlation = if cursor_closed {
                request(&mut peer, 7, 0x180b).await;
                peer.write_all(&response(7, 2, 700, &[])).await.unwrap();
                8
            } else {
                7
            };
            free_request(&request(&mut peer, correlation, 0x1819).await, -91);
            let class = if returned_code == -816 { 2 } else { 7 };
            peer.write_all(&response(correlation, class, returned_code, &[]))
                .await
                .unwrap();
            closed(&mut peer).await;
        });
        if cursor_closed {
            let terminal = db
                .start_fetch(result, NonZeroU32::MIN)
                .unwrap()
                .run(deadline())
                .await
                .unwrap();
            assert_eq!(terminal.state(), FetchState::CursorClosed);
            let stale = db.lob_length(token, deadline()).await.unwrap_err();
            assert_eq!(
                stale.cause(),
                DatabaseFailureCause::Local(Kind::StaleResource)
            );
            assert_eq!(stale.connection_state(), ConversationState::Ready);
        }
        let cleanup = if cursor_closed {
            db.close_result(result, deadline()).await
        } else {
            db.free_lob(token, deadline()).await
        };
        if admitted {
            let cleanup = cleanup.unwrap();
            assert_eq!(cleanup.acknowledged_exchanges(), 0);
            assert_eq!(cleanup.released_locators(), 1);
            assert_eq!(cleanup.released(), (1, 1, 0));
            let locator = cleanup.step(0).unwrap();
            assert_eq!(locator.kind, CleanupKind::Locator);
            assert_eq!(locator.state, CleanupStepState::KnownGone);
            assert_eq!(locator.diagnostics.unwrap().return_code(), -816);
            let cursor = cleanup.step(1).unwrap();
            assert_eq!(cursor.kind, CleanupKind::Cursor);
            assert_eq!(cursor.state, CleanupStepState::KnownGone);
            assert!(cursor.diagnostics.is_none());
        } else {
            let failure = cleanup.unwrap_err();
            assert_eq!(
                failure.failure().cause(),
                if returned_code == -816 {
                    DatabaseFailureCause::UnclassifiedSql
                } else {
                    DatabaseFailureCause::SqlRejected
                }
            );
            assert_eq!(failure.failure().stage(), DatabaseStage::LobFree);
            assert_eq!(
                failure.failure().connection_state(),
                ConversationState::Closed
            );
            assert_eq!(
                failure.failure().diagnostics().unwrap().return_code(),
                returned_code
            );
            let partial = failure.partial().unwrap();
            assert_eq!(partial.step(0).unwrap().state, CleanupStepState::Pending);
            assert_eq!(partial.released_locators(), 0);
            assert_eq!(db.registry.resources.retained_locators_for_test(), Some(1));
        }
        drop(db);
        host.await.unwrap();
    }
}

#[tokio::test]
async fn statement_locator_cleanup_retains_prior_acknowledgment_when_a_later_free_is_uncertain() {
    let (mut db, statement, mut peer) = input_database(&[(961, 65535, -123), (965, 37, 17)]).await;
    let first = db.create_input_lob(&statement, 0, deadline()).unwrap();
    let second = db.create_input_lob(&statement, 1, deadline()).unwrap();
    let host = tokio::spawn(async move {
        free_request(&request(&mut peer, 5, 0x1819).await, -123);
        peer.write_all(&response(5, 0, 0, &[(0x3807, &full_sqlca(0))]))
            .await
            .unwrap();
        free_request(&request(&mut peer, 6, 0x1819).await, 17);
        peer.write_all(&response(
            6,
            0,
            0,
            &[(0x38ff, &[1, 2]), (0x3807, &full_sqlca(0))],
        ))
        .await
        .unwrap();
        closed(&mut peer).await;
    });
    let failure = db
        .close_statement(&statement, deadline())
        .await
        .unwrap_err();
    assert_eq!(failure.failure().stage(), DatabaseStage::LobFree);
    assert_eq!(failure.failure().completed_exchanges(), 1);
    assert_eq!(
        failure.failure().connection_state(),
        ConversationState::Closed
    );
    assert_eq!(failure.failure().cleanup().remote(), RemoteCleanup::Unknown);
    assert_eq!(failure.failure().diagnostics().unwrap().record_count(), 1);
    let partial = failure.partial().unwrap();
    assert_eq!(partial.step_count(), 4);
    assert_eq!(partial.released(), (0, 0, 0));
    assert_eq!(partial.released_locators(), 0);
    assert_eq!(partial.acknowledged_exchanges(), 1);
    let accepted = partial.step(0).unwrap();
    assert_eq!(accepted.kind, CleanupKind::Locator);
    assert_eq!(accepted.state, CleanupStepState::Acknowledged);
    assert_eq!(accepted.diagnostics.unwrap().record_count(), 1);
    for index in 1..partial.step_count() {
        assert_eq!(
            partial.step(index).unwrap().state,
            CleanupStepState::Pending
        );
    }
    assert_eq!(db.registry.resources.retained_locators_for_test(), Some(2));
    for token in [&first, &second] {
        let after = db
            .free_lob(LobTokenRef::Input(token), deadline())
            .await
            .unwrap_err();
        assert_eq!(
            after.failure().connection_state(),
            ConversationState::Closed
        );
        assert_eq!(after.failure().delivery(), Delivery::NotSent);
    }
    host.await.unwrap();
}

#[tokio::test]
async fn unsupported_locator_free_is_refused_before_network_mutation() {
    let (mut db, statement, mut peer) = prepared(
        options(),
        0x0005_0300,
        StatementKind::Change,
        descriptor(&[(961, 65535, -123)]),
        false,
    )
    .await;
    let token = db.create_input_lob(&statement, 0, deadline()).unwrap();
    let host = tokio::spawn(async move {
        read_request(&request(&mut peer, 5, 0x1816).await, -123, 0, 0, None);
        peer.write_all(&response(5, 0, 0, &[(0x3810, &current_length(0))]))
            .await
            .unwrap();
        closed(&mut peer).await;
    });
    let handle = LobTokenRef::Input(&token);
    for single in [true, false] {
        let failure = if single {
            db.free_lob(handle, deadline()).await.unwrap_err()
        } else {
            db.close_statement(&statement, deadline())
                .await
                .unwrap_err()
        };
        assert_eq!(
            failure.failure().cause(),
            DatabaseFailureCause::Local(Kind::UnsupportedCapability)
        );
        assert_eq!(
            failure.failure().connection_state(),
            ConversationState::Ready
        );
        assert_eq!(failure.failure().delivery(), Delivery::NotSent);
        assert!(failure.partial().is_none());
    }
    assert_eq!(
        db.lob_length(handle, deadline())
            .await
            .unwrap()
            .length()
            .units(),
        0
    );
    drop(db);
    host.await.unwrap();
}

#[tokio::test]
async fn output_cleanup_preserves_the_input_locator_until_its_statement_closes() {
    let (mut db, statement, mut peer) = prepared(
        options(),
        0x0007_0500,
        StatementKind::Query,
        descriptor(&[(961, 65535, -123)]),
        true,
    )
    .await;
    let input = db.create_input_lob(&statement, 0, deadline()).unwrap();
    let input_ref = LobTokenRef::Input(&input);
    let host = tokio::spawn(async move {
        request(&mut peer, 5, 0x1e00).await;
        peer.write_all(&response(5, 0, 0, &[])).await.unwrap();
        request(&mut peer, 6, 0x1804).await;
        let columns = descriptor(&[(961, 65535, 0)]);
        peer.write_all(&response(
            6,
            0,
            0,
            &[(0x3807, &full_sqlca(0)), (0x380c, &columns)],
        ))
        .await
        .unwrap();
        request(&mut peer, 7, 0x180b).await;
        peer.write_all(&response(7, 0, 0, &[(0x380e, &data(&[0], &[-91]))]))
            .await
            .unwrap();
        free_request(&request(&mut peer, 8, 0x1819).await, -91);
        peer.write_all(&response(8, 0, 0, &[])).await.unwrap();
        request(&mut peer, 9, 0x180a).await;
        peer.write_all(&response(9, 0, 0, &[])).await.unwrap();
        read_request(&request(&mut peer, 10, 0x1816).await, -123, 0, 0, None);
        peer.write_all(&response(10, 0, 0, &[(0x3810, &current_length(12))]))
            .await
            .unwrap();
        free_request(&request(&mut peer, 11, 0x1819).await, -123);
        peer.write_all(&response(11, 0, 0, &[])).await.unwrap();
        for (correlation, function) in [(12, 0x1e01), (13, 0x1d02), (14, 0x1f01)] {
            request(&mut peer, correlation, function).await;
            peer.write_all(&response(correlation, 0, 0, &[]))
                .await
                .unwrap();
        }
        closed(&mut peer).await;
    });

    let execution = db
        .start_execute_with_lobs(&statement, &[StatementBinding::InputLob(&input)])
        .unwrap()
        .run(deadline())
        .await
        .unwrap();
    let result = execution.current_result().unwrap();
    let batch = db
        .start_fetch(result, NonZeroU32::MIN)
        .unwrap()
        .run(deadline())
        .await
        .unwrap();
    let output = cap(&batch, 0);
    let report = db.close_result(result, deadline()).await.unwrap();
    assert_eq!(report.released_locators(), 1);
    assert_eq!(report.released(), (1, 1, 0));
    let stale = db.free_lob(output, deadline()).await.unwrap_err();
    assert_eq!(
        stale.failure().cause(),
        DatabaseFailureCause::Local(Kind::StaleResource)
    );
    assert_eq!(stale.failure().delivery(), Delivery::NotSent);
    assert_eq!(
        db.lob_length(input_ref, deadline())
            .await
            .unwrap()
            .length()
            .units(),
        12
    );
    let report = db.close_statement(&statement, deadline()).await.unwrap();
    assert_eq!(report.released_locators(), 1);
    assert_eq!(report.released(), (0, 0, 1));
    let stale = db.lob_length(input_ref, deadline()).await.unwrap_err();
    assert_eq!(
        stale.cause(),
        DatabaseFailureCause::Local(Kind::StaleResource)
    );
    assert_eq!(stale.delivery(), Delivery::NotSent);
    drop(db);
    host.await.unwrap();
}

#[tokio::test]
async fn text_reader_decodes_split_sequences_with_actual_lob_units() {
    type Fragment = (&'static [u8], &'static str);
    type Case = (u16, u16, LobUnit, &'static [Fragment]);
    let cases: &[Case] = &[
        (
            965,
            1208,
            LobUnit::Bytes,
            &[(&[0xe3], ""), (&[0x81], ""), (&[0x82], "あ")],
        ),
        (
            969,
            13488,
            LobUnit::GraphicUnits,
            &[(&[0xd8, 0x3d], ""), (&[0xde, 0], "😀")],
        ),
        (
            965,
            930,
            LobUnit::Bytes,
            &[
                (&[0xc1], "A"),
                (&[0x0e], ""),
                (&[0x45], ""),
                (&[0x41], "一"),
                (&[0x0f], ""),
            ],
        ),
        (969, 300, LobUnit::GraphicUnits, &[(&[0x45, 0x41], "一")]),
        (965, 37, LobUnit::Bytes, &[(&[0xc1], "A"), (&[0xc2], "B")]),
    ];
    for &(sql_type, ccsid, unit, fragments) in cases {
        let (mut db, statement, mut peer) = input_database(&[(sql_type, ccsid, -123)]).await;
        let token = db.create_input_lob(&statement, 0, deadline()).unwrap();
        let mut reader = db
            .text_reader(LobTokenRef::Input(&token), deadline())
            .unwrap();
        let total = i32::try_from(fragments.len()).unwrap();
        let host = tokio::spawn(async move {
            for (at, (bytes, _)) in (0..total).zip(fragments) {
                let correlation = 5 + at as u32;
                read_request(
                    &request(&mut peer, correlation, 0x1816).await,
                    -123,
                    at,
                    2,
                    None,
                );
                peer.write_all(&response(
                    correlation,
                    0,
                    0,
                    &[
                        (0x3810, &current_length(total)),
                        (0x380f, &lob_data(1, bytes)),
                        (0x3807, &full_sqlca(0)),
                    ],
                ))
                .await
                .unwrap();
            }
            closed(&mut peer).await;
        });
        let count = LobLength::new(unit, 2).unwrap();
        let other_unit = match unit {
            LobUnit::Bytes => LobUnit::GraphicUnits,
            LobUnit::GraphicUnits => LobUnit::Bytes,
        };
        let error = reader
            .read_next(&mut db, LobLength::new(other_unit, 2).unwrap(), deadline())
            .await
            .unwrap_err();
        assert_eq!(
            error.cause(),
            DatabaseFailureCause::Local(Kind::InvalidInput)
        );
        assert_eq!(error.delivery(), Delivery::NotSent);
        for (index, (_, expected)) in fragments.iter().enumerate() {
            let chunk = reader
                .read_next(&mut db, count, deadline())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(chunk.text(), *expected);
            assert_eq!(chunk.source_length(), LobLength::new(unit, 1).unwrap());
            assert_eq!(chunk.current_length().units(), total as u64);
            assert_eq!(chunk.next_position().units(), (index + 1) as u64);
            assert_eq!(reader.next_position(), chunk.next_position());
            assert_eq!(chunk.end(), index + 1 == fragments.len());
            assert_eq!(chunk.diagnostics().record_count(), 1);
            assert_eq!(format!("{chunk:?}"), "LobTextChunk { redacted }");
        }
        assert!(
            reader
                .read_next(&mut db, count, deadline())
                .await
                .unwrap()
                .is_none()
        );
        drop(db);
        host.await.unwrap();
    }
}

#[tokio::test]
async fn incomplete_text_end_keeps_raw_reply_diagnostics_and_retires_the_reader() {
    for (ccsid, fragment) in [(1208, &[b'A', 0xe3][..]), (930, &[0x0e, 0x45, 0x41][..])] {
        let (mut db, statement, mut peer) = input_database(&[(965, ccsid, -123)]).await;
        let token = db.create_input_lob(&statement, 0, deadline()).unwrap();
        let token = LobTokenRef::Input(&token);
        let mut reader = db.text_reader(token, deadline()).unwrap();
        let units = fragment.len() as i32;
        let host = tokio::spawn(async move {
            read_request(&request(&mut peer, 5, 0x1816).await, -123, 0, units, None);
            peer.write_all(&response(
                5,
                0,
                0,
                &[
                    (0x3810, &current_length(units)),
                    (0x380f, &lob_data(units, fragment)),
                    (0x3807, &full_sqlca(0)),
                ],
            ))
            .await
            .unwrap();
            read_request(&request(&mut peer, 6, 0x1816).await, -123, 0, 0, None);
            peer.write_all(&response(6, 0, 0, &[(0x3810, &current_length(units))]))
                .await
                .unwrap();
            closed(&mut peer).await;
        });
        let count = LobLength::new(LobUnit::Bytes, units as u64).unwrap();
        let error = reader
            .read_next(&mut db, count, deadline())
            .await
            .unwrap_err();
        assert_eq!(
            error.cause(),
            DatabaseFailureCause::Local(Kind::InvalidValue)
        );
        assert_eq!(error.stage(), DatabaseStage::LobTextDecode);
        assert_eq!(error.connection_state(), ConversationState::Ready);
        assert_eq!(error.delivery(), Delivery::ReplyReceived);
        assert_eq!(error.completed_exchanges(), 1);
        assert_eq!(error.diagnostics().unwrap().record_count(), 1);
        assert_eq!(reader.next_position().units(), 0);
        let retired = reader
            .read_next(&mut db, count, deadline())
            .await
            .unwrap_err();
        assert_eq!(
            retired.cause(),
            DatabaseFailureCause::Local(Kind::StaleResource)
        );
        assert_eq!(retired.delivery(), Delivery::NotSent);
        assert_eq!(
            db.lob_length(token, deadline()).await.unwrap().length(),
            count
        );
        drop(db);
        host.await.unwrap();
    }
}

#[tokio::test]
async fn text_uses_the_result_owner_and_cannot_read_after_parent_cleanup() {
    let columns = descriptor(&[(965, 1208, 0)]);
    let (mut db, _statement, execution, mut peer) = query(options(), columns).await;
    let result = execution.current_result().unwrap();
    let host = tokio::spawn(async move {
        request(&mut peer, 6, 0x180b).await;
        peer.write_all(&response(6, 0, 0, &[(0x380e, &data(&[0], &[-91]))]))
            .await
            .unwrap();
        read_request(&request(&mut peer, 7, 0x1816).await, -91, 0, 1, Some(1));
        peer.write_all(&response(
            7,
            0,
            0,
            &[
                (0x3810, &current_length(3)),
                (0x380f, &lob_data(1, &[0xe3])),
            ],
        ))
        .await
        .unwrap();
        free_request(&request(&mut peer, 8, 0x1819).await, -91);
        peer.write_all(&response(8, 0, 0, &[])).await.unwrap();
        request(&mut peer, 9, 0x180a).await;
        peer.write_all(&response(9, 0, 0, &[])).await.unwrap();
        closed(&mut peer).await;
    });
    let batch = db
        .start_fetch(result, NonZeroU32::MIN)
        .unwrap()
        .run(deadline())
        .await
        .unwrap();
    let token = cap(&batch, 0);
    let mut reader = db.text_reader(token, deadline()).unwrap();
    let (mut foreign, mut foreign_peer) = opened_database(options(), 0x0007_0500).await;
    let count = LobLength::new(LobUnit::Bytes, 1).unwrap();
    let error = reader
        .read_next(&mut foreign, count, deadline())
        .await
        .unwrap_err();
    assert_eq!(error.cause(), DatabaseFailureCause::Local(Kind::WrongOwner));
    assert_eq!(error.delivery(), Delivery::NotSent);
    drop(foreign);
    closed(&mut foreign_peer).await;

    let execution_token = execution.token().unwrap();
    let before = db
        .registry
        .counters
        .executions
        .work_for_test(execution_token);
    let chunk = reader
        .read_next(&mut db, count, deadline())
        .await
        .unwrap()
        .unwrap();
    assert!(chunk.text().is_empty());
    assert!(!chunk.end());
    assert!(
        db.registry
            .counters
            .executions
            .work_for_test(execution_token)
            > before
    );
    db.close_result(result, deadline()).await.unwrap();
    let error = reader
        .read_next(&mut db, count, deadline())
        .await
        .unwrap_err();
    assert_eq!(
        error.cause(),
        DatabaseFailureCause::Local(Kind::StaleResource)
    );
    assert_eq!(error.delivery(), Delivery::NotSent);
    assert_eq!(reader.next_position().units(), 1);
    drop(db);
    host.await.unwrap();
}

#[tokio::test]
async fn text_output_uses_the_value_cap_and_unknown_codecs_or_binary_fail_before_send() {
    use crate::database::{
        attributes::CommitmentControl,
        limits::{DatabaseLimits, Resource},
    };
    let mut settings = DatabaseLimits::default().settings();
    settings.set(Resource::ChunkBytes, 16);
    settings.set(Resource::ValueBytes, 20);
    let options = DatabaseOptions::new(
        1208,
        DatabaseLimits::new(settings).unwrap(),
        CommitmentControl::ReadCommitted,
    )
    .unwrap();
    let (mut db, statement, mut peer) = prepared(
        options,
        0x0007_0500,
        StatementKind::Change,
        descriptor(&[(961, 65535, -10), (965, 819, -11), (969, 300, -123)]),
        false,
    )
    .await;
    for (marker, expected) in [(0, Kind::UnsupportedType), (1, Kind::UnsupportedCcsid)] {
        let token = db.create_input_lob(&statement, marker, deadline()).unwrap();
        let error = db
            .text_reader(LobTokenRef::Input(&token), deadline())
            .unwrap_err();
        assert_eq!(error.cause(), DatabaseFailureCause::Local(expected));
        assert_eq!(error.stage(), DatabaseStage::LobTextOpen);
        assert_eq!(error.delivery(), Delivery::NotSent);
    }
    let token = db.create_input_lob(&statement, 2, deadline()).unwrap();
    let token = LobTokenRef::Input(&token);
    let mut reader = db.text_reader(token, deadline()).unwrap();
    let host = tokio::spawn(async move {
        read_request(&request(&mut peer, 5, 0x1816).await, -123, 0, 8, None);
        peer.write_all(&response(
            5,
            0,
            0,
            &[
                (0x3810, &current_length(8)),
                (0x380f, &lob_data(8, &[0x45, 0x41].repeat(8))),
            ],
        ))
        .await
        .unwrap();
        closed(&mut peer).await;
    });
    let count = LobLength::new(LobUnit::GraphicUnits, 8).unwrap();
    let error = reader
        .read_next(&mut db, count, deadline())
        .await
        .unwrap_err();
    assert_eq!(error.cause(), DatabaseFailureCause::Local(Kind::Limit));
    assert_eq!(error.stage(), DatabaseStage::LobTextDecode);
    assert_eq!(error.delivery(), Delivery::ReplyReceived);
    assert_eq!(error.connection_state(), ConversationState::Closed);
    assert_eq!(error.completion(), BusinessCompletion::Completed);
    assert_eq!(reader.next_position().units(), 0);
    assert!(error.diagnostics().is_some());
    assert!(!db.framed.is_open());
    host.await.unwrap();
}
