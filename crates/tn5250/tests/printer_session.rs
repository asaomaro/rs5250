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
        replay::{
            ReplayEnd, ReplayFailure, ReplayOperation, ReplayOutcome, ReplayScript, ReplayState,
            ReplayStep,
        },
        trace::{TraceCapture, TraceEnd, TraceKind, TraceWriteOutcome},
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
    session_with_capture(policy, timing, None).await
}

async fn session_with_capture(
    policy: PrinterOutputPolicy,
    timing: SessionTiming,
    capture: Option<TraceCapture>,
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
    let options = PrinterOptions::new(37);
    let session = match capture {
        Some(capture) => {
            PrinterSession::connect_traced(&config, options, timing, policy, capture).await
        }
        None => PrinterSession::connect(&config, options, timing, policy).await,
    }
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

fn replay_job(end: ReplayStep, timeout: Duration) -> ReplayScript {
    let reply = framed(PrinterReply::NoError.record());
    ReplayScript::new(
        [
            ReplayStep::Receive(Box::new(BINARY)),
            ReplayStep::ExpectWrite(Box::new(BINARY_REPLY)),
            ReplayStep::Receive(startup(I902).into_boxed_slice()),
            ReplayStep::Receive(printer_record(1, 0, &[0xc1]).into_boxed_slice()),
            ReplayStep::ExpectWrite(reply.clone().into_boxed_slice()),
            ReplayStep::Receive(printer_record(1, 8, &[]).into_boxed_slice()),
            ReplayStep::ExpectWrite(reply.into_boxed_slice()),
            end,
        ],
        timeout,
    )
    .unwrap()
}

#[tokio::test]
async fn printer_trace_and_replay_keep_independent_results_and_the_same_report() {
    let timing = SessionTiming::default();
    let policy = PrinterOutputPolicy::Capture;
    let (capture, network_trace) = TraceCapture::new(32).unwrap();
    let (mut network, mut peer) = session_with_capture(policy, timing, Some(capture)).await;
    peer.write_all(&[printer_record(1, 0, &[0xc1]), printer_record(1, 8, &[])].concat())
        .await
        .unwrap();
    exact(&mut peer, &framed(PrinterReply::NoError.record()).repeat(2)).await;
    let expected = next_job(&mut network).await;
    peer.shutdown().await.unwrap();
    assert!(matches!(ended(&network).await, PrinterEnd::Failure(_)));
    network.close().await;
    let network_events = network_trace.snapshot().events;
    assert_eq!(network_events.first().unwrap().kind, TraceKind::Opened);
    assert!(
        matches!(network_events.last().unwrap().kind, TraceKind::Ended(TraceEnd::Failed(error)) if error.failure == TransportFailure::Eof)
    );

    let (capture, replay_trace) = TraceCapture::new(32).unwrap();
    let (mut session, mut reader) = PrinterSession::open_replay(
        PrinterOptions::new(37),
        timing,
        policy,
        replay_job(ReplayStep::Eof, TEST_TIMEOUT),
        Some(capture),
    )
    .await
    .unwrap();
    let actual = next_job(&mut session).await;
    assert_eq!(actual.decoded.end, expected.decoded.end);
    let scs = |content| match content {
        PrinterContent::Scs {
            bytes,
            pages,
            truncated_tail,
        } => (bytes, pages, truncated_tail),
        PrinterContent::HostTransformed { .. } => panic!("expected a decoded SCS job"),
    };
    assert_eq!(scs(actual.decoded.content), scs(expected.decoded.content));
    assert!(matches!(actual.reply, PrinterJobReply::Flushed));
    assert_eq!(reader.wait().await, ReplayOutcome::Matched(ReplayEnd::Eof));
    assert!(matches!(ended(&session).await, PrinterEnd::Failure(_)));
    let events = replay_trace.snapshot().events;
    assert_eq!(events.first().unwrap().kind, TraceKind::Opened);
    assert!(
        matches!(events.last().unwrap().kind, TraceKind::Ended(TraceEnd::Failed(error)) if error.failure == TransportFailure::Eof)
    );
    assert_eq!(
        events
            .iter()
            .filter_map(|event| match event.kind {
                TraceKind::Write { bytes, outcome } => {
                    assert_eq!(outcome, TraceWriteOutcome::Flushed);
                    Some(bytes)
                }
                _ => None,
            })
            .sum::<usize>(),
        BINARY_REPLY.len() + 2 * framed(PrinterReply::NoError.record()).len()
    );
    assert_eq!(network_trace.snapshot().events, network_events);
}

#[tokio::test]
async fn replay_deadline_stops_printer_waiting_for_output_without_a_reader_waiter() {
    let (mut session, reader) = PrinterSession::open_replay(
        PrinterOptions::new(37),
        SessionTiming::default(),
        confirm(TEST_TIMEOUT, 8, 4096),
        replay_job(ReplayStep::Eof, Duration::from_millis(400)),
        None,
    )
    .await
    .unwrap();
    let job = next_job(&mut session).await;
    assert!(matches!(job.reply, PrinterJobReply::Awaiting(_)));
    ended(&session).await;
    let ReplayState::Finished(ReplayOutcome::Failed {
        position,
        reason: ReplayFailure::Deadline,
    }) = reader.state()
    else {
        panic!("replay deadline did not finish before the printer started closing");
    };
    assert_eq!(position.next, ReplayOperation::Write);
    assert!(!position.blocked);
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
async fn denied_external_admission_does_not_send_or_consume_the_held_reply() {
    let (mut session, mut peer) =
        session(confirm(TEST_TIMEOUT, 16, 4096), SessionTiming::default()).await;
    let token = awaiting(&mut session, &mut peer).await;
    let denied = session
        .submit_guarded(token.clone(), PrinterDecision::Written, || None::<()>)
        .unwrap();
    assert_eq!(
        time::timeout(TEST_TIMEOUT, denied.wait()).await.unwrap(),
        PrinterDecisionOutcome::NotAccepted
    );
    assert!(matches!(session.state(), PrinterState::WaitingForOutput(_)));
    assert!(
        time::timeout(Duration::from_millis(30), peer.read_u8())
            .await
            .is_err()
    );

    let allowed = session
        .submit_guarded(token, PrinterDecision::Cancel, || Some(()))
        .unwrap();
    exact(&mut peer, &framed(PrinterReply::NoError.record())).await;
    assert_eq!(
        time::timeout(TEST_TIMEOUT, allowed.wait()).await.unwrap(),
        PrinterDecisionOutcome::Accepted {
            decision: PrinterDecision::Cancel,
            delivery: PrinterReplyDelivery::Flushed,
        }
    );
    session.close().await;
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
