#![cfg(feature = "client")]
//! Public native session contracts are exercised beside a synthetic local TCP host.
use std::{net::Ipv4Addr, num::NonZeroU16, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    sync::oneshot,
    time,
};
use ts5250_tn5250::{
    aid_keys::AidKey,
    datastream::{
        DisplayConfig,
        input::{
            ChoiceAction, InputAction, InputBlock, InputKey, InputOutcome, PointerButton,
            PointerPhase, ScrollbarTarget,
        },
        query_reply::DisplayProfile,
    },
    protocol::gds::{RecordOptions, build_record, parse_record},
    screen::{
        field::ContinuedSegment,
        grid::{GridDirection, GridStroke},
        limits::ScreenLimits,
        model::PublicContent,
    },
    session::{
        auth::{AuthFuture, AuthProvider, Authentication, SubstituteKind},
        client::{
            CommandOutcome, DisplaySession, SessionEnd, SessionState, SessionTiming,
            SessionUpdates, SubmitError,
        },
        config::DisplayOptions,
        conversation::{ConversationError, DisplayUpdate, Presentation},
        interaction::{AidDelivery, AidReceipt, DisplayVersion, Interaction, InteractionRefusal},
        replay::{
            ReplayEnd, ReplayFailure, ReplayOperation, ReplayOutcome, ReplayScript, ReplayState,
            ReplayStep,
        },
        trace::{TraceCapture, TraceEnd, TraceKind},
        transport::{ConnectTimeouts, TransportConfig, TransportSecurity},
    },
    terminal_type::ScreenSize,
};

const IO_TIMEOUT: Duration = Duration::from_secs(5);
const WORK: Duration = Duration::from_millis(100);

fn options() -> DisplayOptions {
    DisplayOptions::new(DisplayConfig {
        ccsid: 37,
        alternate: ScreenSize::Size24x80,
    })
}

fn timing() -> SessionTiming {
    SessionTiming::new(Duration::from_secs(3), WORK, Duration::from_secs(1)).unwrap()
}

async fn open(options: DisplayOptions) -> (DisplaySession, TcpStream) {
    open_with_capture(options, None).await
}

async fn open_with_capture(
    options: DisplayOptions,
    capture: Option<TraceCapture>,
) -> (DisplaySession, TcpStream) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let port = NonZeroU16::new(listener.local_addr().unwrap().port()).unwrap();
    let config = TransportConfig::prepare(
        "127.0.0.1",
        port,
        TransportSecurity::Plaintext,
        ConnectTimeouts::default(),
    )
    .unwrap();
    let session = match capture {
        Some(capture) => DisplaySession::connect_traced(&config, options, timing(), capture).await,
        None => DisplaySession::connect(&config, options, timing()).await,
    }
    .unwrap();
    let (peer, _) = listener.accept().await.unwrap();
    (session, peer)
}

fn display_record(byte: u8) -> Vec<u8> {
    let mut record =
        build_record(3, &[4, 17, 0, 8, 17, 1, 1, byte], RecordOptions::default()).unwrap();
    assert!(!record.contains(&255));
    record.extend_from_slice(&[255, 239]);
    record
}

async fn negotiate(peer: &mut TcpStream) {
    peer.write_all(&[&[255, 253, 0, 255, 251, 0], display_record(0xc1).as_slice()].concat())
        .await
        .unwrap();
    let mut reply = [0; 6];
    time::timeout(IO_TIMEOUT, peer.read_exact(&mut reply))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(reply, [255, 251, 0, 255, 253, 0]);
}

#[tokio::test]
async fn saved_display_options_carry_the_associated_printer_on_the_native_wire() {
    for name in [None, Some("PR@_01")] {
        let mut configuration = options();
        configuration.associated_printer = name.map(|value| value.encode_utf16().collect());
        let (mut session, mut peer) = open(configuration).await;
        peer.write_all(&[255, 253, 39]).await.unwrap();
        let mut will = [0; 3];
        time::timeout(IO_TIMEOUT, peer.read_exact(&mut will))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(will, [255, 251, 39]);

        let mut request = vec![255, 250, 39, 1, 3];
        request.extend_from_slice(b"IBMASSOCPRT");
        request.extend_from_slice(&[255, 240]);
        peer.write_all(&request).await.unwrap();

        let mut reply = vec![255, 250, 39, 0, 3];
        reply.extend_from_slice(b"IBMASSOCPRT");
        if let Some(name) = name {
            reply.push(1);
            reply.extend_from_slice(name.as_bytes());
        }
        reply.extend_from_slice(&[255, 240]);
        let mut actual = vec![0; reply.len()];
        time::timeout(IO_TIMEOUT, peer.read_exact(&mut actual))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(actual, reply);

        negotiate(&mut peer).await;
        ready(&session).await;
        session.close().await;
        let mut tail = [0; 1];
        assert_eq!(
            time::timeout(IO_TIMEOUT, peer.read(&mut tail))
                .await
                .unwrap()
                .unwrap(),
            0
        );
    }
}

#[tokio::test]
async fn guarded_worker_refuses_before_any_native_interaction() {
    let (mut session, mut peer) = open(options()).await;
    negotiate(&mut peer).await;
    let (version, _) = ready(&session).await;
    let queued = session
        .submit_guarded(
            version,
            Interaction::Input(InputAction::Aid(AidKey::Enter)),
            || false,
        )
        .unwrap();
    let delivery = queued.delivery();
    assert!(matches!(queued.wait().await, CommandOutcome::NotStarted));
    assert_eq!(delivery.latest(), AidDelivery::NotSent);
    assert!(matches!(session.state(), SessionState::Live { .. }));
    assert!(
        time::timeout(Duration::from_millis(50), peer.read_u8())
            .await
            .is_err()
    );
    session.close().await;
}

#[tokio::test]
async fn guarded_deferred_aid_is_discarded_if_authority_changes_before_host_dispatch() {
    use std::sync::atomic::{AtomicBool, Ordering};

    let (mut session, mut peer) = open(options()).await;
    negotiate(&mut peer).await;
    let (initial, _) = ready(&session).await;
    let mut clear =
        build_record(2, &[4, 0xf3, 0, 4, 0xd9, 0x71], RecordOptions::default()).unwrap();
    clear.extend([255, 239]);
    peer.write_all(&clear).await.unwrap();
    let mut updates = session.subscribe();
    let (version, _) = view(
        wait_for(&mut updates, |state| {
            matches!(state, SessionState::Live { display: Some(display), .. }
            if display.version.as_ref().is_some_and(|version| version != &initial))
        })
        .await,
    );
    let active = Arc::new(AtomicBool::new(true));
    let proof = active.clone();
    let command = session
        .submit_guarded(
            version,
            Interaction::Input(InputAction::Aid(AidKey::Enter)),
            move || proof.load(Ordering::Acquire),
        )
        .unwrap();
    let CommandOutcome::Applied(receipt) = command.wait().await else {
        panic!("AID was not admitted")
    };
    let AidReceipt::Waiting(delivery) = receipt.aid else {
        panic!("expected deferred AID")
    };
    active.store(false, Ordering::Release);
    let mut read = build_record(2, &[4, 0x42, 0, 0], RecordOptions::default()).unwrap();
    read.extend([255, 239]);
    peer.write_all(&read).await.unwrap();
    assert_eq!(
        time::timeout(IO_TIMEOUT, delivery.wait()).await.unwrap(),
        AidDelivery::NotSent
    );
    time::timeout(IO_TIMEOUT, session.wait_closed())
        .await
        .unwrap();
    assert!(matches!(session.state(), SessionState::Closed(_)));
    let mut byte = [0];
    assert_eq!(
        time::timeout(IO_TIMEOUT, peer.read(&mut byte))
            .await
            .unwrap()
            .unwrap(),
        0
    );
}

async fn wait_for(
    updates: &mut SessionUpdates,
    predicate: impl Fn(&SessionState) -> bool,
) -> SessionState {
    time::timeout(IO_TIMEOUT, async {
        let mut state = updates.latest();
        while !predicate(&state) {
            state = updates
                .changed()
                .await
                .expect("session terminated before predicate");
        }
        state
    })
    .await
    .unwrap()
}

fn view(state: SessionState) -> (DisplayVersion, Arc<DisplayUpdate>) {
    let SessionState::Live {
        presentation: Presentation::Display,
        display: Some(display),
        ..
    } = state
    else {
        panic!("no current 5250 display");
    };
    (display.version.clone().unwrap(), display)
}

async fn ready(session: &DisplaySession) -> (DisplayVersion, Arc<DisplayUpdate>) {
    view(
        wait_for(&mut session.subscribe(), |state| {
            matches!(
                state,
                SessionState::Live {
                    presentation: Presentation::Display,
                    display: Some(_),
                    ..
                }
            )
        })
        .await,
    )
}

async fn send_display_command(peer: &mut TcpStream, opcode: u8, body: &[u8]) {
    let record = build_record(opcode, body, RecordOptions::default()).unwrap();
    let mut framed = Vec::with_capacity(record.len() + 2);
    for byte in record {
        framed.push(byte);
        if byte == 255 {
            framed.push(byte);
        }
    }
    framed.extend([255, 239]);
    peer.write_all(&framed).await.unwrap();
}

