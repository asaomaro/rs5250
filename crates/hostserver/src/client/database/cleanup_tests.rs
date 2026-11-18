//! Explicit cleanup uses owned socket peers and independent ordered wire assertions.
use super::execute_tests::{data, fields, prepared, sql, sqlca, value};
use super::fetch_tests::query;
use super::open_tests::{closed, deadline, options, request};
use super::statement_tests::{full_sqlca, response};
use super::*;
use crate::{
    client::{ClientErrorKind, Delivery},
    database::{
        binding::Binding,
        diagnostic::DiagnosticRef,
        error::DatabaseErrorKind as Kind,
        limits::{DatabaseLimits, Resource},
        request::StatementKind,
    },
};
use std::{num::NonZeroU32, time::Duration};
use tokio::{io::AsyncWriteExt, net::TcpStream};
async fn active_parameter_query() -> (Database, StatementToken, Execution, TcpStream) {
    let (mut database, statement, mut peer) = prepared(
        options(),
        0x0007_0500,
        StatementKind::Query,
        fields(&[0xf0]),
        true,
    )
    .await;
    let host = tokio::spawn(async move {
        request(&mut peer, 5, 0x1e00).await;
        peer.write_all(&response(5, 0, 0, &[])).await.unwrap();
        request(&mut peer, 6, 0x1804).await;
        peer.write_all(&response(6, 0, 0, &[(0x3807, &sqlca(0, 0)), (0x3814, &[])]))
            .await
            .unwrap();
        peer
    });
    let input = value();
    let execution = database
        .start_execute(&statement, &[Binding::Value(&input)])
        .unwrap()
        .run(deadline())
        .await
        .unwrap();
    (database, statement, execution, host.await.unwrap())
}
pub(super) fn close_wire(frame: &[u8], reuse: u8) {
    assert_eq!(frame.len(), 47);
    assert_eq!(&frame[20..24], &0x80000000u32.to_be_bytes());
    assert_eq!(&frame[40..], &[0, 0, 0, 7, 0x38, 0x10, reuse]);
}
#[tokio::test]
async fn query_close_retires_unknown_total_execution_and_reuses_prepared_statement_without_reprepare()
 {
    let (mut database, statement, execution, mut peer) = query(options(), fields(&[0xf0])).await;
    let host = tokio::spawn(async move {
        close_wire(&request(&mut peer, 6, 0x180a).await, 0xf0);
        peer.write_all(&response(6, 0, 0, &[(0x3807, &full_sqlca(12))]))
            .await
            .unwrap();
        request(&mut peer, 7, 0x1804).await;
        peer.write_all(&response(7, 0, 0, &[(0x3814, &[])]))
            .await
            .unwrap();
        closed(&mut peer).await;
    });
    let report = database
        .close_result(execution.current_result().unwrap(), deadline())
        .await
        .unwrap();
    assert_eq!(report.released(), (1, 1, 0));
    assert_eq!(report.acknowledged_exchanges(), 1);
    assert_eq!(report.step_count(), 1);
    assert_eq!(report.step(0).unwrap().kind, CleanupKind::Cursor);
    assert_eq!(
        report.step(0).unwrap().state,
        CleanupStepState::Acknowledged
    );
    assert_eq!(
        database
            .start_fetch(
                execution.current_result().unwrap(),
                NonZeroU32::new(1).unwrap()
            )
            .unwrap_err()
            .cause(),
        DatabaseFailureCause::Local(Kind::StaleResource)
    );
    assert_eq!(
        database
            .next_result(execution.token().unwrap(), deadline())
            .await
            .unwrap_err()
            .cause(),
        DatabaseFailureCause::Local(Kind::StaleResource)
    );
    assert_eq!(
        execution.outcome(),
        ExecutionOutcome::Results { advertised: None }
    );
    database
        .start_execute(&statement, &[])
        .unwrap()
        .run(deadline())
        .await
        .unwrap();
    drop(database);
    host.await.unwrap();
    assert!(
        matches!(report.step(0).unwrap().diagnostics.unwrap().record(0),Some(DiagnosticRef::Sqlca(sqlca))if sqlca.sql_code()==Some(12))
    );
}

