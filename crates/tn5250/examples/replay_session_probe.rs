//! Synthetic public-session smoke check. The fixture requires no sockets or credentials.

use std::{process::ExitCode, time::Duration};

use ts5250_tn5250::{
    aid_keys::AidKey,
    datastream::{
        DisplayConfig, DisplayState,
        effects::Effect,
        input::{ChoiceAction, InputAction, InputOutcome, PointerButton, PointerPhase},
        limits::DisplayLimits,
    },
    printer::{
        client::{PrinterJobReply, PrinterOutputPolicy, PrinterSession},
        connection::PrinterOptions,
        core::{PrinterJobEnd, PrinterReply},
        job::PrinterContent,
    },
    protocol::gds::{RecordOptions, build_negative_response, build_record, parse_record},
    screen::{
        field::ContinuedSegment,
        grid::{GridDirection, GridStroke},
        limits::ScreenLimits,
        model::PublicContent,
        scrollbar::ScrollbarAxis,
    },
    session::{
        client::{CommandOutcome, DisplaySession, SessionState, SessionTiming},
        config::DisplayOptions,
        interaction::{AidReceipt, Interaction},
        replay::{ReplayEnd, ReplayOutcome, ReplayScript, ReplayStep},
        trace::{TraceCapture, TraceEnd, TraceKind, TraceReader, TraceWriteOutcome},
        transport::TransportFailure,
    },
    terminal_type::ScreenSize,
};

const BINARY: [u8; 6] = [255, 253, 0, 255, 251, 0];
const BINARY_REPLY: [u8; 6] = [255, 251, 0, 255, 253, 0];
const LIMIT: Duration = Duration::from_secs(5);

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    if !std::env::args_os().skip(1).eq(["--self-check"]) {
        eprintln!("usage: replay_session_probe --self-check");
        return ExitCode::from(64);
    }
    let result = tokio::time::timeout(LIMIT, async {
        display().await?;
        programmed_pointer().await?;
        screen_controls().await?;
        printer().await
    })
    .await;
    if !matches!(result, Ok(Some(()))) {
        eprintln!("TN5250 synthetic session check failed");
        return ExitCode::FAILURE;
    }
    println!(r#"{{"version":1,"ok":true,"display":true,"printer":true,"trace":true}}"#);
    ExitCode::SUCCESS
}