async fn read_display_reply(peer: &mut TcpStream) -> Vec<u8> {
    // The synthetic peer sends one command at a time and expects one Telnet record.
    let mut receiver = BufReader::new(peer);
    time::timeout(IO_TIMEOUT, async {
        let mut record = Vec::new();
        loop {
            let byte = receiver.read_u8().await.unwrap();
            if byte == 255 {
                match receiver.read_u8().await.unwrap() {
                    239 => return record,
                    255 => (),
                    command => panic!("unexpected Telnet command {command}"),
                }
            }
            record.push(byte);
            assert!(record.len() <= usize::from(u16::MAX));
        }
    })
    .await
    .unwrap()
}

/// The synthetic host uses the reported D9/70 profile to decide which orders to send.
async fn query_device(peer: &mut TcpStream) -> [u8; 68] {
    send_display_command(peer, 2, &[4, 0xf3, 0, 5, 0xd9, 0x70, 0]).await;
    let response = read_display_reply(peer).await;
    let packet = parse_record(&response).unwrap();
    assert_eq!(packet.flag2, 0x80);
    let (header, capabilities) = packet.data.split_at(3);
    assert_eq!(header, &[0, 0, 0x88]);
    capabilities.try_into().unwrap()
}

async fn open_enhanced(mut options: DisplayOptions) -> (DisplaySession, TcpStream) {
    options.profile = DisplayProfile::Enhanced;
    let (session, mut peer) = open(options).await;
    negotiate(&mut peer).await;
    assert_eq!(&query_device(&mut peer).await[50..52], &[0x0f, 0xc8]);
    (session, peer)
}

#[tokio::test]
async fn host_selects_screen_controls_from_the_advertised_display_profile() {
    for (ccsid, alternate, rows, cols, model) in [
        (37, ScreenSize::Size24x80, 24, 80, 0x11),
        (939, ScreenSize::Size27x132, 27, 132, 0x31),
    ] {
        for profile in [DisplayProfile::Standard, DisplayProfile::Enhanced] {
            let mut config = DisplayOptions::new(DisplayConfig { ccsid, alternate });
            config.profile = profile;
            let (mut session, mut peer) = open(config).await;
            negotiate(&mut peer).await;
            let (initial, _) = ready(&session).await;
            let capabilities = query_device(&mut peer).await;
            assert_eq!(capabilities[47], model);
            assert_eq!(capabilities[65], 0);
            let (enhanced, glyph, host_glyph) = match &capabilities[50..52] {
                [0, 0] => (false, 'S', 0xe2),
                [0x0f, 0xc8] => (true, 'E', 0xc5),
                group => panic!("unrecognized capability group {group:?}"),
            };
            assert_eq!(enhanced, profile == DisplayProfile::Enhanced);
            assert_eq!(
                &capabilities[58..60],
                &[u8::from(enhanced && ccsid == 939); 2]
            );

            // Select the screen only from the reply. Both branches send normal field data.
            let mut setup = vec![4, 0x11, 0, 8, 0x11, 1, 1, host_glyph];
            if enhanced {
                setup.extend([
                    0x11, 5, 10, 0x15, 0, 28, 0xd9, 0x50, 0, 0, 0, 0x11, 0xf0, 0, 0, 0, 0, 5, 1, 1,
                    0, 0, 0, 0, 8, 0x10, 0, 0, 0x80, 0xc1, 0xc2, 0xc3,
                ]);
            }
            if rows == 27 {
                send_display_command(&mut peer, 2, &[4, 0x20, 0]).await;
            }
            send_display_command(&mut peer, 3, &setup).await;
            let limits = ScreenLimits::default();
            let (version, view) = view(
                wait_for(&mut session.subscribe(), |state| {
                    matches!(state, SessionState::Live {display: Some(display), ..}
                    if display.screen.row_text(0, &limits).unwrap().starts_with(glyph))
                })
                .await,
            );
            let screen = view.screen.snapshot(&limits).unwrap();
            assert_eq!(
                (screen.geometry().rows(), screen.geometry().cols()),
                (rows, cols)
            );
            assert_eq!(screen.selections().len(), usize::from(enhanced));

            if enhanced {
                let choose = Interaction::Input(InputAction::Choose {
                    field: 0,
                    choice: 0,
                    action: ChoiceAction::Select,
                });
                assert!(matches!(
                    session
                        .submit(initial, choose.clone())
                        .unwrap()
                        .wait()
                        .await,
                    CommandOutcome::Refused(InteractionRefusal::StaleDisplay)
                ));
                assert!(matches!(
                    session.submit(version, choose.clone()).unwrap().wait().await,
                    CommandOutcome::Applied(receipt) if receipt.outcome == Some(InputOutcome::Accepted)
                ));
                send_display_command(&mut peer, 2, &[4, 0x83]).await;
                let reply = read_display_reply(&mut peer).await;
                assert_eq!(
                    &parse_record(&reply).unwrap().data[3..],
                    &[0x11, 5, 11, 0, 0x20]
                );

                let window = [
                    4, 0x11, 0, 8, 0x11, 8, 15, 0x15, 0, 17, 0xd9, 0x51, 0x80, 0, 0, 5, 20, 8,
                    0x10, 0x80, 0, 0, 0, 0xc1, 0xc2,
                ];
                send_display_command(&mut peer, 3, &window).await;
                let mut updates = session.subscribe();
                wait_for(&mut updates, |state| {
                    matches!(state, SessionState::Live {display: Some(display), ..}
                        if display.screen.windows().len() == 1)
                })
                .await;
                send_display_command(&mut peer, 2, &[4, 3, 7, 1, 0, 14, 42]).await;
                let saved = read_display_reply(&mut peer).await;
                let restore = parse_record(&saved).unwrap().data;
                let clear = if rows == 27 {
                    &[4, 0x20, 0][..]
                } else {
                    &[4, 0x40][..]
                };
                send_display_command(&mut peer, 2, clear).await;
                wait_for(&mut updates, |state| {
                    matches!(state, SessionState::Live {display: Some(display), ..}
                        if display.screen.windows().is_empty())
                })
                .await;
                send_display_command(&mut peer, 2, restore).await;
                wait_for(&mut updates, |state| {
                    matches!(state, SessionState::Live {display: Some(display), ..}
                        if display.screen.windows().len() == 1)
                })
                .await;
            } else {
                send_display_command(&mut peer, 2, &[4, 0x62]).await;
                let reply = read_display_reply(&mut peer).await;
                let body = parse_record(&reply).unwrap().data;
                assert_eq!(body.len(), rows * cols);
                assert_eq!(body[0], host_glyph);
            }
            session.close().await;
            assert_eq!(
                time::timeout(IO_TIMEOUT, peer.read_u8())
                    .await
                    .unwrap()
                    .unwrap_err()
                    .kind(),
                std::io::ErrorKind::UnexpectedEof
            );
        }
    }
}

