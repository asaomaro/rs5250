#![cfg(feature = "client")]
//! Loopback peers exercise the public anonymous consumer; fixtures contain only synthetic certificates and bytes.
use std::{num::NonZeroU16, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::TcpListener,
};
use ts5250_hostserver::{
    client::{
        Client, ClientConfig, ClientErrorKind as K, Delivery, Host, Phase, PortSelection, Timeouts,
        TlsTrust,
    },
    limits::WireLimits,
};

/// An independent numeric attributes reply has version1/server-level10 and no password-level default.
fn reply() -> Vec<u8> {
    vec![
        0, 0, 0, 42, 0, 0, 224, 9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 240, 3, 0, 0, 0, 0, 0, 0, 0, 10,
        17, 1, 0, 0, 0, 1, 0, 0, 0, 8, 17, 2, 0, 10,
    ]
}
/// Read one synthetic peer request with a small local cap, never printing its payload on failure.
async fn request(stream: &mut (impl AsyncRead + Unpin)) -> Vec<u8> {
    let mut header = [0u8; 20];
    stream.read_exact(&mut header).await.unwrap();
    let len = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
    assert!((20..=1024).contains(&len));
    let mut bytes = header.to_vec();
    bytes.resize(len, 0);
    stream.read_exact(&mut bytes[20..]).await.unwrap();
    bytes
}
/// Independently check raw attribute0 then EndJob0, including its empty template and no reply exchange.
async fn conversation(stream: &mut (impl AsyncRead + AsyncWrite + Unpin)) {
    let attr = request(stream).await;
    assert!(attr[6..8] == [224, 9] && attr[12..16] == [0, 0, 0, 0]);
    assert!(attr[16..20] == [0, 0, 112, 3]);
    for byte in reply() {
        stream.write_all(&[byte]).await.unwrap();
        tokio::task::yield_now().await;
    }
    let close = request(stream).await;
    assert!(close.len() == 20 && close[12..20] == [0, 0, 0, 0, 0, 0, 112, 6]);
    // The peer deliberately sends no EndJob acknowledgement.
    let mut byte = [0; 1];
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(2), stream.read(&mut byte))
            .await
            .unwrap()
            .unwrap(),
        0
    );
}
/// An explicit IP port makes the public test independent of system DNS and the real mapper.
fn config(port: u16) -> ClientConfig {
    ClientConfig::plaintext(Host::new("127.0.0.1").unwrap())
        .with_signon_port(PortSelection::Explicit(NonZeroU16::new(port).unwrap()))
}
/// Bound test stages with enough time for a loaded CI machine; timeout-specific cases use separate shorter values.
fn timeouts(stage: Duration) -> Timeouts {
    Timeouts::new(
        Duration::from_secs(5),
        stage,
        stage,
        stage,
        stage,
        stage,
        stage,
    )
    .unwrap()
}

#[tokio::test]
async fn explicit_fragmented_attributes_and_no_ack_close_use_real_consumer() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let peer = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        conversation(&mut stream).await;
    });
    let client = Client::prepare(config(port)).unwrap();
    let attrs = client.attributes().await.unwrap();
    assert_eq!(attrs.version(), Some(1));
    assert_eq!(attrs.server_level(), Some(10));
    assert_eq!(attrs.password_level(), None);
    assert_eq!(attrs.header().correlation(), 0);
    peer.await.unwrap();
}

#[tokio::test]
async fn discovery_sends_unterminated_name_then_closes_mapper_before_service_request() {
    let service = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mapper = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = service.local_addr().unwrap().port();
    let mapper_port = mapper.local_addr().unwrap().port();
    let mapped = tokio::spawn(async move {
        let (mut stream, _) = mapper.accept().await.unwrap();
        let mut name = [0; 9];
        stream.read_exact(&mut name).await.unwrap();
        assert!(name == *b"as-signon");
        let mut reply = [0u8; 5];
        reply[0] = 43;
        reply[1..].copy_from_slice(&i32::from(port).to_be_bytes());
        stream.write_all(&reply).await.unwrap();
        let mut byte = [0; 1];
        assert_eq!(stream.read(&mut byte).await.unwrap(), 0);
    });
    let served = tokio::spawn(async move {
        let (mut stream, _) = service.accept().await.unwrap();
        conversation(&mut stream).await;
    });
    let cfg = ClientConfig::plaintext(Host::new("127.0.0.1").unwrap())
        .with_mapper_port(NonZeroU16::new(mapper_port).unwrap());
    Client::prepare(cfg).unwrap().attributes().await.unwrap();
    mapped.await.unwrap();
    served.await.unwrap();
}

