use super::*;
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

const CA: &[u8] = include_bytes!("../../../../hostserver/tests/data/client_tls/ca.der");
const CERTIFICATE: &[u8] =
    include_bytes!("../../../../hostserver/tests/data/client_tls/server.der");
const KEY: &[u8] = include_bytes!("../../../../hostserver/tests/data/client_tls/server-key.der");

fn after_limit() -> Instant {
    Instant::now() + Duration::from_secs(3)
}

async fn listen() -> (TcpListener, NonZeroU16) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = NonZeroU16::new(listener.local_addr().unwrap().port()).unwrap();
    (listener, port)
}

fn for_loopback(port: NonZeroU16, security: TransportSecurity) -> TransportConfig {
    TransportConfig::prepare("127.0.0.1", port, security, ConnectTimeouts::default()).unwrap()
}

fn tls_acceptor() -> TlsAcceptor {
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(
        vec![CertificateDer::from(CERTIFICATE.to_vec())],
        rustls::pki_types::PrivateKeyDer::try_from(KEY.to_vec()).unwrap(),
    )
    .unwrap();
    TlsAcceptor::from(Arc::new(config))
}

#[tokio::test]
async fn traced_open_reports_establishment_for_each_capture_independently() {
    let (_listener, port) = listen().await;
    let config = for_loopback(port, TransportSecurity::Plaintext);
    let (first, first_reader) = TraceCapture::new(3).unwrap();
    let (second, second_reader) = TraceCapture::new(3).unwrap();
    let first = config.open_traced(after_limit(), first).await.unwrap();
    assert_eq!(first_reader.snapshot().events[0].kind, TraceKind::Opened);

    let error = match config.open_traced(Instant::now(), second).await {
        Ok(_) => panic!("an expired deadline admitted a connection"),
        Err(error) => error,
    };
    assert_eq!(error.phase, TransportPhase::Connect);
    assert_eq!(error.failure, TransportFailure::Timeout);
    drop(first);

    let first = first_reader.snapshot();
    let second = second_reader.snapshot();
    assert_eq!(first.events.len(), 2);
    assert_eq!(first.events[1].kind, TraceKind::Ended(TraceEnd::Dropped));
    assert_eq!(second.events.len(), 1);
    assert_eq!(
        second.events[0].kind,
        TraceKind::Ended(TraceEnd::Failed(error))
    );
}

/// The direct plain transport closes on receive EOF and does not reopen itself.
#[tokio::test]
async fn local_tcp_transfer_and_eof_close_the_single_stream() {
    let (listener, port) = listen().await;
    let config = for_loopback(port, TransportSecurity::Plaintext);
    let deadline = after_limit();
    let (capture, reader) = TraceCapture::new(8).unwrap();
    let mut stream = config.open_traced(deadline, capture).await.unwrap();
    let (mut peer, _) = listener.accept().await.unwrap();
    let mut bytes = [0u8; 2];
    assert_eq!(
        stream.read(&mut []).await.unwrap_err().failure,
        TransportFailure::InvalidConfiguration
    );
    assert!(
        time::timeout(Duration::from_millis(20), stream.read(&mut bytes))
            .await
            .is_err()
    );
    drop(stream.write(b"unpolled", deadline));
    assert_eq!(reader.snapshot().events.len(), 1);
    peer.write_all(b"ab").await.unwrap();
    let mut offset = 0;
    while offset < bytes.len() {
        offset += time::timeout_at(deadline, stream.read(&mut bytes[offset..]))
            .await
            .unwrap()
            .unwrap();
    }
    assert_eq!(&bytes, b"ab");
    stream.write(b"cd", deadline).await.unwrap();
    peer.read_exact(&mut bytes).await.unwrap();
    assert_eq!(&bytes, b"cd");
    peer.shutdown().await.unwrap();
    let eof = stream.read(&mut bytes).await.unwrap_err();
    assert_eq!(eof.failure, TransportFailure::Eof);
    assert_eq!(
        stream.read(&mut bytes).await.unwrap_err().failure,
        TransportFailure::Closed
    );
    assert_eq!(
        stream.write(b"ef", deadline).await.unwrap_err().delivery,
        TransportDelivery::NotSent
    );
    stream.close(deadline).await.unwrap();
    let events = reader.snapshot().events;
    let (read_events, end) = events[1..].split_at(events.len() - 3);
    assert_eq!(
        read_events
            .iter()
            .map(|event| match event.kind {
                TraceKind::Read { bytes } => bytes,
                _ => panic!("expected successful reads before the write"),
            })
            .sum::<usize>(),
        2
    );
    assert_eq!(
        end[0].kind,
        TraceKind::Write {
            bytes: 2,
            outcome: TraceWriteOutcome::Flushed
        }
    );
    assert_eq!(end[1].kind, TraceKind::Ended(TraceEnd::Failed(eof)));
}