#[tokio::test]
async fn public_screen_print_error_and_highlight_round_trip() {
    let (mut session, mut peer) = open_enhanced(options()).await;
    ready(&session).await;
    let mut updates = session.subscribe();

    // The focused input-only field and a separate graphical button share a host save.
    let setup = [
        4, 0x11, 0, 8, 0x11, 2, 8, 0x1d, 0x46, 0, 0x89, 0x2d, 0x20, 0, 4, 0xc1, 0xc2, 0xc3, 0xc4,
        0x13, 1, 10, 0x11, 8, 14, 0x15, 0, 28, 0xd9, 0x50, 0, 0, 0, 0x41, 0x20, 0, 0, 0, 0, 5, 1,
        1, 0, 0, 0, 0, 8, 0x10, 0, 0, 0x80, 0xc1, 0xc2, 0xc3,
    ];
    send_display_command(&mut peer, 3, &setup).await;
    let (version, _) = view(
        wait_for(&mut updates, |state| {
            if let SessionState::Closed(end) = state {
                panic!("screen control setup failed: {end:?}");
            }
            matches!(state, SessionState::Live {display: Some(display), ..}
            if !display.status.locked && display.screen.selections().len() == 1)
        })
        .await,
    );
    let CommandOutcome::Applied(moved) = session
        .submit(
            version.clone(),
            Interaction::Input(InputAction::MoveTo { row: 1, column: 10 }),
        )
        .unwrap()
        .wait()
        .await
    else {
        panic!("highlight entry was refused");
    };
    assert!(!view(session.state()).1.status.cursor_visible);
    assert_eq!(view(session.state()).1.status.cursor, 88);
    send_display_command(&mut peer, 2, &[4, 2]).await;
    let save = read_display_reply(&mut peer).await;
    let restore = parse_record(&save).unwrap().data;
    assert_eq!(restore[32] & 0x20, 0x20);

    // 0x22's optional IC moves the physical cursor while ACK retains the field focus.
    send_display_command(&mut peer, 2, &[4, 0x22, 1, 1, 0x13, 4, 11, 0xd1, 4, 0x62]).await;
    let reply = read_display_reply(&mut peer).await;
    let body = parse_record(&reply).unwrap().data;
    assert_eq!((body[87], body[23 * 80]), (0x2d, 0xd1));
    let (error_version, error) = view(wait_for(&mut updates, |state| {
        matches!(state, SessionState::Live {indicators, ..} if indicators.error_message)
    }).await);
    assert_eq!(error.status.cursor, 250);
    assert!(!error.status.cursor_visible);
    assert!(matches!(
        session
            .submit(moved.next_version, Interaction::AcknowledgeMessage)
            .unwrap()
            .wait()
            .await,
        CommandOutcome::Refused(InteractionRefusal::StaleDisplay)
    ));
    let CommandOutcome::Applied(ack) = session
        .submit(error_version, Interaction::AcknowledgeMessage)
        .unwrap()
        .wait()
        .await
    else {
        panic!("error acknowledgement was refused");
    };
    assert!(
        view(session.state())
            .1
            .screen
            .row_text(23, &ScreenLimits::default())
            .unwrap()
            .trim()
            .is_empty()
    );

    send_display_command(&mut peer, 2, restore).await;
    let (_, restored) = view(
        wait_for(&mut updates, |state| {
            matches!(state, SessionState::Live {display: Some(display), ..}
            if display.version.as_ref().is_some_and(|version| version != &ack.next_version)
                && display.status.cursor == 88)
        })
        .await,
    );
    assert!(!restored.status.cursor_visible);
    let grid = [
        0x2b, 0xfd, 6, 0, 0, 0x80, 15, 20, 0x2b, 0xfd, 6, 0, 0, 0x40, 15, 20,
    ];
    for command in [0x66, 0x68, 0x6a, 0x6c] {
        send_display_command(&mut peer, 2, &[4, command]).await;
        let reply = read_display_reply(&mut peer).await;
        let record = parse_record(&reply).unwrap();
        assert_eq!(record.flag2, 0x80);
        let body = record.data;
        match command {
            0x66 => assert_eq!(&body[87..92], &[0x2d, 0xc1, 0xc2, 0xc3, 0xc4]),
            0x68 => assert!(
                body.windows(5)
                    .any(|bytes| bytes == [0x2d, 0xc1, 0xc2, 0xc3, 0xc4])
            ),
            0x6a | 0x6c => {
                let header = body
                    .windows(grid.len())
                    .position(|bytes| bytes == grid)
                    .unwrap()
                    - 5;
                assert_eq!(body[header], 7);
                assert_eq!(&body[header + 3..header + 5], &[0, 16]);
                assert_eq!(
                    body.windows(grid.len())
                        .filter(|bytes| *bytes == grid)
                        .count(),
                    1
                );
                if command == 0x6c {
                    let len = usize::from(u16::from_be_bytes([body[header + 1], body[header + 2]]));
                    assert_eq!(body[header + 4 + len], 0xff);
                }
            }
            _ => unreachable!(),
        }
    }
    session.close().await;
}

#[tokio::test]
async fn public_choice_actions_read_and_restore_the_display_that_exposed_the_indexes() {
    let (mut session, mut peer) = open(options()).await;
    negotiate(&mut peer).await;
    let (old, _) = ready(&session).await;
    let body = [
        4, 0x11, 0, 8, 0x11, 1, 10, 0x1d, 0x48, 0, 0x20, 0, 2, 0xc4, 0xc5, 0x11, 5, 10, 0x15, 0,
        28, 0xd9, 0x50, 0, 0, 0, 0x11, 0xf0, 0, 0, 0, 0, 5, 1, 1, 0, 0, 0, 0, 8, 0x10, 0, 0, 0x80,
        0xc1, 0xc2, 0xc3, 0x11, 16, 10, 0x1d, 0x48, 0, 0x20, 0, 2, 0xc6, 0xc7,
    ];
    send_display_command(&mut peer, 3, &body).await;
    let (version, _) = view(wait_for(&mut session.subscribe(), |state| {
        matches!(state, SessionState::Live { display: Some(display), .. } if display.screen.selections().len() == 1)
    }).await);
    let choose = |action| {
        Interaction::Input(InputAction::Choose {
            field: 0,
            choice: 0,
            action,
        })
    };
    let stale = session.submit(old, choose(ChoiceAction::Select)).unwrap();
    assert!(matches!(
        time::timeout(IO_TIMEOUT, stale.wait()).await.unwrap(),
        CommandOutcome::Refused(InteractionRefusal::StaleDisplay)
    ));
    let current = session
        .submit(version.clone(), choose(ChoiceAction::Select))
        .unwrap();
    assert!(matches!(
        time::timeout(IO_TIMEOUT, current.wait()).await.unwrap(),
        CommandOutcome::Applied(_)
    ));
    let old_toggle = session
        .submit(version, choose(ChoiceAction::Deselect))
        .unwrap();
    assert!(matches!(
        time::timeout(IO_TIMEOUT, old_toggle.wait()).await.unwrap(),
        CommandOutcome::Refused(InteractionRefusal::StaleDisplay)
    ));
    assert!(view(session.state()).1.screen.selections()[0].choices[0].selected);

    let expected = [
        0x11, 1, 11, 0xc4, 0xc5, 0x11, 5, 11, 0, 0x20, 0x11, 16, 11, 0xc6, 0xc7,
    ];
    send_display_command(&mut peer, 2, &[4, 0x83]).await;
    let raw = read_display_reply(&mut peer).await;
    assert_eq!(&parse_record(&raw).unwrap().data[3..], &expected);
    send_display_command(&mut peer, 2, &[4, 2]).await;
    let raw = read_display_reply(&mut peer).await;
    let restore = parse_record(&raw).unwrap().data;
    assert!(restore.starts_with(&[4, 0x12]));

    send_display_command(&mut peer, 2, &[4, 0x40]).await;
    let (cleared_version, _) = view(wait_for(&mut session.subscribe(), |state| {
        matches!(state, SessionState::Live { display: Some(display), .. } if display.screen.selections().is_empty())
    }).await);
    send_display_command(&mut peer, 2, restore).await;
    let (_, restored) = view(wait_for(&mut session.subscribe(), |state| {
        matches!(state, SessionState::Live { display: Some(display), .. } if display.screen.selections().first().is_some_and(|field| field.choices[0].selected))
    }).await);
    let screen = restored.screen.snapshot(&ScreenLimits::default()).unwrap();
    let choice = screen.selections()[0].choices[0];
    assert!(matches!(
        screen.cells()[choice.text_start].content,
        PublicContent::Glyph { ch: 'A', .. }
    ));
    let stale = session
        .submit(cleared_version, choose(ChoiceAction::Deselect))
        .unwrap();
    assert!(matches!(
        time::timeout(IO_TIMEOUT, stale.wait()).await.unwrap(),
        CommandOutcome::Refused(InteractionRefusal::StaleDisplay)
    ));
    send_display_command(&mut peer, 2, &[4, 0x83]).await;
    let raw = read_display_reply(&mut peer).await;
    assert_eq!(&parse_record(&raw).unwrap().data[3..], &expected);
    session.close().await;
}