#[tokio::test]
async fn malformed_header_and_host_refusal_close_without_normal_endjob() {
    for case in 0..5 {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let peer = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            request(&mut stream).await;
            let mut bytes = reply();
            match case {
                0 => bytes[15] = 1,
                1 => bytes[7] = 8,
                2 => bytes[23] = 5,
                3 => bytes[3] = 100,
                _ => {
                    bytes.truncate(10);
                }
            }
            if case == 3 {
                bytes.truncate(20);
            }
            stream.write_all(&bytes).await.unwrap();
            if case == 4 {
                stream.shutdown().await.unwrap();
            }
            let mut byte = [0; 1];
            let closed = tokio::time::timeout(Duration::from_secs(2), stream.read(&mut byte))
                .await
                .unwrap();
            assert!(matches!(closed, Ok(0)) || closed.is_err());
        });
        let mut cfg = config(port);
        if case == 3 {
            cfg = cfg
                .with_wire_limits(WireLimits::new(64, 4096, 64).unwrap())
                .unwrap();
        }
        let error = Client::prepare(cfg)
            .unwrap()
            .attributes()
            .await
            .unwrap_err();
        let kind = match case {
            0 => K::CorrelationMismatch,
            1 => K::InvalidFrame,
            2 => K::HostRejected,
            3 => K::Limit,
            _ => K::UnexpectedEof,
        };
        assert_eq!(error.kind(), kind);
        assert_eq!(error.phase(), Phase::Attributes);
        assert_eq!(
            error.delivery(),
            if case == 2 {
                Delivery::ReplyReceived
            } else {
                Delivery::PossiblySent
            }
        );
        assert_eq!(
            error.host_return_code(),
            if case == 2 { Some(5) } else { None }
        );
        assert!(!format!("{error:?}").contains("127.0.0.1"));
        peer.await.unwrap();
    }
}

#[tokio::test]
async fn timeout_and_cancel_release_real_peer_without_retry() {
    for mode in 0..3 {
        let cancel = mode == 1;
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let (observed_tx, observed_rx) = tokio::sync::oneshot::channel();
        let peer = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            request(&mut stream).await;
            observed_tx.send(()).unwrap();
            let mut byte = [0; 1];
            assert_eq!(
                tokio::time::timeout(Duration::from_millis(500), stream.read(&mut byte))
                    .await
                    .unwrap()
                    .unwrap(),
                0
            );
            assert!(
                tokio::time::timeout(Duration::from_millis(80), listener.accept())
                    .await
                    .is_err()
            );
        });
        let durations = if mode == 2 {
            let stage = Duration::from_secs(2);
            Timeouts::new(
                Duration::from_millis(100),
                stage,
                stage,
                stage,
                stage,
                stage,
                stage,
            )
            .unwrap()
        } else {
            timeouts(if cancel {
                Duration::from_secs(2)
            } else {
                Duration::from_millis(100)
            })
        };
        let cfg = config(port).with_timeouts(durations);
        let client = Client::prepare(cfg).unwrap();
        let mut future = Box::pin(client.attributes());
        if cancel {
            tokio::select! { _=observed_rx=>{}, result=&mut future=>panic!("unexpected completion: {}",result.is_ok()) }
            drop(future);
        } else {
            let error = future.await.unwrap_err();
            assert_eq!(error.kind(), K::Timeout);
            assert_eq!(error.delivery(), Delivery::PossiblySent);
        }
        peer.await.unwrap();
    }
}

/// Build a test-only rustls acceptor from the synthetic DER, using the same explicit provider family.
fn acceptor(wrong: bool) -> tokio_rustls::TlsAcceptor {
    let cert = if wrong {
        include_bytes!("data/client_tls/wrong-name.der").as_slice()
    } else {
        include_bytes!("data/client_tls/server.der").as_slice()
    };
    let key = if wrong {
        include_bytes!("data/client_tls/wrong-name-key.der").as_slice()
    } else {
        include_bytes!("data/client_tls/server-key.der").as_slice()
    };
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(
        vec![rustls::pki_types::CertificateDer::from(cert.to_vec())],
        rustls::pki_types::PrivateKeyDer::try_from(key.to_vec()).unwrap(),
    )
    .unwrap();
    tokio_rustls::TlsAcceptor::from(Arc::new(config))
}
#[tokio::test]
async fn explicit_ca_tls_accepts_ip_and_rejects_wrong_name_or_ca_without_plaintext_retry() {
    for case in 0..3 {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let acceptor = acceptor(case == 1);
        let peer = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let result = acceptor.accept(stream).await;
            if case == 0 {
                conversation(&mut result.unwrap()).await;
            } else {
                assert!(result.is_err());
            }
            assert!(
                tokio::time::timeout(Duration::from_millis(80), listener.accept())
                    .await
                    .is_err()
            );
        });
        let ca = if case == 2 {
            include_bytes!("data/client_tls/other-ca.der").as_slice()
        } else {
            include_bytes!("data/client_tls/ca.der").as_slice()
        };
        let trust = TlsTrust::from_der(&[ca.to_vec()]).unwrap();
        let cfg = ClientConfig::tls(Host::new("127.0.0.1").unwrap(), trust)
            .unwrap()
            .with_signon_port(PortSelection::Explicit(NonZeroU16::new(port).unwrap()));
        let result = Client::prepare(cfg).unwrap().attributes().await;
        if case == 0 {
            assert_eq!(result.unwrap().server_level(), Some(10));
        } else {
            let error = result.unwrap_err();
            assert_eq!(error.kind(), K::Tls);
            assert_eq!(error.delivery(), Delivery::NotSent);
        }
        peer.await.unwrap();
    }
}