/// Only trust plus the original IP or explicit DNS identity can admit the TLS stream.
#[tokio::test]
async fn tls_requires_trusted_chain_and_original_identity() {
    for (ca, name, allowed) in [
        (CA, None, true),
        (CA, Some("localhost"), true),
        (CA, Some("wrong.example.test"), false),
        (CERTIFICATE, None, false),
    ] {
        let (listener, port) = listen().await;
        let mut config = for_loopback(
            port,
            TransportSecurity::Tls(TlsTrust::from_der(&[ca]).unwrap()),
        );
        if let Some(name) = name {
            config.tls.as_mut().unwrap().name = ServerName::try_from(name.to_owned()).unwrap();
        }
        let (capture, reader) = TraceCapture::new(4).unwrap();
        let mut stream =
            tokio::spawn(async move { config.open_traced(after_limit(), capture).await });
        let (socket, _) = time::timeout_at(after_limit(), listener.accept())
            .await
            .unwrap()
            .unwrap();
        let peer = time::timeout_at(after_limit(), tls_acceptor().accept(socket))
            .await
            .unwrap();
        let result = (&mut stream).await.unwrap();
        if allowed {
            let mut client = result.unwrap();
            let mut peer = peer.unwrap();
            const MESSAGE: &[u8] = b"synthetic TLS application payload";
            client.write(MESSAGE, after_limit()).await.unwrap();
            let mut output = [0u8; MESSAGE.len()];
            peer.read_exact(&mut output).await.unwrap();
            assert_eq!(&output, MESSAGE);
            client.close(after_limit()).await.unwrap();
            assert_eq!(peer.read(&mut output).await.unwrap(), 0);
            let events = reader.snapshot().events;
            assert_eq!(events.len(), 3);
            assert_eq!(events[0].kind, TraceKind::Opened);
            assert_eq!(
                events[1].kind,
                TraceKind::Write {
                    bytes: MESSAGE.len(),
                    outcome: TraceWriteOutcome::Flushed
                }
            );
            assert_eq!(events[2].kind, TraceKind::Ended(TraceEnd::Closed));
            assert!(!format!("{events:?}").contains(std::str::from_utf8(MESSAGE).unwrap()));
        } else {
            let expected = TransportError::local(TransportPhase::Tls, TransportFailure::Tls);
            assert!(matches!(result, Err(error) if error == expected));
            assert!(peer.is_err());
            let events = reader.snapshot().events;
            assert_eq!(events.len(), 1);
            assert_eq!(events[0].kind, TraceKind::Ended(TraceEnd::Failed(expected)));
            assert!(
                time::timeout(Duration::from_millis(20), listener.accept())
                    .await
                    .is_err()
            );
        }
    }
}

/// The connect future owns the socket through an unfinished TLS handshake.
#[tokio::test]
async fn dropping_tls_handshake_releases_its_owned_loopback_socket() {
    let (listener, port) = listen().await;
    let config = for_loopback(
        port,
        TransportSecurity::Tls(TlsTrust::from_der(&[CA]).unwrap()),
    );
    let deadline = after_limit();
    let mut connecting = Box::pin(config.open(deadline));
    let (mut peer, _) = tokio::select! {
        result = time::timeout_at(deadline, listener.accept()) => result.unwrap().unwrap(),
        result = &mut connecting => panic!("connect finished without a TLS peer: {}", result.is_ok()),
    };
    let mut first = [0u8; 1];
    tokio::select! {
        result = time::timeout_at(deadline, peer.read_exact(&mut first)) => { result.unwrap().unwrap(); }
        result = &mut connecting => panic!("connect finished before the peer spoke: {}", result.is_ok()),
    }
    assert_eq!(first, [22]); // The ClientHello is a TLS handshake record.
    drop(connecting);
    let mut rest = Vec::new();
    time::timeout_at(deadline, peer.take(4096).read_to_end(&mut rest))
        .await
        .unwrap()
        .unwrap();
    assert!(!rest.is_empty() && rest.len() < 4096);
}

/// Rejection on the first connected target does not advance to the next address.
#[tokio::test]
async fn handshake_timeout_stops_before_attempting_a_second_tcp_candidate() {
    let (listener, port) = listen().await;
    let mut config = for_loopback(
        port,
        TransportSecurity::Tls(TlsTrust::from_der(&[CA]).unwrap()),
    );
    config.timeouts.tls = Duration::from_millis(90);
    let client = tokio::spawn(async move {
        config
            .open_addresses(
                &[IpAddr::V4(std::net::Ipv4Addr::LOCALHOST); 2],
                after_limit(),
            )
            .await
    });
    let (mut peer, _) = time::timeout_at(after_limit(), listener.accept())
        .await
        .unwrap()
        .unwrap();
    let outcome = time::timeout_at(after_limit(), client)
        .await
        .unwrap()
        .unwrap();
    let expected = TransportError::local(TransportPhase::Tls, TransportFailure::Timeout);
    assert!(matches!(outcome, Err(error) if error == expected));
    let received = peer.read(&mut [0; 1]).await.unwrap();
    assert_eq!(received, 1);
    assert!(
        time::timeout(Duration::from_millis(25), listener.accept())
            .await
            .is_err()
    );
}