#[tokio::test]
async fn public_scrollbar_uses_one_display_generation_and_restores_signed_read() {
    let (mut session, mut peer) = open_enhanced(options()).await;
    let (old, _) = ready(&session).await;
    send_display_command(
        &mut peer,
        3,
        &[
            4, 0x11, 0, 8, 0x11, 5, 10, 0x15, 0, 15, 0xd9, 0x53, 0, 0, 0, 0, 1, 0x2c, 0, 0, 0, 100,
            8, 4, 0x52, 0, 8,
        ],
    )
    .await;
    let (version, _) = view(wait_for(&mut session.subscribe(), |state| {
        matches!(state, SessionState::Live { display: Some(display), .. } if display.screen.scrollbars().len() == 1)
    }).await);
    let click = Interaction::Input(InputAction::ScrollbarClick { bar: 0, offset: 1 });
    let stale = session.submit(old, click.clone()).unwrap();
    assert!(matches!(
        time::timeout(IO_TIMEOUT, stale.wait()).await.unwrap(),
        CommandOutcome::Refused(InteractionRefusal::StaleDisplay)
    ));
    let current = session.submit(version, click.clone()).unwrap();
    assert!(matches!(
        time::timeout(IO_TIMEOUT, current.wait()).await.unwrap(),
        CommandOutcome::Applied(_)
    ));
    let reply = read_display_reply(&mut peer).await;
    assert_eq!(
        &parse_record(&reply).unwrap().data[2..],
        &[0xf4, 0x11, 5, 11, 0, 0, 0, 8]
    );

    for (from, to, aid, amount) in [(3, 6, 0xf5, 192i32), (6, 5, 0xf4, -150i32)] {
        send_display_command(&mut peer, 2, &[4, 0x11, 0, 8, 4, 0x52, 0, 8]).await;
        let (version, display) = view(wait_for(&mut session.subscribe(), |state| {
            matches!(state, SessionState::Live { display: Some(display), .. } if !display.status.locked)
        }).await);
        assert_eq!(display.screen.scrollbars()[0].thumb_offset, from as u8);
        let moved = session
            .submit(
                version,
                Interaction::Input(InputAction::ScrollbarDrag {
                    target: ScrollbarTarget::Standalone(0),
                    from,
                    to,
                }),
            )
            .unwrap();
        assert!(matches!(
            time::timeout(IO_TIMEOUT, moved.wait()).await.unwrap(),
            CommandOutcome::Applied(_)
        ));
        let reply = read_display_reply(&mut peer).await;
        let data = parse_record(&reply).unwrap().data;
        assert_eq!(&data[2..6], &[aid, 0x11, 5, 11]);
        assert_eq!(&data[6..], &amount.to_be_bytes());
    }

    send_display_command(&mut peer, 2, &[4, 2]).await;
    let raw = read_display_reply(&mut peer).await;
    let restore = parse_record(&raw).unwrap().data;
    assert!(restore.starts_with(&[4, 0x12]));
    send_display_command(&mut peer, 2, &[4, 0x40]).await;
    wait_for(&mut session.subscribe(), |state| {
        matches!(state, SessionState::Live { display: Some(display), .. } if display.screen.scrollbars().is_empty())
    }).await;
    send_display_command(&mut peer, 2, restore).await;
    let (_, restored) = view(wait_for(&mut session.subscribe(), |state| {
        matches!(state, SessionState::Live { display: Some(display), .. } if display.screen.scrollbars().first().is_some_and(|bar| bar.thumb_offset == 5))
    }).await);
    assert_eq!(restored.screen.scrollbars()[0].first, 100);
    send_display_command(&mut peer, 2, &[4, 0x83]).await;
    let raw = read_display_reply(&mut peer).await;
    assert_eq!(
        &parse_record(&raw).unwrap().data[3..],
        &[0x11, 5, 11, 0xff, 0xff, 0xff, 0x6a]
    );
    session.close().await;
}

#[tokio::test]
async fn public_write_data_and_query_share_the_session_with_host_reads() {
    let (mut session, mut peer) = open(options()).await;
    negotiate(&mut peer).await;
    let (before, _) = ready(&session).await;
    let mut updates = session.subscribe();
    let limits = ScreenLimits::default();

    send_display_command(&mut peer, 2, &[4, 0xf3, 0, 5, 0xd9, 0x70, 0]).await;
    let device = read_display_reply(&mut peer).await;
    let record = parse_record(&device).unwrap();
    assert_eq!(device.len(), 81);
    assert_eq!(record.opcode, 3);
    assert_eq!(&record.data[..8], &[0, 0, 0x88, 0, 68, 0xd9, 0x70, 0x80]);
    assert_eq!(record.data[50], 0x11);
    assert_eq!(&record.data[52..55], &[1, 0, 0]);

    send_display_command(&mut peer, 2, &[4, 0xf3, 0, 6, 0xd9, 0x72, 0x40, 0]).await;
    let charset = read_display_reply(&mut peer).await;
    assert_eq!(charset.len(), 25);
    assert_eq!(&charset[..2], &[0, 27]);
    assert_eq!(
        &charset[10..],
        &[
            0, 0, 0x88, 0, 12, 0xd9, 0x72, 0xc0, 0, 0x34, 0xb0, 0x44, 0xb0, 0x04, 0xb0
        ]
    );

    send_display_command(
        &mut peer,
        2,
        &[
            4, 0x11, 0, 8, 0x11, 5, 9, 0x1d, 0x48, 0, 0x20, 0, 10, 0xc4, 0xc5, 0x11, 5, 10, 0x15,
            0, 9, 0xd9, 0x54, 0x80, 0, 0xd5, 0xc5, 0xe6, 0xe9,
        ],
    )
    .await;
    let (after_ebcdic, _) = view(
        wait_for(&mut updates, |state| {
            matches!(state, SessionState::Live { display: Some(display), .. }
                if display.screen.text(&limits).unwrap().contains("NEWZ"))
        })
        .await,
    );
    assert_ne!(after_ebcdic, before);
    send_display_command(&mut peer, 2, &[4, 0x83]).await;
    let reply = read_display_reply(&mut peer).await;
    assert_eq!(
        &parse_record(&reply).unwrap().data[3..],
        &[0x11, 5, 10, 0xd5, 0xc5, 0xe6, 0xe9]
    );

    send_display_command(
        &mut peer,
        2,
        &[
            4, 0x11, 0, 0, 0x11, 5, 11, 0x15, 0, 7, 0xd9, 0x54, 0x80, 0, 0xc1, 0xe7,
        ],
    )
    .await;
    let sense = read_display_reply(&mut peer).await;
    assert_eq!(
        sense,
        [
            0, 14, 0x12, 0xa0, 0, 0, 4, 0x80, 0, 0, 0x10, 0x05, 0x01, 0x40
        ]
    );
    send_display_command(&mut peer, 2, &[4, 0x83]).await;
    let preserved = read_display_reply(&mut peer).await;
    assert_eq!(
        &parse_record(&preserved).unwrap().data[3..],
        &[0x11, 5, 10, 0xd5, 0xc5, 0xe6, 0xe9]
    );

    send_display_command(
        &mut peer,
        2,
        &[
            4, 0x11, 0, 0, 0x11, 5, 10, 0x15, 0, 12, 0xd9, 0x54, 0xc0, 0, 0x04, 0xb0, 0, b'A', 0,
            b'B', 0xe9,
        ],
    )
    .await;
    let (after_unicode, display) = view(
        wait_for(&mut updates, |state| {
            matches!(state, SessionState::Live { display: Some(display), .. }
                if display.screen.text(&limits).unwrap().contains("ABZ"))
        })
        .await,
    );
    assert_ne!(after_unicode, after_ebcdic);
    assert!(!display.screen.text(&limits).unwrap().contains("NEWZ"));
    send_display_command(&mut peer, 2, &[4, 0x83]).await;
    let reply = read_display_reply(&mut peer).await;
    assert_eq!(
        &parse_record(&reply).unwrap().data[3..],
        &[0x11, 5, 10, 0xc1, 0xc2, 0xe9]
    );
    session.close().await;
}

#[tokio::test]
async fn public_continued_fields_preserve_segment_order_and_read_through_restore() {
    for ccsid in [37, 939] {
        let mut config = options();
        config.display.ccsid = ccsid;
        let (mut session, mut peer) = open(config).await;
        negotiate(&mut peer).await;
        let (initial, _) = ready(&session).await;
        let mut updates = session.subscribe();
        send_display_command(
            &mut peer,
            3,
            &[
                4, 0x11, 0, 8, 0x11, 5, 9, 0x1d, 0x48, 0, 0x86, 1, 0x20, 0, 4, 0xc1, 0, 0xc3, 0,
                0x11, 6, 9, 0x1d, 0x40, 0, 0x20, 0, 2, 0xc4, 0xc5, 0x11, 8, 9, 0x1d, 0x40, 0, 0x86,
                3, 0x20, 0, 4, 0x11, 10, 9, 0x1d, 0x40, 0, 0x86, 2, 0x20, 0, 4, 0x11, 8, 10, 0x15,
                0, 7, 0xd9, 0x54, 0x80, 0, 0xe7, 0xe9,
            ],
        )
        .await;
        let (version, display) = view(wait_for(&mut updates, |state| {
            matches!(state, SessionState::Live { display: Some(display), .. } if display.screen.fields().len() == 4)
        }).await);
        assert_ne!(version, initial);
        assert_eq!(
            display
                .screen
                .fields()
                .iter()
                .map(|field| field.continued)
                .collect::<Vec<_>>(),
            [
                ContinuedSegment::First,
                ContinuedSegment::None,
                ContinuedSegment::Middle,
                ContinuedSegment::Last
            ]
        );

        let expected = [0x11, 5, 10, 0xe7, 0, 0xc3, 0, 0xe9];
        send_display_command(&mut peer, 2, &[4, 0x83]).await;
        let reply = read_display_reply(&mut peer).await;
        assert_eq!(&parse_record(&reply).unwrap().data[3..], &expected);

        // A visible marker identifies the READ publication even when the previous reply
        // and its version reach the watcher first.
        send_display_command(
            &mut peer,
            3,
            &[4, 0x11, 0, 8, 0x11, 1, 2, 0xc3, 4, 0x82, 0, 8],
        )
        .await;
        let (active, _) = view(
            wait_for(&mut updates, |state| {
                matches!(state, SessionState::Live { display: Some(display), .. }
                if !display.status.locked
                    && matches!(
                        display.screen.snapshot(&ScreenLimits::default()).unwrap().cells()[1].content,
                        PublicContent::Glyph { ch: 'C', .. }
                    ))
            })
            .await,
        );
        let q = Interaction::Input(InputAction::Character('Q'));
        let stale = session.submit(version.clone(), q.clone()).unwrap();
        assert!(matches!(
            stale.wait().await,
            CommandOutcome::Refused(InteractionRefusal::StaleDisplay)
        ));
        let point = Interaction::Input(InputAction::MoveTo { row: 7, column: 9 });
        let CommandOutcome::Applied(moved) = session.submit(active, point).unwrap().wait().await
        else {
            panic!("continued cursor could not be moved");
        };
        assert_eq!(moved.outcome, Some(InputOutcome::Accepted));
        let CommandOutcome::Applied(typed) = session
            .submit(moved.next_version, q.clone())
            .unwrap()
            .wait()
            .await
        else {
            panic!("continued keystroke was not applied");
        };
        assert_eq!(typed.outcome, Some(InputOutcome::Accepted));
        let enter = Interaction::Input(InputAction::Aid(AidKey::Enter));
        let CommandOutcome::Applied(sent) = session
            .submit(typed.next_version, enter)
            .unwrap()
            .wait()
            .await
        else {
            panic!("continued input was not sent");
        };
        assert!(matches!(sent.aid, AidReceipt::Flushed));
        let reply = read_display_reply(&mut peer).await;
        let edited = [0x11, 5, 10, 0xe7, 0, 0xc3, 0, 0xd8];
        assert_eq!(
            parse_record(&reply).unwrap().data,
            [&[8, 11, 0xf1][..], &edited].concat()
        );
        let CommandOutcome::Applied(locked) = session
            .submit(sent.next_version, q.clone())
            .unwrap()
            .wait()
            .await
        else {
            panic!("locked keyboard did not report its status");
        };
        assert_eq!(
            locked.outcome,
            Some(InputOutcome::Ignored(InputBlock::Locked))
        );

        send_display_command(&mut peer, 2, &[4, 2]).await;
        let saved = read_display_reply(&mut peer).await;
        let restore = parse_record(&saved).unwrap().data;
        assert!(restore.starts_with(&[4, 0x12]));
        send_display_command(&mut peer, 2, &[4, 0x40]).await;
        wait_for(&mut updates, |state| {
            matches!(state, SessionState::Live { display: Some(display), .. } if display.screen.fields().is_empty())
        }).await;
        send_display_command(&mut peer, 2, restore).await;
        let (restored, _) = view(wait_for(&mut updates, |state| {
            matches!(state, SessionState::Live { display: Some(display), .. } if display.screen.fields().len() == 4)
        }).await);
        assert_ne!(restored, version);
        send_display_command(&mut peer, 2, &[4, 0x83]).await;
        let reply = read_display_reply(&mut peer).await;
        assert_eq!(&parse_record(&reply).unwrap().data[3..], &edited);
        session.close().await;
    }
}

