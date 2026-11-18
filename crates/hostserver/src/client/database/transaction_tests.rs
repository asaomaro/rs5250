//! Owned peers independently check the pre-boundary ordering and unchanged absolute deadline.
use super::{
    cleanup_tests::close_wire,
    execute_tests::prepared,
    lob_tests::{free_request, output_database},
    open_tests::{closed, deadline, options, request},
    statement_tests::{full_sqlca, response},
    *,
};
use crate::{
    client::{ClientErrorKind, Delivery},
    database::{
        attributes::CommitmentControl,
        error::DatabaseErrorKind as Kind,
        limits::{DatabaseLimits, Resource},
        request::{StatementKind, Transaction},
    },
};
use std::{num::NonZeroU32, time::Duration};
use tokio::io::AsyncWriteExt;

fn boundary_request(frame: &[u8], transaction: Transaction) {
    let ors = match transaction {
        Transaction::Commit => 0x8200_0000u32,
        Transaction::Rollback => 0x8000_0000u32,
    };
    assert_eq!(&frame[20..24], &ors.to_be_bytes());
    assert_eq!(&frame[28..32], &[0, 0, 0, 0]);
    assert_eq!(&frame[36..38], &[0, 0]);
    assert_eq!(&frame[40..], &[0, 0, 0, 7, 0x38, 0x0f, 0]);
}

#[tokio::test]
async fn hold_free_boundaries_follow_locator_cursor_and_statement_cleanup() {
    for (transaction, function) in [
        (Transaction::Commit, 0x1807),
        (Transaction::Rollback, 0x1808),
    ] {
        let (mut db, execution, batch, mut peer) = output_database().await;
        let Some(ResultCell::Lob(token)) = batch.cell(0, 0) else {
            panic!("admitted locator")
        };
        let host = tokio::spawn(async move {
            free_request(&request(&mut peer, 7, 0x1819).await, -91);
            peer.write_all(&response(7, 0, 0, &[])).await.unwrap();
            close_wire(&request(&mut peer, 8, 0x180a).await, 0xf0);
            peer.write_all(&response(8, 0, 0, &[])).await.unwrap();
            for (correlation, id) in [(9, 0x1d02), (10, 0x1f01)] {
                request(&mut peer, correlation, id).await;
                peer.write_all(&response(correlation, 0, 0, &[]))
                    .await
                    .unwrap();
            }
            boundary_request(&request(&mut peer, 11, function).await, transaction);
            peer.write_all(&response(11, 0, 0, &[(0x3807, &full_sqlca(0))]))
                .await
                .unwrap();
            closed(&mut peer).await;
        });
        let receipt = match transaction {
            Transaction::Commit => db.commit(deadline()).await.unwrap(),
            Transaction::Rollback => db.rollback(deadline()).await.unwrap(),
        };
        assert_eq!(receipt.operation(), transaction);
        assert_eq!(receipt.diagnostics().record_count(), 1);
        let cleanup = receipt.invalidated().cleanup();
        assert_eq!(cleanup.released(), (1, 1, 1));
        assert_eq!(cleanup.released_locators(), 1);
        assert_eq!(cleanup.acknowledged_exchanges(), 4);
        let stale = db
            .lob_length(LobTokenRef::Output(token), deadline())
            .await
            .unwrap_err();
        assert_eq!(
            stale.cause(),
            DatabaseFailureCause::Local(Kind::StaleResource)
        );
        let stale = db
            .start_fetch(execution.current_result().unwrap(), NonZeroU32::MIN)
            .unwrap_err();
        assert_eq!(
            stale.cause(),
            DatabaseFailureCause::Local(Kind::StaleResource)
        );
        drop(db);
        host.await.unwrap();
    }
}

