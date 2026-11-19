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
