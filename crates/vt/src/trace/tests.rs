use crate::{
    geometry::Size,
    session::{Config, Notice},
};

use super::*;

#[test]
fn trace_retains_a_bounded_prefix_and_reports_no_payload_in_debug() {
    let mut trace = Trace::new(8, 3).unwrap();
    trace.record(Direction::Received, b"body");
    trace.record(Direction::Sent, b"reply");
    trace.record(Direction::Received, b"later");
    trace.finish(End::PeerEof);
    let frames = trace.frames();
    assert_eq!(frames.len(), 2);
    assert_eq!(frames[0].direction(), Direction::Received);
    assert_eq!(frames[0].expose(), b"body");
    assert_eq!(frames[1].direction(), Direction::Sent);
    assert_eq!(frames[1].expose(), b"repl");
    assert_eq!(trace.summary().end, Some(End::Truncated));
    assert_eq!(trace.summary().bytes, 8);
    let diagnostic = format!("{trace:?}{frames:?}");
    assert!(!diagnostic.contains("body"));
    assert!(!diagnostic.contains("repl"));
}

#[test]
fn trace_limits_count_nonempty_frames_and_report_a_clean_exact_boundary() {
    let mut trace = Trace::new(2, 1).unwrap();
    trace.record(Direction::Sent, b"ok");
    trace.record(Direction::Received, b"");
    trace.finish(End::LocalClose);
    assert_eq!(trace.summary().end, Some(End::LocalClose));
    let mut trace = Trace::new(50, 1).unwrap();
    trace.record(Direction::Sent, b"A");
    trace.record(Direction::Received, b"B");
    assert_eq!(trace.summary().frames, 1);
    assert_eq!(trace.summary().end, Some(End::Truncated));
    assert_eq!(Trace::new(0, 1).unwrap_err(), TraceError::Limit);
    assert_eq!(
        Trace::new(MAX_TRACE_BYTES + 1, 1).unwrap_err(),
        TraceError::Limit
    );
    assert_eq!(
        Trace::new(1, MAX_TRACE_FRAMES + 1).unwrap_err(),
        TraceError::Limit
    );
}

#[test]
fn synthetic_replay_routes_wire_data_through_the_live_session() {
    let mut session = Session::new(Config {
        size: Size::new(2, 8).unwrap(),
        ..Config::default()
    })
    .unwrap();
    let chunks = [b"A\xff".as_slice(), b"\xfb\x01\x1b[6n\x07", b"\xe6"];
    let mut notices = Vec::new();
    let mut replies = Vec::new();
    replay(&mut session, chunks, true, |effect| match effect {
        Replayed::Notice(notice) => notices.push(notice),
        Replayed::Reply(reply) => replies.push(reply.expose().to_vec()),
    })
    .unwrap();
    assert_eq!(
        notices,
        [
            Notice::Display { generation: 1 },
            Notice::Bell,
            Notice::TextReplacement,
            Notice::Display { generation: 2 },
            Notice::PeerClosed
        ]
    );
    assert_eq!(replies, [b"\xff\xfd\x01".as_slice(), b"\x1b[1;2R"]);
    assert_eq!(
        session.terminal().buffer().cell(0, 1).unwrap().scalar,
        Some('�')
    );
    assert!(session.telnet().host_echoes());
    assert!(session.is_closed());
}

#[test]
fn truncated_replay_does_not_finalize_pending_multibyte_text() {
    let mut session = Session::new(Config::default()).unwrap();
    replay(&mut session, [b"\xe6".as_slice()], false, |_| {
        panic!("incomplete text")
    })
    .unwrap();
    assert!(!session.is_closed());
    replay(&mut session, [b"\x97\xa5".as_slice()], true, |_| {}).unwrap();
    assert_eq!(
        session.terminal().buffer().cell(0, 0).unwrap().scalar,
        Some('日')
    );
    let mut session = Session::new(Config::default()).unwrap();
    assert_eq!(
        replay(
            &mut session,
            std::iter::repeat_n(b"".as_slice(), MAX_TRACE_FRAMES + 1),
            false,
            |_| {}
        ),
        Err(TraceError::Limit)
    );
}
