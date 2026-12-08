use super::*;
use crate::{
    datastream::{effects::QueryKind, query_reply::query_reply},
    screen::limits::ScreenLimits,
    session::{
        auth::{AuthFuture, AuthProvider, AuthResponse, Authentication, SubstituteKind},
        transport::{ConnectTimeouts, TransportSecurity},
    },
};
use std::{
    net::Ipv4Addr,
    num::NonZeroU16,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::oneshot,
};

const BINARY: [u8; 6] = [255, 253, 0, 255, 251, 0];
const BINARY_REPLY: [u8; 6] = [255, 251, 0, 255, 253, 0];
const GOOD_STARTUP: [u8; 4] = [0xc9, 0xf9, 0xf0, 0xf2];
const DEVICE_IN_USE: [u8; 4] = [0xf8, 0xf9, 0xf0, 0xf2];

fn deadline() -> Instant {
    Instant::now() + Duration::from_secs(3)
}

fn default_options() -> DisplayOptions {
    DisplayOptions::new(DisplayConfig {
        ccsid: 37,
        alternate: ScreenSize::Size24x80,
    })
}

async fn connect(options: DisplayOptions) -> (Conversation, TcpStream) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let port = NonZeroU16::new(listener.local_addr().unwrap().port()).unwrap();
    let cfg = TransportConfig::prepare(
        "127.0.0.1",
        port,
        TransportSecurity::Plaintext,
        ConnectTimeouts::default(),
    )
    .unwrap();
    let session = Conversation::connect(&cfg, options, deadline())
        .await
        .unwrap();
    let (peer, _) = listener.accept().await.unwrap();
    (session, peer)
}

fn startup(code: [u8; 4], misc: u8) -> Vec<u8> {
    let mut record = gds::build_record(0, &[0x40; 62], RecordOptions::default()).unwrap();
    record[4] = misc;
    record[6] = 5;
    record[7] = 0x60;
    record[8] = 6;
    record.insert(10, 0);
    let length = record.len() as u16;
    record[..2].copy_from_slice(&length.to_be_bytes());
    record[16..20].copy_from_slice(&code);
    record
}

fn framed(record: &[u8]) -> Vec<u8> {
    let mut output = Vec::new();
    for byte in record.iter().copied() {
        output.push(byte);
        if byte == 255 {
            output.push(byte);
        }
    }
    output.extend_from_slice(&[255, 239]);
    output
}

fn simple_screen() -> Vec<u8> {
    gds::build_record(3, &[4, 17, 0, 8, 0xc1], RecordOptions::default()).unwrap()
}

async fn next_display(conversation: &mut Conversation) -> Received {
    let until = deadline();
    loop {
        let batch = conversation.receive(until).await.unwrap();
        if batch.display.is_some() {
            return batch;
        }
    }
}

async fn assert_reply(peer: &mut TcpStream, expected: &[u8]) {
    let mut buffer = vec![0u8; expected.len()];
    time::timeout_at(deadline(), peer.read_exact(&mut buffer))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(buffer, expected);
}

/// Valid miscellaneous flags route startup around the strict display parser even after NVT text.
#[tokio::test]
async fn read_only_nvt_startup_and_capability_then_render_use_one_connection() {
    let (mut session, mut peer) = connect(default_options()).await;
    peer.write_all(b"BANNER").await.unwrap();
    let until = deadline();
    loop {
        let banner = session.receive(until).await.unwrap();
        assert_eq!(banner.presentation, Presentation::Banner);
        let banner = banner.display.unwrap();
        assert!(banner.status.locked);
        if banner
            .screen
            .text(&ScreenLimits::default())
            .unwrap()
            .contains("BANNER")
        {
            break;
        }
    }
    let startup = framed(&startup(GOOD_STARTUP, STARTUP_WITH_DIAGNOSTIC));
    let capability = gds::build_record(
        3,
        &[4, 0xf3, 0, 5, 0xd9, 0x70, 0, 4, 17, 0, 8, 0xc1],
        RecordOptions::default(),
    )
    .unwrap();
    peer.write_all(&[BINARY.as_slice(), &startup, &framed(&capability)].concat())
        .await
        .unwrap();
    let received = next_display(&mut session).await;
    assert_eq!(received.presentation, Presentation::Display);
    let text = received
        .display
        .unwrap()
        .screen
        .text(&ScreenLimits::default())
        .unwrap();
    assert!(text.starts_with('A'));
    assert!(!text.contains("BANNER"));
    assert_reply(&mut peer, &BINARY_REPLY).await;
    let caps = DisplayCapabilities {
        ccsid: 37,
        alternate: ScreenSize::Size24x80,
        unicode: true,
        profile: Default::default(),
    };
    assert_reply(
        &mut peer,
        &framed(&query_reply(QueryKind::DeviceCapabilities, caps).unwrap()),
    )
    .await;
    assert!(session.active.as_ref().unwrap().state.startup_confirmed);
}

