use std::{
    future::{Future, poll_fn},
    io,
    num::NonZeroU16,
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll},
};

use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf},
    net::TcpListener,
    time::{self, advance},
};
use tokio_rustls::TlsAcceptor;

use crate::{
    input::{self, InputError},
    telnet::Options,
};

use super::*;

const CA: &[u8] = include_bytes!("../../../hostserver/tests/data/client_tls/ca.der");
const CERTIFICATE: &[u8] = include_bytes!("../../../hostserver/tests/data/client_tls/server.der");
const KEY: &[u8] = include_bytes!("../../../hostserver/tests/data/client_tls/server-key.der");
const OTHER_CA: &[u8] = include_bytes!("../../../hostserver/tests/data/client_tls/other-ca.der");
const WRONG_NAME: &[u8] =
    include_bytes!("../../../hostserver/tests/data/client_tls/wrong-name.der");
const WRONG_KEY: &[u8] =
    include_bytes!("../../../hostserver/tests/data/client_tls/wrong-name-key.der");
const EXPIRED: &[u8] = include_bytes!("../../../hostserver/tests/data/client_tls/expired.der");
const EXPIRED_KEY: &[u8] =
    include_bytes!("../../../hostserver/tests/data/client_tls/expired-key.der");

fn deadline() -> Instant {
    Instant::now() + Duration::from_secs(5)
}

fn config(listener: &TcpListener, security: Security) -> ConnectionConfig {
    let port = NonZeroU16::new(listener.local_addr().unwrap().port()).unwrap();
    ConnectionConfig::prepare("127.0.0.1", port, security).unwrap()
}

fn tls_server(certificate: &'static [u8], key: &'static [u8]) -> TlsAcceptor {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let settings = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![CertificateDer::from(certificate)],
            PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key)),
        )
        .unwrap();
    TlsAcceptor::from(Arc::new(settings))
}

async fn peer_roundtrip(mut stream: impl AsyncRead + AsyncWrite + Unpin) {
    stream
        .write_all(b"hi\xff\xfb\x01\x1b[6n\x1b]2;ready\x07")
        .await
        .unwrap();
    stream.flush().await.unwrap();
    let mut input = [0; 9];
    stream.read_exact(&mut input).await.unwrap();
    assert_eq!(&input, b"\xff\xfd\x01\x1b[1;3R");
    let mut key = [0; 4];
    stream.read_exact(&mut key).await.unwrap();
    assert_eq!(&key, b"ok\r\0");
    stream.write_all(b"!\xe6").await.unwrap();
    stream.shutdown().await.unwrap();
}

#[tokio::test]
async fn public_client_controls_tcp_and_verified_tls_and_exposes_eof_prefix() {
    for tls in [false, true] {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let security = if tls {
            Security::Tls(TlsTrust::from_der(&[CA]).unwrap())
        } else {
            Security::Plaintext
        };
        let config = config(&listener, security)
            .with_keepalive(Duration::from_secs(15))
            .unwrap();
        let peer = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            if tls {
                peer_roundtrip(tls_server(CERTIFICATE, KEY).accept(stream).await.unwrap()).await;
            } else {
                peer_roundtrip(stream).await;
            }
        });
        let mut client = Connection::connect(&config, Config::default(), deadline())
            .await
            .unwrap();
        assert_eq!(client.generation(), 0);
        let mut out = Vec::new();
        while !out.contains(&Notice::TitleChanged) {
            out.extend(client.poll(deadline()).await.unwrap());
        }
        assert!(out.contains(&Notice::Display { generation: 1 }));
        assert_eq!(
            client.terminal().buffer().cell(0, 0).unwrap().scalar,
            Some('h')
        );
        assert_eq!(
            client
                .send_text("ok", false, deadline())
                .await
                .unwrap()
                .application_bytes,
            2
        );
        assert_eq!(
            client
                .send_key(Key::Enter, Modifiers::default(), deadline())
                .await
                .unwrap()
                .application_bytes,
            1
        );
        while !out.contains(&Notice::PeerClosed) {
            out.extend(client.poll(deadline()).await.unwrap());
        }
        assert!(out.contains(&Notice::TextReplacement));
        assert_eq!(
            client.terminal().buffer().cell(0, 2).unwrap().scalar,
            Some('!')
        );
        assert_eq!(
            client.terminal().buffer().cell(0, 3).unwrap().scalar,
            Some('�')
        );
        assert_eq!(
            client.end_reason(),
            Some(ClientError::local(Phase::Read, Failure::Eof))
        );
        assert!(!client.is_open());
        time::timeout_at(deadline(), peer).await.unwrap().unwrap();
    }
}