async fn display() -> Option<()> {
    // D9/54 writes and enhanced field definitions share the same network save.
    let body = [
        4, 0x11, 0, 8, 0x11, 1, 1, 0xc1, 0x15, 0, 0x12, 0xd9, 0x60, 1, 0x20, 0, 0x20, 0, 4, 8, 7,
        0, 0, 5, 5, 2, 0, 0x11, 5, 10, 0x15, 0, 17, 0xd9, 0x51, 0x80, 0, 0, 5, 20, 8, 0x10, 0x80,
        0, 0, 0, 0xe6, 0xc9, 0x11, 8, 14, 0x15, 0, 28, 0xd9, 0x50, 0, 0, 0, 0x11, 0xf0, 0, 0, 0, 0,
        5, 1, 1, 0, 0, 0, 0, 8, 0x10, 0x40, 0, 0x80, 0xc4, 0xc2, 0xc3, 0x11, 15, 32, 0x15, 0, 15,
        0xd9, 0x53, 0x80, 0, 0, 0, 1, 0x2c, 0, 0, 0, 16, 8, 0x11, 3, 9, 0x1d, 0x40, 0, 0x20, 0, 6,
        0x11, 3, 10, 0x15, 0, 7, 0xd9, 0x54, 0x80, 0, 0xe9, 0x11, 4, 12, 0x15, 0, 10, 0xd9, 0x54,
        0x40, 0, 0x04, 0xb0, 0x30, 0x42, 0x11, 17, 4, 0x1d, 0x40, 0, 0x86, 1, 0x86, 0x80, 0x90, 4,
        0x91, 0xb0, 0x20, 0, 8, 0x11, 18, 4, 0x1d, 0x40, 0, 0x86, 2, 0x90, 4, 0x91, 0xb0, 0x20, 0,
        8, 0x11, 17, 5, 0x15, 0, 16, 0xd9, 0x54, 0x40, 0, 4, 0xb0, 0, b'N', 0, b'E', 0, b'W', 0,
        b'Z', 0x11, 18, 5, 0x15, 0, 12, 0xd9, 0x54, 0x40, 0, 4, 0xb0, 0, b'A', 0x30, 0x42,
    ];
    let display = build_record(3, &body, RecordOptions::default()).ok()?;
    let save = build_record(2, &[4, 2], RecordOptions::default()).ok()?;
    let config = DisplayConfig {
        ccsid: 37,
        alternate: ScreenSize::Size24x80,
    };
    let mut source = DisplayState::new(config, DisplayLimits::default()).ok()?;
    source.apply_record(&display).ok()?;
    let saved = source.apply_record(&save).ok()?;
    let reply = saved.effects.iter().find_map(|effect| match effect {
        Effect::SendRecord(bytes) => Some(bytes.as_slice()),
        _ => None,
    })?;
    let restored_body = parse_record(reply).ok()?.data;
    let changed = build_record(
        3,
        &[
            4, 0x11, 0, 0, 0x11, 1, 1, 0xc2, 0x15, 0, 9, 0xd9, 0x60, 1, 0x81, 0, 0, 0, 0x15, 0, 7,
            0xd9, 0x5f, 0, 0, 0,
        ],
        RecordOptions::default(),
    )
    .ok()?;
    let malformed = build_record(
        3,
        &[4, 0x11, 0, 0, 0x15, 0, 7, 0xd9, 0x52, 0, 0, 0],
        RecordOptions::default(),
    )
    .ok()?;
    let sense = build_negative_response(0x1005_0110).ok()?;
    // The second glyph identifies the final publication even if the replay runs ahead of the watcher.
    let after_restore = [
        restored_body,
        &[4, 0x11, 0, 8, 0x11, 1, 2, 0xc3, 4, 0x82, 0, 8],
    ]
    .concat();
    let restored = build_record(3, &after_restore, RecordOptions::default()).ok()?;
    let aid = build_record(
        3,
        &[
            18, 6, 0xf1, 0x11, 17, 5, 0x10, 0, 12, 0, b'N', 0, b'E', 0, b'W', 0, b'Z', 0, b'Q',
            0x30, 0x42,
        ],
        RecordOptions {
            flag2: 0x80,
            ..RecordOptions::default()
        },
    )
    .ok()?;
    let unlock = build_record(3, &[4, 0x11, 0, 8], RecordOptions::default()).ok()?;
    let script = ReplayScript::new(
        [
            ReplayStep::Receive(Box::new(BINARY)),
            ReplayStep::ExpectWrite(Box::new(BINARY_REPLY)),
            ReplayStep::Receive(frame(&display)),
            ReplayStep::Receive(frame(&save)),
            ReplayStep::ExpectWrite(frame(reply)),
            ReplayStep::Receive(frame(&changed)),
            ReplayStep::Receive(frame(&malformed)),
            ReplayStep::ExpectWrite(frame(&sense)),
            ReplayStep::Receive(frame(&restored)),
            ReplayStep::ExpectWrite(frame(&aid)),
            ReplayStep::Receive(frame(&unlock)),
            ReplayStep::Shutdown,
        ],
        LIMIT,
    )
    .ok()?;
    let (capture, trace) = TraceCapture::new(32).ok()?;
    let options = DisplayOptions::new(config);
    let (mut session, mut replay) =
        DisplaySession::open_replay(options, SessionTiming::default(), script, Some(capture))
            .await
            .ok()?;
    let mut updates = session.subscribe();
    let mut state = updates.latest();
    let limits = ScreenLimits::default();
    let (screen, version) = loop {
        match state {
            SessionState::Live {
                display: Some(view),
                ..
            } => {
                let screen = view.screen.snapshot(&limits).ok()?;
                if matches!(
                    screen.cells()[1].content,
                    PublicContent::Glyph { ch: 'C', .. }
                ) {
                    break (screen, view.version.clone()?);
                }
            }
            SessionState::Live { .. } => {}
            SessionState::Closed(_) => return None,
        }
        state = updates.changed().await?;
    };
    if !matches!(
        screen.cells()[0].content,
        PublicContent::Glyph { ch: 'A', .. }
    ) {
        return None;
    }
    for (row, col, expected) in [
        (2, 9, 'Z'),
        (3, 11, 'あ'),
        (16, 4, 'N'),
        (17, 4, 'A'),
        (17, 5, 'あ'),
    ] {
        let position = screen.geometry().position(row, col).ok()?;
        if !matches!(screen.cells()[position].content, PublicContent::Glyph { ch, .. } if ch == expected)
        {
            return None;
        }
    }
    if !screen
        .fields()
        .iter()
        .any(|field| field.continued == ContinuedSegment::First)
        || !screen
            .fields()
            .iter()
            .any(|field| field.continued == ContinuedSegment::Last)
    {
        return None;
    }
    let window = screen.windows().first()?;
    let title = window.title?;
    if screen.windows().len() != 1
        || screen.active_window() != Some(0)
        || !window.cursor_restricted
        || title.start != 331
        || !matches!(
            screen.cells()[title.start].content,
            PublicContent::Glyph { ch: 'W', .. }
        )
    {
        return None;
    }
    let cell = screen.geometry().position(4, 4).ok()?;
    if screen.grid().get(cell)?.stroke(GridDirection::Top)
        != Some(GridStroke {
            color: 4,
            line_style: 8,
        })
    {
        return None;
    }
    let field = screen.selections().first()?;
    let choice = field.choices.first()?;
    if screen.selections().len() != 1
        || !choice.selected
        || !matches!(
            screen.cells()[choice.text_start].content,
            PublicContent::Glyph { ch: 'D', .. }
        )
    {
        return None;
    }
    let bar = screen.scrollbars().first()?;
    if screen.scrollbars().len() != 1
        || bar.axis != ScrollbarAxis::Horizontal
        || bar.origin != 14 * 80 + 31
        || (bar.first, bar.thumb_offset, bar.thumb_length) != (16, 3, 1)
    {
        return None;
    }
    let moved = session
        .submit(
            version,
            Interaction::Input(InputAction::MoveTo { row: 17, column: 4 }),
        )
        .ok()?;
    let CommandOutcome::Applied(moved) = moved.wait().await else {
        return None;
    };
    if moved.outcome != Some(InputOutcome::Accepted) {
        return None;
    }
    let typed = session
        .submit(
            moved.next_version,
            Interaction::Input(InputAction::Character('Q')),
        )
        .ok()?;
    let CommandOutcome::Applied(typed) = typed.wait().await else {
        return None;
    };
    if typed.outcome != Some(InputOutcome::Accepted) {
        return None;
    }
    let sent = session
        .submit(
            typed.next_version,
            Interaction::Input(InputAction::Aid(AidKey::Enter)),
        )
        .ok()?;
    if !matches!(sent.wait().await, CommandOutcome::Applied(receipt) if matches!(receipt.aid, AidReceipt::Flushed))
    {
        return None;
    }
    let caret = screen.geometry().position(17, 4).ok()?;
    let version = loop {
        match session.state() {
            SessionState::Live {
                display: Some(view),
                ..
            } if !view.status.locked
                && matches!(
                    view.screen.snapshot(&limits).ok()?.cells()[caret].content,
                    PublicContent::Glyph { ch: 'Q', .. }
                ) =>
            {
                break view.version.clone()?;
            }
            SessionState::Live { .. } => {}
            SessionState::Closed(_) => return None,
        }
        updates.changed().await?;
    };
    let changed = session
        .submit(
            version,
            Interaction::Input(InputAction::Choose {
                field: 0,
                choice: 0,
                action: ChoiceAction::Deselect,
            }),
        )
        .ok()?;
    if !matches!(changed.wait().await, CommandOutcome::Applied(_))
        || !matches!(
            session.state(),
            SessionState::Live { display: Some(display), .. }
                if !display.screen.selections()[0].choices[0].selected
        )
    {
        return None;
    }
    session.close().await;
    (replay.wait().await == ReplayOutcome::Matched(ReplayEnd::Shutdown)
        && trace_end(&trace) == Some(TraceEnd::Closed))
    .then_some(())
}