/// A valid ordinary display can arrive without a startup block, but a fixed-name rejection closes.
#[tokio::test]
async fn startup_absence_and_device_refusal_have_different_transitions() {
    for refusal in [false, true] {
        let (mut session, mut peer) = connect(default_options()).await;
        let record = if refusal {
            startup(DEVICE_IN_USE, STARTUP_WITH_DIAGNOSTIC)
        } else {
            simple_screen()
        };
        peer.write_all(&[BINARY.as_slice(), &framed(&record)].concat())
            .await
            .unwrap();
        if refusal {
            let until = deadline();
            loop {
                match session.receive(until).await {
                    Ok(batch) => assert!(batch.display.is_none()),
                    Err(error) => {
                        assert_eq!(error, ConversationError::DeviceInUse);
                        break;
                    }
                }
            }
            assert!(session.is_closed());
        } else {
            assert_eq!(
                next_display(&mut session).await.presentation,
                Presentation::Display
            );
        }
    }
}

fn environment(seed: Option<&[u8; 8]>) -> Vec<u8> {
    let mut request = vec![255, 250, 39, 1, 3];
    request.extend_from_slice(b"IBMSUBSPW");
    if let Some(seed) = seed {
        request.push(3);
        request.extend_from_slice(b"IBMRSEED");
        request.extend_from_slice(seed);
    }
    request.extend_from_slice(&[255, 240]);
    request
}

async fn read_environment(peer: &mut TcpStream) -> Vec<u8> {
    let deadline = deadline();
    let mut reply = Vec::new();
    while !reply.ends_with(&[255, 240]) {
        let byte = time::timeout_at(deadline, peer.read_u8())
            .await
            .unwrap()
            .unwrap();
        reply.push(byte);
        assert!(reply.len() < 128);
    }
    reply
}

struct Provider(Arc<AtomicUsize>);
impl AuthProvider for Provider {
    fn respond(&mut self, seed: [u8; 8]) -> AuthFuture<'_> {
        Box::pin(async move {
            assert_eq!(seed, *b"TESTSEED");
            self.0.fetch_add(1, Ordering::SeqCst);
            AuthResponse::new(SubstituteKind::Sha1, *b"CLIENT00", vec![b'P'; 20])
        })
    }
}

/// The provider sees exactly the referenced seed and the wire proof precedes coalesced display.
#[tokio::test]
async fn configured_provider_is_bound_to_seed_and_does_not_run_for_a_missing_seed() {
    for supplied in [false, true] {
        let calls = Arc::new(AtomicUsize::new(0));
        let mut options = default_options();
        options.authentication = Some(Authentication::new(
            "FIXTURE".encode_utf16().collect(),
            SubstituteKind::Sha1,
            Provider(calls.clone()),
        ));
        let (mut session, mut peer) = connect(options).await;
        let seed = supplied.then_some(b"TESTSEED");
        peer.write_all(
            &[
                BINARY.as_slice(),
                &environment(seed),
                &framed(&simple_screen()),
            ]
            .concat(),
        )
        .await
        .unwrap();
        if supplied {
            assert_eq!(
                next_display(&mut session).await.presentation,
                Presentation::Display
            );
            assert_eq!(calls.load(Ordering::SeqCst), 1);
            assert_reply(&mut peer, &BINARY_REPLY).await;
            let env = read_environment(&mut peer).await;
            assert!(env.windows(20).any(|chunk| chunk == [b'P'; 20]));
        } else {
            let until = deadline();
            loop {
                match session.receive(until).await {
                    Ok(batch) => assert!(batch.display.is_none()),
                    Err(error) => {
                        assert_eq!(
                            error,
                            ConversationError::Authentication(AuthError::MissingSeed)
                        );
                        break;
                    }
                }
            }
            assert_eq!(calls.load(Ordering::SeqCst), 0);
            assert_reply(&mut peer, &BINARY_REPLY).await;
            assert_eq!(
                time::timeout_at(deadline(), peer.read(&mut [0u8; 1]))
                    .await
                    .unwrap()
                    .unwrap(),
                0
            );
        }
    }
}

