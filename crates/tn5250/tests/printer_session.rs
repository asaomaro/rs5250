#![cfg(all(feature = "client", feature = "printer"))]
//! Public print delivery, decisions, capacity and connection shutdown via owned loopback peers.
use std::{
    num::{NonZeroU16, NonZeroUsize},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time,
};
use ts5250_tn5250::{
    printer::{
        client::{
            PrinterDecision, PrinterDecisionOutcome, PrinterEnd, PrinterJob, PrinterJobReply,
            PrinterOutputPolicy, PrinterOutputToken, PrinterReplyDelivery, PrinterSession,
            PrinterSessionError, PrinterState, PrinterSubmitError,
        },
        connection::{PrinterConnectionError, PrinterOptions},
        core::{PrinterJobEnd, PrinterReply},
        job::PrinterContent,
    },
    session::{
        client::SessionTiming,
        transport::{ConnectTimeouts, TransportConfig, TransportFailure, TransportSecurity},
    },
};
#[path = "support/printer_wire.rs"]
mod printer_wire;
use printer_wire::{
    BINARY, BINARY_REPLY, I902, TEST_TIMEOUT, exact, framed, printer_record, startup,
};

fn confirm(timeout: Duration, events: usize, bytes: usize) -> PrinterOutputPolicy {
    PrinterOutputPolicy::Confirm {
        timeout,
        max_held_events: NonZeroUsize::new(events).unwrap(),
        max_held_bytes: NonZeroUsize::new(bytes).unwrap(),
    }
}

async fn session(
    policy: PrinterOutputPolicy,
    timing: SessionTiming,
) -> (PrinterSession, TcpStream) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = NonZeroU16::new(listener.local_addr().unwrap().port()).unwrap();
    let config = TransportConfig::prepare(
        "127.0.0.1",
        port,
        TransportSecurity::Plaintext,
        ConnectTimeouts::default(),
    )
    .unwrap();
    let session = PrinterSession::connect(&config, PrinterOptions::new(37), timing, policy)
        .await
        .unwrap();
    let (mut peer, _) = listener.accept().await.unwrap();
    peer.write_all(&[BINARY.as_slice(), &startup(I902)].concat())
        .await
        .unwrap();
    exact(&mut peer, &BINARY_REPLY).await;
    (session, peer)
}

async fn next_job(session: &mut PrinterSession) -> PrinterJob {
    time::timeout(TEST_TIMEOUT, session.next_job())
        .await
        .unwrap()
        .unwrap()
}

async fn awaiting(session: &mut PrinterSession, peer: &mut TcpStream) -> PrinterOutputToken {
    peer.write_all(&[printer_record(1, 0, &[0xc1]), printer_record(1, 8, &[])].concat())
        .await
        .unwrap();
    exact(peer, &framed(PrinterReply::NoError.record())).await;
    let job = next_job(session).await;
    assert_eq!(job.decoded.end, PrinterJobEnd::EndOfJob);
    let PrinterJobReply::Awaiting(token) = job.reply else {
        panic!("expected output decision");
    };
    assert!(matches!(session.state(), PrinterState::WaitingForOutput(id) if id==job.id));
    token
}

async fn ended(session: &PrinterSession) -> PrinterEnd {
    let mut updates = session.subscribe();
    time::timeout(TEST_TIMEOUT, async {
        let mut state = updates.latest();
        loop {
            if let PrinterState::Closed(reason) = state {
                return reason;
            }
            state = updates.changed().await.expect("missed terminal state");
        }
    })
    .await
    .unwrap()
}