/// Verify that a host gesture still reaches its marked coordinate after a network restore.
async fn programmed_pointer() -> Option<()> {
    let config = DisplayConfig {
        ccsid: 37,
        alternate: ScreenSize::Size24x80,
    };
    let mut source = DisplayState::new(config, DisplayLimits::default()).ok()?;
    let definition = build_record(
        3,
        &[
            4, 0x11, 0, 8, 0x15, 0, 11, 0xd9, 0x55, 0, 0, 0, 0xd0, 1, 5, 0x31, 4, 0x52, 0, 8,
        ],
        RecordOptions::default(),
    )
    .ok()?;
    source.apply_record(&definition).ok()?;
    let save = build_record(2, &[4, 2], RecordOptions::default()).ok()?;
    let saved = source.apply_record(&save).ok()?;
    let [Effect::SendRecord(saved)] = saved.effects.as_ref() else {
        return None;
    };
    let restore = build_record(
        3,
        parse_record(saved.as_slice()).ok()?.data,
        RecordOptions::default(),
    )
    .ok()?;
    let expected = build_record(
        3,
        &[6, 12, 0x80, 5, 10, 0x31],
        RecordOptions {
            flag2: 0x80,
            ..Default::default()
        },
    )
    .ok()?;
    let script = ReplayScript::new(
        [
            ReplayStep::Receive(Box::new(BINARY)),
            ReplayStep::ExpectWrite(Box::new(BINARY_REPLY)),
            ReplayStep::Receive(frame(&restore)),
            ReplayStep::ExpectWrite(frame(&expected)),
            ReplayStep::Shutdown,
        ],
        LIMIT,
    )
    .ok()?;
    let (mut session, mut replay) = DisplaySession::open_replay(
        DisplayOptions::new(config),
        SessionTiming::default(),
        script,
        None,
    )
    .await
    .ok()?;
    let mut updates = session.subscribe();
    let version = loop {
        match updates.latest() {
            SessionState::Live {
                display: Some(display),
                ..
            } if !display.status.locked => break display.version.clone()?,
            SessionState::Live { .. } => {}
            SessionState::Closed(_) => return None,
        }
        updates.changed().await?;
    };
    let gesture = |row, column, button, phase| {
        Interaction::Input(InputAction::Pointer {
            row,
            column,
            button,
            phase,
            shifted: false,
        })
    };
    let pressed = session
        .submit(
            version,
            gesture(4, 9, PointerButton::Left, PointerPhase::Press),
        )
        .ok()?;
    let CommandOutcome::Applied(pressed) = pressed.wait().await else {
        return None;
    };
    if !matches!(pressed.aid, AidReceipt::None) {
        return None;
    }
    let SessionState::Live {
        display: Some(marked),
        ..
    } = session.state()
    else {
        return None;
    };
    let snapshot = marked.screen.snapshot(&ScreenLimits::default()).ok()?;
    let at = snapshot.geometry().position(4, 9).ok()?;
    if !snapshot.grid().get(at)?.button_edge(GridDirection::Top) {
        return None;
    }
    let released = session
        .submit(
            pressed.next_version,
            gesture(5, 11, PointerButton::Right, PointerPhase::Click),
        )
        .ok()?;
    let CommandOutcome::Applied(released) = released.wait().await else {
        return None;
    };
    if !matches!(released.aid, AidReceipt::Flushed) {
        return None;
    }
    session.close().await;
    (replay.wait().await == ReplayOutcome::Matched(ReplayEnd::Shutdown)).then_some(())
}