#[tokio::test]
async fn uncertain_cleanup_stops_before_commit_and_retains_earlier_acknowledgment() {
    let (mut db, _, mut peer) =
        prepared(options(), 0x0007_0500, StatementKind::Change, vec![], false).await;
    let host = tokio::spawn(async move {
        request(&mut peer, 5, 0x1d02).await;
        peer.write_all(&response(5, 0, 0, &[(0x3807, &full_sqlca(0))]))
            .await
            .unwrap();
        request(&mut peer, 6, 0x1f01).await;
        peer.write_all(&response(6, 7, -401, &[(0x3807, &full_sqlca(-401))]))
            .await
            .unwrap();
        closed(&mut peer).await;
    });
    let failure = db.commit(deadline()).await.unwrap_err();
    let cause = failure.failure();
    assert_eq!(cause.stage(), DatabaseStage::DeleteStoredResults);
    assert_eq!(cause.cause(), DatabaseFailureCause::SqlRejected);
    assert_eq!(cause.completed_exchanges(), 1);
    assert_eq!(cause.connection_state(), ConversationState::Closed);
    assert_eq!(cause.diagnostics().unwrap().return_code(), -401);
    let cleanup = failure.cleanup().unwrap();
    assert_eq!(cleanup.released(), (0, 0, 0));
    assert_eq!(cleanup.acknowledged_exchanges(), 1);
    assert_eq!(
        cleanup.step(0).unwrap().diagnostics.unwrap().record_count(),
        1
    );
    assert_eq!(cleanup.step(1).unwrap().state, CleanupStepState::Pending);
    host.await.unwrap();
    assert!(!db.framed.is_open());
}

#[tokio::test]
async fn boundary_rejection_keeps_completed_pre_boundary_cleanup() {
    for unknown in [false, true] {
        let (mut db, _, mut peer) =
            prepared(options(), 0x0007_0500, StatementKind::Change, vec![], false).await;
        let host = tokio::spawn(async move {
            for (correlation, id) in [(5, 0x1d02), (6, 0x1f01)] {
                request(&mut peer, correlation, id).await;
                peer.write_all(&response(correlation, 0, 0, &[]))
                    .await
                    .unwrap();
            }
            boundary_request(&request(&mut peer, 7, 0x1808).await, Transaction::Rollback);
            let raw = if unknown {
                response(7, 0, 0, &[(0x38ff, &[1, 2]), (0x3807, &full_sqlca(0))])
            } else {
                response(7, 7, -401, &[(0x3807, &full_sqlca(-401))])
            };
            peer.write_all(&raw).await.unwrap();
            closed(&mut peer).await;
        });
        let failure = db.rollback(deadline()).await.unwrap_err();
        let cause = failure.failure();
        assert_eq!(cause.stage(), DatabaseStage::Rollback);
        assert_eq!(cause.delivery(), Delivery::ReplyReceived);
        assert_eq!(cause.completed_exchanges(), 2);
        assert_eq!(cause.connection_state(), ConversationState::Closed);
        assert_eq!(cause.diagnostics().unwrap().record_count(), 1);
        assert_eq!(
            cause.completion(),
            if unknown {
                BusinessCompletion::Unknown
            } else {
                BusinessCompletion::Rejected
            }
        );
        assert_eq!(failure.cleanup().unwrap().released(), (0, 0, 1));
        assert_eq!(failure.cleanup().unwrap().acknowledged_exchanges(), 2);
        host.await.unwrap();
        assert!(!db.framed.is_open());
    }
}

#[tokio::test]
async fn boundary_preflight_does_not_start_when_cleanup_and_boundary_cannot_both_fit() {
    let mut settings = DatabaseLimits::default().settings();
    settings.set(Resource::OperationFrames, 5);
    let options = DatabaseOptions::new(
        1208,
        DatabaseLimits::new(settings).unwrap(),
        CommitmentControl::ReadCommitted,
    )
    .unwrap();
    let (mut db, _, mut peer) =
        prepared(options, 0x0007_0500, StatementKind::Change, vec![], false).await;
    let host = tokio::spawn(async move {
        for (correlation, id) in [(5, 0x1d02), (6, 0x1f01)] {
            request(&mut peer, correlation, id).await;
            peer.write_all(&response(correlation, 0, 0, &[]))
                .await
                .unwrap();
        }
        closed(&mut peer).await;
    });
    let failure = db.commit(deadline()).await.unwrap_err();
    assert_eq!(
        failure.failure().cause(),
        DatabaseFailureCause::Local(Kind::Limit)
    );
    assert_eq!(failure.failure().delivery(), Delivery::NotSent);
    assert_eq!(
        failure.failure().connection_state(),
        ConversationState::Ready
    );
    assert!(failure.cleanup().is_none());
    assert_eq!(
        db.close_all(deadline()).await.unwrap().released(),
        (0, 0, 1)
    );
    drop(db);
    host.await.unwrap();
}