struct PendingProvider(Option<oneshot::Sender<()>>);
impl AuthProvider for PendingProvider {
    fn respond(&mut self, _: [u8; 8]) -> AuthFuture<'_> {
        self.0.take().unwrap().send(()).unwrap();
        Box::pin(std::future::pending())
    }
}

/// The dispatch future drops the transport and provider after it has admitted an auth challenge.
#[tokio::test]
async fn a_cancelled_auth_batch_cannot_produce_a_late_display_or_reply() {
    let (send, started) = oneshot::channel();
    let mut options = default_options();
    options.authentication = Some(Authentication::new(
        "FIXTURE".encode_utf16().collect(),
        SubstituteKind::Sha1,
        PendingProvider(Some(send)),
    ));
    let (mut session, mut peer) = connect(options).await;
    peer.write_all(&environment(Some(b"TESTSEED")))
        .await
        .unwrap();
    let until = deadline();
    let mut run = Box::pin(async {
        loop {
            if let Err(error) = session.receive(until).await {
                return error;
            }
        }
    });
    tokio::select! {
        result = time::timeout_at(until, started) => result.unwrap().unwrap(),
        error = &mut run => panic!("dispatch finished unexpectedly: {error:?}"),
    }
    drop(run);
    assert!(session.is_closed());
    assert!(matches!(
        session.receive(deadline()).await,
        Err(ConversationError::Closed)
    ));
    assert_eq!(
        time::timeout_at(deadline(), peer.read(&mut [0u8; 1]))
            .await
            .unwrap()
            .unwrap(),
        0
    );
}

/// The original startup clock no longer governs a later mode suspension.
#[tokio::test]
async fn later_mode_withdrawal_keeps_the_conversation_alive() {
    let (mut session, mut peer) = connect(default_options()).await;
    peer.write_all(&[BINARY.as_slice(), &framed(&simple_screen())].concat())
        .await
        .unwrap();
    assert_eq!(
        next_display(&mut session).await.presentation,
        Presentation::Display
    );
    assert!(
        session
            .active
            .as_ref()
            .unwrap()
            .state
            .startup_deadline
            .is_none()
    );
    assert_reply(&mut peer, &BINARY_REPLY).await;
    peer.write_all(&[255, 252, 0, b'N']).await.unwrap();
    let banner = next_display(&mut session).await;
    assert_eq!(banner.presentation, Presentation::Banner);
    assert!(banner.display.unwrap().status.locked);
    assert_reply(&mut peer, &[255, 254, 0]).await;
    peer.write_all(&[&[255, 251, 0], framed(&simple_screen()).as_slice()].concat())
        .await
        .unwrap();
    assert_eq!(
        next_display(&mut session).await.presentation,
        Presentation::Display
    );
}

async fn read_environment_while_driving(
    session: &mut Conversation,
    peer: &mut TcpStream,
) -> Vec<u8> {
    let until = deadline();
    tokio::select! {
        reply = read_environment(peer) => reply,
        result = async {
            loop {
                if let Err(e) = session.receive(until).await { return e; }
            }
        } => panic!("connection ended before the device response: {result:?}"),
    }
}

/// A generated device collision consumes no new socket and waits for the next environment query.
#[tokio::test]
async fn a_pattern_collision_retries_inside_the_same_socket() {
    let mut options = default_options();
    options.device_name = Some("TERM=".encode_utf16().collect());
    let (mut session, mut peer) = connect(options).await;
    peer.write_all(&BINARY).await.unwrap();
    let negotiated = session.receive(deadline()).await.unwrap();
    assert!(negotiated.display.is_none());
    assert_reply(&mut peer, &BINARY_REPLY).await;
    let dev = [b"\xff\xfa\x27\x01\x03".as_slice(), b"DEVNAME", b"\xff\xf0"].concat();
    peer.write_all(&dev).await.unwrap();
    let first = read_environment_while_driving(&mut session, &mut peer).await;
    let busy = framed(&startup(DEVICE_IN_USE, STARTUP_WITH_DIAGNOSTIC));
    peer.write_all(&[busy, dev].concat()).await.unwrap();
    let second = read_environment_while_driving(&mut session, &mut peer).await;
    assert_ne!(first, second);
    assert!(!session.is_closed());
    peer.write_all(
        &[
            framed(&startup(GOOD_STARTUP, STARTUP_WITH_DIAGNOSTIC)),
            framed(&simple_screen()),
        ]
        .concat(),
    )
    .await
    .unwrap();
    assert_eq!(
        next_display(&mut session).await.presentation,
        Presentation::Display
    );
}

