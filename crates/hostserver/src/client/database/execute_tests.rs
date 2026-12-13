//! Ordinary owned-loopback execution regressions use independent native wire literals.
use super::open_tests::{closed, deadline, options, request};
use super::statement_tests::{full_sqlca, opened_database, response};
use super::*;
use crate::{
    client::{ClientErrorKind, Delivery},
    database::{
        attributes::CommitmentControl,
        binding::Binding,
        cell::CellRef,
        diagnostic::DiagnosticRef,
        error::DatabaseErrorKind as Kind,
        format::{DescriptorRole, MarkerDirection},
        limits::{DatabaseLimits, Resource, RetainedLedger, WorkBudget},
        request::{SqlText, StatementKind, TextMode},
        value::{SqlValue, ValueRef},
    },
};
use std::time::Duration;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

pub(super) fn fields(directions: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0; 16 + directions.len() * 64];
    bytes[4..8].copy_from_slice(&(directions.len() as i32).to_be_bytes());
    bytes[12..16].copy_from_slice(&((directions.len() * 4) as i32).to_be_bytes());
    for (index, direction) in directions.iter().enumerate() {
        let field = 16 + index * 64;
        bytes[field + 2..field + 4].copy_from_slice(&497u16.to_be_bytes());
        bytes[field + 4..field + 8].copy_from_slice(&4i32.to_be_bytes());
        bytes[field + 14] = *direction;
    }
    bytes
}
pub(super) fn sql() -> SqlText {
    let limits = DatabaseLimits::default();
    let ledger = RetainedLedger::new(&limits);
    let mut session = WorkBudget::new(limits);
    let mut execution = session.execution();
    let mut work = execution.operation(&mut session).unwrap();
    SqlText::new("VALUES 1", 1208, TextMode::Short, &ledger, &mut work).unwrap()
}
pub(super) fn value() -> SqlValue {
    let limits = DatabaseLimits::default();
    let ledger = RetainedLedger::new(&limits);
    let mut session = WorkBudget::new(limits);
    let mut execution = session.execution();
    let mut work = execution.operation(&mut session).unwrap();
    SqlValue::signed32(17, 0, &ledger, &mut work).unwrap()
}
pub(super) async fn prepared(
    options: DatabaseOptions,
    version: u32,
    kind: StatementKind,
    markers: Vec<u8>,
    columns: bool,
) -> (Database, StatementToken, TcpStream) {
    let (mut database, mut peer) = opened_database(options, version).await;
    let host = tokio::spawn(async move {
        request(&mut peer, 3, 0x1d00).await;
        peer.write_all(&response(3, 0, 0, &[])).await.unwrap();
        request(&mut peer, 4, 0x1803).await;
        let columns_payload = fields(&[0xf0]);
        let mut parameters = vec![(0x380d, markers.as_slice())];
        if columns {
            parameters.push((0x380c, columns_payload.as_slice()));
        }
        peer.write_all(&response(4, 0, 0, &parameters))
            .await
            .unwrap();
        peer
    });
    let statement = database.prepare(sql(), kind, deadline()).await.unwrap();
    (database, statement, host.await.unwrap())
}
pub(super) fn sqlca(result_count: i32, updated: i32) -> [u8; 136] {
    let mut bytes = full_sqlca(0);
    bytes[100..104].copy_from_slice(&result_count.to_be_bytes());
    bytes[104..108].copy_from_slice(&updated.to_be_bytes());
    bytes
}
pub(super) fn data(indicators: &[i16], values: &[i32]) -> Vec<u8> {
    assert_eq!(indicators.len(), values.len());
    let mut bytes = vec![0; 20 + indicators.len() * 6];
    bytes[..4].copy_from_slice(&1i32.to_be_bytes());
    bytes[4..8].copy_from_slice(&1i32.to_be_bytes());
    bytes[8..10].copy_from_slice(&(values.len() as i16).to_be_bytes());
    bytes[10..12].copy_from_slice(&2i16.to_be_bytes());
    bytes[16..20].copy_from_slice(&((values.len() * 4) as i32).to_be_bytes());
    for (index, indicator) in indicators.iter().enumerate() {
        bytes[20 + index * 2..22 + index * 2].copy_from_slice(&indicator.to_be_bytes());
    }
    let offset = 20 + indicators.len() * 2;
    for (index, value) in values.iter().enumerate() {
        bytes[offset + index * 4..offset + index * 4 + 4].copy_from_slice(&value.to_be_bytes());
    }
    bytes
}
pub(super) fn integer(cell: &crate::database::cell::SqlCell) -> i32 {
    match cell.expose() {
        CellRef::Value { value, .. } => match value.expose() {
            ValueRef::I32 { unscaled, .. } => *unscaled,
            _ => panic!("integer value expected"),
        },
        _ => panic!("scalar expected"),
    }
}