#[tokio::test]
async fn tls_rejects_untrusted_wrong_name_and_expired_certificates() {
    for (root, certificate, key) in [
        (OTHER_CA, CERTIFICATE, KEY),
        (CA, WRONG_NAME, WRONG_KEY),
        (CA, EXPIRED, EXPIRED_KEY),
    ] {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let config = config(
            &listener,
            Security::Tls(TlsTrust::from_der(&[root]).unwrap()),
        );
        let peer = tokio::spawn(async move {
            let (socket, _) = listener.accept().await.unwrap();
            assert!(tls_server(certificate, key).accept(socket).await.is_err());
            assert!(
                time::timeout(Duration::from_millis(30), listener.accept())
                    .await
                    .is_err()
            );
        });
        let result = Connection::connect(&config, Config::default(), deadline()).await;
        assert_eq!(
            result.err(),
            Some(ClientError::local(Phase::Tls, Failure::Tls))
        );
        time::timeout_at(deadline(), peer).await.unwrap().unwrap();
    }
    assert!(TlsTrust::from_der(&[]).is_err());
    assert!(TlsTrust::from_der(&[CA, &[1, 2]]).is_err());
}

#[tokio::test]
async fn tls_handshake_respects_the_startup_deadline_without_plaintext_fallback() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let config = config(&listener, Security::Tls(TlsTrust::from_der(&[CA]).unwrap()));
    let peer = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut bytes = Vec::new();
        socket.read_to_end(&mut bytes).await.unwrap();
        assert_eq!(bytes.first(), Some(&0x16));
        assert!(
            time::timeout(Duration::from_millis(30), listener.accept())
                .await
                .is_err()
        );
    });
    let expires = Instant::now() + Duration::from_millis(250);
    let result = Connection::connect(&config, Config::default(), expires).await;
    assert_eq!(
        result.err(),
        Some(ClientError::local(Phase::Tls, Failure::Timeout))
    );
    time::timeout_at(deadline(), peer).await.unwrap().unwrap();
}