/// A capability response must fit the display reply limit before a caller can see its screen.
#[tokio::test]
async fn a_positive_capability_response_cannot_bypass_the_display_reply_limit() {
    let mut options = default_options();
    options.display_limits.max_reply_bytes = 13;
    let (mut session, mut peer) = connect(options).await;
    let capability =
        gds::build_record(3, &[4, 0xf3, 0, 5, 0xd9, 0x70, 0], RecordOptions::default()).unwrap();
    peer.write_all(
        &[
            BINARY.as_slice(),
            &framed(&capability),
            &framed(&simple_screen()),
        ]
        .concat(),
    )
    .await
    .unwrap();
    let until = deadline();
    loop {
        match session.receive(until).await {
            Ok(batch) => assert!(
                batch.display.is_none(),
                "display admitted a reply beyond its configured limit"
            ),
            Err(error) => {
                assert_eq!(
                    error,
                    ConversationError::Display(DisplayError::Limit {
                        resource: DisplayResource::ReplyBytes,
                        limit: 13
                    })
                );
                break;
            }
        }
    }
    assert!(session.is_closed());
    assert_reply(&mut peer, &BINARY_REPLY).await;
    assert_eq!(
        time::timeout_at(deadline(), peer.read(&mut [0u8; 1]))
            .await
            .unwrap()
            .unwrap(),
        0
    );
}

fn version(session: &Conversation) -> DisplayVersion {
    session.current().unwrap().version.clone().unwrap()
}

async fn initial_display(session: &mut Conversation, peer: &mut TcpStream) {
    peer.write_all(&[BINARY.as_slice(), &framed(&simple_screen())].concat())
        .await
        .unwrap();
    assert_eq!(
        next_display(session).await.presentation,
        Presentation::Display
    );
    assert_reply(peer, &BINARY_REPLY).await;
}

/// Only the current version from the same owner can edit the terminal.
#[tokio::test]
async fn old_and_cross_connection_versions_do_not_reach_input() {
    use crate::datastream::input::{InputAction, InputKey};
    let (mut session, mut peer) = connect(default_options()).await;
    let (mut other, mut other_peer) = connect(default_options()).await;
    initial_display(&mut session, &mut peer).await;
    initial_display(&mut other, &mut other_peer).await;
    let foreign = version(&other);
    let current = version(&session);
    let toggle = Interaction::Input(InputAction::Key(InputKey::ToggleInsert));
    assert!(matches!(
        session
            .interact(&foreign, toggle.clone(), deadline())
            .await
            .unwrap(),
        InteractionResult::Refused(InteractionRefusal::StaleDisplay)
    ));
    assert!(matches!(
        session
            .interact(&current, toggle.clone(), deadline())
            .await
            .unwrap(),
        InteractionResult::Applied { .. }
    ));
    assert_ne!(version(&session), current);
    assert!(matches!(
        session
            .interact(&current, toggle, deadline())
            .await
            .unwrap(),
        InteractionResult::Refused(InteractionRefusal::StaleDisplay)
    ));
    assert!(session.current().unwrap().status.insert);
}

fn read_order() -> Vec<u8> {
    let record = gds::build_record(2, &[4, 0x42, 0, 0], RecordOptions::default()).unwrap();
    framed(&record)
}

async fn queue_enter(
    session: &mut Conversation,
    peer: &mut TcpStream,
    deadline: Instant,
) -> crate::session::interaction::AidCompletion {
    use crate::{aid_keys::AidKey, datastream::input::InputAction};
    let clear_read =
        gds::build_record(2, &[4, 0xf3, 0, 4, 0xd9, 0x71], RecordOptions::default()).unwrap();
    peer.write_all(&framed(&clear_read)).await.unwrap();
    next_display(session).await;
    let amount = session
        .interact(
            &version(session),
            Interaction::Input(InputAction::Aid(AidKey::Enter)),
            deadline,
        )
        .await
        .unwrap();
    let InteractionResult::Applied {
        receipt:
            InteractionReceipt {
                aid: AidReceipt::Waiting(completion),
                ..
            },
        ..
    } = amount
    else {
        panic!("AID was not acknowledged as a waiting operation");
    };
    completion
}