#[tokio::test]
async fn zero_markers_skip_descriptor_query_borrows_prepared_columns_with_optional_cursor_attributes()
 {
    for version in [0x0005_0300, 0x0007_0500] {
        for markers in [vec![], fields(&[])] {
            let (mut database, statement, mut peer) =
                prepared(options(), version, StatementKind::Query, markers, true).await;
            let prepared_backing = database
                .statement_metadata(&statement)
                .unwrap()
                .unwrap()
                .envelope()
                .raw()
                .expose()
                .as_ptr();
            let host = tokio::spawn(async move {
                let frame = request(&mut peer, 5, 0x1804).await;
                assert_eq!(frame.len(), 70);
                assert_eq!(
                    &frame[20..24],
                    &(if version >= 0x0006_0100 {
                        0x82008000u32
                    } else {
                        0x82000000
                    })
                    .to_be_bytes()
                );
                assert_eq!(&frame[36..38], &[0, 0]);
                let ca = sqlca(9, 345);
                let cursor = [1, 0, 1, 0, 0x13, 0xa5, 0x5a, 0, 0xde, 0xad];
                let mut parameters = vec![(0x3807, ca.as_slice())];
                if version >= 0x0006_0100 {
                    parameters.push((0x3814, cursor.as_slice()));
                }
                peer.write_all(&response(5, 0, 0, &parameters))
                    .await
                    .unwrap();
                closed(&mut peer).await;
            });
            let execution = database
                .start_execute(&statement, &[])
                .unwrap()
                .run(deadline())
                .await
                .unwrap();
            assert_eq!(
                execution.outcome(),
                ExecutionOutcome::Results { advertised: None }
            );
            assert!(execution.token().is_some());
            let columns = database
                .result_columns(execution.current_result().unwrap())
                .unwrap()
                .unwrap();
            assert_eq!(columns.role(), DescriptorRole::Columns);
            assert_eq!(
                database
                    .statement_metadata(&statement)
                    .unwrap()
                    .unwrap()
                    .envelope()
                    .raw()
                    .expose()
                    .as_ptr(),
                prepared_backing
            );
            if version >= 0x0006_0100 {
                assert_eq!(
                    execution.evidence().cursor_attributes().unwrap().isolation,
                    3
                );
            } else {
                assert!(execution.evidence().cursor_attributes().is_none());
            }
            assert_eq!(
                database.start_execute(&statement, &[]).unwrap_err().cause(),
                DatabaseFailureCause::Local(Kind::Busy)
            );
            drop(database);
            host.await.unwrap();
        }
    }
}

#[tokio::test]
async fn result_less_success_consumes_counter_and_allows_same_statement_reexecution() {
    for kind in [StatementKind::Change, StatementKind::Call] {
        let (mut database, statement, mut peer) =
            prepared(options(), 0x0007_0500, kind, vec![], false).await;
        let host = tokio::spawn(async move {
            for correlation in [5, 6] {
                let frame = request(&mut peer, correlation, 0x1805).await;
                assert_eq!(frame.len(), 63);
                assert_eq!(&frame[20..24], &0x82008000u32.to_be_bytes());
                assert_eq!(&frame[61..63], &(kind as u16).to_be_bytes());
                peer.write_all(&response(correlation, 0, 0, &[(0x3807, &sqlca(0, 12))]))
                    .await
                    .unwrap();
            }
            closed(&mut peer).await;
        });
        for _ in 0..2 {
            let execution = database
                .start_execute(&statement, &[])
                .unwrap()
                .run(deadline())
                .await
                .unwrap();
            assert_eq!(
                execution.outcome(),
                ExecutionOutcome::Update(UpdateCount::Known(12))
            );
            assert!(execution.token().is_none());
            assert!(execution.current_result().is_none());
            assert_eq!(
                execution.evidence().completion(),
                BusinessCompletion::Completed
            );
        }
        drop(database);
        host.await.unwrap();
    }
}

#[tokio::test]
async fn descriptor_and_scalar_call_preserve_original_output_ordinals_null_mapping_and_warning() {
    let (mut database, statement, mut peer) = prepared(
        options(),
        0x0007_0500,
        StatementKind::Call,
        fields(&[0xf0, 0xf1, 0xf2, 0xf1]),
        false,
    )
    .await;
    let host = tokio::spawn(async move {
        let descriptor = request(&mut peer, 5, 0x1e00).await;
        assert_eq!(&descriptor[20..24], &0x80000000u32.to_be_bytes());
        assert_eq!(&descriptor[44..46], &0x381eu16.to_be_bytes());
        assert_eq!(descriptor.len(), 46 + 16 + 64 * 4);
        peer.write_all(&response(5, 0, 0, &[(0x3807, &full_sqlca(0))]))
            .await
            .unwrap();
        let execute = request(&mut peer, 6, 0x1805).await;
        assert_eq!(&execute[20..24], &0x86008000u32.to_be_bytes());
        assert_eq!(&execute[67..69], &0x381fu16.to_be_bytes());
        let mut ca = sqlca(0, 5);
        ca[12..16].copy_from_slice(&19i32.to_be_bytes());
        ca[131..136].copy_from_slice(&[0xf0, 0xf1, 0xf0, 0xf0, 0xf4]);
        peer.write_all(&response(
            6,
            7,
            19,
            &[
                (0x3807, &ca),
                (0x380e, &data(&[0, 0, -1, -2], &[17, 42, 0, 0])),
            ],
        ))
        .await
        .unwrap();
        closed(&mut peer).await;
    });
    let input = value();
    let pending = database
        .start_execute(
            &statement,
            &[
                Binding::Value(&input),
                Binding::Output,
                Binding::Value(&input),
                Binding::Output,
            ],
        )
        .unwrap();
    drop(input); // All requests are owned before the caller's value lifetime ends.
    let execution = pending.run(deadline()).await.unwrap();
    let outputs = execution.evidence().outputs().unwrap();
    assert!(outputs.cell(0).is_none());
    assert_eq!(outputs.direction(1), Some(MarkerDirection::Output));
    assert_eq!(outputs.direction(2), Some(MarkerDirection::InputOutput));
    assert_eq!(integer(outputs.cell(1).unwrap()), 42);
    assert!(matches!(
        outputs.cell(2).unwrap().expose(),
        CellRef::Null { column: 2, .. }
    ));
    assert!(matches!(
        outputs.cell(3).unwrap().expose(),
        CellRef::MappingError { column: 3, .. }
    ));
    assert_eq!(
        execution.evidence().diagnostics().unwrap().return_code(),
        19
    );
    assert_eq!(execution.evidence().diagnostics().unwrap().error_class(), 7);
    drop(database);
    host.await.unwrap();
    assert_eq!(
        integer(execution.evidence().outputs().unwrap().cell(1).unwrap()),
        42
    );
}