#[tokio::test]
async fn startup_succeeds_on_quiet_tcp_and_read_timeout_is_retryable() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let config = config(&listener, Security::Plaintext);
    let mut client = Connection::connect(&config, Config::default(), deadline())
        .await
        .unwrap();
    let (mut stream, _) = listener.accept().await.unwrap();
    let timeout = client
        .poll(Instant::now() + Duration::from_millis(5))
        .await
        .unwrap_err()
        .error;
    assert_eq!(timeout, ClientError::local(Phase::Read, Failure::Timeout));
    assert!(client.is_open());
    stream.write_all(b"awake").await.unwrap();
    assert_eq!(
        client.poll(deadline()).await.unwrap(),
        [Notice::Display { generation: 1 }]
    );
    client.close(Instant::now()).await.unwrap_err();
    assert_eq!(
        client.end_reason(),
        Some(ClientError::local(Phase::Close, Failure::Timeout))
    );
    assert!(!client.is_open());
    client.close(deadline()).await.unwrap();
    let mut byte = [0];
    assert_eq!(
        time::timeout_at(deadline(), stream.read(&mut byte))
            .await
            .unwrap()
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn preparation_and_resolution_classify_failures_without_endpoint_text() {
    let port = NonZeroU16::new(23).unwrap();
    assert_eq!(
        ConnectionConfig::prepare("bad host private", port, Security::Plaintext).unwrap_err(),
        ClientError::invalid()
    );
    let endpoint =
        ConnectionConfig::prepare("safe-fixture.example.test", port, Security::Plaintext).unwrap();
    assert!(!format!("{endpoint:?}").contains("safe-fixture"));
    let error = Connection::connect(&endpoint, Config::default(), Instant::now())
        .await
        .err()
        .unwrap();
    assert_eq!(error, ClientError::local(Phase::Resolve, Failure::Timeout));
    assert!(!format!("{error:?} {error}").contains("safe-fixture"));
    let literal = ConnectionConfig::prepare("127.0.0.1", port, Security::Plaintext).unwrap();
    let error = Connection::connect(&literal, Config::default(), Instant::now())
        .await
        .err()
        .unwrap();
    assert_eq!(error, ClientError::local(Phase::Connect, Failure::Timeout));
    let invalid = Config {
        history_rows: usize::MAX,
        ..Config::default()
    };
    let error = Connection::connect(&literal, invalid, Instant::now())
        .await
        .err()
        .unwrap();
    assert_eq!(
        error,
        ClientError::local(
            Phase::Prepare,
            Failure::SessionConfig(ConfigError::HistoryLimit)
        )
    );
    assert_eq!(literal.write_delay(false), Duration::ZERO);
    assert_eq!(literal.write_delay(true), Duration::from_millis(20));
    assert_eq!(
        literal.with_write_delay(Duration::ZERO).write_delay(true),
        Duration::ZERO
    );
}

#[derive(Clone, Copy)]
enum Policy {
    All,
    FailOnFlush,
    FailAfter(usize),
    WaitAfter(usize),
}

#[derive(Default)]
struct Observed {
    written: Vec<(Instant, Vec<u8>)>,
    write_polls: usize,
    dropped: bool,
}

struct Scripted {
    input: Option<&'static [u8]>,
    reads_eof: bool,
    policy: Policy,
    seen: Arc<Mutex<Observed>>,
}

impl AsyncRead for Scripted {
    fn poll_read(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if let Some(input) = self.input.take() {
            buffer.put_slice(input);
            Poll::Ready(Ok(()))
        } else if self.reads_eof {
            Poll::Ready(Ok(()))
        } else {
            Poll::Pending
        }
    }
}

impl AsyncWrite for Scripted {
    fn poll_write(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
        payload: &[u8],
    ) -> Poll<io::Result<usize>> {
        let mut seen = self.seen.lock().unwrap();
        seen.write_polls += 1;
        let available = match self.policy {
            Policy::All | Policy::FailOnFlush => payload.len(),
            Policy::FailAfter(total) | Policy::WaitAfter(total) => {
                let accepted: usize = seen.written.iter().map(|(_, bytes)| bytes.len()).sum();
                if accepted == total {
                    return if matches!(self.policy, Policy::FailAfter(_)) {
                        Poll::Ready(Err(io::ErrorKind::BrokenPipe.into()))
                    } else {
                        Poll::Pending
                    };
                }
                payload.len().min(total - accepted)
            }
        };
        seen.written
            .push((Instant::now(), payload[..available].to_vec()));
        Poll::Ready(Ok(available))
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(if matches!(self.policy, Policy::FailOnFlush) {
            Err(io::ErrorKind::BrokenPipe.into())
        } else {
            Ok(())
        })
    }

    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

impl Drop for Scripted {
    fn drop(&mut self) {
        let mut seen = self
            .seen
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        seen.dropped = true;
    }
}

fn scripted(
    input: Option<&'static [u8]>,
    policy: Policy,
    delay: Duration,
    protocol: Config,
) -> (Connection, Arc<Mutex<Observed>>) {
    let seen = Arc::new(Mutex::new(Observed::default()));
    let stream = Scripted {
        input,
        reads_eof: false,
        policy,
        seen: seen.clone(),
    };
    let connection =
        Connection::from_socket(Box::new(stream), Session::new(protocol).unwrap(), delay);
    (connection, seen)
}

async fn suspend(mut future: Pin<&mut impl Future>) {
    poll_fn(|cx| {
        // Poll once to place a write or a pacing delay under ownership.
        assert!(future.as_mut().poll(cx).is_pending());
        Poll::Ready(())
    })
    .await;
}

#[tokio::test]
async fn service_finishes_naws_reply_and_reports_negotiation_without_a_display() {
    use std::{future::ready, ops::ControlFlow};
    use tokio::sync::oneshot;

    let (socket, mut peer) = tokio::io::duplex(4);
    let mut client = Connection::from_socket(
        Box::new(socket),
        Session::new(Config::default()).unwrap(),
        Duration::ZERO,
    );
    peer.write_all(b"\xff\xfd\x1f").await.unwrap();
    let reply_timeout = Duration::from_secs(1);
    assert_eq!(
        client
            .service_or(ready(3), Duration::MAX)
            .await
            .unwrap_err()
            .error,
        ClientError::invalid()
    );
    assert_eq!(
        client.service_or(ready(3), reply_timeout).await.unwrap(),
        ControlFlow::Break(3)
    );
    assert!(!client.window_size_negotiated());

    let (wake, mut pending) = oneshot::channel();
    let observe = async {
        assert_eq!(peer.read_u8().await.unwrap(), 255);
        wake.send(7).unwrap();
        let mut rest = [0; 11];
        peer.read_exact(&mut rest).await.unwrap();
        assert_eq!(&rest, b"\xfb\x1f\xff\xfa\x1f\x00\x50\x00\x18\xff\xf0");
    };
    let (received, ()) = time::timeout(reply_timeout, async {
        tokio::join!(client.service_or(&mut pending, reply_timeout), observe)
    })
    .await
    .unwrap();
    assert!(matches!(received.unwrap(), ControlFlow::Continue(_)));
    assert_eq!(client.generation(), 0);
    assert!(client.window_size_negotiated());
    assert_eq!(
        client.service_or(pending, reply_timeout).await.unwrap(),
        ControlFlow::Break(Ok(7))
    );
}

#[tokio::test(start_paused = true)]
async fn guarded_pacing_checks_budget_and_uses_admission_only_after_the_first_delay() {
    use std::cell::Cell;

    let interval = Duration::from_millis(20);
    let (mut client, seen) = scripted(None, Policy::All, interval, Config::default());
    client.send_text("A", false, deadline()).await.unwrap();
    let start = Instant::now();
    let impossible = client
        .send_guarded(ApplicationInput::Paste("BC"), start + interval * 2, || {
            panic!("admission after an impossible pace budget")
        })
        .await
        .unwrap_err();
    assert_eq!(impossible.failure, Failure::Input(InputError::Limit));
    assert_eq!(impossible.delivery, Delivery::NotSent);
    assert_eq!(Instant::now(), start);
    let refused = client
        .send_guarded(ApplicationInput::Paste("DE"), deadline(), || {
            assert_eq!(Instant::now(), start + interval);
            false
        })
        .await
        .unwrap_err();
    assert_eq!(refused.failure, Failure::AdmissionDenied);
    assert_eq!(refused.delivery, Delivery::NotSent);
    assert_eq!(seen.lock().unwrap().write_polls, 1);
    assert!(client.is_open());

    let calls = Cell::new(0);
    let sent = client
        .send_guarded(ApplicationInput::Paste("FG"), deadline(), || {
            calls.set(calls.get() + 1);
            true
        })
        .await
        .unwrap();
    assert_eq!(calls.get(), 1);
    assert_eq!(sent.application_bytes, 2);
    assert_eq!(
        seen.lock().unwrap().written,
        [
            (start, b"A".to_vec()),
            (start + interval, b"F".to_vec()),
            (start + interval * 2, b"G".to_vec()),
        ],
    );
}

#[tokio::test(start_paused = true)]
async fn a_late_initial_pace_wake_can_refuse_the_entire_input() {
    let interval = Duration::from_millis(20);
    let (mut client, seen) = scripted(None, Policy::All, interval, Config::default());
    client.send_text("A", false, deadline()).await.unwrap();
    let end = Instant::now() + Duration::from_millis(45);
    let mut send = Box::pin(client.send_guarded(ApplicationInput::Paste("BC"), end, || {
        panic!("the first pace woke too late to emit both bytes")
    }));
    suspend(send.as_mut()).await;
    advance(Duration::from_millis(30)).await;
    let refused = send.await.unwrap_err();
    assert_eq!(refused.failure, Failure::Input(InputError::Limit));
    assert_eq!(refused.delivery, Delivery::NotSent);
    assert_eq!(seen.lock().unwrap().write_polls, 1);
    assert!(client.is_open());
}

#[tokio::test(start_paused = true)]
async fn user_pacing_spans_calls_preserves_pairs_and_does_not_delay_replies() {
    let interval = Duration::from_millis(20);
    let (mut client, seen) = scripted(
        Some(b"\xff\xfb\x01\x1b[20h"),
        Policy::All,
        interval,
        Config::default(),
    );
    client.send_text("A", false, deadline()).await.unwrap();
    let start = Instant::now();
    let result = client.poll(deadline()).await.unwrap();
    assert_eq!(result, [Notice::Display { generation: 1 }]);
    assert_eq!(Instant::now(), start);
    client
        .send_key(Key::Enter, Modifiers::default(), deadline())
        .await
        .unwrap();
    client.send_text("B", false, deadline()).await.unwrap();
    let mouse = input::MouseEvent {
        action: input::MouseAction::Press(input::MouseButton::Left),
        row: 0,
        column: 0,
        modifiers: Modifiers::default(),
    };
    assert_eq!(
        client
            .send_mouse(mouse, deadline())
            .await
            .unwrap()
            .application_bytes,
        0
    );
    let observed = seen.lock().unwrap();
    assert_eq!(
        observed.written,
        [
            (start, b"A".to_vec()),
            (start, b"\xff\xfd\x01".to_vec()),
            (start + interval, b"\r\n".to_vec()),
            (start + interval * 2, b"B".to_vec()),
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn escaped_units_keep_iac_and_nvt_carriage_return_together() {
    let interval = Duration::from_millis(20);
    let (mut client, seen) = scripted(
        Some(b"\x1b[?1000h"),
        Policy::All,
        interval,
        Config {
            size: Size::new(24, 223).unwrap(),
            ..Config::default()
        },
    );
    client.poll(deadline()).await.unwrap();
    let mouse = input::MouseEvent {
        action: input::MouseAction::Press(input::MouseButton::Left),
        row: 0,
        column: 222,
        modifiers: Modifiers::default(),
    };
    client.send_mouse(mouse, deadline()).await.unwrap();
    client
        .send_key(Key::Enter, Modifiers::default(), deadline())
        .await
        .unwrap();
    {
        let seen = seen.lock().unwrap();
        let bytes: Vec<_> = seen
            .written
            .iter()
            .map(|(_, byte)| byte.as_slice())
            .collect();
        assert_eq!(
            bytes,
            [
                b"\x1b".as_slice(),
                b"[",
                b"M",
                b" ",
                b"\xff\xff",
                b"!",
                b"\r\0"
            ]
        );
    }

    let protocol = Config {
        telnet: Options::ibm_i(37, None).unwrap(),
        ..Config::default()
    };
    let (mut ibm_i, seen) = scripted(None, Policy::All, Duration::ZERO, protocol);
    ibm_i
        .send_key(Key::Enter, Modifiers::default(), deadline())
        .await
        .unwrap();
    assert_eq!(seen.lock().unwrap().written[0].1, b"\r");
}

#[tokio::test(start_paused = true)]
async fn cancelled_or_expired_pace_without_attempt_keeps_the_socket() {
    let interval = Duration::from_millis(20);
    let (mut client, seen) = scripted(None, Policy::All, interval, Config::default());
    client.send_text("A", false, deadline()).await.unwrap();
    {
        let mut future = Box::pin(client.send_text("B", false, deadline()));
        suspend(future.as_mut()).await;
    }
    assert!(client.is_open());
    let error = client
        .send_text("B", false, Instant::now() + Duration::from_millis(5))
        .await
        .unwrap_err();
    assert_eq!(error, ClientError::writing(Failure::Timeout, false));
    assert!(client.is_open());
    assert_eq!(seen.lock().unwrap().write_polls, 1);
    client.send_text("B", false, deadline()).await.unwrap();
    assert_eq!(seen.lock().unwrap().write_polls, 2);
}

#[tokio::test(start_paused = true)]
async fn elapsed_deadline_does_not_poll_a_blocked_write_again() {
    let (mut client, seen) = scripted(
        None,
        Policy::WaitAfter(1),
        Duration::ZERO,
        Config::default(),
    );
    let end = Instant::now() + Duration::from_millis(15);
    let mut send = Box::pin(client.send_text("XYZ", false, end));
    suspend(send.as_mut()).await;
    assert_eq!(seen.lock().unwrap().write_polls, 2);
    advance(Duration::from_millis(16)).await;
    let failure = send.await.unwrap_err();
    assert_eq!(failure, ClientError::writing(Failure::Timeout, true));
    let seen = seen.lock().unwrap();
    assert_eq!(seen.written[0].1, b"X");
    assert_eq!(seen.write_polls, 2);
    assert!(seen.dropped);
    assert!(!client.is_open());
}

#[tokio::test(start_paused = true)]
async fn a_later_pacing_timeout_in_the_same_send_remains_possibly_sent() {
    let (mut client, seen) = scripted(
        None,
        Policy::All,
        Duration::from_millis(20),
        Config::default(),
    );
    let end = Instant::now() + Duration::from_millis(15);
    let failure = client.send_text("AB", false, end).await.unwrap_err();
    assert_eq!(failure, ClientError::writing(Failure::Timeout, true));
    assert!(!client.is_open());
    let seen = seen.lock().unwrap();
    assert_eq!(seen.written[0].1, b"A");
    assert_eq!(seen.write_polls, 1);
}

#[tokio::test]
async fn failed_automatic_reply_preserves_only_the_prefix_and_retires_transport() {
    let (mut client, seen) = scripted(
        Some(b"pre\x07\x1b[6npost\x07"),
        Policy::FailAfter(2),
        Duration::ZERO,
        Config::default(),
    );
    let failure = client.poll(deadline()).await.unwrap_err();
    assert_eq!(failure.error, ClientError::writing(Failure::Io, true));
    assert_eq!(
        failure.notices,
        [Notice::Display { generation: 1 }, Notice::Bell]
    );
    assert_eq!(client.generation(), 1);
    assert_eq!(
        client.terminal().buffer().cell(0, 3).unwrap().scalar,
        Some(' ')
    );
    assert_eq!(seen.lock().unwrap().written[0].1, b"\x1b[");
    assert!(!client.is_open());
}

#[tokio::test]
async fn a_cancelled_reply_or_user_write_releases_the_owned_socket() {
    for reply in [false, true] {
        let (mut client, seen) = scripted(
            Some(b"pre\x1b[5npost"),
            Policy::WaitAfter(0),
            Duration::ZERO,
            Config::default(),
        );
        if reply {
            let mut future = Box::pin(client.poll(deadline()));
            suspend(future.as_mut()).await;
        } else {
            let mut future = Box::pin(client.send_text("A", false, deadline()));
            suspend(future.as_mut()).await;
        }
        assert_eq!(
            client.end_reason(),
            Some(ClientError::writing(Failure::Cancelled, true))
        );
        assert!(!client.is_open());
        assert!(seen.lock().unwrap().dropped);
        assert_eq!(client.generation(), u64::from(reply));
    }
}

#[tokio::test]
async fn invalid_user_input_is_rejected_without_writing_or_closing() {
    let (mut client, seen) = scripted(None, Policy::All, Duration::ZERO, Config::default());
    let failure = client
        .send_paste("private\x1b[201~", deadline())
        .await
        .unwrap_err();
    assert_eq!(
        failure,
        ClientError::local(Phase::Write, Failure::Input(InputError::ControlInText))
    );
    assert!(!format!("{failure}").contains("private"));
    assert!(client.is_open());
    assert_eq!(seen.lock().unwrap().write_polls, 0);
}

#[tokio::test]
async fn failed_naws_reports_local_resize_and_retires() {
    let (mut client, _) = scripted(
        Some(b"\xff\xfd\x1f\x07"),
        Policy::FailAfter(12),
        Duration::ZERO,
        Config::default(),
    );
    assert_eq!(client.poll(deadline()).await.unwrap(), [Notice::Bell]);
    let size = Size::new(26, 81).unwrap();
    let error = client.resize(size, deadline()).await.unwrap_err();
    assert_eq!(error.error, ClientError::writing(Failure::Io, true));
    assert_eq!(error.notices, [Notice::Display { generation: 1 }]);
    assert_eq!(client.terminal().buffer().size(), size);
    assert!(!client.is_open());
}

#[tokio::test]
async fn retired_transport_never_reuses_the_previous_delivery_classification() {
    let (mut client, seen) = scripted(
        None,
        Policy::FailAfter(1),
        Duration::ZERO,
        Config::default(),
    );
    let previous = client.send_text("AB", false, deadline()).await.unwrap_err();
    assert_eq!(previous, ClientError::writing(Failure::Io, true));
    let following = client
        .send_key(Key::Enter, Modifiers::default(), deadline())
        .await
        .unwrap_err();
    assert_eq!(following, ClientError::local(Phase::Write, Failure::Closed));
    assert_eq!(client.end_reason(), Some(previous));
    assert_eq!(seen.lock().unwrap().write_polls, 2);
}

#[tokio::test]
async fn failed_negotiation_does_not_publish_echo_or_terminal_type() {
    let (mut echo, _) = scripted(
        Some(b"\xff\xfb\x01"),
        Policy::FailAfter(0),
        Duration::ZERO,
        Config::default(),
    );
    let failure = echo.poll(deadline()).await.unwrap_err();
    assert_eq!(failure.error, ClientError::writing(Failure::Io, true));
    assert!(!echo.host_echoes());

    let wire = b"\xff\xfd\x18\xff\xfa\x18\x01\xff\xf0suffix";
    let (mut terminal, seen) = scripted(
        Some(wire),
        Policy::FailAfter(3),
        Duration::ZERO,
        Config::default(),
    );
    let failure = terminal.poll(deadline()).await.unwrap_err();
    assert_eq!(failure.error, ClientError::writing(Failure::Io, true));
    assert_eq!(seen.lock().unwrap().written[0].1, b"\xff\xfb\x18");
    assert!(failure.notices.is_empty());
    assert_eq!(terminal.terminal_type(), None);
    assert_eq!(terminal.generation(), 0);
}

#[tokio::test]
async fn io_trace_captures_read_and_locally_written_prefix_before_a_failure() {
    use crate::trace::{Direction, End, Trace};
    let wire = b"pre\x1b[6npost";
    let (mut connection, _) = scripted(
        Some(wire),
        Policy::FailAfter(2),
        Duration::ZERO,
        Config::default(),
    );
    assert!(connection.take_trace().is_none());
    connection
        .attach_trace(Trace::new(256, 8).unwrap())
        .unwrap();
    let failure = connection.poll(deadline()).await.unwrap_err();
    assert_eq!(failure.notices, [Notice::Display { generation: 1 }]);
    let trace = connection.take_trace().unwrap();
    assert_eq!(trace.summary().end, Some(End::Transport));
    let entries: Vec<_> = trace
        .frames()
        .iter()
        .map(|frame| (frame.direction(), frame.expose()))
        .collect();
    assert_eq!(
        entries,
        [
            (Direction::Received, wire.as_slice()),
            (Direction::Sent, b"\x1b[")
        ]
    );
}

#[tokio::test]
async fn trace_cutoff_does_not_interrupt_the_session_or_replace_the_reason() {
    use crate::trace::{End, Trace};
    let (mut connection, seen) = scripted(
        Some(b"\xff\xfb\x01Q"),
        Policy::All,
        Duration::ZERO,
        Config::default(),
    );
    connection.attach_trace(Trace::new(2, 8).unwrap()).unwrap();
    assert_eq!(
        connection.poll(deadline()).await.unwrap(),
        [Notice::Display { generation: 1 }]
    );
    assert!(connection.host_echoes());
    connection
        .send_text("still", false, deadline())
        .await
        .unwrap();
    connection.close(deadline()).await.unwrap();
    let trace = connection.take_trace().unwrap();
    assert_eq!(trace.summary().end, Some(End::Truncated));
    assert_eq!(trace.frames()[0].expose(), b"\xff\xfb");
    assert_eq!(seen.lock().unwrap().written.last().unwrap().1, b"still");
}

#[tokio::test]
async fn cancelled_reply_ends_trace_with_only_the_accepted_output() {
    use crate::trace::{End, Trace};
    let (mut connection, _) = scripted(
        Some(b"pre\x1b[5n"),
        Policy::WaitAfter(1),
        Duration::ZERO,
        Config::default(),
    );
    connection
        .attach_trace(Trace::new(256, 8).unwrap())
        .unwrap();
    {
        let mut future = Box::pin(connection.poll(deadline()));
        suspend(future.as_mut()).await;
    }
    let trace = connection.take_trace().unwrap();
    assert_eq!(trace.summary().end, Some(End::Cancelled));
    assert_eq!(trace.frames()[1].expose(), b"\x1b");
}

#[tokio::test]
async fn a_full_traced_reply_can_precede_a_failed_flush() {
    use crate::trace::{End, Trace};
    let (mut connection, _) = scripted(
        Some(b"pre\x1b[5npost"),
        Policy::FailOnFlush,
        Duration::ZERO,
        Config::default(),
    );
    connection
        .attach_trace(Trace::new(256, 8).unwrap())
        .unwrap();
    let failure = connection.poll(deadline()).await.unwrap_err();
    assert_eq!(failure.error, ClientError::writing(Failure::Io, true));
    assert_eq!(failure.notices, [Notice::Display { generation: 1 }]);
    assert_eq!(
        connection.terminal().buffer().cell(0, 3).unwrap().scalar,
        Some(' ')
    );
    let trace = connection.take_trace().unwrap();
    assert_eq!(trace.summary().end, Some(End::Transport));
    assert_eq!(trace.frames()[1].expose(), b"\x1b[0n");
}