#[tokio::test]
async fn boundary_after_cleanup_keeps_the_initial_deadline_and_drop_closes_after_send() {
    for abandon in [false, true] {
        let (mut db, _, mut peer) =
            prepared(options(), 0x0007_0500, StatementKind::Change, vec![], false).await;
        let (sent, observe) = tokio::sync::oneshot::channel();
        let host = tokio::spawn(async move {
            request(&mut peer, 5, 0x1d02).await;
            if !abandon {
                tokio::time::sleep(Duration::from_millis(350)).await;
            }
            peer.write_all(&response(5, 0, 0, &[])).await.unwrap();
            request(&mut peer, 6, 0x1f01).await;
            peer.write_all(&response(6, 0, 0, &[])).await.unwrap();
            boundary_request(&request(&mut peer, 7, 0x1807).await, Transaction::Commit);
            sent.send(()).unwrap();
            if !abandon {
                tokio::time::sleep(Duration::from_millis(400)).await;
                let _ = peer.write_all(&response(7, 0, 0, &[])).await;
            }
            closed(&mut peer).await;
        });
        let deadline = if abandon {
            deadline()
        } else {
            Deadline::after(Duration::from_millis(600)).unwrap()
        };
        let mut future = Box::pin(db.commit(deadline));
        if abandon {
            tokio::select! {
                result = &mut future => panic!("commit returned before the peer sent an acknowledgment: {result:?}"),
                observed = observe => observed.unwrap(),
            }
            drop(future);
        } else {
            let (result, observed) = tokio::join!(future, observe);
            observed.unwrap();
            let failure = result.unwrap_err();
            assert_eq!(
                failure.failure().cause(),
                DatabaseFailureCause::Transport(ClientErrorKind::Timeout)
            );
            assert_eq!(failure.failure().stage(), DatabaseStage::Commit);
            assert_eq!(failure.failure().delivery(), Delivery::PossiblySent);
            assert_eq!(failure.failure().completed_exchanges(), 2);
            assert_eq!(failure.cleanup().unwrap().released(), (0, 0, 1));
        }
        assert!(!db.framed.is_open());
        host.await.unwrap();
    }
}

fn manual_options() -> DatabaseOptions {
    options().with_transaction(false, CommitmentControl::ReadCommitted)
}

fn settings_request(frame: &[u8], auto_flag: u8, parser_value: i16) {
    let parameters = super::open_tests::attribute_parameters(frame);
    assert_eq!(parameters.len(), 2);
    assert!(parameters.contains(&(0x3824, vec![auto_flag])));
    assert!(parameters.contains(&(0x380e, parser_value.to_be_bytes().to_vec())));
}

fn settings_attributes(isolation: i16) -> Vec<u8> {
    let mut attrs = super::open_tests::server_attributes(true, "V7R5M00005");
    attrs[16..18].copy_from_slice(&isolation.to_be_bytes());
    attrs
}

#[tokio::test]
async fn inactive_manual_setting_change_uses_set_and_fresh_confirmation_without_commit() {
    let (mut db, mut peer) =
        super::statement_tests::opened_database(manual_options(), 0x0007_0500).await;
    let host = tokio::spawn(async move {
        for (start, flag, parser) in [(3, 0xe8, 3), (5, 0xd5, 2)] {
            settings_request(&request(&mut peer, start, 0x1f80).await, flag, parser);
            peer.write_all(&response(start, 0, 0, &[])).await.unwrap();
            request(&mut peer, start + 1, 0x1f81).await;
            peer.write_all(&response(
                start + 1,
                0,
                0,
                &[(0x3804, &settings_attributes(parser))],
            ))
            .await
            .unwrap();
        }
        closed(&mut peer).await;
    });
    for (settings, parser) in [
        (
            TransactionOptions::new(true, CommitmentControl::RepeatableRead),
            3,
        ),
        (
            TransactionOptions::new(false, CommitmentControl::ReadUncommitted),
            2,
        ),
    ] {
        let receipt = db.set_transaction(settings, deadline()).await.unwrap();
        assert_eq!(receipt.options(), settings);
        assert!(receipt.commit_diagnostics().is_none());
        assert_eq!(receipt.attribute_diagnostics()[0].return_code(), 0);
        assert_eq!(receipt.invalidated().cleanup().released(), (0, 0, 0));
        assert_eq!(db.transaction_options(), settings);
        assert_eq!(
            db.attributes().record(0).unwrap().parser_options()[7],
            parser
        );
    }
    drop(db);
    host.await.unwrap();
}