#[tokio::test]
async fn unrun_drop_invalid_bindings_owner_and_input_loc_are_not_sent_and_leave_ready() {
    let (mut database, statement, mut peer) = prepared(
        options(),
        0x0007_0500,
        StatementKind::Change,
        fields(&[0xf0]),
        false,
    )
    .await;
    let (mut other, foreign, mut other_peer) =
        prepared(options(), 0x0007_0500, StatementKind::Change, vec![], false).await;
    assert_eq!(
        database.start_execute(&foreign, &[]).unwrap_err().cause(),
        DatabaseFailureCause::Local(Kind::WrongOwner)
    );
    let failure = database.start_execute(&statement, &[]).unwrap_err();
    assert_eq!(failure.connection_state(), ConversationState::Ready);
    assert_eq!(failure.delivery(), Delivery::NotSent);
    let input = value();
    drop(
        database
            .start_execute(&statement, &[Binding::Value(&input)])
            .unwrap(),
    );
    let mut byte = [0];
    assert!(
        tokio::time::timeout(Duration::from_millis(20), peer.read(&mut byte))
            .await
            .is_err()
    );
    let host = tokio::spawn(async move {
        request(&mut peer, 5, 0x1e00).await;
        peer.write_all(&response(5, 0, 0, &[])).await.unwrap();
        request(&mut peer, 6, 0x1805).await;
        peer.write_all(&response(6, 0, 0, &[(0x3807, &sqlca(0, 1))]))
            .await
            .unwrap();
        closed(&mut peer).await;
    });
    database
        .start_execute(&statement, &[Binding::Value(&input)])
        .unwrap()
        .run(deadline())
        .await
        .unwrap();
    drop(database);
    host.await.unwrap();
    drop(other.start_execute(&foreign, &[]).unwrap());
    drop(other);
    closed(&mut other_peer).await;
    for direction in [0xf0, 0xf1, 0xf2] {
        let mut markers = fields(&[direction]);
        markers[18..20].copy_from_slice(&965u16.to_be_bytes());
        let (mut database, statement, mut peer) =
            prepared(options(), 0x0007_0500, StatementKind::Call, markers, false).await;
        let binding = if direction == 0xf1 {
            Binding::Output
        } else {
            Binding::Null
        };
        let failure = database.start_execute(&statement, &[binding]).unwrap_err();
        assert_eq!(
            failure.cause(),
            DatabaseFailureCause::Local(Kind::UnsupportedCapability)
        );
        assert_eq!(failure.connection_state(), ConversationState::Ready);
        drop(database);
        closed(&mut peer).await;
    }
}

