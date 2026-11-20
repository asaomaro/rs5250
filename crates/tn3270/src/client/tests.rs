use std::{num::NonZeroU16, sync::Arc, time::Duration};

use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, DuplexStream},
    net::TcpListener,
    sync::oneshot,
    time::{self, Instant},
};
use tokio_rustls::TlsAcceptor;

use crate::{
    datastream::{Aid, FunctionKey},
    geometry::Model,
    session::{Session, SessionEvent, View},
    telnet::Mode,
    terminal::{HostProfile, TerminalOptions},
};

use super::*;

const CA: &[u8] = include_bytes!("../../../hostserver/tests/data/client_tls/ca.der");
const CERTIFICATE: &[u8] = include_bytes!("../../../hostserver/tests/data/client_tls/server.der");
const KEY: &[u8] = include_bytes!("../../../hostserver/tests/data/client_tls/server-key.der");
const OPTIONS: &[u8] = &[255, 253, 25, 255, 251, 25, 255, 253, 0, 255, 251, 0];
const NEGOTIATION_REPLY: &[u8] = &[255, 251, 25, 255, 253, 25, 255, 251, 0, 255, 253, 0];
const FIRST_WRITE: &[u8] = &[0xf5, 0xc2, 0x1d, 0xc0, 0x13, 0xc1];
const QUERY: &[u8] = &[0x11, 0, 0, 1, 0xff, 2];

fn deadline() -> Instant {
    Instant::now() + Duration::from_secs(5)
}

fn options(profile: HostProfile) -> TerminalOptions {
    TerminalOptions::new(Model::Two, 37, profile).unwrap()
}

fn config(listener: &TcpListener, security: Security) -> ConnectionConfig {
    ConnectionConfig::prepare(
        "127.0.0.1",
        NonZeroU16::new(listener.local_addr().unwrap().port()).unwrap(),
        security,
    )
    .unwrap()
}

fn tls_server() -> TlsAcceptor {
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(
        vec![CertificateDer::from(CERTIFICATE)],
        PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(KEY)),
    )
    .unwrap();
    TlsAcceptor::from(Arc::new(config))
}

async fn frame(stream: &mut (impl AsyncWrite + Unpin), data: &[u8]) {
    let mut bytes = Vec::with_capacity(data.len() * 2 + 2);
    for &byte in data {
        bytes.push(byte);
        if byte == 255 {
            bytes.push(255);
        }
    }
    bytes.extend([255, 239]);
    stream.write_all(&bytes).await.unwrap();
    stream.flush().await.unwrap();
}

async fn record(stream: &mut (impl AsyncRead + Unpin)) -> Vec<u8> {
    let mut result = Vec::new();
    loop {
        let byte = stream.read_u8().await.unwrap();
        if byte == 255 {
            match stream.read_u8().await.unwrap() {
                239 => return result,
                255 => {}
                byte => panic!("unexpected byte after IAC {byte}"),
            }
        }
        result.push(byte);
        assert!(result.len() <= 65_536);
    }
}

async fn negotiate(stream: &mut (impl AsyncRead + AsyncWrite + Unpin)) {
    stream.write_all(OPTIONS).await.unwrap();
    stream.flush().await.unwrap();
    let mut response = [0; 12];
    stream.read_exact(&mut response).await.unwrap();
    assert_eq!(response, NEGOTIATION_REPLY);
}

async fn open_screen(connection: &mut Connection) -> View {
    loop {
        let events = connection.poll(deadline()).await.unwrap();
        if let Some(view) = events.into_iter().find_map(|event| match event {
            SessionEvent::Screen(view) if !view.keyboard_locked => Some(view),
            _ => None,
        }) {
            return view;
        }
    }
}

async fn normal_peer(mut stream: impl AsyncRead + AsyncWrite + Unpin) {
    negotiate(&mut stream).await;
    frame(&mut stream, QUERY).await;
    let query = record(&mut stream).await;
    assert_eq!(query[0], 0x88);
    assert_eq!(query.len(), 130);
    frame(&mut stream, FIRST_WRITE).await;
    let request = record(&mut stream).await;
    assert_eq!(request, [0x7d, 0x40, 0xc3, 0x11, 0x40, 0xc1, 0xd6, 0xd2]);
    frame(&mut stream, &[0xf1, 0xc2]).await;
    assert_eq!(stream.read(&mut [0]).await.unwrap(), 0);
}

