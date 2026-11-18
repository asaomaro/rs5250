//! Owned target and control sockets use barriers for ordering and the clock only for deadlines.
use super::{CancelFailure, CancelOutcome, ControlCloseOutcome, JOB_BYTES, tests::open_target};
use crate::client::database::{
    execute_tests::{fields, sql, sqlca, value},
    open_tests::{closed, connected_as, deadline, reply, request, server_attributes},
    statement_tests::response,
};
use crate::{
    client::{
        ClientErrorKind, Connection, Delivery, PreparedContext,
        database::{
            BusinessCompletion, ConversationState, Database, DatabaseFailureCause, DatabaseStage,
            Deadline, Execution, ExecutionOutcome, StatementToken, UpdateCount,
        },
    },
    database::{binding::Binding, error::DatabaseErrorKind as Kind, request::StatementKind},
    handshake::Service,
};
use std::{net::Ipv4Addr, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    sync::oneshot,
};

const WAIT: Duration = Duration::from_secs(3);

async fn control(
    context: Arc<PreparedContext>,
    stall_after: Option<usize>,
) -> (Connection, TcpStream) {
    connected_as(
        0x0007_0500,
        512,
        stall_after,
        Service::Database,
        Ipv4Addr::LOCALHOST.into(),
        context,
    )
    .await
}

async fn target(
    context: Arc<PreparedContext>,
    kind: StatementKind,
    markers: &[u8],
) -> (Database, StatementToken, TcpStream) {
    let (mut db, mut peer) = open_target(context, "V7R5M00005", [0xc1; JOB_BYTES]).await;
    let host = async {
        request(&mut peer, 3, 0x1d00).await;
        peer.write_all(&reply(3, 0, 0, None, None)).await.unwrap();
        request(&mut peer, 4, 0x1803).await;
        peer.write_all(&response(4, 0, 0, &[(0x380d, markers)]))
            .await
            .unwrap();
    };
    let (statement, ()) = tokio::join!(db.prepare(sql(), kind, deadline()), host);
    (db, statement.unwrap(), peer)
}

async fn control_attributes(peer: &mut TcpStream) {
    let attributes = server_attributes(true, "V7R5M00005");
    peer.write_all(&reply(1, 0, 0, Some(&attributes), None))
        .await
        .unwrap();
}

async fn acknowledged_control_close(peer: &mut TcpStream) {
    peer.write_all(&reply(2, 0, 0, None, None)).await.unwrap();
    request(peer, 0, 0x1fff).await;
    closed(peer).await;
}

async fn barrier(event: oneshot::Receiver<()>) {
    tokio::time::timeout(WAIT, event).await.unwrap().unwrap();
}

async fn change_reply(peer: &mut TcpStream, correlation: u32) {
    peer.write_all(&response(correlation, 0, 0, &[(0x3807, &sqlca(0, 7))]))
        .await
        .unwrap();
}

fn assert_change(execution: Execution) {
    assert_eq!(
        execution.outcome(),
        ExecutionOutcome::Update(UpdateCount::Known(7))
    );
    assert_eq!(
        execution.evidence().completion(),
        BusinessCompletion::Completed
    );
}

fn assert_control_stale(failure: &CancelFailure) {
    assert_eq!(failure.failure().stage(), DatabaseStage::CancelRequest);
    assert_eq!(
        failure.failure().cause(),
        DatabaseFailureCause::Local(Kind::StaleResource)
    );
    assert_eq!(failure.cancel_delivery(), Delivery::NotSent);
    assert!(failure.setup_diagnostics().is_some());
    assert_eq!(
        failure.control_close(),
        ControlCloseOutcome::Closed {
            end_job: Delivery::NotSent
        }
    );
}