#[tokio::test]
async fn cursor_closed_receipt_has_no_new_wire_ack_and_statement_id_waits_for_stored_cleanup() {
    let (mut database, statement, execution, mut peer) = query(options(), fields(&[0xf0])).await;
    let host = tokio::spawn(async move {
        request(&mut peer, 6, 0x180b).await;
        peer.write_all(&response(6, 2, 700, &[(0x380e, &data(&[0], &[42]))]))
            .await
            .unwrap();
        let rpb = request(&mut peer, 7, 0x1d02).await;
        assert_eq!(&rpb[28..32], &[0, 1, 0, 1]);
        peer.write_all(&response(7, 0, 0, &[])).await.unwrap();
        request(&mut peer, 8, 0x1f01).await;
        peer.write_all(&response(8, 0, 0, &[(0x3807, &full_sqlca(12))]))
            .await
            .unwrap();
        let create = request(&mut peer, 9, 0x1d00).await;
        assert_eq!(&create[28..32], &[0, 1, 0, 1]);
        peer.write_all(&response(9, 0, 0, &[])).await.unwrap();
        request(&mut peer, 10, 0x1803).await;
        peer.write_all(&response(10, 0, 0, &[(0x380d, &[])]))
            .await
            .unwrap();
        closed(&mut peer).await;
    });
    let batch = database
        .start_fetch(
            execution.current_result().unwrap(),
            NonZeroU32::new(1).unwrap(),
        )
        .unwrap()
        .run(deadline())
        .await
        .unwrap();
    assert_eq!(batch.state(), FetchState::CursorClosed);
    let report = database
        .close_result(execution.current_result().unwrap(), deadline())
        .await
        .unwrap();
    assert_eq!(report.step_count(), 1);
    assert_eq!(report.step(0).unwrap().state, CleanupStepState::KnownGone);
    assert!(report.step(0).unwrap().diagnostics.is_none());
    assert_eq!(report.acknowledged_exchanges(), 0);
    assert_eq!(report.released(), (1, 1, 0));
    let statement_report = database
        .close_statement(&statement, deadline())
        .await
        .unwrap();
    assert_eq!(statement_report.step_count(), 2);
    assert_eq!(
        statement_report.step(0).unwrap().kind,
        CleanupKind::ParameterBlock
    );
    assert_eq!(
        statement_report.step(1).unwrap().kind,
        CleanupKind::StoredResults
    );
    assert_eq!(statement_report.released(), (0, 0, 1));
    assert_eq!(
        database.statement_metadata(&statement).unwrap_err().kind(),
        Kind::StaleResource
    );
    database
        .prepare(sql(), StatementKind::Query, deadline())
        .await
        .unwrap();
    drop(database);
    host.await.unwrap();
    assert_eq!(batch.row_count(), 1);
}

#[tokio::test]
async fn full_statement_cleanup_orders_cursor_descriptor_rpb_stored_before_reclaiming_all_local_owners()
 {
    let (mut database, statement, execution, mut peer) = active_parameter_query().await;
    let host = tokio::spawn(async move {
        for (correlation, function) in [(7, 0x180a), (8, 0x1e01), (9, 0x1d02), (10, 0x1f01)] {
            let frame = request(&mut peer, correlation, function).await;
            assert_eq!(&frame[20..24], &0x80000000u32.to_be_bytes());
            assert_eq!(&frame[28..32], &[0, 1, 0, 1]);
            if function == 0x180a {
                close_wire(&frame, 0xf0);
            }
            if function == 0x1e01 {
                assert_eq!(&frame[36..38], &[0, 1]);
            }
            peer.write_all(&response(
                correlation,
                0,
                0,
                &[(0x3807, &full_sqlca(correlation as i32))],
            ))
            .await
            .unwrap();
        }
        closed(&mut peer).await;
    });
    let report = database
        .close_statement(&statement, deadline())
        .await
        .unwrap();
    assert_eq!(report.released(), (1, 1, 1));
    assert_eq!(report.acknowledged_exchanges(), 4);
    assert_eq!(
        (0..4)
            .map(|i| report.step(i).unwrap().kind)
            .collect::<Vec<_>>(),
        vec![
            CleanupKind::Cursor,
            CleanupKind::Descriptor,
            CleanupKind::ParameterBlock,
            CleanupKind::StoredResults
        ]
    );
    assert_eq!(
        database.statement_metadata(&statement).unwrap_err().kind(),
        Kind::StaleResource
    );
    assert_eq!(
        database
            .start_fetch(
                execution.current_result().unwrap(),
                NonZeroU32::new(1).unwrap()
            )
            .unwrap_err()
            .cause(),
        DatabaseFailureCause::Local(Kind::StaleResource)
    );
    drop(database);
    host.await.unwrap();
    for index in 0..4 {
        assert!(report.step(index).unwrap().diagnostics.is_some());
    }
}