#[tokio::test]
async fn public_connection_drives_the_same_screen_over_plain_tcp_and_tls() {
    for tls in [false, true] {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let security = if tls {
            Security::Tls(TlsTrust::from_der(&[CA]).unwrap())
        } else {
            Security::Plaintext
        };
        let config = config(&listener, security)
            .with_keepalive(Duration::from_secs(30))
            .unwrap();
        let peer = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            if tls {
                normal_peer(tls_server().accept(stream).await.unwrap()).await;
            } else {
                normal_peer(stream).await;
            }
        });
        let mut connection =
            Connection::connect(&config, options(HostProfile::Generic), deadline())
                .await
                .unwrap();
        let initial = open_screen(&mut connection).await;
        assert_eq!(initial.mode, Mode::Basic3270);
        assert_eq!(initial.screen.cells[1].character, Some('A'));
        assert_eq!(connection.type_text("OK"), Ok(2));
        connection.send_aid(Aid::Enter, deadline()).await.unwrap();
        assert!(connection.view().unwrap().keyboard_locked);
        let restored = open_screen(&mut connection).await;
        assert!(restored.generation > initial.generation);
        connection.close(deadline()).await.unwrap();
        assert_eq!(connection.mode(), Mode::Closed);
        assert!(connection.view().is_none());
        connection.close(deadline()).await.unwrap();
        assert_eq!(
            connection.poll(deadline()).await.unwrap_err().error.failure,
            Failure::Closed
        );
        time::timeout_at(deadline(), peer).await.unwrap().unwrap();
    }
}

#[tokio::test]
async fn trust_and_server_identity_fail_without_plaintext_fallback() {
    for (trust, wrong_name) in [(CERTIFICATE, false), (CA, true)] {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let mut config = config(
            &listener,
            Security::Tls(TlsTrust::from_der(&[trust]).unwrap()),
        );
        if wrong_name {
            config.tls.as_mut().unwrap().name = ServerName::try_from("wrong.example.test").unwrap();
        }
        let peer = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            assert!(tls_server().accept(stream).await.is_err());
            assert!(
                time::timeout(Duration::from_millis(30), listener.accept())
                    .await
                    .is_err()
            );
        });
        let connection =
            Connection::connect(&config, options(HostProfile::Generic), deadline()).await;
        assert_eq!(
            connection.err().map(|failure| failure.error),
            Some(ClientError::local(Phase::Tls, Failure::Tls))
        );
        peer.await.unwrap();
    }
    assert!(TlsTrust::from_der(&[]).is_err());
    assert!(TlsTrust::from_der(&[CA, &[1, 2, 3]]).is_err());
}

#[tokio::test]
async fn negotiation_and_tls_expire_under_the_same_absolute_budget() {
    for tls in [false, true] {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let security = if tls {
            Security::Tls(TlsTrust::from_der(&[CA]).unwrap())
        } else {
            Security::Plaintext
        };
        let config = config(&listener, security);
        let peer = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut bytes = Vec::new();
            socket.read_to_end(&mut bytes).await.unwrap();
            if tls {
                assert_eq!(bytes[0], 0x16);
            } else {
                assert!(bytes.is_empty());
            }
        });
        let expires = Instant::now() + Duration::from_millis(100);
        let connection = Connection::connect(&config, options(HostProfile::Generic), expires).await;
        let phase = if tls { Phase::Tls } else { Phase::Negotiate };
        assert_eq!(
            connection.err().map(|failure| failure.error),
            Some(ClientError::local(phase, Failure::Timeout))
        );
        time::timeout_at(deadline(), peer).await.unwrap().unwrap();
    }
}