#[tokio::test]
async fn input_locators_come_from_exact_markers_and_encode_owned_statement_values() {
    let handles = [i32::MIN + 12, 35];
    let mut markers = fields(&[0xf0, 0xf0, 0xf0]);
    for (index, handle) in handles.into_iter().enumerate() {
        let at = 16 + index * 64;
        markers[at + 2..at + 4].copy_from_slice(&965u16.to_be_bytes());
        markers[at + 12..at + 14].copy_from_slice(&65535u16.to_be_bytes());
        markers[at + 17..at + 21].copy_from_slice(&handle.to_be_bytes());
        markers[at + 26..at + 30].copy_from_slice(&4096i32.to_be_bytes());
    }
    let (mut database, statement, mut peer) = prepared(
        options(),
        0x0007_0500,
        StatementKind::Change,
        markers.clone(),
        false,
    )
    .await;
    let (mut foreign, foreign_statement, mut foreign_peer) = prepared(
        options(),
        0x0007_0500,
        StatementKind::Change,
        markers.clone(),
        false,
    )
    .await;
    let foreign_token = foreign
        .create_input_lob(&foreign_statement, 0, deadline())
        .unwrap();
    let expired = Deadline::after(Duration::from_millis(1)).unwrap();
    tokio::time::sleep(Duration::from_millis(2)).await;
    let failure = database
        .create_input_lob(&statement, 0, expired)
        .unwrap_err();
    assert_eq!(
        failure.cause(),
        DatabaseFailureCause::Transport(ClientErrorKind::Timeout)
    );
    assert_eq!(failure.delivery(), Delivery::NotSent);
    assert_eq!(failure.connection_state(), ConversationState::Ready);
    assert_eq!(
        database.registry.resources.retained_locators_for_test(),
        None
    );
    assert_eq!(
        database
            .create_input_lob(&statement, 2, deadline())
            .unwrap_err()
            .cause(),
        DatabaseFailureCause::Local(Kind::UnsupportedType)
    );
    assert_eq!(
        database
            .create_input_lob(&foreign_statement, 0, deadline())
            .unwrap_err()
            .cause(),
        DatabaseFailureCause::Local(Kind::WrongOwner)
    );
    let first = database
        .create_input_lob(&statement, 0, deadline())
        .unwrap();
    let second = database
        .create_input_lob(&statement, 1, deadline())
        .unwrap();
    assert_eq!(
        database
            .create_input_lob(&statement, 0, deadline())
            .unwrap_err()
            .cause(),
        DatabaseFailureCause::Local(Kind::Busy)
    );
    let prepare_peer = tokio::spawn(async move {
        request(&mut peer, 5, 0x1d00).await;
        peer.write_all(&response(5, 0, 0, &[])).await.unwrap();
        request(&mut peer, 6, 0x1803).await;
        peer.write_all(&response(6, 0, 0, &[(0x380d, &markers)]))
            .await
            .unwrap();
        (peer, markers)
    });
    let another_statement = database
        .prepare(sql(), StatementKind::Change, deadline())
        .await
        .unwrap();
    let (mut peer, markers) = prepare_peer.await.unwrap();
    let scalar = value();
    for (owner, bindings) in [
        (
            &statement,
            [
                StatementBinding::InputLob(&second),
                StatementBinding::InputLob(&first),
                StatementBinding::Scalar(Binding::Value(&scalar)),
            ],
        ),
        (
            &statement,
            [
                StatementBinding::InputLob(&foreign_token),
                StatementBinding::InputLob(&second),
                StatementBinding::Scalar(Binding::Value(&scalar)),
            ],
        ),
        (
            &another_statement,
            [
                StatementBinding::InputLob(&first),
                StatementBinding::InputLob(&second),
                StatementBinding::Scalar(Binding::Value(&scalar)),
            ],
        ),
    ] {
        let failure = database
            .start_execute_with_lobs(owner, &bindings)
            .unwrap_err();
        assert_eq!(
            failure.cause(),
            DatabaseFailureCause::Local(Kind::WrongOwner)
        );
        assert_eq!(failure.delivery(), Delivery::NotSent);
        assert_eq!(failure.connection_state(), ConversationState::Ready);
    }
    let host = tokio::spawn(async move {
        let descriptor = request(&mut peer, 7, 0x1e00).await;
        assert_eq!(&descriptor[44..46], &0x381eu16.to_be_bytes());
        assert_eq!(descriptor.len(), 46 + 16 + 64 * 3);
        assert_eq!(&descriptor[64..66], &961u16.to_be_bytes());
        assert_eq!(&descriptor[128..130], &961u16.to_be_bytes());
        peer.write_all(&response(7, 0, 0, &[])).await.unwrap();
        let execute = request(&mut peer, 8, 0x1805).await;
        assert_eq!(&execute[67..69], &0x381fu16.to_be_bytes());
        assert_eq!(&execute[63..67], &44u32.to_be_bytes());
        let values = 69 + 20 + 3 * 2;
        assert_eq!(&execute[values..values + 4], &handles[0].to_be_bytes());
        assert_eq!(&execute[values + 4..values + 8], &handles[1].to_be_bytes());
        assert_eq!(&execute[values + 8..values + 12], &17i32.to_be_bytes());
        assert_eq!(&execute[values + 12..], &[0, 0, 0, 8, 0x38, 0x14, 0, 0]);
        peer.write_all(&response(
            8,
            0,
            0,
            &[(0x3807, &sqlca(0, 1)), (0x380d, &markers)],
        ))
        .await
        .unwrap();
        closed(&mut peer).await;
    });
    let operation = database
        .start_execute_with_lobs(
            &statement,
            &[
                StatementBinding::InputLob(&first),
                StatementBinding::InputLob(&second),
                StatementBinding::Scalar(Binding::Value(&scalar)),
            ],
        )
        .unwrap();
    drop((first, second, scalar));
    assert_eq!(
        operation.run(deadline()).await.unwrap().outcome(),
        ExecutionOutcome::Update(UpdateCount::Known(1))
    );
    drop(database);
    host.await.unwrap();
    drop(foreign);
    closed(&mut foreign_peer).await;
}