/// One queued ticket resolves only when the corresponding READ reply is flushed.
#[tokio::test]
async fn pending_aid_receipts_distinguish_read_flush_peer_eof_and_deadline() {
    for scenario in 0..3 {
        let (mut session, mut peer) = connect(default_options()).await;
        initial_display(&mut session, &mut peer).await;
        let send_deadline = if scenario == 2 {
            Instant::now() + Duration::from_millis(100)
        } else {
            deadline()
        };
        let completion = queue_enter(&mut session, &mut peer, send_deadline).await;
        match scenario {
            0 => {
                peer.write_all(&read_order()).await.unwrap();
                next_display(&mut session).await;
                assert_eq!(
                    time::timeout_at(deadline(), completion.wait())
                        .await
                        .unwrap(),
                    AidDelivery::Flushed
                );
                let mut wire = [0u8; 15];
                time::timeout_at(deadline(), peer.read_exact(&mut wire))
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!(&wire[wire.len() - 2..], &[255, 239]);
            }
            1 => {
                peer.shutdown().await.unwrap();
                assert!(matches!(
                    session.receive(deadline()).await,
                    Err(ConversationError::Transport(_))
                ));
                assert_eq!(completion.wait().await, AidDelivery::NotSent);
                assert!(session.current().is_none());
            }
            _ => {
                assert!(matches!(
                    session.receive(deadline()).await,
                    Err(ConversationError::Timeout)
                ));
                assert_eq!(completion.wait().await, AidDelivery::NotSent);
                assert!(session.current().is_none());
            }
        }
    }
}

#[tokio::test]
async fn queued_aid_rechecks_after_a_prior_reply_finishes() {
    use crate::{aid_keys::AidKey, datastream::input::InputAction};
    use std::sync::atomic::AtomicBool;

    let (mut session, mut peer) = connect(default_options()).await;
    initial_display(&mut session, &mut peer).await;
    let clear =
        gds::build_record(2, &[4, 0xf3, 0, 4, 0xd9, 0x71], RecordOptions::default()).unwrap();
    peer.write_all(&framed(&clear)).await.unwrap();
    next_display(&mut session).await;
    let valid = Arc::new(AtomicBool::new(true));
    let proof = valid.clone();
    let delivery = CommandDelivery::default();
    let gate = InputGate {
        admission: Some(Arc::new(move || proof.load(Ordering::Acquire))),
        delivery: delivery.clone(),
    };
    let queued = session
        .interact_with_gate(
            &version(&session),
            Interaction::Input(InputAction::Aid(AidKey::Enter)),
            deadline(),
            Some(&gate),
        )
        .await
        .unwrap();
    let InteractionResult::Applied {
        receipt:
            InteractionReceipt {
                aid: AidReceipt::Waiting(completion),
                ..
            },
        ..
    } = queued
    else {
        panic!("expected a queued AID");
    };
    let capabilities = session.active.as_ref().unwrap().state.capabilities;
    let expected_prior = framed(&query_reply(QueryKind::DeviceCapabilities, capabilities).unwrap());
    let capability =
        gds::build_record(3, &[4, 0xf3, 0, 5, 0xd9, 0x70, 0], RecordOptions::default()).unwrap();
    let combined = [framed(&capability), read_order()].concat();
    let mut bytes = [0; READ_BYTES];
    bytes[..combined.len()].copy_from_slice(&combined);
    let (stream, mut output) = tokio::io::duplex(2);
    session.active.as_mut().unwrap().transport = Transport::test_stream(stream);
    let work = session.dispatch_chunk(
        Ok(ReadChunk {
            bytes,
            length: combined.len(),
            read_at: Instant::now(),
        }),
        deadline(),
    );
    tokio::pin!(work);
    let first = tokio::select! {
        biased;
        first = output.read_u8() => first.unwrap(),
        _ = &mut work => panic!("dispatch finished before its blocked prior reply"),
    };
    assert_eq!(first, expected_prior[0]);
    assert_eq!(delivery.latest(), AidDelivery::NotSent);
    valid.store(false, Ordering::Release);
    let mut rest = Vec::new();
    let (result, read) = tokio::join!(&mut work, output.read_to_end(&mut rest));
    assert!(matches!(result, Err(ConversationError::InputRevoked)));
    read.unwrap();
    assert_eq!(rest, expected_prior[1..]);
    assert_eq!(completion.wait().await, AidDelivery::NotSent);
    assert_eq!(delivery.latest(), AidDelivery::NotSent);
}

