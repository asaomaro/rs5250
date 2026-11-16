#![cfg(feature = "client")]
//! Owned authentication consumers use synthetic loopback peers and the existing pure calculation owner.
use std::{net::Ipv4Addr, num::NonZeroU16, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
use ts5250_hostserver::{
    auth::{
        AdditionalFactor, Credentials, Password, PasswordLevel, Seed, UserId, password_substitute,
    },
    client::{
        Client, ClientConfig, ClientErrorKind as K, ConnectionState, Delivery, Host, Phase,
        PortSelection,
    },
    handshake::Service,
    limits::WireLimits,
    wire::FrameView,
};

/// No real credentials are used; separate owned values let the peer independently compute the expected substitute.
fn credentials() -> Credentials {
    Credentials::new(
        UserId::new("USER").unwrap(),
        Password::new("password".into()).unwrap(),
    )
}
/// Synthetic fixed server seed is never an observation of a real connection.
fn server_seed() -> [u8; 8] {
    [8, 7, 6, 5, 4, 3, 2, 1]
}
/// Encode a small independent peer reply; header identities/lengths are checked separately on received requests.
fn response(
    server: u16,
    id: u16,
    correlation: u32,
    template: &[u8],
    params: &[(u16, Vec<u8>)],
) -> Vec<u8> {
    let len = 20 + template.len() + params.iter().map(|(_, v)| 6 + v.len()).sum::<usize>();
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&(len as u32).to_be_bytes());
    bytes.extend_from_slice(&0u16.to_be_bytes());
    bytes.extend_from_slice(&server.to_be_bytes());
    bytes.extend_from_slice(&0u32.to_be_bytes());
    bytes.extend_from_slice(&correlation.to_be_bytes());
    bytes.extend_from_slice(&(template.len() as u16).to_be_bytes());
    bytes.extend_from_slice(&id.to_be_bytes());
    bytes.extend_from_slice(template);
    for (cp, value) in params {
        bytes.extend_from_slice(&((value.len() + 6) as u32).to_be_bytes());
        bytes.extend_from_slice(&cp.to_be_bytes());
        bytes.extend_from_slice(value);
    }
    bytes
}
/// Keep a synthetic peer from hanging the suite when a client regression stops progressing.
async fn request(stream: &mut TcpStream) -> Vec<u8> {
    tokio::time::timeout(Duration::from_secs(5), async {
        let mut header = [0; 20];
        stream.read_exact(&mut header).await.unwrap();
        let len = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
        assert!((20..=8192).contains(&len));
        let mut bytes = header.to_vec();
        bytes.resize(len, 0);
        stream.read_exact(&mut bytes[20..]).await.unwrap();
        bytes
    })
    .await
    .unwrap()
}
/// Only safe identities are used as diagnostic expectations; payload comparisons use boolean assertions.
fn identity(bytes: &[u8], server: u16, id: u16, correlation: u32, template_len: u16) {
    assert_eq!(
        u32::from_be_bytes(bytes[..4].try_into().unwrap()) as usize,
        bytes.len()
    );
    assert_eq!(u16::from_be_bytes(bytes[6..8].try_into().unwrap()), server);
    assert_eq!(u32::from_be_bytes(bytes[8..12].try_into().unwrap()), 0);
    assert_eq!(
        u32::from_be_bytes(bytes[12..16].try_into().unwrap()),
        correlation
    );
    assert_eq!(
        u16::from_be_bytes(bytes[16..18].try_into().unwrap()),
        template_len
    );
    assert_eq!(u16::from_be_bytes(bytes[18..20].try_into().unwrap()), id);
}
/// Borrow one validated parameter through H0; no second parser for LL/CP is needed in the client tests.
fn parameter(bytes: &[u8], cp: u16) -> Option<&[u8]> {
    FrameView::parse_exact(bytes, WireLimits::default())
        .unwrap()
        .parameters()
        .unwrap()
        .find(|p| p.code_point() == cp)
        .map(|p| p.expose_data())
}
/// Capture the client-generated seed from its public wire consumer, then send independent attribute fields.
async fn attributes(
    stream: &mut TcpStream,
    level: Option<u8>,
    server_level: u16,
    version: u32,
    seed_present: bool,
    rc: u32,
) -> [u8; 8] {
    let bytes = request(stream).await;
    identity(&bytes, 0xe009, 0x7003, 0, 0);
    assert!(parameter(&bytes, 0x1101) == Some(&[0, 0, 0, 1][..]));
    assert!(parameter(&bytes, 0x1102) == Some(&[0, 10][..]));
    let seed: [u8; 8] = parameter(&bytes, 0x1103)
        .expect("credential attribute request has seed")
        .try_into()
        .unwrap();
    let mut params = vec![
        (0x1101, version.to_be_bytes().to_vec()),
        (0x1102, server_level.to_be_bytes().to_vec()),
    ];
    if let Some(level) = level {
        params.push((0x1119, vec![level]));
    }
    if seed_present {
        params.push((0x1103, server_seed().to_vec()));
    }
    stream
        .write_all(&response(0xe009, 0xf003, 0, &rc.to_be_bytes(), &params))
        .await
        .unwrap();
    seed
}
/// EOF or reset both prove the peer socket closed; neither is an acknowledgement of remote job termination.
async fn closed(stream: &mut TcpStream) {
    let mut byte = [0; 1];
    let result = tokio::time::timeout(Duration::from_secs(3), stream.read(&mut byte))
        .await
        .unwrap();
    assert!(matches!(result, Ok(0)) || result.is_err());
}
/// Compare actual client close bytes to the independently observed fresh-EndJob fixture.
async fn endjob(stream: &mut TcpStream, server: u16) {
    let bytes = request(stream).await;
    let rows: serde_json::Value =
        serde_json::from_str(include_str!("data/client_close_correlation.json")).unwrap();
    let row = rows["facts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["server_id"].as_u64() == Some(u64::from(server)))
        .unwrap();
    let expected: Vec<u8> = row["wire"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| u8::try_from(n.as_u64().unwrap()).unwrap())
        .collect();
    assert!(bytes == expected);
    assert_eq!(row["accessor_correlation"].as_u64(), Some(0));
    closed(stream).await;
}
/// Direct IP/ports keep these public consumer tests independent of system DNS and external services.
fn config(signon: u16, service: Option<(Service, u16)>) -> ClientConfig {
    let mut cfg = ClientConfig::plaintext(Host::new("127.0.0.1").unwrap())
        .with_signon_port(PortSelection::Explicit(NonZeroU16::new(signon).unwrap()));
    if let Some((service, port)) = service {
        cfg = cfg.with_service_port(
            service,
            PortSelection::Explicit(NonZeroU16::new(port).unwrap()),
        );
    }
    cfg
}
/// A plaintext synthetic peer can validate authentication without exposing the generated secret in an assertion.
fn check_substitute(bytes: &[u8], level: u8, client_seed: [u8; 8]) {
    let expected = password_substitute(
        &credentials(),
        PasswordLevel::try_from(level).unwrap(),
        &Seed::new(client_seed),
        &Seed::new(server_seed()),
    )
    .unwrap();
    assert!(parameter(bytes, 0x1105) == Some(expected.expose()));
    assert!(
        parameter(bytes, 0x1104) == Some(UserId::new("USER").unwrap().expose_wire().as_slice())
    );
}

#[tokio::test]
async fn every_password_level_verifies_via_normal_one_and_fresh_endjob_zero() {
    for level in 0..=4u8 {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let peer = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let seed = attributes(&mut stream, Some(level), 18, 0x00070501, true, 0).await;
            let bytes = request(&mut stream).await;
            identity(&bytes, 0xe009, 0x7004, 1, 1);
            check_substitute(&bytes, level, seed);
            let kind = match level {
                0 | 1 => 1,
                2 | 3 => 3,
                _ => 7,
            };
            assert_eq!(bytes[20], kind);
            assert!(parameter(&bytes, 0x112f).is_none());
            let mut user = 37u32.to_be_bytes().to_vec();
            user.extend_from_slice(&[193, 194]);
            stream
                .write_all(&response(
                    0xe009,
                    0xf004,
                    1,
                    &[0; 4],
                    &[
                        (0x1114, 37u32.to_be_bytes().to_vec()),
                        (0x1104, user),
                        (0x1106, vec![7, 232, 12, 31, 23, 59, 58, 0xa7]),
                        (0x1107, vec![0, 0, 0, 0, 0, 0, 0, 0xa8]),
                        (0x1108, vec![255, 255, 255, 0, 60, 255, 255, 0xa9]),
                    ],
                ))
                .await
                .unwrap();
            endjob(&mut stream, 0xe009).await;
        });
        let result = Client::prepare(config(port, None))
            .unwrap()
            .verify_signon(credentials(), None)
            .await
            .unwrap();
        assert_eq!(result.server_ccsid(), Some(37));
        let first = result.date_1106().unwrap();
        assert!(first.expose() == [7, 232, 12, 31, 23, 59, 58, 0xa7]);
        assert_eq!(
            (
                first.year(),
                first.month(),
                first.day(),
                first.hour(),
                first.minute(),
                first.second()
            ),
            (2024, 12, 31, 23, 59, 58)
        );
        let zero = result.date_1107().unwrap();
        assert!(zero.expose() == [0, 0, 0, 0, 0, 0, 0, 0xa8]);
        assert_eq!(zero.year(), 0);
        let unusual = result.date_1108().unwrap();
        assert!(unusual.expose() == [255, 255, 255, 0, 60, 255, 255, 0xa9]);
        assert_eq!(
            (unusual.year(), unusual.hour(), unusual.second()),
            (65535, 60, 255)
        );
        assert_eq!(format!("{first:?}"), "RawDate { redacted }");
        assert_eq!(result.user().unwrap().ccsid(), 37);
        assert!(result.user().unwrap().expose() == [193, 194]);
        assert_eq!(format!("{result:?}"), "SignonReply { redacted }");
        peer.await.unwrap();
    }
}