#[tokio::test]
async fn changed_input_locator_in_execute_reply_does_not_replace_the_prepared_authority() {
    let mut markers = fields(&[0xf0]);
    markers[18..20].copy_from_slice(&961u16.to_be_bytes());
    markers[28..30].copy_from_slice(&65535u16.to_be_bytes());
    markers[33..37].copy_from_slice(&51i32.to_be_bytes());
    let (mut database, statement, mut peer) = prepared(
        options(),
        0x0007_0500,
        StatementKind::Change,
        markers.clone(),
        false,
    )
    .await;
    let locator = database
        .create_input_lob(&statement, 0, deadline())
        .unwrap();
    let host = tokio::spawn(async move {
        request(&mut peer, 5, 0x1e00).await;
        peer.write_all(&response(5, 0, 0, &[])).await.unwrap();
        request(&mut peer, 6, 0x1805).await;
        markers[33..37].copy_from_slice(&52i32.to_be_bytes());
        peer.write_all(&response(
            6,
            0,
            0,
            &[(0x3807, &sqlca(0, 1)), (0x380d, &markers)],
        ))
        .await
        .unwrap();
        closed(&mut peer).await;
    });
    let failure = database
        .start_execute_with_lobs(&statement, &[StatementBinding::InputLob(&locator)])
        .unwrap()
        .run(deadline())
        .await
        .unwrap_err();
    assert_eq!(
        failure.failure().cause(),
        DatabaseFailureCause::Local(Kind::UnsupportedCapability)
    );
    assert_eq!(failure.failure().delivery(), Delivery::ReplyReceived);
    assert_eq!(
        failure.failure().connection_state(),
        ConversationState::Closed
    );
    assert_eq!(failure.failure().diagnostics().unwrap().record_count(), 1);
    assert!(failure.partial().metadata().is_some());
    assert_eq!(
        database.registry.resources.retained_locators_for_test(),
        Some(1)
    );
    host.await.unwrap();
}

#[tokio::test]
async fn output_markers_do_not_grant_input_locators_or_execute_with_lobs() {
    for direction in [0xf1, 0xf2] {
        let mut markers = fields(&[direction]);
        markers[18..20].copy_from_slice(&965u16.to_be_bytes());
        markers[33..37].copy_from_slice(&9i32.to_be_bytes());
        let (mut database, statement, mut peer) =
            prepared(options(), 0x0007_0500, StatementKind::Call, markers, false).await;
        assert_eq!(
            database
                .create_input_lob(&statement, 0, deadline())
                .unwrap_err()
                .cause(),
            DatabaseFailureCause::Local(Kind::UnsupportedCapability)
        );
        assert_eq!(
            database
                .start_execute_with_lobs(&statement, &[StatementBinding::Scalar(Binding::Output)],)
                .unwrap_err()
                .cause(),
            DatabaseFailureCause::Local(Kind::UnsupportedCapability)
        );
        assert_eq!(
            database.registry.resources.retained_locators_for_test(),
            None
        );
        drop(database);
        closed(&mut peer).await;
    }
}

#[tokio::test]
async fn original_marker_metadata_does_not_invent_an_input_locator() {
    let (mut database, mut peer) = opened_database(options(), 0x0007_0500).await;
    let host = tokio::spawn(async move {
        request(&mut peer, 3, 0x1d00).await;
        peer.write_all(&response(3, 0, 0, &[])).await.unwrap();
        request(&mut peer, 4, 0x1803).await;
        let mut marker = [0; 8 + 54];
        marker[4..6].copy_from_slice(&1i16.to_be_bytes());
        marker[6..8].copy_from_slice(&4i16.to_be_bytes());
        marker[10..12].copy_from_slice(&961u16.to_be_bytes());
        marker[12..14].copy_from_slice(&4i16.to_be_bytes());
        marker[18..20].copy_from_slice(&65535u16.to_be_bytes());
        marker[20] = 0xf0;
        peer.write_all(&response(4, 0, 0, &[(0x3808, &marker)]))
            .await
            .unwrap();
        closed(&mut peer).await;
    });
    let statement = database
        .prepare(sql(), StatementKind::Change, deadline())
        .await
        .unwrap();
    let failure = database
        .create_input_lob(&statement, 0, deadline())
        .unwrap_err();
    assert_eq!(
        failure.cause(),
        DatabaseFailureCause::Local(Kind::UnsupportedCapability)
    );
    assert_eq!(failure.delivery(), Delivery::NotSent);
    assert_eq!(failure.connection_state(), ConversationState::Ready);
    assert_eq!(
        database.registry.resources.retained_locators_for_test(),
        None
    );
    drop(database);
    host.await.unwrap();
}