#[tokio::test]
async fn original_reply_during_control_setup_refuses_late_cancel_and_preserves_reuse() {
    let context = Arc::new(PreparedContext);
    let (mut db, statement, mut target_peer) =
        target(context.clone(), StatementKind::Change, &[]).await;
    let (control, mut control_peer) = control(context, None).await;
    let mut pending = db.start_execute(&statement, &[]).unwrap();
    let ticket = pending.cancel_ticket().unwrap();
    let (control_sent, control_seen) = oneshot::channel();
    let (setup_release, setup_allowed) = oneshot::channel();
    let remote_control = tokio::spawn(async move {
        request(&mut control_peer, 1, 0x1f80).await;
        control_sent.send(()).unwrap();
        barrier(setup_allowed).await;
        control_attributes(&mut control_peer).await;
        closed(&mut control_peer).await;
    });

    let call = {
        let run = pending.run(deadline());
        tokio::pin!(run);
        tokio::select! {
            _ = request(&mut target_peer, 5, 0x1805) => {},
            outcome = &mut run => panic!("target returned before its reply: {outcome:?}"),
        }
        let call = tokio::spawn(ticket.request(control, deadline()));
        barrier(control_seen).await;
        change_reply(&mut target_peer, 5).await;
        assert_change(run.await.unwrap());
        call
    };
    let failure = db.start_execute(&statement, &[]).unwrap_err();
    assert_eq!(failure.cause(), DatabaseFailureCause::Local(Kind::Busy));
    assert_eq!(failure.delivery(), Delivery::NotSent);
    assert_eq!(failure.connection_state(), ConversationState::Ready);
    setup_release.send(()).unwrap();
    let failure = call.await.unwrap().unwrap_err();
    assert_control_stale(&failure);
    remote_control.await.unwrap();

    let next = db.start_execute(&statement, &[]).unwrap().run(deadline());
    let peer = async {
        request(&mut target_peer, 6, 0x1805).await;
        change_reply(&mut target_peer, 6).await;
    };
    let (outcome, ()) = tokio::join!(next, peer);
    assert_change(outcome.unwrap());
    drop(db);
    closed(&mut target_peer).await;
}

#[tokio::test]
async fn acknowledged_cancel_and_original_sql_result_are_independent_in_both_orders() {
    for control_first in [false, true] {
        let context = Arc::new(PreparedContext);
        let (mut db, statement, mut target_peer) =
            target(context.clone(), StatementKind::Change, &[]).await;
        let (control, mut control_peer) = control(context, None).await;
        let mut pending = db.start_execute(&statement, &[]).unwrap();
        let ticket = pending.cancel_ticket().unwrap();
        let (cancel_sent, cancel_seen) = oneshot::channel();
        let (cancel_release, cancel_allowed) = oneshot::channel();
        let remote_control = tokio::spawn(async move {
            request(&mut control_peer, 1, 0x1f80).await;
            control_attributes(&mut control_peer).await;
            request(&mut control_peer, 2, 0x1818).await;
            cancel_sent.send(()).unwrap();
            barrier(cancel_allowed).await;
            acknowledged_control_close(&mut control_peer).await;
        });

        let call = {
            let run = pending.run(deadline());
            tokio::pin!(run);
            tokio::select! {
                _ = request(&mut target_peer, 5, 0x1805) => {},
                outcome = &mut run => panic!("target returned before either reply: {outcome:?}"),
            }
            let call = tokio::spawn(ticket.request(control, deadline()));
            barrier(cancel_seen).await;
            let call = if control_first {
                cancel_release.send(()).unwrap();
                assert_eq!(
                    call.await.unwrap().unwrap().outcome(),
                    CancelOutcome::CancelRequested
                );
                None
            } else {
                Some((call, cancel_release))
            };
            change_reply(&mut target_peer, 5).await;
            assert_change(run.await.unwrap());
            call
        };
        closed(&mut target_peer).await;
        assert!(!db.framed.is_open());
        let next = db.start_execute(&statement, &[]).unwrap_err();
        assert_eq!(next.cause(), DatabaseFailureCause::Local(Kind::Closed));
        assert_eq!(next.delivery(), Delivery::NotSent);
        if let Some((call, release)) = call {
            assert!(!call.is_finished());
            release.send(()).unwrap();
            assert_eq!(
                call.await.unwrap().unwrap().outcome(),
                CancelOutcome::CancelRequested
            );
        }
        remote_control.await.unwrap();
    }
}

#[tokio::test]
async fn cancelling_during_descriptor_setup_preserves_its_reply_and_blocks_execute_write() {
    let context = Arc::new(PreparedContext);
    let (mut db, statement, mut target_peer) =
        target(context.clone(), StatementKind::Call, &fields(&[0xf0])).await;
    let (control, mut control_peer) = control(context, None).await;
    let value = value();
    let mut pending = db
        .start_execute(&statement, &[Binding::Value(&value)])
        .unwrap();
    let ticket = pending.cancel_ticket().unwrap();
    let host = tokio::spawn(async move {
        request(&mut control_peer, 1, 0x1f80).await;
        control_attributes(&mut control_peer).await;
        request(&mut control_peer, 2, 0x1818).await;
        acknowledged_control_close(&mut control_peer).await;
    });
    {
        let run = pending.run(deadline());
        tokio::pin!(run);
        tokio::select! {
            _ = request(&mut target_peer, 5, 0x1e00) => {},
            outcome = &mut run => panic!("descriptor returned before its reply: {outcome:?}"),
        }
        assert_eq!(
            ticket.request(control, deadline()).await.unwrap().outcome(),
            CancelOutcome::CancelRequested
        );
        target_peer
            .write_all(&reply(5, 0, 0, None, None))
            .await
            .unwrap();
        let failure = run.await.unwrap_err();
        assert_eq!(failure.failure().stage(), DatabaseStage::Execute);
        assert_eq!(failure.failure().delivery(), Delivery::NotSent);
        assert_eq!(failure.failure().completed_exchanges(), 1);
        assert!(failure.partial().descriptor_diagnostics().is_some());
    }
    closed(&mut target_peer).await;
    host.await.unwrap();
}