#[tokio::test]
async fn dropping_connect_during_negotiation_releases_the_socket() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let config = config(&listener, Security::Plaintext);
    let mut connect = Box::pin(Connection::connect(
        &config,
        options(HostProfile::Generic),
        deadline(),
    ));
    let mut socket = tokio::select! {
        completed = &mut connect => { let _ = completed; panic!("completed without a peer") }
        result = listener.accept() => result.unwrap().0
    };
    drop(connect);
    assert_eq!(
        time::timeout_at(deadline(), socket.read(&mut [0]))
            .await
            .unwrap()
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn a_late_invalid_record_preserves_the_earlier_publication_and_wire_effects() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let config = config(&listener, Security::Plaintext);
    let (fire, ready) = oneshot::channel();
    let peer = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        negotiate(&mut socket).await;
        ready.await.unwrap();
        let both = [
            0x11, 0, 0, 1, 0xff, 0xff, 2, 0xff, 0xef, 0xf1, 0xc2, 0x11, 0xff, 0xef,
        ];
        socket.write_all(&both).await.unwrap();
        assert_eq!(record(&mut socket).await[0], 0x88);
        assert_eq!(socket.read(&mut [0]).await.unwrap(), 0);
    });
    let mut connection = Connection::connect(&config, options(HostProfile::Generic), deadline())
        .await
        .unwrap();
    fire.send(()).unwrap();
    let mut confirmed = Vec::new();
    loop {
        match connection.poll(deadline()).await {
            Ok(events) => confirmed.extend(events),
            Err(failure) => {
                assert!(matches!(
                    failure.error.failure,
                    Failure::Session(SessionError::Record(_))
                ));
                confirmed.extend(failure.events);
                break;
            }
        }
    }
    assert!(matches!(confirmed.as_slice(),[SessionEvent::Screen(view)] if view.keyboard_locked));
    assert_eq!(connection.mode(), Mode::Closed);
    peer.await.unwrap();
}

#[tokio::test]
async fn idle_timeout_and_ibm_i_key_deadline_do_not_send_a_late_second_stage() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let config = config(&listener, Security::Plaintext);
    let (expire, gate) = oneshot::channel();
    let peer = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        negotiate(&mut stream).await;
        frame(&mut stream, FIRST_WRITE).await;
        assert_eq!(record(&mut stream).await, [0x6c]);
        gate.await.unwrap();
        frame(&mut stream, &[0xf1, 0xc2]).await;
        assert_eq!(stream.read(&mut [0]).await.unwrap(), 0);
    });
    let mut connection = Connection::connect(&config, options(HostProfile::IbmI), deadline())
        .await
        .unwrap();
    open_screen(&mut connection).await;
    let before = connection.view();
    assert_eq!(
        connection
            .poll(Instant::now() + Duration::from_millis(10))
            .await
            .unwrap_err()
            .error,
        ClientError::local(Phase::Read, Failure::Timeout),
    );
    assert_eq!(connection.view(), before);
    assert_eq!(
        connection.send_aid(Aid::Enter, Instant::now()).await,
        Err(ClientError::local(Phase::Write, Failure::Timeout))
    );
    assert_eq!(connection.view(), before);
    let key = FunctionKey::new(2).unwrap();
    connection
        .send_function(key, Duration::from_millis(30), deadline())
        .await
        .unwrap();
    assert_eq!(
        connection.poll(deadline()).await.unwrap(),
        [SessionEvent::FunctionKeyExpired(key)]
    );
    expire.send(()).unwrap();
    let view = open_screen(&mut connection).await;
    assert_eq!(view.pending_key, None);
    connection.close(deadline()).await.unwrap();
    peer.await.unwrap();
}

fn memory_connection() -> (Connection, DuplexStream) {
    let mut session = Session::new(options(HostProfile::Generic)).unwrap();
    let now = Instant::now().into_std();
    session.receive(OPTIONS, now).unwrap();
    session.receive(&[0xf5, 0xc2, 0xc1, 255, 239], now).unwrap();
    let (socket, peer) = tokio::io::duplex(2);
    (Connection::from_socket(Box::new(socket), session), peer)
}

#[tokio::test]
async fn an_automatic_reply_can_time_out_during_initial_negotiation() {
    let session = Session::new(options(HostProfile::Generic)).unwrap();
    let (socket, mut peer) = tokio::io::duplex(3);
    let connection = Connection::from_socket(Box::new(socket), session);
    let (opening, fed) = tokio::join!(
        connection.await_ready(Instant::now() + Duration::from_millis(150)),
        peer.write_all(&OPTIONS[..6]),
    );
    fed.unwrap();
    let failure = opening.err().unwrap().error;
    assert_eq!(failure.phase, Phase::Write);
    assert_eq!(failure.failure, Failure::Timeout);
    assert_eq!(failure.delivery, Delivery::PossiblySent);
}