/// Cancelling in a partial write cannot make the outstanding result look unsent or leave a live view.
#[tokio::test]
async fn partial_queued_aid_write_cancellation_reports_possible_delivery() {
    let (mut session, mut peer) = connect(default_options()).await;
    initial_display(&mut session, &mut peer).await;
    let completion = queue_enter(&mut session, &mut peer, deadline()).await;
    let (stream, substitute) = tokio::io::duplex(8);
    session.active.as_mut().unwrap().transport = Transport::test_stream(stream);
    let (mut reader, mut writer) = tokio::io::split(substitute);
    let send = tokio::spawn(async move { writer.write_all(&read_order()).await.unwrap() });
    let until = deadline();
    let mut reading = Box::pin(async {
        loop {
            let batch = session.receive(until).await.unwrap();
            assert!(
                batch.display.is_none(),
                "incomplete write published a display"
            );
        }
    });
    let mut prefix = [0u8; 8];
    tokio::select! {
        biased;
        result = time::timeout_at(until, reader.read_exact(&mut prefix)) => { result.unwrap().unwrap(); }
        _ = &mut reading => panic!("read and dispatch unexpectedly completed"),
    }
    drop(reading);
    assert_eq!(&prefix[2..4], &[0x12, 0xa0]);
    assert_eq!(
        time::timeout_at(until, completion.wait()).await.unwrap(),
        AidDelivery::PossiblySent
    );
    assert!(session.is_closed());
    assert!(session.current().is_none());
    send.await.unwrap();
}

fn message_continuation() -> Vec<u8> {
    let record =
        gds::build_record(2, &[4, 0x21, 0xf0, 4, 17, 0, 8], RecordOptions::default()).unwrap();
    framed(&record)
}

fn write_cell(byte: u8) -> Vec<u8> {
    let record =
        gds::build_record(2, &[4, 17, 0, 8, 17, 1, 1, byte], RecordOptions::default()).unwrap();
    framed(&record)
}

/// Host frames held by a message are replayed once in arrival order after local acknowledgement.
#[tokio::test]
async fn message_ack_releases_held_records_in_order_and_enforces_the_capacity() {
    let held = [write_cell(0xc2), write_cell(0xc3)];
    let bare_bytes = held.iter().map(|frame| frame.len() - 2).sum::<usize>();
    let default_bytes = HoldLimits::default().bytes;
    for (limits, accepted) in [
        (
            HoldLimits {
                records: 1,
                bytes: default_bytes,
            },
            false,
        ),
        (
            HoldLimits {
                records: 2,
                bytes: default_bytes,
            },
            true,
        ),
        (
            HoldLimits {
                records: 3,
                bytes: bare_bytes - 1,
            },
            false,
        ),
        (
            HoldLimits {
                records: 3,
                bytes: bare_bytes,
            },
            true,
        ),
    ] {
        let mut options = default_options();
        options.hold_limits = limits;
        let (mut session, mut peer) = connect(options).await;
        initial_display(&mut session, &mut peer).await;
        peer.write_all(&message_continuation()).await.unwrap();
        let first = next_display(&mut session).await;
        assert_eq!(
            first.display.unwrap().progress,
            Progress::AwaitingMessageAck
        );
        let token = version(&session);
        peer.write_all(&held.concat()).await.unwrap();
        let until = deadline();
        loop {
            match session.receive(until).await {
                Ok(batch) => {
                    assert!(batch.display.is_none());
                    if session.active.as_ref().unwrap().state.held.len() == 2 {
                        assert!(accepted, "held data exceeded one configured limit");
                        break;
                    }
                }
                Err(error) => {
                    assert!(!accepted);
                    assert_eq!(error, ConversationError::HeldLimit);
                    break;
                }
            }
        }
        if accepted {
            let reply = session
                .interact(&token, Interaction::AcknowledgeMessage, deadline())
                .await
                .unwrap();
            let InteractionResult::Applied { received, .. } = reply else {
                panic!("acknowledgement refused");
            };
            let current = received.display.unwrap();
            let text = current.screen.text(&ScreenLimits::default()).unwrap();
            assert!(text.starts_with('C'));
            assert_eq!(current.progress, Progress::Complete);
            assert_ne!(current.version.as_ref().unwrap(), &token);
        } else {
            assert!(session.is_closed());
            assert!(session.current().is_none());
            assert_eq!(
                time::timeout_at(deadline(), peer.read(&mut [0u8; 1]))
                    .await
                    .unwrap()
                    .unwrap(),
                0
            );
        }
    }
}

