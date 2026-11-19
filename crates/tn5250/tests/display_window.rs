#![cfg(feature = "client")]
//! A shaped window error is a host reply. The public session still publishes and accepts input.

use std::time::Duration;
use ts5250_tn5250::{
    datastream::{
        DisplayConfig,
        input::{InputAction, InputKey},
    },
    protocol::gds::{RecordOptions, build_negative_response, build_record},
    screen::{limits::ScreenLimits, model::PublicContent},
    session::{
        client::{CommandOutcome, DisplaySession, SessionState, SessionTiming},
        config::DisplayOptions,
        interaction::Interaction,
        replay::{ReplayEnd, ReplayOutcome, ReplayScript, ReplayStep},
    },
    terminal_type::ScreenSize,
};

const LIMIT: Duration = Duration::from_secs(5);

fn telnet_record(record: &[u8]) -> Box<[u8]> {
    let mut bytes = Vec::new();
    for &byte in record {
        bytes.push(byte);
        if byte == 255 {
            bytes.push(byte);
        }
    }
    bytes.extend_from_slice(&[255, 239]);
    bytes.into_boxed_slice()
}

fn record(body: &[u8]) -> ReplayStep {
    ReplayStep::Receive(telnet_record(
        &build_record(3, body, RecordOptions::default()).unwrap(),
    ))
}

#[tokio::test]
async fn a_session_flushes_window_sense_then_publishes_and_handles_arrows() {
    let window = [
        4, 0x11, 0, 8, 0x11, 5, 10, 0x15, 0, 17, 0xd9, 0x51, 0x80, 0, 0, 5, 20, 8, 0x10, 0x80, 0,
        0, 0, 0xc1, 0xc2,
    ];
    let bad = [
        4, 0x11, 0, 8, 0x11, 1, 1, 0xc1, 0x15, 0, 7, 0xd9, 0x52, 0, 0, 0, 0x11, 1, 2, 0xc2,
    ];
    let script = ReplayScript::new(
        [
            ReplayStep::Receive(Box::new([255, 253, 0, 255, 251, 0])),
            ReplayStep::ExpectWrite(Box::new([255, 251, 0, 255, 253, 0])),
            record(&window),
            record(&bad),
            ReplayStep::ExpectWrite(telnet_record(
                &build_negative_response(0x1005_0110).unwrap(),
            )),
            record(&[4, 0x11, 0, 8, 0x11, 1, 3, 0xc3]),
            ReplayStep::Shutdown,
        ],
        LIMIT,
    )
    .unwrap();
    let options = DisplayOptions::new(DisplayConfig {
        ccsid: 37,
        alternate: ScreenSize::Size24x80,
    });
    let (mut session, mut replay) =
        DisplaySession::open_replay(options, SessionTiming::default(), script, None)
            .await
            .unwrap();
    let mut updates = session.subscribe();
    let (view, screen) = tokio::time::timeout(LIMIT, async {
        let mut state = updates.latest();
        loop {
            if let SessionState::Live {
                display: Some(view),
                ..
            } = state
            {
                let screen = view.screen.snapshot(&ScreenLimits::default()).unwrap();
                if matches!(
                    screen.cells()[2].content,
                    PublicContent::Glyph { ch: 'C', .. }
                ) {
                    break (view, screen);
                }
            }
            state = updates
                .changed()
                .await
                .expect("session closed before the next host frame");
        }
    })
    .await
    .unwrap();
    assert!(matches!(
        screen.cells()[0].content,
        PublicContent::Glyph { ch: 'A', .. }
    ));
    assert!(!matches!(
        screen.cells()[1].content,
        PublicContent::Glyph { ch: 'B', .. }
    ));
    assert!(matches!(
        screen.cells()[331].content,
        PublicContent::Glyph { ch: 'A', .. }
    ));
    assert_eq!(screen.active_window(), Some(0));
    assert!(screen.windows()[0].cursor_restricted);

    let mut version = view.version.clone().unwrap();
    for (action, position) in [
        (InputAction::MoveTo { row: 6, column: 13 }, 493),
        (InputAction::Key(InputKey::Up), 413),
        (InputAction::Key(InputKey::Up), 733),
    ] {
        let command = session.submit(version, Interaction::Input(action)).unwrap();
        assert!(matches!(
            tokio::time::timeout(LIMIT, command.wait()).await.unwrap(),
            CommandOutcome::Applied(_)
        ));
        let SessionState::Live {
            display: Some(current),
            ..
        } = session.state()
        else {
            panic!("session did not publish the input");
        };
        assert_eq!(current.status.cursor, position);
        version = current.version.clone().unwrap();
    }
    session.close().await;
    assert_eq!(
        tokio::time::timeout(LIMIT, replay.wait()).await.unwrap(),
        ReplayOutcome::Matched(ReplayEnd::Shutdown)
    );
}