#[tokio::test]
async fn public_unicode_continuations_wrap_and_return_one_body_after_restore() {
    let (mut session, mut peer) = open_enhanced(options()).await;
    ready(&session).await;
    let mut updates = session.subscribe();
    let mut body = vec![
        4, 0x40, 4, 0x11, 0, 8, 0x11, 5, 9, 0x1d, 0x40, 0, 0x86, 1, 0x86, 0x80, 0x90, 4, 0x91,
        0xb0, 0x20, 0, 22, 0x11, 8, 9, 0x1d, 0x40, 0, 0x86, 2, 0x90, 4, 0x91, 0xb0, 0x20, 0, 26,
    ];
    for (row, value) in [(5, "aaa bbbb cc"), (8, "cc dddd")] {
        let len = u8::try_from(8 + 2 * value.encode_utf16().count()).unwrap();
        body.extend([0x11, row, 10, 0x15, 0, len, 0xd9, 0x54, 0x40, 0, 4, 0xb0]);
        body.extend(value.encode_utf16().flat_map(u16::to_be_bytes));
    }
    body.extend([0x11, 1, 2, 0xc3, 4, 0x52, 0, 8]);
    send_display_command(&mut peer, 3, &body).await;
    let (mut version, _) = view(
        wait_for(&mut updates, |state| {
            matches!(state, SessionState::Live { display: Some(display), .. }
            if !display.status.locked && display.screen.fields().len() == 2)
        })
        .await,
    );
    for action in [
        InputAction::MoveTo { row: 4, column: 18 },
        InputAction::Character('c'),
    ] {
        let CommandOutcome::Applied(receipt) = session
            .submit(version, Interaction::Input(action))
            .unwrap()
            .wait()
            .await
        else {
            panic!("Unicode word wrap keystroke was refused");
        };
        assert_eq!(receipt.outcome, Some(InputOutcome::Accepted));
        version = receipt.next_version;
    }
    let (_, reflowed) = view(session.state());
    assert_eq!(reflowed.status.cursor, 7 * 80 + 10);

    send_display_command(&mut peer, 2, &[4, 2]).await;
    let saved = read_display_reply(&mut peer).await;
    let restore = parse_record(&saved).unwrap().data;
    assert!(restore.starts_with(&[4, 0x12]));
    send_display_command(&mut peer, 2, &[4, 0x40]).await;
    wait_for(&mut updates, |state| {
        matches!(state, SessionState::Live { display: Some(display), .. } if display.screen.fields().is_empty())
    }).await;
    let restored = [restore, &[4, 0x11, 0, 8, 4, 0x52, 0, 8]].concat();
    send_display_command(&mut peer, 3, &restored).await;
    (version, _) = view(
        wait_for(&mut updates, |state| {
            matches!(state, SessionState::Live { display: Some(display), .. }
            if !display.status.locked && display.screen.fields().len() == 2)
        })
        .await,
    );
    for action in [
        InputAction::MoveTo { row: 7, column: 18 },
        InputAction::Character('\0'),
        InputAction::Aid(AidKey::Enter),
    ] {
        let CommandOutcome::Applied(receipt) = session
            .submit(version, Interaction::Input(action))
            .unwrap()
            .wait()
            .await
        else {
            panic!("restored Unicode word wrap field was not editable");
        };
        assert_eq!(receipt.outcome, Some(InputOutcome::Accepted));
        if matches!(action, InputAction::Aid(_)) {
            assert!(matches!(receipt.aid, AidReceipt::Flushed));
        }
        version = receipt.next_version;
    }
    let mut cooked = vec![8, 20, 0xf1, 0x11, 5, 10, 0x10, 0, 42];
    cooked.extend(
        "aaa bbbb   cccc dddd\0"
            .encode_utf16()
            .flat_map(u16::to_be_bytes),
    );
    let reply = read_display_reply(&mut peer).await;
    assert_eq!(parse_record(&reply).unwrap().data, cooked);

    let mut raw = vec![0x11, 5, 10, 0x10, 0, 42];
    raw.extend(
        "aaa bbbb \0\0cccc dddd\0"
            .encode_utf16()
            .flat_map(u16::to_be_bytes),
    );
    send_display_command(&mut peer, 2, &[4, 0x83]).await;
    let reply = read_display_reply(&mut peer).await;
    assert_eq!(&parse_record(&reply).unwrap().data[3..], raw);
    session.close().await;
}

async fn closed(updates: &mut SessionUpdates) -> SessionEnd {
    let SessionState::Closed(end) =
        wait_for(updates, |state| matches!(state, SessionState::Closed(_))).await
    else {
        unreachable!();
    };
    end
}

fn replay_screen(last: ReplayStep, timeout: Duration) -> ReplayScript {
    ReplayScript::new(
        [
            ReplayStep::Receive(Box::new([255])),
            ReplayStep::Receive(Box::new([253, 0])),
            ReplayStep::ExpectWrite(Box::new([255, 251, 0])),
            ReplayStep::Receive(Box::new([255, 251, 0])),
            ReplayStep::ExpectWrite(Box::new([255, 253, 0])),
            ReplayStep::Receive(display_record(0xc1).into_boxed_slice()),
            last,
        ],
        timeout,
    )
    .unwrap()
}