#[tokio::test]
async fn active_manual_to_auto_commits_before_settings_and_keeps_partial_receipts() {
    for failure_stage in [
        None,
        Some(DatabaseStage::SetAttributes),
        Some(DatabaseStage::RetrieveAttributes),
    ] {
        let (mut db, stmt, mut peer) = prepared(
            manual_options(),
            0x0007_0500,
            StatementKind::Change,
            vec![],
            false,
        )
        .await;
        let host = tokio::spawn(async move {
            request(&mut peer, 5, 0x1805).await;
            peer.write_all(&response(5, 0, 0, &[(0x3807, &full_sqlca(0))]))
                .await
                .unwrap();
            for (correlation, id) in [(6, 0x1d02), (7, 0x1f01)] {
                request(&mut peer, correlation, id).await;
                peer.write_all(&response(correlation, 0, 0, &[]))
                    .await
                    .unwrap();
            }
            boundary_request(&request(&mut peer, 8, 0x1807).await, Transaction::Commit);
            peer.write_all(&response(8, 0, 0, &[(0x3807, &full_sqlca(0))]))
                .await
                .unwrap();
            settings_request(&request(&mut peer, 9, 0x1f80).await, 0xe8, 4);
            if failure_stage == Some(DatabaseStage::SetAttributes) {
                peer.write_all(&response(9, 7, -704, &[(0x3807, &full_sqlca(-704))]))
                    .await
                    .unwrap();
            } else {
                peer.write_all(&response(9, 0, 0, &[(0x3807, &full_sqlca(0))]))
                    .await
                    .unwrap();
                request(&mut peer, 10, 0x1f81).await;
                let parser = if failure_stage.is_some() { 1 } else { 4 };
                peer.write_all(&response(
                    10,
                    0,
                    0,
                    &[(0x3804, &settings_attributes(parser))],
                ))
                .await
                .unwrap();
            }
            closed(&mut peer).await;
        });
        db.start_execute(&stmt, &[])
            .unwrap()
            .run(deadline())
            .await
            .unwrap();
        assert!(db.manual_transaction_active);
        let settings = TransactionOptions::new(true, CommitmentControl::Serializable);
        let result = db.set_transaction(settings, deadline()).await;
        if let Some(stage) = failure_stage {
            let failure = result.unwrap_err();
            assert_eq!(failure.failure().stage(), stage);
            assert_eq!(failure.failure().delivery(), Delivery::ReplyReceived);
            assert_eq!(
                failure.failure().connection_state(),
                ConversationState::Closed
            );
            assert_eq!(
                failure.failure().completed_exchanges(),
                if stage == DatabaseStage::SetAttributes {
                    3
                } else {
                    4
                }
            );
            assert_eq!(failure.cleanup().unwrap().released(), (0, 0, 1));
            assert_eq!(failure.commit_diagnostics().unwrap().record_count(), 1);
            assert_eq!(
                failure.settings_diagnostics().is_some(),
                stage == DatabaseStage::RetrieveAttributes
            );
            assert_eq!(
                db.transaction_options(),
                TransactionOptions::new(false, CommitmentControl::ReadCommitted)
            );
            assert!(failure.failure().diagnostics().is_some());
            assert!(!db.framed.is_open());
        } else {
            let receipt = result.unwrap();
            assert_eq!(receipt.commit_diagnostics().unwrap().record_count(), 1);
            assert_eq!(receipt.attribute_diagnostics()[0].record_count(), 1);
            assert_eq!(receipt.invalidated().cleanup().released(), (0, 0, 1));
            assert_eq!(db.transaction_options(), settings);
            assert_eq!(db.attributes().record(0).unwrap().parser_options()[7], 4);
            assert!(!db.manual_transaction_active);
        }
        drop(db);
        host.await.unwrap();
    }
}