#[tokio::test]
async fn call_opens_first_advertised_result_with_distinct_preencoded_role_and_retains_scalars() {
    for first_reject in [false, true] {
        let (mut database, statement, mut peer) = prepared(
            options(),
            0x0007_0500,
            StatementKind::Call,
            fields(&[0xf1]),
            false,
        )
        .await;
        let host = tokio::spawn(async move {
            request(&mut peer, 5, 0x1e00).await;
            peer.write_all(&response(5, 0, 0, &[])).await.unwrap();
            request(&mut peer, 6, 0x1805).await;
            peer.write_all(&response(
                6,
                0,
                0,
                &[(0x3807, &sqlca(2, 3)), (0x380e, &data(&[0], &[42]))],
            ))
            .await
            .unwrap();
            let open = request(&mut peer, 7, 0x1804).await;
            assert_eq!(open.len(), 55);
            assert_eq!(&open[20..24], &0x8a000000u32.to_be_bytes());
            assert_eq!(
                &open[40..],
                &[0, 0, 0, 7, 0x38, 9, 0x80, 0, 0, 0, 8, 0x38, 0x0d, 0, 0]
            );
            assert_eq!(&open[36..38], &[0, 0]);
            if first_reject {
                peer.write_all(&response(7, 7, -104, &[(0x3807, &full_sqlca(-104))]))
                    .await
                    .unwrap();
            } else {
                peer.write_all(&response(
                    7,
                    0,
                    0,
                    &[
                        (0x380c, &fields(&[0xf0])),
                        (0x3814, &[1, 0, 1, 0, 3, 0, 0, 0, 0, 0]),
                    ],
                ))
                .await
                .unwrap();
            }
            closed(&mut peer).await;
        });
        let outcome = database
            .start_execute(&statement, &[Binding::Output])
            .unwrap()
            .run(deadline())
            .await;
        if first_reject {
            let error = outcome.unwrap_err();
            assert_eq!(error.failure().stage(), DatabaseStage::FirstResult);
            assert_eq!(error.failure().completion(), BusinessCompletion::Completed);
            assert_eq!(error.failure().completed_exchanges(), 2);
            assert_eq!(error.failure().cause(), DatabaseFailureCause::SqlRejected);
            assert_eq!(
                integer(error.partial().outputs().unwrap().cell(0).unwrap()),
                42
            );
            assert!(error.partial().descriptor_diagnostics().is_some());
            assert!(error.partial().diagnostics().is_some());
            assert!(error.failure().diagnostics().is_some());
            assert_eq!(
                database
                    .start_execute(&statement, &[Binding::Output])
                    .unwrap_err()
                    .connection_state(),
                ConversationState::Closed
            );
        } else {
            let execution = outcome.unwrap();
            assert_eq!(
                execution.outcome(),
                ExecutionOutcome::Results {
                    advertised: Some(2)
                }
            );
            assert!(execution.token().is_some());
            assert_eq!(
                database
                    .result_columns(execution.current_result().unwrap())
                    .unwrap()
                    .unwrap()
                    .len(),
                1
            );
            assert_eq!(
                integer(execution.evidence().outputs().unwrap().cell(0).unwrap()),
                42
            );
            assert!(execution.evidence().first_result_diagnostics().is_some());
            let cursor = execution.evidence().cursor_attributes().unwrap();
            assert_eq!(
                (
                    cursor.holdable,
                    cursor.scrollable,
                    cursor.updatable,
                    cursor.sensitive,
                    cursor.isolation
                ),
                (true, false, true, true, 3)
            );
        }
        drop(database);
        host.await.unwrap();
    }
}

#[tokio::test]
async fn newly_reported_output_loc_keeps_safe_scalars_and_closes_without_registering_handle() {
    let (mut database, statement, mut peer) = prepared(
        options(),
        0x0007_0500,
        StatementKind::Call,
        fields(&[0xf1, 0xf1]),
        false,
    )
    .await;
    let host = tokio::spawn(async move {
        request(&mut peer, 5, 0x1e00).await;
        peer.write_all(&response(5, 0, 0, &[])).await.unwrap();
        request(&mut peer, 6, 0x1805).await;
        let mut markers = fields(&[0xf1, 0xf1]);
        markers[82..84].copy_from_slice(&965u16.to_be_bytes());
        peer.write_all(&response(
            6,
            0,
            0,
            &[
                (0x3807, &sqlca(0, 0)),
                (0x380d, &markers),
                (0x380e, &data(&[0, 0], &[42, i32::MIN])),
            ],
        ))
        .await
        .unwrap();
        closed(&mut peer).await;
    });
    let failure = database
        .start_execute(&statement, &[Binding::Output, Binding::Output])
        .unwrap()
        .run(deadline())
        .await
        .unwrap_err();
    assert_eq!(
        failure.failure().cause(),
        DatabaseFailureCause::Local(Kind::UnsupportedCapability)
    );
    assert_eq!(failure.failure().delivery(), Delivery::ReplyReceived);
    assert_eq!(
        failure.failure().completion(),
        BusinessCompletion::Completed
    );
    assert!(failure.failure().diagnostics().is_some());
    let outputs = failure.partial().outputs().unwrap();
    assert_eq!(integer(outputs.cell(0).unwrap()), 42);
    assert!(matches!(
        outputs.cell(1).unwrap().expose(),
        CellRef::Unsupported { column: 1, .. }
    ));
    assert_eq!(
        database
            .start_execute(&statement, &[Binding::Output, Binding::Output])
            .unwrap_err()
            .connection_state(),
        ConversationState::Closed
    );
    drop(database);
    host.await.unwrap();
    assert_eq!(
        integer(failure.partial().outputs().unwrap().cell(0).unwrap()),
        42
    );
}

#[tokio::test]
async fn execute_unknown_short_negative_and_malformed_cursor_replies_keep_diagnostics_and_close() {
    for case in 0..8 {
        let (mut database, statement, mut peer) =
            prepared(options(), 0x0007_0500, StatementKind::Change, vec![], false).await;
        let host = tokio::spawn(async move {
            request(&mut peer, 5, 0x1805).await;
            let positive = sqlca(0, 3);
            let negative = full_sqlca(-104);
            let extra: &[u8] = &[];
            let parameters = match case {
                0 => vec![(0x3807, positive.as_slice()), (0x7ffe, extra)],
                1 => vec![(0x3807, &[0u8; 4][..])],
                2 => vec![(0x3807, positive.as_slice()), (0x3807, negative.as_slice())],
                3 => vec![(0x3807, positive.as_slice()), (0x3814, &[0u8; 7][..])],
                4 => vec![
                    (0x3807, positive.as_slice()),
                    (0x3814, extra),
                    (0x3814, extra),
                ],
                5 => vec![(0x3807, positive.as_slice()), (0x3901, extra)],
                6 => vec![
                    (0x3807, positive.as_slice()),
                    (0x380c, extra),
                    (0x3805, extra),
                ],
                _ => vec![(0x3807, positive.as_slice())],
            };
            peer.write_all(&response(5, if case == 7 { 9 } else { 0 }, 0, &parameters))
                .await
                .unwrap();
            closed(&mut peer).await;
        });
        let failure = database
            .start_execute(&statement, &[])
            .unwrap()
            .run(deadline())
            .await
            .unwrap_err();
        assert_eq!(
            failure.failure().connection_state(),
            ConversationState::Closed,
            "case {case}"
        );
        assert_eq!(
            failure.failure().delivery(),
            Delivery::ReplyReceived,
            "case {case}"
        );
        assert!(failure.failure().diagnostics().is_some(), "case {case}");
        assert_eq!(
            database
                .start_execute(&statement, &[])
                .unwrap_err()
                .connection_state(),
            ConversationState::Closed
        );
        drop(database);
        host.await.unwrap();
        assert!(failure.failure().diagnostics().is_some());
    }
}