#[tokio::test]
async fn close_all_finds_dropped_capabilities_and_preflight_rejects_whole_oversized_plan_without_splitting()
 {
    for frame_cap in [6, 64] {
        let mut settings = DatabaseLimits::default().settings();
        settings.set(Resource::OperationFrames, frame_cap);
        let options = DatabaseOptions::new(
            1208,
            DatabaseLimits::new(settings).unwrap(),
            crate::database::attributes::CommitmentControl::ReadCommitted,
        )
        .unwrap();
        let (mut database, first, mut peer) =
            prepared(options, 0x0007_0500, StatementKind::Query, vec![], false).await;
        drop(first);
        let host = tokio::spawn(async move {
            let create = request(&mut peer, 5, 0x1d00).await;
            assert_eq!(&create[28..32], &[0, 2, 0, 2]);
            peer.write_all(&response(5, 0, 0, &[])).await.unwrap();
            request(&mut peer, 6, 0x1803).await;
            peer.write_all(&response(6, 0, 0, &[(0x380d, &[])]))
                .await
                .unwrap();
            if frame_cap == 64 {
                for (correlation, function, id) in [
                    (7, 0x1d02, 1u8),
                    (8, 0x1f01, 1),
                    (9, 0x1d02, 2),
                    (10, 0x1f01, 2),
                ] {
                    let frame = request(&mut peer, correlation, function).await;
                    assert_eq!(&frame[28..32], &[0, id, 0, id]);
                    peer.write_all(&response(correlation, 0, 0, &[]))
                        .await
                        .unwrap();
                }
            }
            closed(&mut peer).await;
        });
        let second = database
            .prepare(sql(), StatementKind::Call, deadline())
            .await
            .unwrap();
        drop(second);
        let result = database.close_all(deadline()).await;
        if frame_cap == 64 {
            let report = result.unwrap();
            assert_eq!(report.released(), (0, 0, 2));
            assert_eq!(report.acknowledged_exchanges(), 4);
            assert_eq!(
                database.close_all(deadline()).await.unwrap().step_count(),
                0
            );
        } else {
            let failure = result.unwrap_err();
            assert_eq!(
                failure.failure().cause(),
                DatabaseFailureCause::Local(Kind::Limit)
            );
            assert_eq!(
                failure.failure().connection_state(),
                ConversationState::Ready
            );
            assert!(failure.partial().is_none());
        }
        drop(database);
        host.await.unwrap();
    }
}

#[tokio::test]
async fn every_cleanup_failure_preserves_prior_acknowledgements_last_diagnostics_and_nonreuse() {
    for fail_index in 0..4 {
        let (mut database, statement, _execution, mut peer) = active_parameter_query().await;
        let host = tokio::spawn(async move {
            let functions = [0x180a, 0x1e01, 0x1d02, 0x1f01];
            for (index, function) in functions.into_iter().enumerate() {
                let correlation = 7 + index as u32;
                request(&mut peer, correlation, function).await;
                let failing = index == fail_index;
                peer.write_all(&response(
                    correlation,
                    if failing { 7 } else { 0 },
                    if failing { -704 } else { 0 },
                    &[(0x3807, &full_sqlca(if failing { -704 } else { 12 }))],
                ))
                .await
                .unwrap();
                if failing {
                    break;
                }
            }
            closed(&mut peer).await;
        });
        let failure = database
            .close_statement(&statement, deadline())
            .await
            .unwrap_err();
        assert_eq!(failure.failure().cause(), DatabaseFailureCause::SqlRejected);
        assert_eq!(failure.failure().delivery(), Delivery::ReplyReceived);
        assert_eq!(failure.failure().completed_exchanges(), fail_index as u32);
        assert_eq!(
            failure.failure().connection_state(),
            ConversationState::Closed
        );
        assert!(failure.failure().cleanup().local_closed());
        assert_eq!(failure.failure().cleanup().remote(), RemoteCleanup::Unknown);
        let receipt = failure.partial().unwrap();
        assert_eq!(receipt.released(), (0, 0, 0));
        assert_eq!(receipt.acknowledged_exchanges(), fail_index as u32);
        for index in 0..fail_index {
            assert_eq!(
                receipt.step(index).unwrap().state,
                CleanupStepState::Acknowledged
            );
            assert!(receipt.step(index).unwrap().diagnostics.is_some());
        }
        assert_eq!(
            database
                .prepare(sql(), StatementKind::Query, deadline())
                .await
                .unwrap_err()
                .connection_state(),
            ConversationState::Closed
        );
        assert_eq!(
            database
                .close_statement(&statement, deadline())
                .await
                .unwrap_err()
                .failure()
                .connection_state(),
            ConversationState::Closed
        );
        let close = database.close(deadline()).await.unwrap();
        assert_eq!(close.delivery(), Delivery::NotSent);
        assert_eq!(close.remote(), RemoteCleanup::Unknown);
        host.await.unwrap();
        assert!(
            matches!(failure.failure().diagnostics().unwrap().record(0),Some(DiagnosticRef::Sqlca(sqlca))if sqlca.sql_code()==Some(-704))
        );
    }
}