/// SysReq input releases a different continuation from the message acknowledgement path.
#[tokio::test]
async fn sysreq_enter_leaves_the_overlay_and_releases_a_held_record() {
    use crate::{aid_keys::AidKey, datastream::input::InputAction};
    let (mut session, mut peer) = connect(default_options()).await;
    initial_display(&mut session, &mut peer).await;
    let result = session
        .interact(
            &version(&session),
            Interaction::Input(InputAction::Aid(AidKey::SysReq)),
            deadline(),
        )
        .await
        .unwrap();
    assert!(matches!(
        result,
        InteractionResult::Applied {
            receipt: InteractionReceipt {
                aid: AidReceipt::None,
                ..
            },
            ..
        }
    ));
    peer.write_all(&write_cell(0xc2)).await.unwrap();
    let busy = next_display(&mut session).await;
    assert_eq!(
        busy.display.unwrap().progress,
        Progress::AwaitingSystemRequestResponse
    );
    peer.write_all(&write_cell(0xc3)).await.unwrap();
    let until = deadline();
    while session.active.as_ref().unwrap().state.held.is_empty() {
        assert!(session.receive(until).await.unwrap().display.is_none());
    }
    let result = session
        .interact(
            &version(&session),
            Interaction::Input(InputAction::Aid(AidKey::Enter)),
            deadline(),
        )
        .await
        .unwrap();
    let InteractionResult::Applied {
        received,
        receipt: InteractionReceipt {
            aid: AidReceipt::Flushed,
            ..
        },
    } = result
    else {
        panic!("SysReq Enter did not leave the overlay");
    };
    assert!(
        received
            .display
            .unwrap()
            .screen
            .text(&ScreenLimits::default())
            .unwrap()
            .starts_with('C')
    );
    let mut packet = [0; 12];
    time::timeout_at(deadline(), peer.read_exact(&mut packet))
        .await
        .unwrap()
        .unwrap();
    assert!(gds::parse_record(&packet[..10]).unwrap().flags.srq);
    assert_eq!(&packet[10..], &[255, 239]);
}

/// Peer EOF distinguishes a partially read Telnet/GDS record from a clean record boundary.
#[tokio::test]
async fn partial_gds_and_telnet_option_eof_clear_the_current_publication() {
    for fragment in [&[0, 13, 0x12, 0xa0][..], &[255, 251][..]] {
        let (mut session, mut peer) = connect(default_options()).await;
        initial_display(&mut session, &mut peer).await;
        peer.write_all(fragment).await.unwrap();
        peer.shutdown().await.unwrap();
        let until = deadline();
        loop {
            match session.receive(until).await {
                Ok(batch) => assert!(batch.display.is_none()),
                Err(error) => {
                    assert_eq!(error, ConversationError::IncompleteWire);
                    break;
                }
            }
        }
        assert!(session.current().is_none());
    }
}