/// Service bootstrap helper supplies independent seed metadata; credentials must not be sent on a rejected seed reply.
async fn seed(
    stream: &mut TcpStream,
    service: Service,
    indicator: Option<bool>,
    rc: u32,
) -> [u8; 8] {
    let bytes = request(stream).await;
    identity(&bytes, service.server_id(), 0x7001, 0, 8);
    assert!(bytes[4..6] == [3, 0]);
    let client: [u8; 8] = bytes[20..28].try_into().unwrap();
    let mut template = rc.to_be_bytes().to_vec();
    template.extend_from_slice(&server_seed());
    let params = indicator
        .map(|value| vec![(0x112e, vec![u8::from(value)])])
        .unwrap_or_default();
    stream
        .write_all(&response(
            service.server_id(),
            0xf001,
            0,
            &template,
            &params,
        ))
        .await
        .unwrap();
    client
}

#[tokio::test]
async fn all_six_services_use_pinned_seed_start_zero_and_confirmed_close_contracts() {
    for service in [
        Service::Central,
        Service::File,
        Service::Print,
        Service::Database,
        Service::DataQueue,
        Service::Command,
    ] {
        let signon = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let signon_port = signon.local_addr().unwrap().port();
        let general = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let general_port = general.local_addr().unwrap().port();
        let (seed_tx, seed_rx) = tokio::sync::oneshot::channel();
        let auth = tokio::spawn(async move {
            let (mut stream, _) = signon.accept().await.unwrap();
            let seed = attributes(&mut stream, Some(2), 18, 0x00070501, true, 0).await;
            assert!(seed_tx.send(seed).is_ok());
            endjob(&mut stream, 0xe009).await;
        });
        let peer = tokio::spawn(async move {
            let (mut stream, from) = general.accept().await.unwrap();
            assert_eq!(from.ip(), Ipv4Addr::LOCALHOST);
            let client_seed = seed(&mut stream, service, None, 0).await;
            let attribute_seed = seed_rx.await.unwrap();
            assert!(client_seed != attribute_seed);
            let bytes = request(&mut stream).await;
            identity(&bytes, service.server_id(), 0x7002, 0, 2);
            assert!(bytes[4..6] == [2, 0] && bytes[20..22] == [3, 1]);
            check_substitute(&bytes, 2, client_seed);
            assert!(parameter(&bytes, 0x112f).is_none());
            let mut job = 37u32.to_be_bytes().to_vec();
            job.extend_from_slice(&[193, 194]);
            stream
                .write_all(&response(
                    service.server_id(),
                    0xf002,
                    0,
                    &[0; 4],
                    &[(0x111f, job)],
                ))
                .await
                .unwrap();
            if matches!(
                service,
                Service::Central | Service::Database | Service::Command
            ) {
                endjob(&mut stream, service.server_id()).await;
            } else {
                closed(&mut stream).await;
            }
        });
        let connection = Client::prepare(config(signon_port, Some((service, general_port))))
            .unwrap()
            .connect(service, credentials(), None)
            .await
            .unwrap();
        assert_eq!(connection.service(), service);
        assert_eq!(connection.authenticated_version(), 0x00070501);
        assert_eq!(connection.peer_ip(), Ipv4Addr::LOCALHOST);
        assert!(connection.metadata().job().unwrap().expose() == [193, 194]);
        assert_eq!(format!("{connection:?}"), "Connection { redacted }");
        connection.close().await.unwrap();
        auth.await.unwrap();
        peer.await.unwrap();
    }
}