/// Match the entire host print reply after restoring a highlighted field and button.
async fn screen_controls() -> Option<()> {
    let config = DisplayConfig {
        ccsid: 37,
        alternate: ScreenSize::Size24x80,
    };
    let record = |body: &[u8]| build_record(2, body, RecordOptions::default()).ok();
    let mut source = DisplayState::new(config, DisplayLimits::default()).ok()?;
    let setup = record(&[
        4, 0x11, 0, 8, 0x11, 2, 8, 0x1d, 0x46, 0, 0x89, 0x2d, 0x20, 0, 4, 0xc1, 0xc2, 0xc3, 0xc4,
        0x13, 2, 11, 0x11, 8, 14, 0x15, 0, 28, 0xd9, 0x50, 0, 0, 0, 0x41, 0x20, 0, 0, 0, 0, 5, 1,
        1, 0, 0, 0, 0, 8, 0x10, 0, 0, 0x80, 0xc1, 0xc2, 0xc3,
    ])?;
    source.apply_record(&setup).ok()?;
    let saved = source.apply_record(&record(&[4, 2])?).ok()?;
    let [Effect::SendRecord(saved)] = saved.effects.as_ref() else {
        return None;
    };
    let restore = record(parse_record(saved.as_slice()).ok()?.data)?;
    let request = record(&[4, 0x6c])?;
    let expected = source.apply_record(&request).ok()?;
    let [Effect::SendRecord(expected)] = expected.effects.as_ref() else {
        return None;
    };
    let body = parse_record(expected.as_slice()).ok()?.data;
    if !body
        .windows(5)
        .any(|part| part == [0x2d, 0xc1, 0xc2, 0xc3, 0xc4])
        || !body.windows(16).any(|part| {
            part == [
                0x2b, 0xfd, 6, 0, 0, 0x80, 15, 20, 0x2b, 0xfd, 6, 0, 0, 0x40, 15, 20,
            ]
        })
    {
        return None;
    }
    let script = ReplayScript::new(
        [
            ReplayStep::Receive(Box::new(BINARY)),
            ReplayStep::ExpectWrite(Box::new(BINARY_REPLY)),
            ReplayStep::Receive(frame(&restore)),
            ReplayStep::Receive(frame(&request)),
            ReplayStep::ExpectWrite(frame(expected.as_slice())),
            ReplayStep::Eof,
        ],
        LIMIT,
    )
    .ok()?;
    let (mut session, mut replay) = DisplaySession::open_replay(
        DisplayOptions::new(config),
        SessionTiming::default(),
        script,
        None,
    )
    .await
    .ok()?;
    let result = replay.wait().await;
    session.close().await;
    (result == ReplayOutcome::Matched(ReplayEnd::Eof)).then_some(())
}