/// Once a partial frame starts a deadline, a selected command cannot extend it with a new write budget.
#[tokio::test]
async fn incomplete_input_deadline_caps_a_blocked_application_write() {
    use crate::{
        aid_keys::AidKey,
        datastream::input::InputAction,
        session::client::{
            CommandOutcome, DisplaySession, SessionEnd, SessionState, SessionTiming,
        },
    };
    let (mut session, mut peer) = connect(default_options()).await;
    initial_display(&mut session, &mut peer).await;
    let token = version(&session);
    peer.write_all(&[0, 13, 0x12, 0xa0]).await.unwrap();
    while session
        .active
        .as_ref()
        .unwrap()
        .state
        .incomplete_since
        .is_none()
    {
        assert!(session.receive(deadline()).await.unwrap().display.is_none());
    }
    let work = Duration::from_secs(4);
    let (stream, mut wire) = tokio::io::duplex(2);
    let active = session.active.as_mut().unwrap();
    active.transport = Transport::test_stream(stream);
    active.state.incomplete_since = Some(Instant::now() - work + Duration::from_millis(500));
    let timing = SessionTiming::new(work, work, Duration::from_secs(1)).unwrap();
    let mut owner = DisplaySession::start(session, timing);
    let result = owner
        .submit(token, Interaction::Input(InputAction::Aid(AidKey::Enter)))
        .unwrap();
    let cutoff = Instant::now() + Duration::from_millis(1750);
    let mut prefix = [0; 2];
    time::timeout_at(cutoff, wire.read_exact(&mut prefix))
        .await
        .unwrap()
        .unwrap();
    let result = time::timeout_at(cutoff, result.wait())
        .await
        .expect("command extended the partial input deadline");
    assert!(
        matches!(result, CommandOutcome::Failed(ConversationError::Transport(error)) if error.failure == TransportFailure::Timeout && error.delivery == TransportDelivery::PossiblySent)
    );
    assert!(matches!(
        owner.state(),
        SessionState::Closed(SessionEnd::Failure(_))
    ));
    owner.close().await;
    let mut rest = Vec::new();
    time::timeout_at(cutoff, wire.read_to_end(&mut rest))
        .await
        .unwrap()
        .unwrap();
    assert!(rest.len() <= 2);
}

/// A Telnet command inside a partial subnegotiation cannot renew that element's clock.
#[tokio::test]
async fn negotiation_inside_incomplete_sb_preserves_the_original_clock() {
    let (mut session, mut peer) = connect(default_options()).await;
    initial_display(&mut session, &mut peer).await;
    let began = Instant::now() - Duration::from_secs(1);
    let later = Instant::now();
    let work = Duration::from_secs(2);
    for (input, at, expected) in [
        (&[255, 250, 44][..], began, began),
        (&[255, 254, 0][..], later, began),
        (&[255, 253, 0][..], later, began),
        (&[255, 240, 255, 250, 44][..], later, later),
    ] {
        let mut bytes = [0; READ_BYTES];
        bytes[..input.len()].copy_from_slice(input);
        session
            .dispatch_chunk(
                Ok(ReadChunk {
                    bytes,
                    length: input.len(),
                    read_at: at,
                }),
                deadline(),
            )
            .await
            .unwrap();
        assert_eq!(session.next_deadline(work), Some(expected + work));
    }
}

/// A flushed queued AID is released only after the batch publishes its resulting state.
#[tokio::test]
async fn queued_aid_receipt_observes_closed_after_a_subsequent_write_fails() {
    use crate::{
        aid_keys::AidKey,
        datastream::input::InputAction,
        session::client::{
            CommandOutcome, DisplaySession, SessionEnd, SessionState, SessionTiming,
        },
    };
    let (mut session, mut peer) = connect(default_options()).await;
    initial_display(&mut session, &mut peer).await;
    let clear_read =
        gds::build_record(2, &[4, 0xf3, 0, 4, 0xd9, 0x71], RecordOptions::default()).unwrap();
    peer.write_all(&framed(&clear_read)).await.unwrap();
    next_display(&mut session).await;
    let token = version(&session);
    let capability =
        gds::build_record(3, &[4, 0xf3, 0, 5, 0xd9, 0x70, 0], RecordOptions::default()).unwrap();
    let request = [read_order(), framed(&capability)].concat();
    let (stream, mut wire) = tokio::io::duplex(request.len());
    session.active.as_mut().unwrap().transport = Transport::test_stream(stream);
    let mut owner = DisplaySession::start(session, SessionTiming::default());
    let result = owner
        .submit(token, Interaction::Input(InputAction::Aid(AidKey::Enter)))
        .unwrap();
    let CommandOutcome::Applied(InteractionReceipt {
        aid: AidReceipt::Waiting(completion),
        ..
    }) = time::timeout_at(deadline(), result.wait()).await.unwrap()
    else {
        panic!("expected a queued AID");
    };
    let completion = completion.wait();
    tokio::pin!(completion);
    wire.write_all(&request).await.unwrap();
    assert!(
        time::timeout(Duration::from_millis(80), &mut completion)
            .await
            .is_err()
    );
    drop(wire);
    assert_eq!(
        time::timeout_at(deadline(), completion).await.unwrap(),
        AidDelivery::Flushed
    );
    assert!(matches!(
        owner.state(),
        SessionState::Closed(SessionEnd::Failure(_))
    ));
    owner.close().await;
}
