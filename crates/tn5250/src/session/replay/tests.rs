use super::*;
use crate::session::trace::{TraceCapture, TraceEnd, TraceKind, TraceWriteOutcome};
use crate::session::transport::{Transport, TransportDelivery, TransportFailure};
use std::future::poll_fn;

const TIME: Duration = Duration::from_secs(3);

fn fixture(
    steps: impl IntoIterator<Item = ReplayStep>,
    capture: Option<TraceCapture>,
) -> (Transport, ReplayReader) {
    Transport::open_replay(ReplayScript::new(steps, TIME).unwrap(), capture)
}

fn receive(bytes: &[u8]) -> ReplayStep {
    ReplayStep::Receive(bytes.into())
}

fn expect(bytes: &[u8]) -> ReplayStep {
    ReplayStep::ExpectWrite(bytes.into())
}

fn deadline() -> Instant {
    Instant::now() + TIME
}

#[test]
fn script_budget_and_boundaries_are_validated_before_opening() {
    use ReplayScriptError::*;
    assert!(matches!(ReplayScript::new([], TIME), Err(MissingEnd)));
    assert!(matches!(
        ReplayScript::new([ReplayStep::Eof], Duration::ZERO),
        Err(Timeout)
    ));
    assert!(matches!(
        ReplayScript::new([ReplayStep::Eof], MAX_REPLAY_TIME + Duration::from_secs(1)),
        Err(Timeout)
    ));
    assert!(matches!(
        ReplayScript::new([receive(b""), ReplayStep::Eof], TIME),
        Err(EmptyBytes)
    ));
    assert!(matches!(
        ReplayScript::new([ReplayStep::Eof, ReplayStep::Shutdown], TIME),
        Err(StepAfterEnd)
    ));
    assert!(matches!(
        ReplayScript::new([ReplayStep::HoldFlush], TIME),
        Err(FlushWithoutWrite)
    ));
    let maximum_steps = || (1..MAX_REPLAY_STEPS).map(|_| receive(b"x"));
    assert!(ReplayScript::new(maximum_steps().chain([ReplayStep::Eof]), TIME).is_ok());
    assert!(matches!(
        ReplayScript::new(
            maximum_steps().chain([receive(b"x"), ReplayStep::Eof]),
            TIME
        ),
        Err(StepLimit)
    ));
    assert!(matches!(
        ReplayScript::new(
            [
                ReplayStep::Receive(vec![0; MAX_REPLAY_BYTES - 1].into_boxed_slice()),
                expect(b"ab"),
                ReplayStep::Eof,
            ],
            TIME
        ),
        Err(ByteLimit)
    ));
}

#[tokio::test]
async fn split_inputs_and_different_write_chunk_boundaries_are_matched() {
    let (mut transport, mut reader) = fixture(
        [
            receive(b"ab"),
            receive(b"c"),
            expect(b"d"),
            expect(b"ef"),
            ReplayStep::Eof,
        ],
        None,
    );
    let mut byte = [0];
    for expected in b"abc" {
        assert_eq!(transport.read(&mut byte).await.unwrap(), 1);
        assert_eq!(byte[0], *expected);
    }
    transport.write(b"de", deadline()).await.unwrap();
    transport.write(b"f", deadline()).await.unwrap();
    assert_eq!(
        transport.read(&mut byte).await.unwrap_err().failure,
        TransportFailure::Eof
    );
    assert_eq!(reader.wait().await, ReplayOutcome::Matched(ReplayEnd::Eof));
    assert_eq!(
        transport
            .write(b"extra", deadline())
            .await
            .unwrap_err()
            .failure,
        TransportFailure::Closed
    );
    transport.close(deadline()).await.unwrap();
    assert_eq!(reader.wait().await, ReplayOutcome::Matched(ReplayEnd::Eof));
}

