use super::*;

#[test]
fn capacity_is_explicit_and_drops_the_oldest_event() {
    assert!(TraceCapture::new(0).is_err());
    assert!(TraceCapture::new(MAX_TRACE_EVENTS + 1).is_err());
    assert!(TraceCapture::new(MAX_TRACE_EVENTS).is_ok());
    let (capture, reader) = TraceCapture::new(2).unwrap();
    assert!(reader.snapshot().events.is_empty());
    let mut recorder = capture.start();
    recorder.record(TraceKind::Opened);
    recorder.record(TraceKind::Read { bytes: 29 });
    recorder.end(TraceEnd::Closed);
    recorder.record(TraceKind::Read { bytes: 10 });
    drop(recorder);

    let snapshot = reader.snapshot();
    assert_eq!(snapshot.evicted, 1);
    assert_eq!(snapshot.events.len(), 2);
    assert_eq!(snapshot.events[0].sequence, 2);
    assert_eq!(snapshot.events[0].kind, TraceKind::Read { bytes: 29 });
    assert_eq!(snapshot.events[1].sequence, 3);
    assert_eq!(snapshot.events[1].kind, TraceKind::Ended(TraceEnd::Closed));
    assert!(snapshot.events[0].elapsed <= snapshot.events[1].elapsed);
    assert!(!snapshot.sequence_exhausted);
}

#[test]
fn a_reader_keeps_only_its_own_connection_and_survives_the_recorder() {
    let (first, first_reader) = TraceCapture::new(2).unwrap();
    let (second, second_reader) = TraceCapture::new(2).unwrap();
    let first = first.start();
    first.record(TraceKind::Opened);
    drop(first);
    drop(second);

    assert_eq!(
        first_reader.snapshot().events[1].kind,
        TraceKind::Ended(TraceEnd::Dropped)
    );
    assert!(second_reader.snapshot().events.is_empty());
}

#[test]
fn sequence_limit_cannot_wrap_or_reuse_a_number() {
    let (capture, reader) = TraceCapture::new(1).unwrap();
    lock(&capture.0).last = u64::MAX - 1;
    let mut recorder = capture.start();
    recorder.record(TraceKind::Opened);
    assert!(!reader.snapshot().sequence_exhausted);
    recorder.end(TraceEnd::Closed);
    let snapshot = reader.snapshot();
    assert!(snapshot.sequence_exhausted);
    assert_eq!(snapshot.events.len(), 1);
    assert_eq!(snapshot.events[0].sequence, u64::MAX);
    assert_eq!(snapshot.events[0].kind, TraceKind::Opened);
}