async fn printer() -> Option<()> {
    let mut startup = build_record(0, &[0x40; 62], RecordOptions::default()).ok()?;
    startup[4] = 0x90;
    startup[16..20].copy_from_slice(&[0xc9, 0xf9, 0xf0, 0xf2]);
    let reply = frame(PrinterReply::NoError.record());
    let data = build_record(1, &[0xc1], RecordOptions::default()).ok()?;
    let mut end = build_record(1, &[], RecordOptions::default()).ok()?;
    end[7] = 0x08;
    let script = ReplayScript::new(
        [
            ReplayStep::Receive(Box::new(BINARY)),
            ReplayStep::ExpectWrite(Box::new(BINARY_REPLY)),
            ReplayStep::Receive(frame(&startup)),
            ReplayStep::Receive(frame(&data)),
            ReplayStep::ExpectWrite(reply.clone()),
            ReplayStep::Receive(frame(&end)),
            ReplayStep::ExpectWrite(reply),
            ReplayStep::Eof,
        ],
        LIMIT,
    )
    .ok()?;
    let (capture, trace) = TraceCapture::new(32).ok()?;
    let (mut session, mut replay) = PrinterSession::open_replay(
        PrinterOptions::new(37),
        SessionTiming::default(),
        PrinterOutputPolicy::Capture,
        script,
        Some(capture),
    )
    .await
    .ok()?;
    let job = session.next_job().await?;
    if job.decoded.end != PrinterJobEnd::EndOfJob
        || !matches!(job.reply, PrinterJobReply::Flushed)
        || !matches!(job.decoded.content, PrinterContent::Scs { bytes, pages, truncated_tail: false } if bytes == [0xc1] && pages.first().and_then(|page| page.lines.first()).is_some_and(|line| line == "A"))
        || replay.wait().await != ReplayOutcome::Matched(ReplayEnd::Eof)
    {
        return None;
    }
    session.close().await;
    matches!(trace_end(&trace), Some(TraceEnd::Failed(error)) if error.failure == TransportFailure::Eof)
        .then_some(())
}

fn trace_end(trace: &TraceReader) -> Option<TraceEnd> {
    let snapshot = trace.snapshot();
    if snapshot.evicted != 0
        || snapshot.events.first()?.kind != TraceKind::Opened
        || !snapshot.events.iter().any(|event| {
            matches!(
                event.kind,
                TraceKind::Write {
                    outcome: TraceWriteOutcome::Flushed,
                    ..
                }
            )
        })
    {
        return None;
    }
    match snapshot.events.last()?.kind {
        TraceKind::Ended(end) => Some(end),
        _ => None,
    }
}

fn frame(record: &[u8]) -> Box<[u8]> {
    let mut bytes = Vec::new();
    for &byte in record {
        bytes.push(byte);
        if byte == 255 {
            bytes.push(255);
        }
    }
    bytes.extend_from_slice(&[255, 239]);
    bytes.into_boxed_slice()
}