async fn eof(peer: &mut TcpStream) {
    assert_eq!(
        time::timeout(TEST_TIMEOUT, peer.read(&mut [0; 1]))
            .await
            .unwrap()
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn explicit_cancel_replies_to_the_held_eoj_before_later_clear_and_data() {
    let (mut session, mut peer) =
        session(confirm(TEST_TIMEOUT, 16, 4096), SessionTiming::default()).await;
    let token = awaiting(&mut session, &mut peer).await;
    peer.write_all(
        &[
            printer_record(2, 0, &[]),
            printer_record(1, 0x18, &[0x0c]),
            printer_record(2, 0, &[]),
        ]
        .concat(),
    )
    .await
    .unwrap();
    assert!(
        time::timeout(Duration::from_millis(30), peer.read_u8())
            .await
            .is_err()
    );
    let receipt = session
        .submit_decision(token.clone(), PrinterDecision::Cancel)
        .unwrap();
    assert!(matches!(
        session.submit_decision(token.clone(), PrinterDecision::Written),
        Err(PrinterSubmitError::Busy)
    ));
    let outcome = time::timeout(TEST_TIMEOUT, receipt.wait()).await.unwrap();
    assert_eq!(
        outcome,
        PrinterDecisionOutcome::Accepted {
            decision: PrinterDecision::Cancel,
            delivery: PrinterReplyDelivery::Flushed
        }
    );
    assert!(matches!(
        session.submit_decision(token, PrinterDecision::Written),
        Err(PrinterSubmitError::StaleToken)
    ));
    let no_error = framed(PrinterReply::NoError.record());
    let clear = framed(PrinterReply::ClearProcessed.record());
    exact(
        &mut peer,
        &[no_error.as_slice(), &clear, &no_error, &clear].concat(),
    )
    .await;
    let cleared = next_job(&mut session).await;
    assert_eq!(cleared.decoded.end, PrinterJobEnd::Cleared);
    assert!(matches!(cleared.reply, PrinterJobReply::Flushed));
    let PrinterContent::Scs { bytes, .. } = cleared.decoded.content else {
        panic!("expected SCS");
    };
    assert_eq!(bytes, [0x0c]);
    session.close().await;
    assert!(matches!(
        session.state(),
        PrinterState::Closed(PrinterEnd::Requested)
    ));
    eof(&mut peer).await;
}

#[tokio::test]
async fn a_token_from_another_connection_cannot_resolve_the_same_local_job_number() {
    let policy = confirm(TEST_TIMEOUT, 16, 4096);
    let (mut a, mut peer_a) = session(policy, SessionTiming::default()).await;
    let (mut b, mut peer_b) = session(policy, SessionTiming::default()).await;
    let token_a = awaiting(&mut a, &mut peer_a).await;
    let token_b = awaiting(&mut b, &mut peer_b).await;
    assert!(matches!(
        b.submit_decision(token_a, PrinterDecision::Written),
        Err(PrinterSubmitError::StaleToken)
    ));
    let written = b
        .submit_decision(token_b, PrinterDecision::Written)
        .unwrap();
    assert_eq!(
        time::timeout(TEST_TIMEOUT, written.wait()).await.unwrap(),
        PrinterDecisionOutcome::Accepted {
            decision: PrinterDecision::Written,
            delivery: PrinterReplyDelivery::Flushed
        }
    );
    exact(&mut peer_b, &framed(PrinterReply::NoError.record())).await;
    assert!(matches!(b.state(), PrinterState::Ready(_)));
    a.close().await;
    eof(&mut peer_a).await;
}

#[tokio::test]
async fn eof_or_output_deadline_before_decision_leaves_the_job_reply_unsent() {
    for disconnect in [false, true] {
        let (mut session, mut peer) = session(
            confirm(Duration::from_millis(400), 16, 4096),
            SessionTiming::default(),
        )
        .await;
        let token = awaiting(&mut session, &mut peer).await;
        if disconnect {
            peer.shutdown().await.unwrap();
        }
        let PrinterEnd::Failure(reason) = ended(&session).await else {
            panic!("expected closed failure");
        };
        if disconnect {
            assert!(
                matches!(reason.as_ref(), PrinterSessionError::Connection(PrinterConnectionError::Transport(error)) if error.failure == TransportFailure::Eof)
            );
        } else {
            assert!(matches!(
                reason.as_ref(),
                PrinterSessionError::ConfirmationTimeout
            ));
        }
        assert!(matches!(
            session.submit_decision(token, PrinterDecision::Written),
            Err(PrinterSubmitError::Closed)
        ));
        eof(&mut peer).await;
    }
}

#[tokio::test]
async fn hold_counts_and_bytes_are_independently_bounded() {
    for (events, bytes) in [(1, 4096), (16, 16)] {
        let (mut session, mut peer) = session(
            confirm(TEST_TIMEOUT, events, bytes),
            SessionTiming::default(),
        )
        .await;
        awaiting(&mut session, &mut peer).await;
        peer.write_all(&[printer_record(2, 0, &[]), printer_record(2, 0, &[])].concat())
            .await
            .unwrap();
        let PrinterEnd::Failure(error) = ended(&session).await else {
            panic!("expected closed limit");
        };
        assert!(matches!(
            error.as_ref(),
            PrinterSessionError::Connection(PrinterConnectionError::HoldLimit)
        ));
        eof(&mut peer).await;
    }
}

#[tokio::test]
async fn later_input_can_complete_its_read_clock_while_dispatch_is_held() {
    let timing = SessionTiming::new(
        TEST_TIMEOUT,
        Duration::from_millis(250),
        Duration::from_secs(1),
    )
    .unwrap();
    let (mut session, mut peer) = session(confirm(TEST_TIMEOUT, 16, 4096), timing).await;
    let token = awaiting(&mut session, &mut peer).await;
    let clear = printer_record(2, 0, &[]);
    peer.write_all(&clear[..4]).await.unwrap();
    time::sleep(Duration::from_millis(30)).await;
    peer.write_all(&clear[4..]).await.unwrap();
    assert!(
        time::timeout(Duration::from_millis(400), peer.read_u8())
            .await
            .is_err()
    );
    let result = session
        .submit_decision(token, PrinterDecision::Written)
        .unwrap();
    assert_eq!(
        time::timeout(TEST_TIMEOUT, result.wait()).await.unwrap(),
        PrinterDecisionOutcome::Accepted {
            decision: PrinterDecision::Written,
            delivery: PrinterReplyDelivery::Flushed
        }
    );
    exact(
        &mut peer,
        &[
            framed(PrinterReply::NoError.record()),
            framed(PrinterReply::ClearProcessed.record()),
        ]
        .concat(),
    )
    .await;
}

#[tokio::test]
async fn capture_does_not_acknowledge_a_report_that_would_exceed_the_publication_slot() {
    let (mut session, mut peer) =
        session(PrinterOutputPolicy::Capture, SessionTiming::default()).await;
    let payload = [
        printer_record(1, 0, &[0xc1]),
        printer_record(1, 8, &[]),
        printer_record(1, 0, &[0xc2]),
        printer_record(1, 8, &[]),
    ]
    .concat();
    peer.write_all(&payload).await.unwrap();
    let PrinterEnd::Failure(error) = ended(&session).await else {
        panic!("expected queue full");
    };
    assert!(matches!(
        error.as_ref(),
        PrinterSessionError::ReportQueueFull
    ));
    let no_error = framed(PrinterReply::NoError.record());
    exact(&mut peer, &no_error.repeat(3)).await;
    eof(&mut peer).await;
    assert!(matches!(
        next_job(&mut session).await.reply,
        PrinterJobReply::Flushed
    ));
    assert!(
        time::timeout(TEST_TIMEOUT, session.next_job())
            .await
            .unwrap()
            .is_none()
    );
}