#[tokio::test]
async fn owner_stale_and_unknown_cleanup_cp_refusals_do_not_emit_followup_requests() {
    let (mut database, statement, mut peer) =
        prepared(options(), 0x0007_0500, StatementKind::Query, vec![], false).await;
    let (other, foreign, mut other_peer) =
        prepared(options(), 0x0007_0500, StatementKind::Query, vec![], false).await;
    let foreign_failure = database
        .close_statement(&foreign, deadline())
        .await
        .unwrap_err();
    assert_eq!(
        foreign_failure.failure().cause(),
        DatabaseFailureCause::Local(Kind::WrongOwner)
    );
    assert_eq!(
        foreign_failure.failure().connection_state(),
        ConversationState::Ready
    );
    let host = tokio::spawn(async move {
        request(&mut peer, 5, 0x1d02).await;
        peer.write_all(&response(
            5,
            0,
            0,
            &[(0x3807, &full_sqlca(12)), (0x7ffe, &[])],
        ))
        .await
        .unwrap();
        closed(&mut peer).await;
    });
    let failure = database
        .close_statement(&statement, deadline())
        .await
        .unwrap_err();
    assert_eq!(
        failure.failure().cause(),
        DatabaseFailureCause::Local(Kind::UnsupportedCapability)
    );
    assert!(failure.failure().diagnostics().is_some());
    assert_eq!(failure.partial().unwrap().acknowledged_exchanges(), 0);
    drop(database);
    host.await.unwrap();
    drop(other);
    closed(&mut other_peer).await;
}

#[tokio::test]
async fn cleanup_cancellation_timeout_and_last_request_progress_close_the_real_socket_with_database_alive()
 {
    for cancel in [false, true] {
        let (mut database, statement, _execution, mut peer) = active_parameter_query().await;
        let (sent_tx, sent_rx) = tokio::sync::oneshot::channel();
        let host = tokio::spawn(async move {
            request(&mut peer, 7, 0x180a).await;
            peer.write_all(&response(7, 0, 0, &[(0x3807, &full_sqlca(12))]))
                .await
                .unwrap();
            request(&mut peer, 8, 0x1e01).await;
            sent_tx.send(()).unwrap();
            closed(&mut peer).await;
        });
        if cancel {
            let future = database.close_statement(&statement, deadline());
            tokio::pin!(future);
            tokio::select! {_=sent_rx=>{},reply=&mut future=>panic!("unexpected cleanup: {reply:?}")}
        } else {
            let failure = database
                .close_statement(
                    &statement,
                    Deadline::after(Duration::from_millis(100)).unwrap(),
                )
                .await
                .unwrap_err();
            assert_eq!(
                failure.failure().cause(),
                DatabaseFailureCause::Transport(ClientErrorKind::Timeout)
            );
            assert_eq!(failure.failure().delivery(), Delivery::PossiblySent);
            assert_eq!(failure.failure().completed_exchanges(), 1);
            assert_eq!(failure.partial().unwrap().acknowledged_exchanges(), 1);
            assert!(
                failure
                    .partial()
                    .unwrap()
                    .step(0)
                    .unwrap()
                    .diagnostics
                    .is_some()
            );
        }
        host.await.unwrap();
        assert_eq!(
            database
                .close_all(deadline())
                .await
                .unwrap_err()
                .failure()
                .connection_state(),
            ConversationState::Closed
        );
    }
}

#[tokio::test]
async fn endjob_close_is_separate_bounded_and_has_no_cleanup_or_transaction_acknowledgement() {
    for expired in [false, true] {
        let (database, _statement, mut peer) =
            prepared(options(), 0x0007_0500, StatementKind::Query, vec![], false).await;
        let deadline = if expired {
            let value = Deadline::after(Duration::from_millis(1)).unwrap();
            tokio::time::sleep(Duration::from_millis(5)).await;
            value
        } else {
            deadline()
        };
        let host = tokio::spawn(async move {
            if !expired {
                let close = request(&mut peer, 0, 0x1fff).await;
                assert_eq!(close.len(), 40);
                assert!(close[20..].iter().all(|byte| *byte == 0));
            }
            closed(&mut peer).await;
        });
        let result = database.close(deadline).await;
        if expired {
            let failure = result.unwrap_err();
            assert_eq!(
                failure.cause(),
                DatabaseFailureCause::Transport(ClientErrorKind::Timeout)
            );
            assert_eq!(failure.delivery(), Delivery::NotSent);
            assert!(failure.cleanup().local_closed());
            assert_eq!(failure.cleanup().remote(), RemoteCleanup::Unknown);
        } else {
            let closed = result.unwrap();
            assert!(closed.local_closed());
            assert_eq!(closed.remote(), RemoteCleanup::Unknown);
            assert_eq!(closed.delivery(), Delivery::PossiblySent);
        }
        host.await.unwrap();
    }
}