fn control_setup_size(db: &Database) -> usize {
    use crate::database::limits::{RetainedLedger, WorkBudget};
    let limits = db.options().limits();
    let ledger = RetainedLedger::new(limits);
    let mut budget = WorkBudget::new(limits.clone());
    let mut execution = budget.execution();
    let mut work = execution.operation(&mut budget).unwrap();
    crate::client::database::exchange::open_set_request(
        db.options(),
        0x0007_0500,
        &ledger,
        &mut work,
    )
    .unwrap()
    .expose()
    .len()
}

#[tokio::test]
async fn partial_cancel_write_then_timeout_or_drop_still_retires_the_original_connection() {
    for drop_control in [false, true] {
        let context = Arc::new(PreparedContext);
        let (mut db, statement, mut target_peer) =
            target(context.clone(), StatementKind::Change, &[]).await;
        let setup_len = control_setup_size(&db);
        let (control, mut control_peer) = control(context, Some(setup_len + 8)).await;
        let mut pending = db.start_execute(&statement, &[]).unwrap();
        let ticket = pending.cancel_ticket().unwrap();
        let (prefix_sent, prefix_seen) = oneshot::channel();
        let peer = tokio::spawn(async move {
            let setup = request(&mut control_peer, 1, 0x1f80).await;
            assert_eq!(setup.len(), setup_len);
            control_attributes(&mut control_peer).await;
            let mut prefix = [0; 8];
            tokio::time::timeout(WAIT, control_peer.read_exact(&mut prefix))
                .await
                .unwrap()
                .unwrap();
            assert_eq!(&prefix[..4], &76u32.to_be_bytes());
            assert_eq!(&prefix[6..8], &[0xe0, 0x04]);
            prefix_sent.send(()).unwrap();
            closed(&mut control_peer).await;
        });
        {
            let run = pending.run(deadline());
            tokio::pin!(run);
            tokio::select! {
                _ = request(&mut target_peer, 5, 0x1805) => {},
                outcome = &mut run => panic!("target returned before partial cancel: {outcome:?}"),
            }
            let control_deadline = Deadline::after(Duration::from_secs(1)).unwrap();
            let call = tokio::spawn(ticket.request(control, control_deadline));
            barrier(prefix_seen).await;
            if drop_control {
                call.abort();
                assert!(call.await.unwrap_err().is_cancelled());
            } else {
                let failure = call.await.unwrap().unwrap_err();
                assert_eq!(
                    failure.failure().cause(),
                    DatabaseFailureCause::Transport(ClientErrorKind::Timeout)
                );
                assert_eq!(failure.failure().stage(), DatabaseStage::CancelRequest);
                assert_eq!(failure.cancel_delivery(), Delivery::PossiblySent);
                assert!(failure.setup_diagnostics().is_some());
            }
            peer.await.unwrap();
            change_reply(&mut target_peer, 5).await;
            assert_change(run.await.unwrap());
        }
        assert!(!db.framed.is_open());
        closed(&mut target_peer).await;
    }
}

#[tokio::test]
async fn dropping_control_during_setup_does_not_retire_the_original_database() {
    let context = Arc::new(PreparedContext);
    let (mut db, statement, mut target_peer) =
        target(context.clone(), StatementKind::Change, &[]).await;
    let (control, mut control_peer) = control(context, None).await;
    let mut pending = db.start_execute(&statement, &[]).unwrap();
    let ticket = pending.cancel_ticket().unwrap();
    {
        let run = pending.run(deadline());
        tokio::pin!(run);
        tokio::select! {
            _ = request(&mut target_peer, 5, 0x1805) => {},
            outcome = &mut run => panic!("target returned before setup-drop barrier: {outcome:?}"),
        }
        let call = tokio::spawn(ticket.request(control, deadline()));
        tokio::time::timeout(WAIT, request(&mut control_peer, 1, 0x1f80))
            .await
            .unwrap();
        call.abort();
        assert!(call.await.unwrap_err().is_cancelled());
        closed(&mut control_peer).await;
        change_reply(&mut target_peer, 5).await;
        assert_change(run.await.unwrap());
    }
    assert!(db.framed.is_open());
    let next = db.start_execute(&statement, &[]).unwrap().run(deadline());
    let host = async {
        request(&mut target_peer, 6, 0x1805).await;
        change_reply(&mut target_peer, 6).await;
    };
    let (outcome, ()) = tokio::join!(next, host);
    assert_change(outcome.unwrap());
    drop(db);
    closed(&mut target_peer).await;
}

