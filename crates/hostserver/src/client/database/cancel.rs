//! The initial authenticated attributes seal the target job for the lifetime of the conversation.
//! AS400JDBCConnectionImpl takes the job from SQL server attributes only at functional level 5+
//! and sends cancellation through a separate connection (parent research F6/F26/F48).
use super::{DatabaseFailure, DatabaseStage, local_failure};
use crate::{
    client::{Connection, Delivery, Phase, PreparedContext, connection::DatabaseParts},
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

#[cfg_attr(
    not(test),
    allow(
        dead_code,
        reason = "T6/T7 consume the sealed target and its separate control admission"
    )
)]
pub(super) struct CancelTarget {
    context: Arc<PreparedContext>,
    peer: IpAddr,
    ccsid: u16,
    job: Zeroizing<[u8; JOB_BYTES]>,
    _lease: RetentionLease,
}

impl CancelTarget {
    /// Copy only the bounded, validated field; later attribute changes cannot retarget a ticket.
    pub(super) fn capture(
        attributes: &AttributeReply,
        peer: IpAddr,
        context: Arc<PreparedContext>,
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
        let lease = ledger.lease(size, 1)?;
        Ok(Some(Arc::new(Self {
            context,
            peer,
            ccsid,
            job: Zeroizing::new(*job),
            _lease: lease,
        })))
    }

    /// A separately authenticated connection may act only for the same preparation and selected peer.
    #[cfg_attr(
        not(test),
        allow(
            dead_code,
            reason = "T7 consumes this sealed admission before control I/O"
        )
    )]
    pub(super) fn authorize_control(
        &self,
        connection: Connection,
        frame_cap: usize,
    ) -> std::result::Result<DatabaseParts, DatabaseFailure> {
        let phase = Phase::DatabaseExchange;
        let stage = DatabaseStage::CancelControl;
        let parts = connection
            .into_database_parts(frame_cap, phase)
            .map_err(|error| DatabaseFailure::transport(error, stage, 0))?;
        if !Arc::ptr_eq(&self.context, &parts.context) || self.peer != parts.peer {
            return Err(local_failure(Kind::WrongOwner, stage, Delivery::NotSent, 0));
        }
        Ok(parts)
    }

    /// Lend the unmodified host bytes and codec to the bounded cancel request encoder.
    #[cfg_attr(
        not(test),
        allow(dead_code, reason = "T7 encodes the request from the checked target")
    )]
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

    async fn open_target(
        context: Arc<PreparedContext>,
        version: &'static str,
        job: [u8; JOB_BYTES],
    ) -> (Database, TcpStream) {
        let (connection, mut peer) = connected_as(
            0x0007_0500,
            512,
            false,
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
        let db = Database::open(connection, options(), deadline())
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
                connected_as(0x0007_0500, 512, false, service, addr, control_context).await;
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
}