/// An already-expired deadline cannot create a connection or expose late completion.
#[tokio::test]
async fn expired_deadline_admits_no_socket_and_drops_a_late_ready_value() {
    let (listener, port) = listen().await;
    let config = for_loopback(port, TransportSecurity::Plaintext);
    let outcome = config.open(Instant::now()).await;
    let error = TransportError::local(TransportPhase::Connect, TransportFailure::Timeout);
    assert!(matches!(outcome, Err(actual) if actual == error));
    assert!(
        time::timeout(Duration::from_millis(25), listener.accept())
            .await
            .is_err()
    );
    let deadline = Instant::now() + Duration::from_millis(25);
    let result = run_until(deadline, error, async {
        std::thread::sleep(Duration::from_millis(30));
        Ok(8)
    })
    .await;
    assert_eq!(result.unwrap_err(), error);
}

/// A partial write is never reused after timing out or dropping its owning future.
#[tokio::test]
async fn partial_write_timeout_and_future_drop_dispose_the_stream() {
    for timeout in [true, false] {
        let (socket, mut peer) = tokio::io::duplex(2);
        let (capture, reader) = TraceCapture::new(3).unwrap();
        let mut transport = Transport {
            stream: Some(Box::new(socket)),
            trace: Some(capture.start()),
        };
        let mut prefix = [0u8; 2];
        let (outcome, end) = if timeout {
            let deadline = Instant::now() + Duration::from_millis(30);
            let error = transport.write(b"partial", deadline).await.unwrap_err();
            assert_eq!(error, TransportError::writing(TransportFailure::Timeout));
            peer.read_exact(&mut prefix).await.unwrap();
            (TraceWriteOutcome::Failed(error), TraceEnd::Failed(error))
        } else {
            let mut write = Box::pin(transport.write(b"partial", after_limit()));
            tokio::select! {
                biased;
                result = time::timeout_at(after_limit(), peer.read_exact(&mut prefix)) => { result.unwrap().unwrap(); }
                _ = &mut write => panic!("write accepted more than the peer can receive"),
            }
            drop(write);
            (TraceWriteOutcome::CancelledPossiblySent, TraceEnd::Dropped)
        };
        assert_eq!(&prefix, b"pa");
        assert_eq!(peer.read(&mut prefix).await.unwrap(), 0);
        assert_eq!(
            transport.read(&mut prefix).await.unwrap_err().failure,
            TransportFailure::Closed
        );
        drop(transport);
        let events = reader.snapshot().events;
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].kind, TraceKind::Write { bytes: 7, outcome });
        assert_eq!(events[1].kind, TraceKind::Ended(end));
    }
}

#[tokio::test]
async fn expired_write_is_recorded_as_unsent_before_terminal_failure() {
    let (socket, mut peer) = tokio::io::duplex(1);
    let (capture, reader) = TraceCapture::new(2).unwrap();
    let mut transport = Transport {
        stream: Some(Box::new(socket)),
        trace: Some(capture.start()),
    };
    let error = transport
        .write(b"expired", Instant::now())
        .await
        .unwrap_err();
    assert_eq!(error.delivery, TransportDelivery::NotSent);
    assert_eq!(peer.read(&mut [0]).await.unwrap(), 0);
    transport.close(after_limit()).await.unwrap();
    let events = reader.snapshot().events;
    assert_eq!(
        events[0].kind,
        TraceKind::Write {
            bytes: 7,
            outcome: TraceWriteOutcome::Failed(error)
        }
    );
    assert_eq!(events[1].kind, TraceKind::Ended(TraceEnd::Failed(error)));
    assert_eq!(reader.snapshot().evicted, 0);
}

#[test]
fn endpoint_and_root_validation_are_bounded_and_redacted() {
    let port = NonZeroU16::new(23).unwrap();
    for name in [
        "",
        "https://example.test",
        "example.test:23",
        " name",
        "bad..test",
        "[::1]",
    ] {
        let result = TransportConfig::prepare(
            name,
            port,
            TransportSecurity::Plaintext,
            ConnectTimeouts::default(),
        );
        assert!(matches!(result, Err(e) if e.failure == TransportFailure::InvalidConfiguration));
    }
    assert!(TlsTrust::from_der(&[]).is_err());
    assert!(TlsTrust::from_der(&[CA, &[1, 2, 3]]).is_err());
    assert!(
        ConnectTimeouts::new(
            Duration::ZERO,
            Duration::from_secs(1),
            Duration::from_secs(1)
        )
        .is_err()
    );
    let debug = format!(
        "{:?}",
        for_loopback(
            port,
            TransportSecurity::Tls(TlsTrust::from_der(&[CA]).unwrap())
        )
    );
    assert!(!debug.contains("127.0.0.1"));
}