#[tokio::test]
async fn cancel_reply_wait_uses_the_deadline_that_started_before_setup() {
    use tokio::time::{Instant, sleep_until, timeout_at};
    let context = Arc::new(PreparedContext);
    let (mut db, statement, mut target_peer) =
        target(context.clone(), StatementKind::Change, &[]).await;
    let (control, mut control_peer) = control(context, None).await;
    let mut pending = db.start_execute(&statement, &[]).unwrap();
    let ticket = pending.cancel_ticket().unwrap();
    {
        let run = pending.run(Deadline::after(Duration::from_secs(6)).unwrap());
        tokio::pin!(run);
        tokio::select! {
            _ = request(&mut target_peer, 5, 0x1805) => {},
            outcome = &mut run => panic!("target returned before the deadline scenario: {outcome:?}"),
        }
        let start = Instant::now();
        let control_deadline = Deadline::after(Duration::from_secs(2)).unwrap();
        let call = tokio::spawn(ticket.request(control, control_deadline));
        tokio::time::timeout(WAIT, request(&mut control_peer, 1, 0x1f80))
            .await
            .unwrap();
        sleep_until(start + Duration::from_millis(1400)).await;
        control_attributes(&mut control_peer).await;
        timeout_at(
            start + Duration::from_millis(2200),
            request(&mut control_peer, 2, 0x1818),
        )
        .await
        .unwrap();
        let failure = timeout_at(start + Duration::from_millis(2800), call)
            .await
            .unwrap()
            .unwrap()
            .unwrap_err();
        assert_eq!(
            failure.failure().cause(),
            DatabaseFailureCause::Transport(ClientErrorKind::Timeout)
        );
        assert_eq!(failure.failure().stage(), DatabaseStage::CancelRequest);
        assert_eq!(failure.cancel_delivery(), Delivery::PossiblySent);
        assert!(failure.setup_diagnostics().is_some());
        closed(&mut control_peer).await;
        change_reply(&mut target_peer, 5).await;
        assert_change(run.await.unwrap());
    }
    closed(&mut target_peer).await;
}

#[tokio::test]
async fn acknowledged_cancel_survives_a_partial_endjob_write() {
    let context = Arc::new(PreparedContext);
    let (mut db, statement, mut target_peer) =
        target(context.clone(), StatementKind::Change, &[]).await;
    let setup_len = control_setup_size(&db);
    let (control, mut control_peer) = control(context, Some(setup_len + 76 + 8)).await;
    let mut pending = db.start_execute(&statement, &[]).unwrap();
    let ticket = pending.cancel_ticket().unwrap();
    let peer = tokio::spawn(async move {
        request(&mut control_peer, 1, 0x1f80).await;
        control_attributes(&mut control_peer).await;
        assert_eq!(request(&mut control_peer, 2, 0x1818).await.len(), 76);
        control_peer
            .write_all(&reply(2, 0, 0, None, None))
            .await
            .unwrap();
        let mut prefix = [0; 8];
        tokio::time::timeout(WAIT, control_peer.read_exact(&mut prefix))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(&prefix[..4], &40u32.to_be_bytes());
        assert_eq!(&prefix[6..8], &[0xe0, 0x04]);
        closed(&mut control_peer).await;
    });
    {
        let run = pending.run(deadline());
        tokio::pin!(run);
        tokio::select! {
            _ = request(&mut target_peer, 5, 0x1805) => {},
            outcome = &mut run => panic!("target returned before control close: {outcome:?}"),
        }
        let receipt = ticket
            .request(control, Deadline::after(Duration::from_secs(1)).unwrap())
            .await
            .unwrap();
        assert_eq!(receipt.outcome(), CancelOutcome::CancelRequested);
        assert_eq!(
            receipt.control_close(),
            ControlCloseOutcome::ClosedAfterShutdownFailure {
                kind: ClientErrorKind::Timeout,
                end_job: Delivery::PossiblySent,
            }
        );
        assert_eq!(receipt.diagnostics().return_code(), 0);
        change_reply(&mut target_peer, 5).await;
        assert_change(run.await.unwrap());
    }
    peer.await.unwrap();
    closed(&mut target_peer).await;
}

