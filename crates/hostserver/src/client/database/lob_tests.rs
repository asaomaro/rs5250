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

fn descriptor(fields_by_type: &[(u16, u16, i32)]) -> Vec<u8> {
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

async fn output_database() -> (Database, Execution, FetchBatch, TcpStream) {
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
        request(&mut peer, 12, 0x180a).await;
        peer.write_all(&response(12, 0, 0, &[])).await.unwrap();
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
    db.close_result(execution.current_result().unwrap(), deadline())
        .await
        .unwrap();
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