#[tokio::test]
async fn negotiated_factor_uses_signed_version_or_explicit_indicator_before_start() {
    for (version, indicator, allowed) in [
        (0x00070500, None, false),
        (0x00070501, Some(false), true),
        (0x80000000, None, false),
        (0x80000000, Some(true), true),
    ] {
        let signon = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let signon_port = signon.local_addr().unwrap().port();
        let general = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let general_port = general.local_addr().unwrap().port();
        let auth = tokio::spawn(async move {
            let (mut stream, _) = signon.accept().await.unwrap();
            attributes(&mut stream, Some(0), 18, version, true, 0).await;
            endjob(&mut stream, 0xe009).await;
        });
        let peer = tokio::spawn(async move {
            let (mut stream, _) = general.accept().await.unwrap();
            seed(&mut stream, Service::Central, indicator, 0).await;
            if allowed {
                let bytes = request(&mut stream).await;
                identity(&bytes, 0xe000, 0x7002, 0, 2);
                assert!(parameter(&bytes, 0x112f) == Some(&[0, 0, 4, 184, 65, 66][..]));
                assert_eq!(
                    FrameView::parse_exact(&bytes, WireLimits::default())
                        .unwrap()
                        .parameters()
                        .unwrap()
                        .len(),
                    3
                );
                stream
                    .write_all(&response(0xe000, 0xf002, 0, &[0; 4], &[]))
                    .await
                    .unwrap();
                endjob(&mut stream, 0xe000).await;
            } else {
                closed(&mut stream).await;
            }
        });
        let result = Client::prepare(config(signon_port, Some((Service::Central, general_port))))
            .unwrap()
            .connect(
                Service::Central,
                credentials(),
                Some(AdditionalFactor::new("AB".into()).unwrap()),
            )
            .await;
        if allowed {
            result.unwrap().close().await.unwrap();
        } else {
            let error = result.unwrap_err();
            assert_eq!(error.kind(), K::UnsupportedCapability);
            assert_eq!(error.phase(), Phase::Authenticate);
            assert_eq!(error.delivery(), Delivery::NotSent);
        }
        auth.await.unwrap();
        peer.await.unwrap();
    }
}