#[tokio::test]
async fn service_yields_before_read_but_finishes_an_inflight_host_reply() {
    use std::{future::ready, ops::ControlFlow};

    let mut session = Session::new(options(HostProfile::Generic)).unwrap();
    session.receive(OPTIONS, Instant::now().into_std()).unwrap();
    let (socket, mut peer) = tokio::io::duplex(64);
    let mut client = Connection::from_socket(Box::new(socket), session);
    frame(&mut peer, QUERY).await;
    let reply_timeout = Duration::from_secs(1);
    assert_eq!(
        client
            .service_or(ready(5), Duration::MAX)
            .await
            .unwrap_err()
            .error,
        ClientError::invalid()
    );
    assert_eq!(
        client.service_or(ready(5), reply_timeout).await.unwrap(),
        ControlFlow::Break(5)
    );

    let (wake, mut pending) = oneshot::channel();
    let observe = async {
        let first = peer.read_u8().await.unwrap();
        assert_eq!(first, 0x88);
        wake.send(9).unwrap();
        assert!(record(&mut peer).await.len() > 64);
    };
    let (received, ()) = time::timeout(reply_timeout, async {
        tokio::join!(client.service_or(&mut pending, reply_timeout), observe)
    })
    .await
    .unwrap();
    assert!(matches!(received.unwrap(), ControlFlow::Continue(_)));
    assert_eq!(
        client.service_or(pending, reply_timeout).await.unwrap(),
        ControlFlow::Break(Ok(9))
    );
    assert_eq!(client.mode(), Mode::Basic3270);
}

#[tokio::test]
async fn dropping_an_inflight_partial_write_retires_the_session_without_retry() {
    let (mut connection, mut peer) = memory_connection();
    let mut send = Box::pin(connection.send_aid(Aid::Enter, deadline()));
    let mut prefix = [0; 2];
    tokio::select! {
        completed=&mut send=>panic!("unexpected write completion: {completed:?}"),
        read=peer.read_exact(&mut prefix)=>{read.unwrap();}
    }
    assert_eq!(prefix, [0x7d, 0x40]);
    drop(send);
    assert_eq!(connection.mode(), Mode::Closed);
    assert_eq!(connection.session.mode(), Mode::Closed);
    assert_eq!(
        connection.end_reason(),
        Some(ClientError::writing(Failure::Cancelled))
    );
    assert_eq!(
        connection.send_aid(Aid::Enter, deadline()).await,
        Err(ClientError::writing(Failure::Cancelled))
    );
    let mut tail = Vec::new();
    peer.read_to_end(&mut tail).await.unwrap();
    assert!(tail.len() < 4);
}

#[tokio::test]
async fn an_attempted_timeout_is_distinct_from_a_preexpired_send() {
    let (mut connection, mut peer) = memory_connection();
    let before = connection.view();
    assert_eq!(
        connection.send_aid(Aid::Enter, Instant::now()).await,
        Err(ClientError::local(Phase::Write, Failure::Timeout))
    );
    assert_eq!(connection.view(), before);
    assert_eq!(
        connection
            .send_aid(Aid::Enter, Instant::now() + Duration::from_millis(20))
            .await,
        Err(ClientError::writing(Failure::Timeout))
    );
    let mut bytes = Vec::new();
    peer.read_to_end(&mut bytes).await.unwrap();
    assert_eq!(bytes, [0x7d, 0x40]);
    assert!(connection.view().is_none());
}

#[tokio::test]
async fn eof_mid_record_and_tcp_connection_refusal_have_fixed_errors() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let config = config(&listener, Security::Plaintext);
    let peer = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        negotiate(&mut socket).await;
        socket.write_all(&[0xf5, 0xc2, 0x11]).await.unwrap();
        socket.shutdown().await.unwrap();
    });
    let mut connection = Connection::connect(&config, options(HostProfile::Generic), deadline())
        .await
        .unwrap();
    let error = connection.poll(deadline()).await.unwrap_err().error;
    assert_eq!(
        error.failure,
        Failure::Session(SessionError::Telnet(
            crate::telnet::TelnetError::TruncatedRecord
        )),
    );
    assert_eq!(connection.mode(), Mode::Closed);
    peer.await.unwrap();
    let failed = Connection::connect(&config, options(HostProfile::Generic), deadline()).await;
    assert_eq!(
        failed.err().map(|failure| failure.error),
        Some(ClientError::local(Phase::Connect, Failure::Connect))
    );
}

#[tokio::test]
async fn localhost_resolves_and_identity_is_checked_for_a_dns_connection() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = NonZeroU16::new(listener.local_addr().unwrap().port()).unwrap();
    let config = ConnectionConfig::prepare(
        "localhost",
        port,
        Security::Tls(TlsTrust::from_der(&[CA]).unwrap()),
    )
    .unwrap();
    let peer = tokio::spawn(async move {
        let (socket, _) = listener.accept().await.unwrap();
        let mut stream = tls_server().accept(socket).await.unwrap();
        negotiate(&mut stream).await;
        frame(&mut stream, FIRST_WRITE).await;
        assert_eq!(stream.read(&mut [0]).await.unwrap(), 0);
    });
    let mut connection = Connection::connect(&config, options(HostProfile::Generic), deadline())
        .await
        .unwrap();
    open_screen(&mut connection).await;
    connection.close(deadline()).await.unwrap();
    peer.await.unwrap();
}