#[tokio::test]
async fn busy_lob_and_text_paths_preserve_the_locator_and_poison_closes_before_free() {
    use super::tests::reserve_epoch;
    use crate::client::database::{LobTokenRef, gate, lob_tests::descriptor};
    use crate::database::lob::{LobLength, LobOffset, LobRange, LobUnit};

    let context = Arc::new(PreparedContext);
    let (mut db, statement, mut peer) = target(
        context,
        StatementKind::Change,
        &descriptor(&[(965, 37, 17)]),
    )
    .await;
    let token = db.create_input_lob(&statement, 0, deadline()).unwrap();
    let token_ref = LobTokenRef::Input(&token);
    let offset = LobOffset::new(LobUnit::Bytes, 0).unwrap();
    let length = LobLength::new(LobUnit::Bytes, 1).unwrap();
    let range = LobRange::new(offset, length).unwrap();
    let mut reader = db.text_reader(token_ref, deadline()).unwrap();

    let mut epoch = reserve_epoch(&db);
    let ticket = epoch.issue().unwrap();
    let (lease, poisoned) = gate::run(Some(epoch), async { ticket.acquire().unwrap() }).await;
    assert!(!poisoned);

    let busy = |failure: &crate::client::database::DatabaseFailure| {
        assert_eq!(failure.cause(), DatabaseFailureCause::Local(Kind::Busy));
        assert_eq!(failure.delivery(), Delivery::NotSent);
        assert_eq!(failure.connection_state(), ConversationState::Ready);
    };
    busy(&db.lob_length(token_ref, deadline()).await.unwrap_err());
    busy(
        &db.read_lob_chunk(token_ref, range, deadline())
            .await
            .unwrap_err(),
    );
    busy(&db.text_reader(token_ref, deadline()).unwrap_err());
    busy(
        &reader
            .read_next(&mut db, length, deadline())
            .await
            .unwrap_err(),
    );
    busy(
        db.write_lob_chunk(&token, offset, &[0xc1], deadline())
            .await
            .unwrap_err()
            .failure(),
    );
    busy(
        db.truncate_lob(&token, length, deadline())
            .await
            .unwrap_err()
            .failure(),
    );
    busy(
        db.free_lob(token_ref, deadline())
            .await
            .unwrap_err()
            .failure(),
    );
    drop(lease);

    let host = async {
        request(&mut peer, 5, 0x1816).await;
        peer.write_all(&response(5, 0, 0, &[(0x3810, &[0, 4, 0, 0, 0, 7])]))
            .await
            .unwrap();
    };
    let (measured, ()) = tokio::join!(db.lob_length(token_ref, deadline()), host);
    assert_eq!(measured.unwrap().length().units(), 7);

    let mut epoch = reserve_epoch(&db);
    let ticket = epoch.issue().unwrap();
    let ((), poisoned) = gate::run(Some(epoch), async {
        ticket.acquire().unwrap().start_write().unwrap();
    })
    .await;
    assert!(poisoned);
    let failure = db.free_lob(token_ref, deadline()).await.unwrap_err();
    assert_eq!(
        failure.failure().cause(),
        DatabaseFailureCause::Local(Kind::Closed)
    );
    assert_eq!(failure.failure().delivery(), Delivery::NotSent);
    closed(&mut peer).await;
}

#[tokio::test]
async fn dropping_original_run_during_control_setup_retires_the_ticket_before_cancel_write() {
    let context = Arc::new(PreparedContext);
    let (mut db, statement, mut target_peer) =
        target(context.clone(), StatementKind::Change, &[]).await;
    let (control, mut control_peer) = control(context, None).await;
    let mut pending = db.start_execute(&statement, &[]).unwrap();
    let ticket = pending.cancel_ticket().unwrap();
    let call = {
        let run = pending.run(deadline());
        tokio::pin!(run);
        tokio::select! {
            _ = request(&mut target_peer, 5, 0x1805) => {},
            outcome = &mut run => panic!("original completed before its reply: {outcome:?}"),
        }
        let call = tokio::spawn(ticket.request(control, deadline()));
        tokio::time::timeout(WAIT, request(&mut control_peer, 1, 0x1f80))
            .await
            .unwrap();
        call
    };
    closed(&mut target_peer).await;
    assert!(!db.framed.is_open());
    control_attributes(&mut control_peer).await;
    assert_control_stale(&call.await.unwrap().unwrap_err());
    closed(&mut control_peer).await;
}