#[tokio::test]
async fn signon_factor_capability_and_missing_metadata_never_send_credentials() {
    for case in 0..5 {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let peer = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            attributes(
                &mut stream,
                match case {
                    1 => None,
                    2 => Some(5),
                    _ => Some(0),
                },
                if case == 0 { 17 } else { 18 },
                0x00070501,
                case != 3,
                if case == 4 { 7 } else { 0 },
            )
            .await;
            closed(&mut stream).await;
        });
        let factor = if case == 0 {
            Some(AdditionalFactor::new("AB".into()).unwrap())
        } else {
            None
        };
        let error = Client::prepare(config(port, None))
            .unwrap()
            .verify_signon(credentials(), factor)
            .await
            .unwrap_err();
        assert_eq!(
            error.kind(),
            if case == 4 {
                K::HostRejected
            } else {
                K::UnsupportedCapability
            }
        );
        assert_eq!(
            error.phase(),
            if case == 0 {
                Phase::Authenticate
            } else {
                Phase::Attributes
            }
        );
        assert_eq!(
            error.host_return_code(),
            if case == 4 { Some(7) } else { None }
        );
        peer.await.unwrap();
    }
}

#[tokio::test]
async fn host_signon_seed_and_start_refusals_are_interpreted_not_retried() {
    for phase in [Phase::Authenticate, Phase::Seed, Phase::Exchange] {
        let signon = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let signon_port = signon.local_addr().unwrap().port();
        let general = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let general_port = general.local_addr().unwrap().port();
        let auth = tokio::spawn(async move {
            let (mut stream, _) = signon.accept().await.unwrap();
            attributes(&mut stream, Some(0), 18, 0x00070501, true, 0).await;
            if phase == Phase::Authenticate {
                let bytes = request(&mut stream).await;
                identity(&bytes, 0xe009, 0x7004, 1, 1);
                stream
                    .write_all(&response(0xe009, 0xf004, 1, &9u32.to_be_bytes(), &[]))
                    .await
                    .unwrap();
                closed(&mut stream).await;
            } else {
                endjob(&mut stream, 0xe009).await;
            }
        });
        let peer = tokio::spawn(async move {
            if phase != Phase::Authenticate {
                let (mut stream, _) = general.accept().await.unwrap();
                seed(
                    &mut stream,
                    Service::Central,
                    None,
                    if phase == Phase::Seed { 10 } else { 0 },
                )
                .await;
                if phase != Phase::Seed {
                    let bytes = request(&mut stream).await;
                    identity(&bytes, 0xe000, 0x7002, 0, 2);
                    stream
                        .write_all(&response(0xe000, 0xf002, 0, &11u32.to_be_bytes(), &[]))
                        .await
                        .unwrap();
                }
                closed(&mut stream).await;
            }
        });
        let client =
            Client::prepare(config(signon_port, Some((Service::Central, general_port)))).unwrap();
        let error = if phase == Phase::Authenticate {
            client.verify_signon(credentials(), None).await.unwrap_err()
        } else {
            client
                .connect(Service::Central, credentials(), None)
                .await
                .unwrap_err()
        };
        assert_eq!(error.kind(), K::HostRejected);
        assert_eq!(error.delivery(), Delivery::ReplyReceived);
        assert_eq!(error.connection_state(), ConnectionState::Closed);
        assert_eq!(
            error.host_return_code(),
            Some(match phase {
                Phase::Authenticate => 9,
                Phase::Seed => 10,
                _ => 11,
            })
        );
        auth.await.unwrap();
        peer.await.unwrap();
    }
}

