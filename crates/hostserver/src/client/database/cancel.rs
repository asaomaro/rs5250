//! The initial authenticated attributes seal the target job for the lifetime of the conversation.
//! AS400JDBCConnectionImpl takes the job from SQL server attributes only at functional level 5+
//! and sends cancellation through a separate connection (parent research F6/F26/F48).
mod control;
#[cfg(test)]
mod races;
pub use control::{CancelFailure, CancelOutcome, CancelReceipt, ControlCloseOutcome};

use super::{
    DatabaseFailure, DatabaseOptions, DatabaseStage,
    gate::{CancelTicket, OperationEpochGuard, OperationGate},
    local_failure,
};
use crate::{
    client::{Connection, Delivery, Phase, PreparedContext, connection::FramedConnection},
    database::{
        attributes::AttributeReply,
        error::{DatabaseErrorKind as Kind, Result},
        limits::{OperationWork, RetainedLedger, RetentionLease},
        request::CancelJob,
    },
};
use std::{mem::size_of, net::IpAddr, sync::Arc};
use ts5250_ebcdic::strict::StrictCodec;
use zeroize::Zeroizing;

const JOB_BYTES: usize = 26;

/// The control exchange keeps only the transport and validated policy inputs.
pub(super) struct ControlConnection {
    framed: FramedConnection,
    authenticated_version: u32,
    close_timeout: std::time::Duration,
    effective_frame_cap: usize,
}

pub(super) struct CancelTarget {
    context: Arc<PreparedContext>,
    peer: IpAddr,
    ccsid: u16,
    job: Zeroizing<[u8; JOB_BYTES]>,
    gate: Arc<OperationGate>,
    control_options: DatabaseOptions,
    ledger: RetainedLedger,
    _lease: RetentionLease,
}