#[tokio::test]
async fn tls_handshake_timeout_closes_socket_without_sending_plaintext_attributes() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let peer = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        // Drain the TLS ClientHello but supply no ServerHello; a plaintext fallback would create another socket.
        let mut bytes = [0; 4096];
        let first = stream.read(&mut bytes).await.unwrap();
        assert!(first > 0 && bytes[0] == 22);
        loop {
            match tokio::time::timeout(Duration::from_secs(2), stream.read(&mut bytes))
                .await
                .unwrap()
            {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
        }
        assert!(
            tokio::time::timeout(Duration::from_millis(80), listener.accept())
                .await
                .is_err()
        );
    });
    let trust = TlsTrust::from_der(&[include_bytes!("data/client_tls/ca.der").to_vec()]).unwrap();
    let cfg = ClientConfig::tls(Host::new("127.0.0.1").unwrap(), trust)
        .unwrap()
        .with_signon_port(PortSelection::Explicit(NonZeroU16::new(port).unwrap()))
        .with_timeouts(timeouts(Duration::from_millis(100)));
    let error = Client::prepare(cfg)
        .unwrap()
        .attributes()
        .await
        .unwrap_err();
    assert_eq!(error.kind(), K::Timeout);
    assert_eq!(error.phase(), Phase::Tls);
    assert_eq!(error.delivery(), Delivery::NotSent);
    peer.await.unwrap();
}

#[test]
fn public_configuration_is_bounded_and_redacted_without_starting_a_runtime() {
    for host in [
        "",
        "http://localhost",
        "localhost:449",
        "a b",
        "bad_thing",
        "-bad",
        "a..b",
        "[::1]",
    ] {
        assert!(Host::new(host).is_err());
    }
    for host in ["localhost", "localhost.", "127.0.0.1", "::1"] {
        assert_eq!(
            format!("{:?}", Host::new(host).unwrap()),
            "Host { redacted }"
        );
    }
    assert!(Host::new(&"a".repeat(254)).is_err());
    let second = Duration::from_secs(1);
    assert!(
        Timeouts::new(
            Duration::ZERO,
            second,
            second,
            second,
            second,
            second,
            second
        )
        .is_err()
    );
    assert!(
        Timeouts::new(
            second,
            second,
            second,
            second,
            second,
            second,
            Duration::from_secs(86401)
        )
        .is_err()
    );
    assert!(TlsTrust::from_der(&[]).is_err());
    assert!(TlsTrust::from_der(&[vec![0; 65537]]).is_err());
    let valid_root = include_bytes!("data/client_tls/ca.der").to_vec();
    assert!(TlsTrust::from_der(&vec![valid_root.clone(); 256]).is_ok());
    assert!(TlsTrust::from_der(&vec![valid_root; 257]).is_err());
    assert!(TlsTrust::from_der(&[vec![0; 4]]).is_err());
    assert!(
        config(1)
            .with_wire_limits(WireLimits::new(32 * 1024 * 1024 + 1, 1, 1).unwrap())
            .is_err()
    );
    assert!(
        config(1)
            .with_wire_limits(WireLimits::new(20, 4097, 1).unwrap())
            .is_err()
    );
    assert!(
        config(1)
            .with_wire_limits(WireLimits::new(20, 1, 65).unwrap())
            .is_err()
    );
    assert_eq!(
        format!("{:?}", Client::prepare(config(1)).unwrap()),
        "Client { redacted }"
    );
    let canary = ClientConfig::plaintext(Host::new("secret-canary.invalid").unwrap());
    assert_eq!(format!("{canary:?}"), "ClientConfig { redacted }");
}