#[tokio::test]
async fn first_sqlca_empty_is_unknown_even_with_later_full_and_change_negative_count_is_unknown() {
    for kind in [StatementKind::Call, StatementKind::Change] {
        let (mut database, statement, mut peer) =
            prepared(options(), 0x0007_0500, kind, vec![], false).await;
        let host = tokio::spawn(async move {
            request(&mut peer, 5, 0x1805).await;
            peer.write_all(&response(
                5,
                0,
                0,
                &[(0x3807, &[]), (0x3807, &sqlca(4, -1))],
            ))
            .await
            .unwrap();
            closed(&mut peer).await;
        });
        let result = database
            .start_execute(&statement, &[])
            .unwrap()
            .run(deadline())
            .await;
        if kind == StatementKind::Call {
            let failure = result.unwrap_err();
            assert_eq!(
                failure.failure().connection_state(),
                ConversationState::Closed
            );
            assert!(
                matches!(failure.failure().diagnostics().unwrap().record(0),Some(DiagnosticRef::Sqlca(sqlca)) if sqlca.sql_code().is_none())
            );
        } else {
            assert_eq!(
                result.unwrap().outcome(),
                ExecutionOutcome::Update(UpdateCount::Unknown)
            );
        }
        drop(database);
        host.await.unwrap();
    }
}

#[tokio::test]
async fn one_operation_frame_limit_preserves_completed_descriptor_and_execute_before_unsent_first_open()
 {
    let mut settings = DatabaseLimits::default().settings();
    settings.set(Resource::OperationFrames, 4);
    let options = DatabaseOptions::new(
        1208,
        DatabaseLimits::new(settings).unwrap(),
        CommitmentControl::ReadCommitted,
    )
    .unwrap();
    let (mut database, statement, mut peer) = prepared(
        options,
        0x0007_0500,
        StatementKind::Call,
        fields(&[0xf1]),
        false,
    )
    .await;
    let host = tokio::spawn(async move {
        request(&mut peer, 5, 0x1e00).await;
        peer.write_all(&response(5, 0, 0, &[])).await.unwrap();
        request(&mut peer, 6, 0x1805).await;
        peer.write_all(&response(
            6,
            0,
            0,
            &[(0x3807, &sqlca(1, 0)), (0x380e, &data(&[0], &[42]))],
        ))
        .await
        .unwrap();
        closed(&mut peer).await;
    });
    let failure = database
        .start_execute(&statement, &[Binding::Output])
        .unwrap()
        .run(deadline())
        .await
        .unwrap_err();
    assert_eq!(
        failure.failure().cause(),
        DatabaseFailureCause::Local(Kind::Limit)
    );
    assert_eq!(failure.failure().stage(), DatabaseStage::FirstResult);
    assert_eq!(failure.failure().delivery(), Delivery::NotSent);
    assert_eq!(failure.failure().completed_exchanges(), 2);
    assert_eq!(
        failure.failure().completion(),
        BusinessCompletion::Completed
    );
    assert!(failure.partial().descriptor_diagnostics().is_some());
    assert!(failure.partial().diagnostics().is_some());
    assert_eq!(
        integer(failure.partial().outputs().unwrap().cell(0).unwrap()),
        42
    );
    assert_eq!(
        database
            .start_execute(&statement, &[Binding::Output])
            .unwrap_err()
            .connection_state(),
        ConversationState::Closed
    );
    drop(database);
    host.await.unwrap();
}

#[tokio::test]
async fn execution_uses_one_absolute_deadline_and_active_future_drop_closes_while_database_lives() {
    for cancel in [false, true] {
        let (mut database, statement, mut peer) = prepared(
            options(),
            0x0007_0500,
            StatementKind::Change,
            fields(&[0xf0]),
            false,
        )
        .await;
        let (sent_tx, sent_rx) = tokio::sync::oneshot::channel();
        let host = tokio::spawn(async move {
            request(&mut peer, 5, 0x1e00).await;
            peer.write_all(&response(5, 0, 0, &[])).await.unwrap();
            request(&mut peer, 6, 0x1805).await;
            sent_tx.send(()).unwrap();
            closed(&mut peer).await;
        });
        let input = value();
        let pending = database
            .start_execute(&statement, &[Binding::Value(&input)])
            .unwrap();
        let deadline = Deadline::after(Duration::from_millis(100)).unwrap();
        if cancel {
            let future = pending.run(deadline);
            tokio::pin!(future);
            tokio::select! { _=sent_rx=>{}, value=&mut future=>panic!("unexpected completion: {value:?}") }
            // The pinned future is dropped at the end of this block, while Database remains alive.
        } else {
            let failure = pending.run(deadline).await.unwrap_err();
            assert_eq!(
                failure.failure().cause(),
                DatabaseFailureCause::Transport(ClientErrorKind::Timeout)
            );
            assert_eq!(failure.failure().delivery(), Delivery::PossiblySent);
            assert_eq!(failure.failure().completed_exchanges(), 1);
            assert!(failure.partial().descriptor_diagnostics().is_some());
        }
        // Database is deliberately alive when the peer observes EOF.
        host.await.unwrap();
        assert_eq!(
            database
                .start_execute(&statement, &[Binding::Value(&input)])
                .unwrap_err()
                .connection_state(),
            ConversationState::Closed
        );
    }
}