#[tokio::test]
async fn an_explicit_boundary_ends_manual_activity_before_enabling_auto_commit() {
    let (mut db, stmt, mut peer) = prepared(
        manual_options(),
        0x0007_0500,
        StatementKind::Change,
        vec![],
        false,
    )
    .await;
    let host = tokio::spawn(async move {
        request(&mut peer, 5, 0x1805).await;
        peer.write_all(&response(5, 0, 0, &[(0x3807, &full_sqlca(0))]))
            .await
            .unwrap();
        for (correlation, id) in [(6, 0x1d02), (7, 0x1f01)] {
            request(&mut peer, correlation, id).await;
            peer.write_all(&response(correlation, 0, 0, &[]))
                .await
                .unwrap();
        }
        boundary_request(&request(&mut peer, 8, 0x1808).await, Transaction::Rollback);
        peer.write_all(&response(8, 0, 0, &[])).await.unwrap();
        settings_request(&request(&mut peer, 9, 0x1f80).await, 0xe8, 1);
        peer.write_all(&response(9, 0, 0, &[])).await.unwrap();
        request(&mut peer, 10, 0x1f81).await;
        peer.write_all(&response(10, 0, 0, &[(0x3804, &settings_attributes(1))]))
            .await
            .unwrap();
        closed(&mut peer).await;
    });
    db.start_execute(&stmt, &[])
        .unwrap()
        .run(deadline())
        .await
        .unwrap();
    assert!(db.manual_transaction_active);
    db.rollback(deadline()).await.unwrap();
    assert!(!db.manual_transaction_active);
    let settings = TransactionOptions::new(true, CommitmentControl::ReadCommitted);
    let receipt = db.set_transaction(settings, deadline()).await.unwrap();
    assert!(receipt.commit_diagnostics().is_none());
    assert_eq!(db.transaction_options(), settings);
    drop(db);
    host.await.unwrap();
}

#[tokio::test]
async fn active_change_rejects_an_over_budget_plan_before_any_cleanup() {
    let mut limits = DatabaseLimits::default().settings();
    limits.set(Resource::OperationFrames, 9);
    let options = DatabaseOptions::new(
        1208,
        DatabaseLimits::new(limits).unwrap(),
        CommitmentControl::ReadCommitted,
    )
    .unwrap()
    .with_transaction(false, CommitmentControl::ReadCommitted);
    let (mut db, stmt, mut peer) =
        prepared(options, 0x0007_0500, StatementKind::Change, vec![], false).await;
    let host = tokio::spawn(async move {
        request(&mut peer, 5, 0x1805).await;
        peer.write_all(&response(5, 0, 0, &[(0x3807, &full_sqlca(0))]))
            .await
            .unwrap();
        for (correlation, id) in [(6, 0x1d02), (7, 0x1f01)] {
            request(&mut peer, correlation, id).await;
            peer.write_all(&response(correlation, 0, 0, &[]))
                .await
                .unwrap();
        }
        boundary_request(&request(&mut peer, 8, 0x1807).await, Transaction::Commit);
        peer.write_all(&response(8, 0, 0, &[])).await.unwrap();
        closed(&mut peer).await;
    });
    db.start_execute(&stmt, &[])
        .unwrap()
        .run(deadline())
        .await
        .unwrap();
    let settings = TransactionOptions::new(true, CommitmentControl::ReadCommitted);
    let failure = db.set_transaction(settings, deadline()).await.unwrap_err();
    assert_eq!(
        failure.failure().cause(),
        DatabaseFailureCause::Local(Kind::Limit)
    );
    assert_eq!(failure.failure().delivery(), Delivery::NotSent);
    assert_eq!(
        failure.failure().connection_state(),
        ConversationState::Ready
    );
    assert!(failure.cleanup().is_none());
    assert!(db.manual_transaction_active);
    assert!(!db.transaction_options().auto_commit());
    assert_eq!(
        db.commit(deadline())
            .await
            .unwrap()
            .invalidated()
            .cleanup()
            .released(),
        (0, 0, 1)
    );
    drop(db);
    host.await.unwrap();
}