#[tokio::test]
async fn wrong_or_extra_bytes_and_early_shutdown_have_distinct_results() {
    let (mut transport, mut reader) = fixture([expect(b"abcdef"), ReplayStep::Eof], None);
    transport.write(b"ab", deadline()).await.unwrap();
    assert_eq!(
        transport
            .write(b"cdX", deadline())
            .await
            .unwrap_err()
            .failure,
        TransportFailure::Io
    );
    assert_eq!(
        reader.wait().await,
        ReplayOutcome::Failed {
            position: ReplayPosition {
                step: 1,
                offset: 4,
                next: ReplayOperation::Write,
                blocked: false,
            },
            reason: ReplayFailure::MismatchedByte,
        }
    );

    let (mut transport, mut reader) = fixture([expect(b"a"), ReplayStep::Eof], None);
    transport.write(b"ab", deadline()).await.unwrap_err();
    assert!(matches!(
        reader.wait().await,
        ReplayOutcome::Failed {
            position: ReplayPosition {
                step: 2,
                next: ReplayOperation::Read,
                ..
            },
            reason: ReplayFailure::UnexpectedWrite,
        }
    ));

    let (transport, mut reader) = fixture([ReplayStep::Eof], None);
    transport.close(deadline()).await.unwrap_err();
    assert!(matches!(
        reader.wait().await,
        ReplayOutcome::Failed {
            reason: ReplayFailure::EarlyShutdown,
            ..
        }
    ));

    let (transport, mut reader) = fixture([ReplayStep::Shutdown], None);
    transport.close(deadline()).await.unwrap();
    assert_eq!(
        reader.wait().await,
        ReplayOutcome::Matched(ReplayEnd::Shutdown)
    );
}

#[tokio::test]
async fn partial_write_and_flush_holds_are_observable_before_cancellation() {
    for (hold, operation, bytes) in [
        (ReplayStep::HoldWrite, ReplayOperation::Write, &b"abcd"[..]),
        (ReplayStep::HoldFlush, ReplayOperation::Flush, &b"ab"[..]),
    ] {
        let (capture, trace) = TraceCapture::new(4).unwrap();
        let (mut transport, mut reader) = fixture([expect(b"ab"), hold], Some(capture));
        let end = deadline();
        let mut write = Box::pin(transport.write(bytes, end));
        poll_fn(|cx| {
            assert!(write.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        })
        .await;
        let position = ReplayPosition {
            step: 2,
            offset: 0,
            next: operation,
            blocked: true,
        };
        assert_eq!(reader.state(), ReplayState::Running(position));
        drop(write);
        assert_eq!(
            reader.wait().await,
            ReplayOutcome::Failed {
                position,
                reason: ReplayFailure::Dropped,
            }
        );
        let events = trace.snapshot().events;
        assert_eq!(events.len(), 3);
        assert_eq!(
            events[1].kind,
            TraceKind::Write {
                bytes: bytes.len(),
                outcome: TraceWriteOutcome::CancelledPossiblySent
            }
        );
        assert_eq!(events[2].kind, TraceKind::Ended(TraceEnd::Dropped));
        drop(transport);
    }
}

#[tokio::test]
async fn a_matched_write_that_fails_its_flush_is_not_a_flushed_write() {
    let (capture, trace) = TraceCapture::new(4).unwrap();
    let (mut transport, mut reader) =
        fixture([expect(b"synthetic"), ReplayStep::FailFlush], Some(capture));
    let error = transport.write(b"synthetic", deadline()).await.unwrap_err();
    assert_eq!(error.failure, TransportFailure::Io);
    assert_eq!(error.delivery, TransportDelivery::PossiblySent);
    assert!(matches!(
        reader.wait().await,
        ReplayOutcome::Failed {
            position: ReplayPosition {
                step: 2,
                next: ReplayOperation::Flush,
                ..
            },
            reason: ReplayFailure::InjectedFlush,
        }
    ));
    let events = trace.snapshot().events;
    assert_eq!(
        events[1].kind,
        TraceKind::Write {
            bytes: 9,
            outcome: TraceWriteOutcome::Failed(error)
        }
    );
    assert_eq!(events[2].kind, TraceKind::Ended(TraceEnd::Failed(error)));
}

#[tokio::test]
async fn replay_deadline_finishes_when_the_owner_never_polls_the_stream() {
    let script = ReplayScript::new(
        [expect(b"operator output"), ReplayStep::Eof],
        Duration::from_millis(5),
    )
    .unwrap();
    let (mut transport, mut reader) = Transport::open_replay(script, None);
    let outcome = reader.wait().await;
    assert_eq!(
        outcome,
        ReplayOutcome::Failed {
            position: ReplayPosition {
                step: 1,
                offset: 0,
                next: ReplayOperation::Write,
                blocked: false
            },
            reason: ReplayFailure::Deadline,
        }
    );
    assert!(
        transport
            .write(b"operator output", deadline())
            .await
            .is_err()
    );
    assert_eq!(reader.wait().await, outcome);
}