#[tokio::test]
async fn session_publishes_grid_with_unicode_and_fields_and_restores_them_after_sysreq() {
    const BODY: &[u8] = &[
        4, 0x11, 0, 8, 0x15, 0, 0x16, 0xd9, 0x60, 1, 0x20, 0, 0x20, 0, 4, 8, 11, 4, 0, 5, 5, 40, 8,
        0xff, 0xff, 0xff, 0xff, 0x15, 0, 10, 0xd9, 0x54, 0x40, 0, 0x04, 0xb0, 0, 0x41, 0x11, 2, 2,
        0x1d, 0x40, 0, 0x20, 0, 4,
    ];
    let record = build_record(3, BODY, RecordOptions::default()).unwrap();
    let mut framed = Vec::new();
    for byte in record {
        framed.push(byte);
        if byte == 255 {
            framed.push(byte);
        }
    }
    framed.extend_from_slice(&[255, 239]);
    let script = ReplayScript::new(
        [
            ReplayStep::Receive(Box::new([255, 253, 0, 255, 251, 0])),
            ReplayStep::ExpectWrite(Box::new([255, 251, 0, 255, 253, 0])),
            ReplayStep::Receive(framed.into_boxed_slice()),
            ReplayStep::Shutdown,
        ],
        IO_TIMEOUT,
    )
    .unwrap();
    let (mut session, mut replay) = DisplaySession::open_replay(options(), timing(), script, None)
        .await
        .unwrap();
    let (version, update) = ready(&session).await;
    let screen = update.screen.snapshot(&ScreenLimits::default()).unwrap();
    assert!(matches!(
        screen.cells()[0].content,
        PublicContent::Glyph { ch: 'A', .. }
    ));
    assert_eq!(screen.fields().len(), 1);
    let cell = screen.geometry().position(4, 4).unwrap();
    assert_eq!(
        screen.grid()[cell].stroke(GridDirection::Top),
        Some(GridStroke {
            color: 4,
            line_style: 8
        })
    );

    let command = session
        .submit(
            version,
            Interaction::Input(InputAction::Aid(AidKey::SysReq)),
        )
        .unwrap();
    assert!(matches!(command.wait().await, CommandOutcome::Applied(_)));
    let (version, temporary) = view(session.state());
    assert!(temporary.status.sysreq);
    assert_eq!(
        temporary
            .screen
            .snapshot(&ScreenLimits::default())
            .unwrap()
            .grid(),
        screen.grid()
    );
    let command = session
        .submit(
            version,
            Interaction::Input(InputAction::Key(InputKey::Reset)),
        )
        .unwrap();
    assert!(matches!(command.wait().await, CommandOutcome::Applied(_)));
    let (_, restored) = view(session.state());
    assert!(!restored.status.sysreq);
    let restored_screen = restored.screen.snapshot(&ScreenLimits::default()).unwrap();
    assert_eq!(restored_screen.cells(), screen.cells());
    assert_eq!(restored_screen.fields(), screen.fields());
    assert_eq!(restored_screen.grid(), screen.grid());
    session.close().await;
    assert_eq!(
        replay.wait().await,
        ReplayOutcome::Matched(ReplayEnd::Shutdown)
    );
}

#[tokio::test]
async fn display_trace_is_opt_in_and_replay_renders_through_the_same_actor() {
    let (capture, network_trace) = TraceCapture::new(32).unwrap();
    let (mut network, mut peer) = open_with_capture(options(), Some(capture)).await;
    negotiate(&mut peer).await;
    let (_, expected) = ready(&network).await;
    network.close().await;
    let network_events = network_trace.snapshot().events;
    assert_eq!(network_events.first().unwrap().kind, TraceKind::Opened);
    assert_eq!(
        network_events.last().unwrap().kind,
        TraceKind::Ended(TraceEnd::Closed)
    );

    let (capture, replay_trace) = TraceCapture::new(32).unwrap();
    let (mut session, mut reader) = DisplaySession::open_replay(
        options(),
        timing(),
        replay_screen(ReplayStep::Shutdown, IO_TIMEOUT),
        Some(capture),
    )
    .await
    .unwrap();
    let (_, actual) = ready(&session).await;
    let limits = ScreenLimits::default();
    let actual = actual.screen.snapshot(&limits).unwrap();
    let expected = expected.screen.snapshot(&limits).unwrap();
    assert_eq!(actual.geometry(), expected.geometry());
    assert_eq!(actual.navigation(), expected.navigation());
    assert_eq!(actual.cells(), expected.cells());
    assert_eq!(actual.fields(), expected.fields());
    session.close().await;
    assert_eq!(
        reader.wait().await,
        ReplayOutcome::Matched(ReplayEnd::Shutdown)
    );
    let events = replay_trace.snapshot().events;
    assert_eq!(events.first().unwrap().kind, TraceKind::Opened);
    assert_eq!(
        events.last().unwrap().kind,
        TraceKind::Ended(TraceEnd::Closed)
    );
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event.kind, TraceKind::Write { .. }))
            .count(),
        2
    );
    assert_eq!(network_trace.snapshot().events, network_events);
}

#[tokio::test]
async fn replay_deadline_stops_display_waiting_for_input_without_a_reader_waiter() {
    let script = replay_screen(ReplayStep::HoldWrite, Duration::from_millis(400));
    let (session, reader) = DisplaySession::open_replay(options(), timing(), script, None)
        .await
        .unwrap();
    ready(&session).await;
    closed(&mut session.subscribe()).await;
    let ReplayState::Finished(ReplayOutcome::Failed {
        position,
        reason: ReplayFailure::Deadline,
    }) = reader.state()
    else {
        panic!("replay deadline did not finish before the session started closing");
    };
    assert_eq!(position.next, ReplayOperation::Write);
    assert!(!position.blocked);
}

/// The producer continues through multiple updates while the second observer remains untouched.
#[tokio::test]
async fn slow_subscription_keeps_only_the_terminal_publication() {
    let (mut session, mut peer) = open(options()).await;
    let mut lagging = session.subscribe();
    negotiate(&mut peer).await;
    let (previous, _) = ready(&session).await;
    peer.write_all(&[display_record(0xc2), display_record(0xc3)].concat())
        .await
        .unwrap();
    let mut current = session.subscribe();
    let _ = wait_for(&mut current, |state| {
        let SessionState::Live {
            display: Some(screen),
            ..
        } = state
        else {
            return false;
        };
        screen
            .screen
            .text(&ScreenLimits::default())
            .unwrap()
            .starts_with('C')
    })
    .await;
    peer.shutdown().await.unwrap();
    assert!(matches!(
        closed(&mut current).await,
        SessionEnd::Failure(ConversationError::Transport(_))
    ));
    session.close().await;
    assert!(matches!(
        lagging.changed().await,
        Some(SessionState::Closed(_))
    ));
    assert!(lagging.changed().await.is_none());
    let toggle = Interaction::Input(InputAction::Key(InputKey::ToggleInsert));
    assert!(matches!(
        session.submit(previous, toggle),
        Err(SubmitError::Closed)
    ));
}

/// Read idleness is separate from the bounded queue and operation clock.
#[tokio::test]
async fn state_switch_and_queue_capacity_at_the_application_entry_point() {
    let (mut session, mut peer) = open(options()).await;
    negotiate(&mut peer).await;
    let (old, _) = ready(&session).await;
    time::sleep(WORK * 2).await;
    assert!(matches!(session.state(), SessionState::Live { .. }));
    let toggle = Interaction::Input(InputAction::Key(InputKey::ToggleInsert));
    let pending = session.submit(old.clone(), toggle.clone()).unwrap();
    assert!(matches!(
        session.submit(old.clone(), toggle.clone()),
        Err(SubmitError::Busy)
    ));
    assert!(matches!(
        time::timeout(IO_TIMEOUT, pending.wait()).await.unwrap(),
        CommandOutcome::Applied(_)
    ));
    assert!(view(session.state()).1.status.insert);
    let stale = session.submit(old, toggle).unwrap();
    assert!(matches!(
        time::timeout(IO_TIMEOUT, stale.wait()).await.unwrap(),
        CommandOutcome::Refused(InteractionRefusal::StaleDisplay)
    ));
    session.close().await;
    session.close().await;
    assert!(matches!(
        session.state(),
        SessionState::Closed(SessionEnd::Requested)
    ));
    assert_eq!(
        time::timeout(IO_TIMEOUT, peer.read(&mut [0u8; 1]))
            .await
            .unwrap()
            .unwrap(),
        0
    );
}

/// A whole draft has the same stale/admission gate and one actual AID flush as single-action input.
#[tokio::test]
async fn draft_commit_uses_the_publication_gate_and_single_wire_reply() {
    use ts5250_tn5250::datastream::input::draft::{Draft, DraftEdit, DraftValue, FieldDraft};
    let (mut session, mut peer) = open(options()).await;
    negotiate(&mut peer).await;
    let (initial, _) = ready(&session).await;
    send_display_command(
        &mut peer,
        2,
        &[
            4, 64, 4, 17, 0, 8, 17, 1, 2, 29, 0x40, 0, 32, 0, 4, 19, 1, 3, 4, 0x42, 0, 0,
        ],
    )
    .await;
    let (version, _) = view(wait_for(&mut session.subscribe(), |state| {
        matches!(state, SessionState::Live {display: Some(display), ..}
            if display.version.as_ref().is_some_and(|v| v != &initial) && display.screen.fields().len() == 1)
    }).await);
    let draft = Interaction::CommitDraft(Arc::new(Draft {
        fields: vec![FieldDraft {
            start: 2,
            length: 4,
            edits: vec![DraftEdit {
                offset: 0,
                value: DraftValue::Character('Q'),
            }],
            completion: None,
            either_active: None,
        }],
        cursor: 2,
        aid: AidKey::Enter,
    }));
    assert!(matches!(
        session.submit(initial, draft.clone()).unwrap().wait().await,
        CommandOutcome::Refused(InteractionRefusal::StaleDisplay)
    ));
    let refused = session
        .submit_guarded(version.clone(), draft.clone(), || false)
        .unwrap();
    let refused_delivery = refused.delivery();
    assert!(matches!(refused.wait().await, CommandOutcome::NotStarted));
    assert_eq!(refused_delivery.latest(), AidDelivery::NotSent);
    assert!(
        time::timeout(Duration::from_millis(50), peer.read_u8())
            .await
            .is_err()
    );
    let accepted = session.submit(version, draft).unwrap();
    let delivery = accepted.delivery();
    assert!(
        matches!(accepted.wait().await, CommandOutcome::Applied(receipt)
        if receipt.outcome == Some(InputOutcome::Accepted) && matches!(receipt.aid, AidReceipt::Flushed))
    );
    assert_eq!(delivery.latest(), AidDelivery::Flushed);
    let reply = read_display_reply(&mut peer).await;
    assert!(parse_record(&reply).unwrap().data.contains(&0xd8));
    assert!(
        time::timeout(Duration::from_millis(50), peer.read_u8())
            .await
            .is_err()
    );
    session.close().await;
}

