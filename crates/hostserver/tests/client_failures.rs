#![cfg(feature = "client")]
//! Additional failure boundaries use owned synthetic loopback peers; existing T3/T4 cases are not repeated here.
use std::{num::NonZeroU16, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
use ts5250_hostserver::{
    auth::{Credentials, Password, UserId},
    client::{
        Client, ClientConfig, ClientErrorKind as K, Delivery, Host, Phase, PortSelection, Timeouts,
    },
};

/// An independent bounded peer consumes the complete request before choosing where to interrupt its reply.
async fn request(stream: &mut TcpStream, request_id: u16, correlation: u32) {
    tokio::time::timeout(Duration::from_secs(3), async {
        let mut header = [0; 20];
        stream.read_exact(&mut header).await.unwrap();
        assert_eq!(
            u16::from_be_bytes(header[18..20].try_into().unwrap()),
            request_id
        );
        assert_eq!(
            u32::from_be_bytes(header[12..16].try_into().unwrap()),
            correlation
        );
        let len = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
        assert!((20..=1024).contains(&len));
        let mut body = vec![0; len - 20];
        stream.read_exact(&mut body).await.unwrap();
    })
    .await
    .unwrap();
}
/// Close is observed at the peer and followed by a finite absence-of-retry check.
async fn closed_without_retry(stream: &mut TcpStream, listener: &TcpListener) {
    let mut byte = [0; 1];
    let closed = tokio::time::timeout(Duration::from_secs(3), stream.read(&mut byte))
        .await
        .unwrap();
    assert!(matches!(closed, Ok(0)) || closed.is_err());
    assert!(
        tokio::time::timeout(Duration::from_millis(100), listener.accept())
            .await
            .is_err()
    );
}
/// A synthetic attributes reply admits password-level0 without exposing credential data to test output.
fn attributes() -> Vec<u8> {
    vec![
        0, 0, 0, 63, 0, 0, 224, 9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 240, 3, 0, 0, 0, 0, 0, 0, 0, 10,
        17, 1, 0, 7, 5, 1, 0, 0, 0, 8, 17, 2, 0, 18, 0, 0, 0, 7, 17, 25, 0, 0, 0, 0, 14, 17, 3, 8,
        7, 6, 5, 4, 3, 2, 1,
    ]
}
/// Explicit loopback port and comfortable setup deadlines isolate the authentication reply under test.
fn config(port: u16, handshake: Duration) -> ClientConfig {
    let five = Duration::from_secs(5);
    ClientConfig::plaintext(Host::new("127.0.0.1").unwrap())
        .with_signon_port(PortSelection::Explicit(NonZeroU16::new(port).unwrap()))
        .with_timeouts(Timeouts::new(five, five, five, five, handshake, five, five).unwrap())
}

#[tokio::test]
async fn authentication_partial_header_or_body_timeout_and_cancel_drop_socket_without_retry() {
    for cancel in [false, true] {
        for body in [false, true] {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let (seen_tx, seen_rx) = tokio::sync::oneshot::channel();
            let peer = tokio::spawn(async move {
                let (mut stream, _) = listener.accept().await.unwrap();
                request(&mut stream, 0x7003, 0).await;
                stream.write_all(&attributes()).await.unwrap();
                request(&mut stream, 0x7004, 1).await;
                let reply = [
                    0, 0, 0, 24, 0, 0, 224, 9, 0, 0, 0, 0, 0, 0, 0, 1, 0, 4, 240, 4, 0, 0, 0, 0,
                ];
                stream
                    .write_all(&reply[..if body { 22 } else { 8 }])
                    .await
                    .unwrap();
                assert!(seen_tx.send(()).is_ok());
                closed_without_retry(&mut stream, &listener).await;
            });
            let client = Client::prepare(config(
                port,
                if cancel {
                    Duration::from_secs(3)
                } else {
                    Duration::from_millis(250)
                },
            ))
            .unwrap();
            let credentials = Credentials::new(
                UserId::new("USER").unwrap(),
                Password::new("password".into()).unwrap(),
            );
            let mut authentication = Box::pin(client.verify_signon(credentials, None));
            if cancel {
                tokio::select! {_=seen_rx=>{},result=&mut authentication=>panic!("authentication completed before cancellation: {}",result.is_ok())}
                drop(authentication);
            } else {
                let error = authentication.await.unwrap_err();
                assert_eq!(error.kind(), K::Timeout);
                assert_eq!(error.phase(), Phase::Authenticate);
                assert_eq!(error.delivery(), Delivery::PossiblySent);
                assert!(error.host_return_code().is_none());
            }
            peer.await.unwrap();
        }
    }
}

#[tokio::test]
async fn expired_tls_certificate_is_rejected_before_any_plaintext_or_credential_retry() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let tls = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(
        vec![rustls::pki_types::CertificateDer::from(
            include_bytes!("data/client_tls/expired.der").to_vec(),
        )],
        rustls::pki_types::PrivateKeyDer::try_from(
            include_bytes!("data/client_tls/expired-key.der").to_vec(),
        )
        .unwrap(),
    )
    .unwrap();
    let peer = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        assert!(
            tokio::time::timeout(
                Duration::from_secs(3),
                tokio_rustls::TlsAcceptor::from(Arc::new(tls)).accept(stream)
            )
            .await
            .unwrap()
            .is_err()
        );
        assert!(
            tokio::time::timeout(Duration::from_millis(100), listener.accept())
                .await
                .is_err()
        );
    });
    let trust =
        ts5250_hostserver::client::TlsTrust::from_der(&[
            include_bytes!("data/client_tls/ca.der").to_vec()
        ])
        .unwrap();
    let cfg = ClientConfig::tls(Host::new("127.0.0.1").unwrap(), trust)
        .unwrap()
        .with_signon_port(PortSelection::Explicit(NonZeroU16::new(port).unwrap()));
    let credentials = Credentials::new(
        UserId::new("USER").unwrap(),
        Password::new("password".into()).unwrap(),
    );
    let error = Client::prepare(cfg)
        .unwrap()
        .verify_signon(credentials, None)
        .await
        .unwrap_err();
    assert_eq!(error.kind(), K::Tls);
    assert_eq!(error.phase(), Phase::Tls);
    assert_eq!(error.delivery(), Delivery::NotSent);
    peer.await.unwrap();
}