#[tokio::test]
async fn dropping_authenticated_connection_closes_without_background_endjob() {
    let signon = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = signon.local_addr().unwrap().port();
    let general = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let general_port = general.local_addr().unwrap().port();
    let auth = tokio::spawn(async move {
        let (mut stream, _) = signon.accept().await.unwrap();
        attributes(&mut stream, Some(0), 18, 0x00070501, true, 0).await;
        endjob(&mut stream, 0xe009).await;
    });
    let peer = tokio::spawn(async move {
        let (mut stream, _) = general.accept().await.unwrap();
        seed(&mut stream, Service::Central, None, 0).await;
        request(&mut stream).await;
        stream
            .write_all(&response(0xe000, 0xf002, 0, &[0; 4], &[]))
            .await
            .unwrap();
        closed(&mut stream).await;
    });
    let connection = Client::prepare(config(port, Some((Service::Central, general_port))))
        .unwrap()
        .connect(Service::Central, credentials(), None)
        .await
        .unwrap();
    drop(connection);
    auth.await.unwrap();
    peer.await.unwrap();
}

#[tokio::test]
async fn supported_signon_factor_is_included_without_token_only_metadata() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let peer = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        attributes(&mut stream, Some(0), 18, 0x00070501, true, 0).await;
        let bytes = request(&mut stream).await;
        identity(&bytes, 0xe009, 0x7004, 1, 1);
        assert!(parameter(&bytes, 0x112f) == Some(&[0, 0, 4, 184, 65, 66][..]));
        assert_eq!(
            FrameView::parse_exact(&bytes, WireLimits::default())
                .unwrap()
                .parameters()
                .unwrap()
                .len(),
            5
        );
        stream
            .write_all(&response(0xe009, 0xf004, 1, &[0; 4], &[]))
            .await
            .unwrap();
        endjob(&mut stream, 0xe009).await;
    });
    Client::prepare(config(port, None))
        .unwrap()
        .verify_signon(
            credentials(),
            Some(AdditionalFactor::new("AB".into()).unwrap()),
        )
        .await
        .unwrap();
    peer.await.unwrap();
}

#[tokio::test]
async fn des_incompatible_but_publicly_valid_password_is_local_config_before_credential_write() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let peer = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        attributes(&mut stream, Some(0), 18, 0x00070501, true, 0).await;
        closed(&mut stream).await;
    });
    let credentials = Credentials::new(
        UserId::new("USER").unwrap(),
        Password::new("longpassword".into()).unwrap(),
    );
    let error = Client::prepare(config(port, None))
        .unwrap()
        .verify_signon(credentials, None)
        .await
        .unwrap_err();
    assert_eq!(error.kind(), K::InvalidConfig);
    assert_eq!(error.phase(), Phase::Authenticate);
    assert_eq!(error.delivery(), Delivery::NotSent);
    assert!(error.host_return_code().is_none());
    peer.await.unwrap();
}