impl CancelTarget {
    /// Copy only the bounded, validated field; later attribute changes cannot retarget a ticket.
    pub(super) fn capture(
        attributes: &AttributeReply,
        peer: IpAddr,
        context: Arc<PreparedContext>,
        options: &DatabaseOptions,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<Option<Arc<Self>>> {
        let record = attributes.record(0).ok_or(Kind::Internal)?;
        if !record.has_cancel_job_identifier() {
            return Ok(None);
        }
        let job: &[u8; JOB_BYTES] = record
            .job_identifier()
            .try_into()
            .map_err(|_| Kind::Internal)?;
        if *job == [0; JOB_BYTES] {
            return Ok(None);
        }
        let ccsid = record.server_ccsid();
        let codec = StrictCodec::new(u32::from(ccsid)).map_err(|_| Kind::Internal)?;
        let mut text = Zeroizing::new([0u8; JOB_BYTES * 4]);
        work.charge(u64::try_from(2 * JOB_BYTES + text.len()).map_err(|_| Kind::Overflow)?)?;
        let Ok(written) = codec.decode_into(job, &mut text[..]) else {
            return Ok(None);
        };
        let job_text = std::str::from_utf8(&text[..written]).map_err(|_| Kind::Internal)?;
        if job_text.contains('\0') || job_text.trim().is_empty() {
            return Ok(None);
        }
        let size = size_of::<Self>() + 2 * size_of::<usize>();
        work.charge(u64::try_from(size).map_err(|_| Kind::Overflow)?)?;
        let gate_size = size_of::<OperationGate>() + 2 * size_of::<usize>();
        work.charge(u64::try_from(gate_size).map_err(|_| Kind::Overflow)?)?;
        let lease = ledger.lease(size, 1)?;
        let gate = OperationGate::new(ledger.lease(gate_size, 1)?);
        Ok(Some(Arc::new(Self {
            context,
            peer,
            ccsid,
            job: Zeroizing::new(*job),
            gate,
            control_options: options.copy_for_control(),
            ledger: ledger.clone(),
            _lease: lease,
        })))
    }

    pub(super) fn unavailable(&self) -> Option<Kind> {
        self.gate.unavailable()
    }

    pub(super) fn reserve(
        self: &Arc<Self>,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<OperationEpochGuard> {
        let size = size_of::<CancelTicket>();
        work.charge(u64::try_from(size).map_err(|_| Kind::Overflow)?)?;
        self.gate.reserve(self.clone(), ledger.lease(size, 1)?)
    }

    /// A separately authenticated connection may act only for the same preparation and selected peer.
    pub(super) fn authorize_control(
        &self,
        connection: Connection,
        frame_cap: usize,
    ) -> std::result::Result<ControlConnection, DatabaseFailure> {
        let phase = Phase::DatabaseExchange;
        let stage = DatabaseStage::CancelControl;
        let parts = connection
            .into_database_parts(frame_cap, phase)
            .map_err(|error| DatabaseFailure::transport(error, stage, 0))?;
        if !Arc::ptr_eq(&self.context, &parts.context) || self.peer != parts.peer {
            return Err(local_failure(Kind::WrongOwner, stage, Delivery::NotSent, 0));
        }
        // Only the socket and scalar inputs survive admission. The authenticated reply can
        // own an entire frame and its indexes, which the control exchange never consumes.
        Ok(ControlConnection {
            framed: parts.framed,
            authenticated_version: parts.authenticated_version,
            close_timeout: parts.close_timeout,
            effective_frame_cap: parts.effective_frame_cap,
        })
    }

    /// Lend the unmodified host bytes and codec to the bounded cancel request encoder.
    pub(super) fn job<'a>(&'a self, work: &mut OperationWork<'_>) -> Result<CancelJob<'a>> {
        CancelJob::new(self.ccsid, &self.job[..], work)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        ConversationState, Database, DatabaseFailureCause, TransactionOptions,
        open_tests::{closed, connected_as, deadline, options, reply, request, server_attributes},
    };
    use super::*;
    use crate::{
        client::ClientErrorKind,
        database::{
            attributes::CommitmentControl,
            limits::{DatabaseLimits, WorkBudget},
        },
        handshake::Service,
    };
    use std::net::Ipv4Addr;
    use tokio::{io::AsyncWriteExt, net::TcpStream};

    pub(super) async fn open_target(
        context: Arc<PreparedContext>,
        version: &'static str,
        job: [u8; JOB_BYTES],
    ) -> (Database, TcpStream) {
        open_target_with_options(context, version, job, options()).await
    }

    async fn open_target_with_options(
        context: Arc<PreparedContext>,
        version: &'static str,
        job: [u8; JOB_BYTES],
        options: DatabaseOptions,
    ) -> (Database, TcpStream) {
        let (connection, mut peer) = connected_as(
            0x0007_0500,
            512,
            None,
            Service::Database,
            Ipv4Addr::LOCALHOST.into(),
            context,
        )
        .await;
        let host = tokio::spawn(async move {
            let mut attributes = server_attributes(true, version);
            attributes[90..116].copy_from_slice(&job);
            for (correlation, function) in [(1, 0x1f80), (2, 0x1f81)] {
                request(&mut peer, correlation, function).await;
                peer.write_all(&reply(correlation, 0, 0, Some(&attributes), None))
                    .await
                    .unwrap();
            }
            peer
        });
        let db = Database::open(connection, options, deadline())
            .await
            .unwrap();
        (db, host.await.unwrap())
    }

    #[tokio::test]
    async fn cancellation_target_requires_the_confirmed_function_level_and_nonempty_job() {
        let mut embedded_null = [0xc1; JOB_BYTES];
        embedded_null[3] = 0;
        for (version, job, supported) in [
            ("V7R5M00004", [0xc1; JOB_BYTES], false),
            ("V7R5M00005", [0; JOB_BYTES], false),
            ("V7R5M00005", [0x40; JOB_BYTES], false),
            ("V7R5M00005", embedded_null, false),
            ("V7R5M00005", [0xc1; JOB_BYTES], true),
        ] {
            let (db, mut peer) = open_target(Arc::new(PreparedContext), version, job).await;
            assert_eq!(db.supports_cancellation(), supported);
            assert!(db.framed.is_open());
            drop(db);
            closed(&mut peer).await;
        }
    }

    #[tokio::test]
    async fn only_a_separate_same_context_peer_and_database_connection_can_be_control() {
        let context = Arc::new(PreparedContext);
        let (db, mut target_peer) =
            open_target(context.clone(), "V7R5M00005", [0xc1; JOB_BYTES]).await;
        let target = db.cancel_target.as_ref().unwrap();
        let localhost = Ipv4Addr::LOCALHOST.into();
        for (service, addr, control_context, expected) in [
            (Service::Database, localhost, context.clone(), None),
            (
                Service::Database,
                localhost,
                Arc::new(PreparedContext),
                Some(DatabaseFailureCause::Local(Kind::WrongOwner)),
            ),
            (
                Service::Database,
                Ipv4Addr::new(127, 0, 0, 2).into(),
                context.clone(),
                Some(DatabaseFailureCause::Local(Kind::WrongOwner)),
            ),
            (
                Service::Command,
                localhost,
                context.clone(),
                Some(DatabaseFailureCause::Transport(
                    ClientErrorKind::InvalidConfig,
                )),
            ),
        ] {
            let (control, mut peer) =
                connected_as(0x0007_0500, 512, None, service, addr, control_context).await;
            match (target.authorize_control(control, 256), expected) {
                (Ok(owner), None) => {
                    assert_eq!(owner.effective_frame_cap, 256);
                    assert!(owner.framed.is_open());
                    drop(owner);
                }
                (Err(error), Some(expected)) => {
                    assert_eq!(error.cause(), expected);
                    assert_eq!(error.stage(), DatabaseStage::CancelControl);
                    assert_eq!(error.delivery(), Delivery::NotSent);
                    assert_eq!(error.connection_state(), ConversationState::Closed);
                }
                _ => panic!("control did not match its authenticated ownership"),
            }
            closed(&mut peer).await;
            assert!(db.framed.is_open());
        }
        drop(db);
        closed(&mut target_peer).await;
    }

    #[tokio::test]
    async fn refreshing_attributes_cannot_retarget_or_normalize_the_initial_job() {
        let mut original = [0xc1; JOB_BYTES];
        original[24..].copy_from_slice(&[0x81, 0x40]);
        let (mut db, mut peer) =
            open_target(Arc::new(PreparedContext), "V7R5M00005", original).await;
        let target = db.cancel_target.as_ref().unwrap().clone();
        let host = tokio::spawn(async move {
            request(&mut peer, 3, 0x1f80).await;
            peer.write_all(&reply(3, 0, 0, None, None)).await.unwrap();
            request(&mut peer, 4, 0x1f81).await;
            let mut attrs = server_attributes(true, "V7R5M00005");
            attrs[90..116].fill(0xc2);
            peer.write_all(&reply(4, 0, 0, Some(&attrs), None))
                .await
                .unwrap();
            closed(&mut peer).await;
        });
        db.set_transaction(
            TransactionOptions::new(false, CommitmentControl::ReadCommitted),
            deadline(),
        )
        .await
        .unwrap();
        assert!(Arc::ptr_eq(db.cancel_target.as_ref().unwrap(), &target));
        assert_ne!(
            db.attributes().record(0).unwrap().job_identifier(),
            original
        );
        let mut budget = WorkBudget::new(DatabaseLimits::default());
        let mut counter = budget.execution();
        let mut operation = counter.operation(&mut budget).unwrap();
        assert_eq!(target.job(&mut operation).unwrap().expose(), &original);
        drop(db);
        host.await.unwrap();
    }

    pub(super) fn reserve_epoch(db: &Database) -> OperationEpochGuard {
        let mut budget = WorkBudget::new(DatabaseLimits::default());
        let mut counter = budget.execution();
        db.cancel_target
            .as_ref()
            .unwrap()
            .reserve(&db.ledger, &mut counter.operation(&mut budget).unwrap())
            .unwrap()
    }

    #[tokio::test]
    async fn tickets_are_one_per_epoch_and_never_outlive_pending_or_unpolled_run() {
        use std::future;
        let (db, mut peer) =
            open_target(Arc::new(PreparedContext), "V7R5M00005", [0xc1; JOB_BYTES]).await;
        let mut epoch = reserve_epoch(&db);
        assert_eq!(
            epoch.issue().unwrap().acquire().err().unwrap().kind(),
            Kind::CancelNotActive
        );
        assert_eq!(
            epoch.issue().unwrap_err().kind(),
            Kind::CancelAlreadyRequested
        );
        drop(epoch);

        let mut epoch = reserve_epoch(&db);
        let stale = epoch.issue().unwrap();
        let run = super::super::gate::run(Some(epoch), future::pending::<()>());
        drop(run);
        let mut epoch = reserve_epoch(&db);
        let newer = epoch.issue().unwrap();
        let ((), poisoned) = super::super::gate::run(Some(epoch), async {
            assert_eq!(stale.acquire().err().unwrap().kind(), Kind::StaleResource);
            let lease = newer.acquire().unwrap();
            assert_eq!(
                db.cancel_target.as_ref().unwrap().unavailable(),
                Some(Kind::Busy)
            );
            drop(lease);
        })
        .await;
        assert!(!poisoned);
        assert_eq!(db.cancel_target.as_ref().unwrap().unavailable(), None);
        drop(db);
        closed(&mut peer).await;
    }

    #[tokio::test]
    async fn run_drop_settles_the_epoch_before_releasing_inner_io() {
        use std::{future, pin::pin};
        struct BeforeClose(Option<CancelTicket>);
        impl Drop for BeforeClose {
            fn drop(&mut self) {
                assert_eq!(
                    self.0.take().unwrap().acquire().err().unwrap().kind(),
                    Kind::StaleResource
                );
            }
        }
        let (db, mut peer) =
            open_target(Arc::new(PreparedContext), "V7R5M00005", [0xc1; JOB_BYTES]).await;
        let mut epoch = reserve_epoch(&db);
        let probe = BeforeClose(Some(epoch.issue().unwrap()));
        {
            let mut run = pin!(super::super::gate::run(Some(epoch), async move {
                let _probe = probe;
                future::pending::<()>().await
            }));
            future::poll_fn(|cx| {
                assert!(run.as_mut().poll(cx).is_pending());
                std::task::Poll::Ready(())
            })
            .await;
        }
        assert_eq!(db.cancel_target.as_ref().unwrap().unavailable(), None);
        drop(db);
        closed(&mut peer).await;
    }

    #[tokio::test]
    async fn lease_blocks_next_sql_until_release_and_write_attempt_closes_the_target() {
        let (mut db, mut peer) =
            open_target(Arc::new(PreparedContext), "V7R5M00005", [0xc1; JOB_BYTES]).await;
        let mut epoch = reserve_epoch(&db);
        let ticket = epoch.issue().unwrap();
        let (lease, poisoned) = super::super::gate::run(Some(epoch), async {
            let lease = ticket.acquire().unwrap();
            assert!(std::ptr::eq(
                lease.target(),
                db.cancel_target.as_deref().unwrap()
            ));
            lease
        })
        .await;
        assert!(!poisoned);
        let failure = db.commit(deadline()).await.unwrap_err();
        assert_eq!(
            failure.failure().cause(),
            DatabaseFailureCause::Local(Kind::Busy)
        );
        assert_eq!(failure.failure().delivery(), Delivery::NotSent);
        assert_eq!(
            failure.failure().connection_state(),
            ConversationState::Ready
        );
        assert_eq!(lease.start_write().unwrap_err().kind(), Kind::StaleResource);
        assert!(db.framed.is_open());
        drop(lease);
        assert!(db.ensure_available(DatabaseStage::Commit).is_ok());

        let mut epoch = reserve_epoch(&db);
        let ticket = epoch.issue().unwrap();
        let ((), poisoned) = super::super::gate::run(Some(epoch), async {
            let lease = ticket.acquire().unwrap();
            lease.start_write().unwrap();
        })
        .await;
        assert!(poisoned);
        let failure = db.rollback(deadline()).await.unwrap_err();
        assert_eq!(
            failure.failure().cause(),
            DatabaseFailureCause::Local(Kind::Closed)
        );
        assert_eq!(failure.failure().delivery(), Delivery::NotSent);
        assert!(!db.framed.is_open());
        closed(&mut peer).await;
    }

    #[tokio::test]
    async fn execute_and_fetch_retire_their_own_tickets_and_gate_later_wire_operations() {
        use super::super::{
            execute_tests::{data, fields, sql, sqlca},
            statement_tests::response,
        };
        use crate::database::request::StatementKind;
        use std::num::NonZeroU32;
        use tokio::sync::oneshot;

        let (mut db, mut peer) =
            open_target(Arc::new(PreparedContext), "V7R5M00005", [0xc1; JOB_BYTES]).await;
        let prepare = async {
            request(&mut peer, 3, 0x1d00).await;
            peer.write_all(&response(3, 0, 0, &[])).await.unwrap();
            request(&mut peer, 4, 0x1803).await;
            peer.write_all(&response(
                4,
                0,
                0,
                &[(0x380d, &[]), (0x380c, &fields(&[0xf0]))],
            ))
            .await
            .unwrap();
        };
        let (statement, ()) =
            tokio::join!(db.prepare(sql(), StatementKind::Query, deadline()), prepare);
        let statement = statement.unwrap();

        let mut abandoned = db.start_execute(&statement, &[]).unwrap();
        let old = abandoned.cancel_ticket().unwrap();
        drop(abandoned);
        let mut pending = db.start_execute_with_lobs(&statement, &[]).unwrap();
        let current = pending.cancel_ticket().unwrap();
        let (sent_tx, sent_rx) = oneshot::channel();
        let (reply_tx, reply_rx) = oneshot::channel();
        let host = tokio::spawn(async move {
            request(&mut peer, 5, 0x1804).await;
            sent_tx.send(()).unwrap();
            reply_rx.await.unwrap();
            peer.write_all(&response(
                5,
                0,
                0,
                &[(0x3807, &sqlca(0, 0)), (0x380c, &fields(&[0xf0]))],
            ))
            .await
            .unwrap();
            peer
        });
        let (execution, lease) = {
            let run = pending.run(deadline());
            tokio::pin!(run);
            tokio::select! {
                ready = sent_rx => ready.unwrap(),
                outcome = &mut run => panic!("execute returned before the peer reply: {outcome:?}"),
            }
            assert_eq!(old.acquire().err().unwrap().kind(), Kind::StaleResource);
            let lease = current.acquire().unwrap();
            reply_tx.send(()).unwrap();
            (run.await.unwrap(), lease)
        };
        let mut peer = host.await.unwrap();
        let result = execution.current_result().unwrap();
        let count = NonZeroU32::new(1).unwrap();
        let busy = |failure: &DatabaseFailure| {
            assert_eq!(failure.cause(), DatabaseFailureCause::Local(Kind::Busy));
            assert_eq!(failure.delivery(), Delivery::NotSent);
            assert_eq!(failure.connection_state(), ConversationState::Ready);
        };
        busy(&db.start_execute(&statement, &[]).unwrap_err());
        busy(&db.start_execute_with_lobs(&statement, &[]).unwrap_err());
        busy(&db.start_fetch(result, count).unwrap_err());
        busy(
            &db.next_result(execution.token().unwrap(), deadline())
                .await
                .unwrap_err(),
        );
        busy(
            &db.prepare(sql(), StatementKind::Query, deadline())
                .await
                .unwrap_err(),
        );
        busy(&db.create_input_lob(&statement, 0, deadline()).unwrap_err());
        busy(
            db.close_result(result, deadline())
                .await
                .unwrap_err()
                .failure(),
        );
        busy(
            db.close_statement(&statement, deadline())
                .await
                .unwrap_err()
                .failure(),
        );
        busy(db.close_all(deadline()).await.unwrap_err().failure());
        busy(
            db.set_transaction(db.transaction_options(), deadline())
                .await
                .unwrap_err()
                .failure(),
        );
        busy(db.commit(deadline()).await.unwrap_err().failure());
        busy(db.rollback(deadline()).await.unwrap_err().failure());
        assert_eq!(lease.start_write().unwrap_err().kind(), Kind::StaleResource);
        drop(lease);

        let mut pending = db.start_fetch(result, count).unwrap();
        let ticket = pending.cancel_ticket().unwrap();
        let (sent_tx, sent_rx) = oneshot::channel();
        let (reply_tx, reply_rx) = oneshot::channel();
        let host = tokio::spawn(async move {
            request(&mut peer, 6, 0x180b).await;
            sent_tx.send(()).unwrap();
            reply_rx.await.unwrap();
            peer.write_all(&response(6, 0, 0, &[(0x380e, &data(&[0], &[7]))]))
                .await
                .unwrap();
            closed(&mut peer).await;
        });
        {
            let run = pending.run(deadline());
            tokio::pin!(run);
            tokio::select! {
                ready = sent_rx => ready.unwrap(),
                outcome = &mut run => panic!("fetch returned before the peer reply: {outcome:?}"),
            }
            let lease = ticket.acquire().unwrap();
            lease.start_write().unwrap();
            drop(lease);
            reply_tx.send(()).unwrap();
            assert_eq!(run.await.unwrap().row_count(), 1);
        }
        assert!(!db.framed.is_open());
        assert_eq!(
            db.start_fetch(result, count)
                .unwrap_err()
                .connection_state(),
            ConversationState::Closed
        );
        assert_eq!(
            db.close(deadline()).await.unwrap().delivery(),
            Delivery::NotSent
        );
        host.await.unwrap();
    }

    #[tokio::test]
    async fn dedicated_control_separates_cancel_ack_refusal_and_setup_delivery() {
        use super::super::open_tests::attribute_parameters;
        use super::{CancelOutcome, ControlCloseOutcome};

        let mut job = [0xc1; JOB_BYTES];
        job[24..].copy_from_slice(&[0x81, 0x40]);
        for cancel in [Some((0, 0)), Some((7, -901)), None] {
            let context = Arc::new(PreparedContext);
            let (mut db, mut target_peer) = open_target(context.clone(), "V7R5M00005", job).await;
            let (control, mut control_peer) = connected_as(
                0x0007_0500,
                512,
                None,
                Service::Database,
                Ipv4Addr::LOCALHOST.into(),
                context,
            )
            .await;
            let mut epoch = reserve_epoch(&db);
            let ticket = epoch.issue().unwrap();
            let host = tokio::spawn(async move {
                let set = request(&mut control_peer, 1, 0x1f80).await;
                assert!(attribute_parameters(&set).contains(&(0x3801, vec![4, 0xb8])));
                if let Some((class, code)) = cancel {
                    let mut attrs = server_attributes(true, "V7R5M00005");
                    attrs[90..116].fill(0xc2);
                    control_peer
                        .write_all(&reply(1, 0, 0, Some(&attrs), None))
                        .await
                        .unwrap();
                    let raw = request(&mut control_peer, 2, 0x1818).await;
                    assert_eq!(&raw[20..24], &[0x80, 0, 0, 0]);
                    assert_eq!(&raw[28..38], &[0; 10]);
                    assert_eq!(&raw[40..50], &[0, 0, 0, 36, 0x38, 0x26, 0, 37, 0, 26]);
                    assert_eq!(&raw[50..], &job);
                    control_peer
                        .write_all(&reply(2, class, code, None, None))
                        .await
                        .unwrap();
                    if class == 0 && code == 0 {
                        assert_eq!(request(&mut control_peer, 0, 0x1fff).await.len(), 40);
                    }
                } else {
                    control_peer
                        .write_all(&reply(1, 7, -704, None, None))
                        .await
                        .unwrap();
                }
                closed(&mut control_peer).await;
            });
            let (result, poisoned) =
                super::super::gate::run(Some(epoch), ticket.request(control, deadline())).await;
            assert_eq!(poisoned, cancel.is_some());
            host.await.unwrap();
            match cancel {
                Some((0, 0)) => {
                    let receipt = result.unwrap();
                    assert_eq!(receipt.outcome(), CancelOutcome::CancelRequested);
                    assert_eq!(receipt.setup_diagnostics().error_class(), 0);
                    assert_eq!(receipt.diagnostics().return_code(), 0);
                    assert_eq!(
                        receipt.control_close(),
                        ControlCloseOutcome::Closed {
                            end_job: Delivery::PossiblySent
                        }
                    );
                    assert_eq!(format!("{receipt:?}"), "CancelReceipt { redacted }");
                }
                Some((_, code)) => {
                    let failure = result.unwrap_err();
                    assert_eq!(failure.cancel_delivery(), Delivery::ReplyReceived);
                    assert_eq!(failure.failure().stage(), DatabaseStage::CancelRequest);
                    assert_eq!(failure.failure().cause(), DatabaseFailureCause::SqlRejected);
                    assert_eq!(failure.failure().diagnostics().unwrap().return_code(), code);
                    assert_eq!(failure.setup_diagnostics().unwrap().error_class(), 0);
                    assert_eq!(
                        failure.control_close(),
                        ControlCloseOutcome::Closed {
                            end_job: Delivery::NotSent
                        }
                    );
                }
                None => {
                    let failure = result.unwrap_err();
                    assert_eq!(failure.cancel_delivery(), Delivery::NotSent);
                    assert_eq!(failure.failure().stage(), DatabaseStage::CancelSetup);
                    assert_eq!(failure.failure().delivery(), Delivery::ReplyReceived);
                    assert!(failure.failure().uninterpreted_reply().is_some());
                    assert!(failure.setup_diagnostics().is_none());
                    assert_eq!(
                        failure.control_close(),
                        ControlCloseOutcome::Closed {
                            end_job: Delivery::NotSent
                        }
                    );
                    assert!(db.ensure_available(DatabaseStage::Commit).is_ok());
                }
            }
            drop(db);
            closed(&mut target_peer).await;
        }
    }

    #[tokio::test]
    async fn control_preflight_refuses_an_incomplete_frame_budget_before_setup() {
        use crate::database::limits::Resource;
        let context = Arc::new(PreparedContext);
        let mut settings = DatabaseLimits::default().settings();
        settings.set(Resource::OperationFrames, 4);
        let options = DatabaseOptions::new(
            1208,
            DatabaseLimits::new(settings).unwrap(),
            CommitmentControl::ReadCommitted,
        )
        .unwrap();
        let (mut db, mut target_peer) =
            open_target_with_options(context.clone(), "V7R5M00005", [0xc1; JOB_BYTES], options)
                .await;
        let (control, mut control_peer) = connected_as(
            0x0007_0500,
            512,
            None,
            Service::Database,
            Ipv4Addr::LOCALHOST.into(),
            context,
        )
        .await;
        let mut epoch = reserve_epoch(&db);
        let ticket = epoch.issue().unwrap();
        let (result, poisoned) =
            super::super::gate::run(Some(epoch), ticket.request(control, deadline())).await;
        assert!(!poisoned);
        let failure = result.unwrap_err();
        assert_eq!(failure.cancel_delivery(), Delivery::NotSent);
        assert_eq!(failure.failure().stage(), DatabaseStage::CancelSetup);
        assert_eq!(
            failure.failure().cause(),
            DatabaseFailureCause::Local(Kind::Limit)
        );
        assert_eq!(failure.failure().delivery(), Delivery::NotSent);
        assert!(failure.setup_diagnostics().is_none());
        assert!(db.ensure_available(DatabaseStage::Commit).is_ok());
        closed(&mut control_peer).await;
        drop(db);
        closed(&mut target_peer).await;
    }
}