/// A partial host frame acquires its own absolute timeout even after the first display.
#[tokio::test]
async fn idle_partial_host_frame_expires_and_invalidates_the_view() {
    let (session, mut peer) = open(options()).await;
    negotiate(&mut peer).await;
    ready(&session).await;
    peer.write_all(&[0, 13, 0x12, 0xa0]).await.unwrap();
    assert_eq!(
        closed(&mut session.subscribe()).await,
        SessionEnd::Failure(ConversationError::Timeout)
    );
    assert_eq!(
        time::timeout(IO_TIMEOUT, peer.read(&mut [0u8; 1]))
            .await
            .unwrap()
            .unwrap(),
        0
    );
}

struct WaitingProvider(Option<oneshot::Sender<()>>);
impl AuthProvider for WaitingProvider {
    fn respond(&mut self, _: [u8; 8]) -> AuthFuture<'_> {
        self.0.take().unwrap().send(()).unwrap();
        Box::pin(std::future::pending())
    }
}

const SYNTHETIC_CHALLENGE: &[u8] = b"\xff\xfa\x27\x01\x03IBMRSEEDTESTSEED\xff\xf0";

/// A retained subscriber has no power to keep a dropped session or its provider alive.
#[tokio::test]
async fn dropping_session_cancels_auth_with_a_live_observer() {
    let (signal, started) = oneshot::channel();
    let mut options = options();
    options.authentication = Some(Authentication::new(
        "FIXTURE".encode_utf16().collect(),
        SubstituteKind::Sha1,
        WaitingProvider(Some(signal)),
    ));
    let (session, mut peer) = open(options).await;
    let mut observer = session.subscribe();
    peer.write_all(SYNTHETIC_CHALLENGE).await.unwrap();
    time::timeout(IO_TIMEOUT, started).await.unwrap().unwrap();
    drop(session);
    assert_eq!(closed(&mut observer).await, SessionEnd::Requested);
    assert_eq!(
        time::timeout(IO_TIMEOUT, peer.read(&mut [0u8; 1]))
            .await
            .unwrap()
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn replay_deadline_interrupts_an_auth_provider_without_transport_polling() {
    let (signal, started) = oneshot::channel();
    let mut options = options();
    options.authentication = Some(Authentication::new(
        "FIXTURE".encode_utf16().collect(),
        SubstituteKind::Sha1,
        WaitingProvider(Some(signal)),
    ));
    let timing = SessionTiming::new(IO_TIMEOUT, IO_TIMEOUT, IO_TIMEOUT).unwrap();
    let script = ReplayScript::new(
        [
            ReplayStep::Receive(SYNTHETIC_CHALLENGE.into()),
            ReplayStep::HoldWrite,
        ],
        Duration::from_millis(400),
    )
    .unwrap();
    let (session, reader) = DisplaySession::open_replay(options, timing, script, None)
        .await
        .unwrap();
    time::timeout(IO_TIMEOUT, started).await.unwrap().unwrap();
    assert_eq!(
        closed(&mut session.subscribe()).await,
        SessionEnd::WorkerStopped
    );
    assert!(matches!(
        reader.state(),
        ReplayState::Finished(ReplayOutcome::Failed {
            reason: ReplayFailure::Deadline,
            ..
        })
    ));
}

/// Even an error returned by a command observes the terminal publication before its response.
#[tokio::test]
async fn failed_command_receipt_precedes_no_stale_live_view() {
    let mut options = options();
    options.wire_limits.max_outgoing_bytes = 8;
    let (session, mut peer) = open(options).await;
    negotiate(&mut peer).await;
    let (token, _) = ready(&session).await;
    let pending = session
        .submit(token, Interaction::Input(InputAction::Aid(AidKey::Enter)))
        .unwrap();
    let outcome = time::timeout(IO_TIMEOUT, pending.wait()).await.unwrap();
    assert!(matches!(
        outcome,
        CommandOutcome::Failed(ConversationError::Wire)
    ));
    assert!(matches!(
        session.state(),
        SessionState::Closed(SessionEnd::Failure(ConversationError::Wire))
    ));
}

/// A runtime abort still replaces a previously published display for an owned subscription.
#[test]
fn dropping_runtime_without_session_close_invalidates_the_last_view() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let (session, peer) = runtime.block_on(async {
        let (session, mut peer) = open(options()).await;
        negotiate(&mut peer).await;
        ready(&session).await;
        (session, peer)
    });
    let observer = session.subscribe();
    drop(runtime);
    assert!(matches!(
        observer.latest(),
        SessionState::Closed(SessionEnd::WorkerStopped)
    ));
    drop(peer);
}

/// Dropping the runtime must release a never-written AID after invalidating the current view.
#[test]
fn dropping_runtime_settles_a_queued_aid_as_unsent() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let (session, peer, completion) = runtime.block_on(async {
        let (session, mut peer) = open(options()).await;
        negotiate(&mut peer).await;
        let (old, _) = ready(&session).await;
        let mut clear_read = build_record(2, &[4, 0xf3, 0, 4, 0xd9, 0x71], RecordOptions::default()).unwrap();
        clear_read.extend_from_slice(&[255, 239]);
        peer.write_all(&clear_read).await.unwrap();
        let mut observer = session.subscribe();
        let next = wait_for(&mut observer, |state| {
            matches!(state, SessionState::Live { display: Some(display), .. } if display.version.as_ref().is_some_and(|version| version != &old))
        }).await;
        let command = session.submit(view(next).0, Interaction::Input(InputAction::Aid(AidKey::Enter))).unwrap();
        let result = time::timeout(IO_TIMEOUT, command.wait()).await.unwrap();
        let CommandOutcome::Applied(receipt) = result else { panic!("expected accepted Enter"); };
        let AidReceipt::Waiting(completion) = receipt.aid else { panic!("expected READ wait"); };
        (session, peer, completion)
    });
    drop(runtime);
    assert!(matches!(
        session.state(),
        SessionState::Closed(SessionEnd::WorkerStopped)
    ));
    let observer = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    assert_eq!(
        observer.block_on(async { time::timeout(IO_TIMEOUT, completion.wait()).await.unwrap() }),
        AidDelivery::NotSent
    );
    drop(peer);
}

#[tokio::test]
async fn replay_pointer_deadline_publishes_after_the_native_interval() {
    let definition = [
        4, 0x11, 0, 8, 0x15, 0, 15, 0xd9, 0x55, 0, 0, 0, 0x40, 2, 0, 0x31, 0x40, 3, 0, 0x32, 4,
        0x52, 0, 8,
    ];
    let mut incoming = build_record(3, &definition, RecordOptions::default()).unwrap();
    incoming.extend([255, 239]);
    let mut outgoing = build_record(
        3,
        &[5, 10, 0x31],
        RecordOptions {
            flag2: 0x80,
            ..Default::default()
        },
    )
    .unwrap();
    outgoing.extend([255, 239]);
    let script = ReplayScript::new(
        [
            ReplayStep::Receive(Box::new([255, 253, 0, 255, 251, 0])),
            ReplayStep::ExpectWrite(Box::new([255, 251, 0, 255, 253, 0])),
            ReplayStep::Receive(incoming.into_boxed_slice()),
            ReplayStep::ExpectWrite(outgoing.into_boxed_slice()),
            ReplayStep::Shutdown,
        ],
        IO_TIMEOUT,
    )
    .unwrap();
    let mut native = options();
    native.pointer_click_interval = Duration::from_millis(250);
    let (mut session, mut replay) = DisplaySession::open_replay(native, timing(), script, None)
        .await
        .unwrap();
    let (version, _) = ready(&session).await;
    time::pause();
    let action = Interaction::Input(InputAction::Pointer {
        row: 4,
        column: 9,
        button: PointerButton::Left,
        phase: PointerPhase::Click,
        shifted: false,
    });
    let CommandOutcome::Applied(receipt) = session.submit(version, action).unwrap().wait().await
    else {
        panic!("pointer was refused");
    };
    assert!(matches!(receipt.aid, AidReceipt::None));
    let (waiting_version, waiting) = view(session.state());
    assert!(!waiting.status.locked);

    // Work is 100 ms; the longer interval still leaves the conversation alive and prepared to reply.
    time::advance(Duration::from_millis(249)).await;
    let (still_waiting, _) = view(session.state());
    assert_eq!(still_waiting, waiting_version);
    time::advance(Duration::from_millis(2)).await;
    let mut updates = session.subscribe();
    let (sent_version, sent) = view(wait_for(&mut updates, |state| {
        matches!(state, SessionState::Live {display: Some(display), ..} if display.status.locked)
    }).await);
    assert_ne!(sent_version, waiting_version);
    assert_eq!(sent.status.cursor, 4 * 80 + 9);
    session.close().await;
    assert_eq!(
        replay.wait().await,
        ReplayOutcome::Matched(ReplayEnd::Shutdown)
    );
}