#[tokio::test]
async fn startup_returns_the_confirmed_prefix_when_a_later_record_is_invalid() {
    let session = Session::new(options(HostProfile::Generic)).unwrap();
    let (socket, mut peer) = tokio::io::duplex(512);
    peer.write_all(OPTIONS).await.unwrap();
    frame(&mut peer, QUERY).await;
    frame(&mut peer, &[0xf5, 0xc2, 0x11]).await;
    let failure = Connection::from_socket(Box::new(socket), session)
        .await_ready(deadline())
        .await
        .err()
        .unwrap();
    assert_eq!(failure.error.phase, Phase::Negotiate);
    assert!(matches!(
        failure.error.failure,
        Failure::Session(SessionError::Record(_))
    ));
    assert!(
        matches!(failure.events.as_slice(),[SessionEvent::Screen(view)] if view.keyboard_locked)
    );
    let mut replies = [0; 12];
    peer.read_exact(&mut replies).await.unwrap();
    assert_eq!(replies, NEGOTIATION_REPLY);
    assert_eq!(record(&mut peer).await[0], 0x88);
    assert_eq!(peer.read(&mut [0]).await.unwrap(), 0);
}

#[tokio::test]
async fn queued_host_reply_cannot_push_a_function_key_past_its_deadline() {
    let mut session = Session::new(options(HostProfile::IbmI)).unwrap();
    let now = Instant::now();
    session.receive(OPTIONS, now.into_std()).unwrap();
    session
        .receive(&[0xf5, 0xc2, 0xc1, 255, 239], now.into_std())
        .unwrap();
    let key = FunctionKey::new(1).unwrap();
    let key_deadline = now + Duration::from_millis(75);
    session
        .send_function(key, now.into_std(), key_deadline - now)
        .unwrap();

    let (socket, mut peer) = tokio::io::duplex(64);
    let mut connection = Connection::from_socket(Box::new(socket), session);
    frame(&mut peer, QUERY).await;
    frame(&mut peer, &[0xf1, 0xc2]).await;
    let drive_peer = async {
        assert_eq!(peer.read_u8().await.unwrap(), 0x88);
        time::sleep_until(key_deadline).await;
        assert_eq!(record(&mut peer).await.len(), 129);
        assert_eq!(peer.read(&mut [0]).await.unwrap(), 0);
    };
    let (failure, ()) = tokio::join!(connection.poll(deadline()), drive_peer);
    let failure = failure.unwrap_err();
    assert_eq!(
        failure.error,
        ClientError::local(Phase::Write, Failure::Timeout)
    );
    assert!(
        matches!(failure.events.as_slice(),[SessionEvent::Screen(_),SessionEvent::FunctionKeyExpired(key)] if key.number()==1)
    );
    assert_eq!(connection.mode(), Mode::Closed);
}

#[tokio::test]
async fn a_pending_write_is_not_polled_after_clock_expiry_even_when_ready() {
    use std::{future::poll_fn, task::Poll};
    use zeroize::Zeroizing;

    let mut session = Session::new(options(HostProfile::Generic)).unwrap();
    session.receive(OPTIONS, Instant::now().into_std()).unwrap();
    let (mut socket, mut peer) = tokio::io::duplex(1);
    socket.write_all(&[0xc1]).await.unwrap();
    let mut connection = Connection::from_socket(Box::new(socket), session);
    let deadline = Instant::now() + Duration::from_millis(30);
    let payload = WireBytes::from_owned(Zeroizing::new(vec![0xf1]));
    let mut sending = Box::pin(connection.flush(payload, deadline));
    poll_fn(|context| {
        assert!(sending.as_mut().poll(context).is_pending());
        Poll::Ready(())
    })
    .await;
    time::sleep_until(deadline + Duration::from_millis(5)).await;
    assert_eq!(peer.read_u8().await.unwrap(), 0xc1);
    assert_eq!(sending.await, Err(ClientError::writing(Failure::Timeout)));
    assert_eq!(peer.read(&mut [0]).await.unwrap(), 0);
    assert_eq!(connection.mode(), Mode::Closed);
}