#[tokio::test]
async fn negative_call_classification_does_not_require_success_outputs_but_keeps_partial_data() {
    for has_data in [false, true] {
        let (mut database, statement, mut peer) = prepared(
            options(),
            0x0007_0500,
            StatementKind::Call,
            fields(&[0xf1]),
            false,
        )
        .await;
        let host = tokio::spawn(async move {
            request(&mut peer, 5, 0x1e00).await;
            peer.write_all(&response(5, 0, 0, &[])).await.unwrap();
            request(&mut peer, 6, 0x1805).await;
            let mut ca = sqlca(1, 0);
            ca[12..16].copy_from_slice(&(-104i32).to_be_bytes());
            ca[116..120].copy_from_slice(&1i32.to_be_bytes());
            let row = data(&[0], &[42]);
            let mut parameters = vec![(0x3807, ca.as_slice())];
            if has_data {
                parameters.push((0x380e, row.as_slice()));
            }
            peer.write_all(&response(6, 7, -104, &parameters))
                .await
                .unwrap();
            closed(&mut peer).await;
        });
        let failure = database
            .start_execute(&statement, &[Binding::Output])
            .unwrap()
            .run(deadline())
            .await
            .unwrap_err();
        assert_eq!(failure.failure().cause(), DatabaseFailureCause::SqlRejected);
        assert_eq!(failure.failure().stage(), DatabaseStage::Execute);
        assert_eq!(
            failure.failure().connection_state(),
            ConversationState::Closed
        );
        assert_eq!(failure.failure().delivery(), Delivery::ReplyReceived);
        assert!(failure.failure().diagnostics().is_some());
        assert_eq!(failure.partial().outputs().is_some(), has_data);
        if has_data {
            assert_eq!(
                integer(failure.partial().outputs().unwrap().cell(0).unwrap()),
                42
            );
        }
        assert_eq!(
            database
                .start_execute(&statement, &[Binding::Output])
                .unwrap_err()
                .connection_state(),
            ConversationState::Closed
        );
        drop(database);
        host.await.unwrap();
    }
}

#[tokio::test]
async fn sql_class_1_positive_warning_is_accepted_on_change() {
    let (mut database, statement, mut peer) =
        prepared(options(), 0x0007_0500, StatementKind::Change, vec![], false).await;
    let host = tokio::spawn(async move {
        request(&mut peer, 5, 0x1805).await;
        let mut ca = sqlca(0, 0);
        ca[12..16].copy_from_slice(&7905i32.to_be_bytes());
        // EBCDIC "01567" (0xF0 0xF1 0xF5 0xF6 0xF7)
        ca[131..136].copy_from_slice(&[0xF0, 0xF1, 0xF5, 0xF6, 0xF7]);
        peer.write_all(&response(5, 1, 7905, &[(0x3807, ca.as_slice())]))
            .await
            .unwrap();
        closed(&mut peer).await;
    });
    let executed = database
        .start_execute(&statement, &[])
        .unwrap()
        .run(deadline())
        .await
        .unwrap();
    let diag = executed.evidence().diagnostics().unwrap();
    assert_eq!(diag.error_class(), 1);
    assert_eq!(diag.return_code(), 7905);
    drop(database);
    host.await.unwrap();
}

#[tokio::test]
async fn sql_class_1_negative_error_is_classified_as_sql_rejected() {
    let (mut database, statement, mut peer) =
        prepared(options(), 0x0007_0500, StatementKind::Call, vec![], false).await;
    let host = tokio::spawn(async move {
        request(&mut peer, 5, 0x1805).await;
        let mut ca = sqlca(0, 0);
        ca[12..16].copy_from_slice(&(-443i32).to_be_bytes());
        // EBCDIC "38501" (0xF3 0xF8 0xF5 0xF0 0xF1)
        ca[131..136].copy_from_slice(&[0xF3, 0xF8, 0xF5, 0xF0, 0xF1]);
        peer.write_all(&response(5, 1, -443, &[(0x3807, ca.as_slice())]))
            .await
            .unwrap();
        closed(&mut peer).await;
    });
    let failure = database
        .start_execute(&statement, &[])
        .unwrap()
        .run(deadline())
        .await
        .unwrap_err();
    assert_eq!(failure.failure().cause(), DatabaseFailureCause::SqlRejected);
    assert_eq!(failure.failure().stage(), DatabaseStage::Execute);
    drop(database);
    host.await.unwrap();
}