#[tokio::test]
async fn public_pointer_roundtrip_checks_versions_marker_read_and_disconnect() {
    let mut native = options();
    native.pointer_click_interval = Duration::from_secs(1);
    let (mut session, mut peer) = open_enhanced(native).await;
    let (initial, _) = ready(&session).await;
    let mut updates = session.subscribe();
    send_display_command(
        &mut peer,
        3,
        &[
            4, 0x11, 0, 8, 0x15, 0, 19, 0xd9, 0x55, 0, 0, 0, 0xd0, 10, 5, 0x31, 0x40, 2, 0, 0x32,
            0x40, 3, 0, 0x33, 4, 0x52, 0, 8,
        ],
    )
    .await;
    let revised = |prior: &DisplayVersion| {
        let prior = prior.clone();
        move |state: &SessionState| {
            matches!(state, SessionState::Live {display: Some(display), ..}
            if display.version.as_ref().is_some_and(|version| *version != prior))
        }
    };
    let (installed, _) = view(wait_for(&mut updates, revised(&initial)).await);
    let pointer = |row, column, button, phase, shifted| {
        Interaction::Input(InputAction::Pointer {
            row,
            column,
            button,
            phase,
            shifted,
        })
    };
    let first = pointer(4, 9, PointerButton::Left, PointerPhase::Press, true);
    let second = pointer(5, 11, PointerButton::Right, PointerPhase::Click, false);
    assert!(matches!(
        session.submit(initial, first.clone()).unwrap().wait().await,
        CommandOutcome::Refused(InteractionRefusal::StaleDisplay)
    ));
    assert!(matches!(
        session
            .submit(
                installed.clone(),
                pointer(24, 0, PointerButton::Left, PointerPhase::Press, true)
            )
            .unwrap()
            .wait()
            .await,
        CommandOutcome::Refused(InteractionRefusal::Display(_))
    ));
    let CommandOutcome::Applied(first_receipt) = session
        .submit(installed, first.clone())
        .unwrap()
        .wait()
        .await
    else {
        panic!("first pointer was refused");
    };
    assert!(matches!(first_receipt.aid, AidReceipt::None));
    let marked = |view: &DisplayUpdate| {
        view.screen
            .snapshot(&ScreenLimits::default())
            .unwrap()
            .grid()
            .get(4 * 80 + 9)
            .is_some_and(|cell| cell.button_edge(GridDirection::Left))
    };
    assert!(marked(&view(session.state()).1));

    send_display_command(&mut peer, 2, &[4, 2]).await;
    let saved = read_display_reply(&mut peer).await;
    let saved_version = view(wait_for(&mut updates, revised(&first_receipt.next_version)).await).0;
    let CommandOutcome::Applied(receipt) = session
        .submit(saved_version, second.clone())
        .unwrap()
        .wait()
        .await
    else {
        panic!("second pointer was refused");
    };
    assert!(matches!(receipt.aid, AidReceipt::Flushed));
    let reply = read_display_reply(&mut peer).await;
    assert_eq!(
        parse_record(&reply).unwrap().data,
        [6, 12, 0x80, 5, 10, 0x31]
    );
    assert!(!marked(&view(session.state()).1));

    send_display_command(&mut peer, 3, parse_record(&saved).unwrap().data).await;
    let (restored, state) = view(wait_for(&mut updates, revised(&receipt.next_version)).await);
    assert!(marked(&state));
    let CommandOutcome::Applied(no_pair) = session
        .submit(restored, second.clone())
        .unwrap()
        .wait()
        .await
    else {
        panic!("restored display was not ready");
    };
    assert!(matches!(no_pair.aid, AidReceipt::None));
    let CommandOutcome::Applied(new_pair) = session
        .submit(no_pair.next_version, first.clone())
        .unwrap()
        .wait()
        .await
    else {
        panic!("restored definition was not ready");
    };
    let CommandOutcome::Applied(done) = session
        .submit(new_pair.next_version, second.clone())
        .unwrap()
        .wait()
        .await
    else {
        panic!("restored second pointer was refused");
    };
    assert!(matches!(done.aid, AidReceipt::Flushed));
    let reply = read_display_reply(&mut peer).await;
    assert_eq!(
        parse_record(&reply).unwrap().data,
        [6, 12, 0x80, 5, 10, 0x31]
    );

    send_display_command(&mut peer, 3, &[4, 0x52, 0, 8]).await;
    let (unlocked, _) = view(wait_for(&mut updates, revised(&done.next_version)).await);
    let delayed = pointer(7, 12, PointerButton::Left, PointerPhase::Click, false);
    let CommandOutcome::Applied(delayed) = session.submit(unlocked, delayed).unwrap().wait().await
    else {
        panic!("delayed pointer was refused");
    };
    assert!(matches!(delayed.aid, AidReceipt::None));
    session.close().await;
    assert_eq!(closed(&mut updates).await, SessionEnd::Requested);
    let mut byte = [0; 1];
    assert_eq!(
        time::timeout(IO_TIMEOUT, peer.read(&mut byte))
            .await
            .unwrap()
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn record_mode_exit_discards_pointer_without_a_delivery_receipt() {
    for timed in [true, false] {
        let mut native = options();
        native.pointer_click_interval = Duration::from_millis(10);
        let (mut session, mut peer) = open(native).await;
        peer.write_all(&[255, 253, 0, 255, 251, 0]).await.unwrap();
        let mut binary = [0; 6];
        time::timeout(IO_TIMEOUT, peer.read_exact(&mut binary))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(binary, [255, 251, 0, 255, 253, 0]);
        let mut updates = session.subscribe();
        let (body, button) = if timed {
            (
                &[
                    4, 0x11, 0, 8, 0x15, 0, 15, 0xd9, 0x55, 0, 0, 0, 0x40, 2, 0, 0x32, 0x40, 3, 0,
                    0x33,
                ][..],
                PointerButton::Left,
            )
        } else {
            (
                &[
                    4, 0x11, 0x20, 0, 0x15, 0, 11, 0xd9, 0x55, 0, 0, 0, 0x60, 5, 0, 0x32,
                ][..],
                PointerButton::Right,
            )
        };
        send_display_command(&mut peer, 2, body).await;
        let (version, view_before) = ready(&session).await;
        assert_eq!(view_before.status.locked, !timed);
        let reserved = Interaction::Input(InputAction::Pointer {
            row: 4,
            column: 9,
            button,
            phase: PointerPhase::Click,
            shifted: false,
        });
        let CommandOutcome::Applied(receipt) =
            session.submit(version, reserved).unwrap().wait().await
        else {
            panic!("valid pointer input was refused");
        };
        assert_eq!(receipt.outcome, Some(InputOutcome::Accepted));
        assert!(matches!(receipt.aid, AidReceipt::None));
        if timed {
            wait_for(&mut updates, |state| {
                matches!(state, SessionState::Live {display: Some(display), ..}
                    if display.aid.pending.is_some())
            })
            .await;
        }

        for (request, response) in [(254, 252), (253, 251)] {
            peer.write_all(&[255, request, 0]).await.unwrap();
            let mut received = [0; 3];
            time::timeout(IO_TIMEOUT, peer.read_exact(&mut received))
                .await
                .unwrap()
                .unwrap();
            assert_eq!(received, [255, response, 0]);
            wait_for(&mut updates, |state| {
                matches!(
                    state,
                    SessionState::Live {
                        presentation: Presentation::Negotiating,
                        display: None,
                        ..
                    }
                )
            })
            .await;
        }

        send_display_command(&mut peer, 3, &[4, 0x11, 0, 8, 4, 0x52, 0, 8]).await;
        let (current, resumed) = ready(&session).await;
        assert!(resumed.aid.pending.is_none());
        assert!(
            resumed.aid.queued_record.is_none(),
            "old AID elapsed, timed={timed}"
        );
        assert!(
            !resumed.status.locked,
            "obsolete pointer consumed the new mode's READ, timed={timed}"
        );
        let command = session
            .submit(current, Interaction::Input(InputAction::Aid(AidKey::Enter)))
            .unwrap();
        assert!(
            matches!(command.wait().await, CommandOutcome::Applied(r) if matches!(r.aid, AidReceipt::Flushed))
        );
        let response = read_display_reply(&mut peer).await;
        assert_eq!(
            parse_record(&response).unwrap().data[2],
            0xf1,
            "timed={timed}"
        );
        session.close().await;
    }
}
