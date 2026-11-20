use super::*;
use crate::{
    auth::{Password, Seed, UserId},
    client::{ClientConfig, Host, PortSelection, Timeouts},
    limits::WireLimits,
    wire::{HeaderFields, encode_frame},
};
use std::num::NonZeroU16;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

const TIMEOUT: Duration = Duration::from_secs(3);
const SERVER_SEED: [u8; 8] = [8, 7, 6, 5, 4, 3, 2, 1];

fn credentials() -> Credentials {
    Credentials::new(
        UserId::new("TESTUSER").unwrap(),
        Password::new("TESTPW".into()).unwrap(),
    )
}

async fn created(timeouts: Timeouts) -> (Client, TcpListener, TcpListener) {
    let signon = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let ddm = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let config = ClientConfig::plaintext(Host::new("127.0.0.1").unwrap())
        .with_signon_port(PortSelection::Explicit(
            NonZeroU16::new(signon.local_addr().unwrap().port()).unwrap(),
        ))
        .with_ddm_port(NonZeroU16::new(ddm.local_addr().unwrap().port()).unwrap())
        .with_timeouts(timeouts);
    (Client::prepare(config).unwrap(), signon, ddm)
}

async fn accepted(listener: &TcpListener) -> TcpStream {
    tokio::time::timeout(TIMEOUT, listener.accept())
        .await
        .unwrap()
        .unwrap()
        .0
}

async fn read_exact(socket: &mut TcpStream, bytes: &mut [u8]) {
    tokio::time::timeout(TIMEOUT, socket.read_exact(bytes))
        .await
        .unwrap()
        .unwrap();
}

async fn closed(socket: &mut TcpStream) {
    let mut byte = [0];
    let read = tokio::time::timeout(TIMEOUT, socket.read(&mut byte))
        .await
        .unwrap();
    assert!(matches!(read, Ok(0)) || read.is_err());
}

async fn read_signon(socket: &mut TcpStream) -> Vec<u8> {
    let mut prefix = [0; 4];
    read_exact(socket, &mut prefix).await;
    let total = u32::from_be_bytes(prefix) as usize;
    assert!((20..=1024).contains(&total));
    let mut packet = vec![0; total];
    packet[..4].copy_from_slice(&prefix);
    read_exact(socket, &mut packet[4..]).await;
    packet
}

async fn signon(listener: &TcpListener, level: PasswordLevel, mfa: Option<bool>) {
    let mut socket = accepted(listener).await;
    assert_eq!(&read_signon(&mut socket).await[18..20], &[0x70, 3]);
    let level = [level.number()];
    let version = [0, 7, 5, 0];
    let flag = [u8::from(mfa.unwrap_or(false))];
    let mut fields: Vec<(u16, &[u8])> =
        vec![(0x1101, &version), (0x1102, &[0, 18]), (0x1119, &level)];
    if mfa.is_some() {
        fields.push((0x112e, &flag));
    }
    let header = HeaderFields {
        attributes: 0,
        server_id: 0xe009,
        instance: 0,
        correlation: 0,
        request_id: 0xf003,
    };
    let answer = encode_frame(header, &[0; 4], &fields, WireLimits::default()).unwrap();
    socket.write_all(answer.expose()).await.unwrap();
    let close = read_signon(&mut socket).await;
    assert_eq!(close.len(), 20);
    assert_eq!(&close[18..20], &[0x70, 6]);
    closed(&mut socket).await;
}

fn record(code_point: u16, value: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::from(((4 + value.len()) as u16).to_be_bytes());
    bytes.extend(code_point.to_be_bytes());
    bytes.extend_from_slice(value);
    bytes
}

fn dss(kind: u8, correlation: u16, code_point: u16, fields: &[(u16, &[u8])]) -> Vec<u8> {
    let data: Vec<u8> = fields
        .iter()
        .flat_map(|(id, value)| record(*id, value))
        .collect();
    let body = record(code_point, &data);
    let mut wire = Vec::from(((6 + body.len()) as u16).to_be_bytes());
    wire.extend([0xd0, kind]);
    wire.extend(correlation.to_be_bytes());
    wire.extend(body);
    wire
}

async fn request(socket: &mut TcpStream, id: u16) -> Vec<u8> {
    let mut header = [0; 10];
    read_exact(socket, &mut header).await;
    let size = usize::from(u16::from_be_bytes([header[0], header[1]]));
    assert!((10..=5000).contains(&size));
    assert_eq!(header[2..6], [0xd0, 1, 0, 0]);
    assert_eq!(header[6..8], ((size - 6) as u16).to_be_bytes());
    assert_eq!(header[8..10], id.to_be_bytes());
    let mut packet = header.to_vec();
    packet.resize(size, 0);
    read_exact(socket, &mut packet[10..]).await;
    packet
}

async fn exchange(socket: &mut TcpStream, fragmented: bool) {
    let sent = request(socket, 0x1041).await;
    assert_eq!(sent.len(), 126);
    assert_eq!(sent[10..14], [0, 9, 0x11, 0x5e]);
    assert_eq!(sent[19..23], [0, 11, 0x11, 0x47]);
    assert_eq!(sent[30..38], [0, 96, 0x14, 4, 0x14, 3, 0, 3]);
    assert_eq!(sent[122..], [0x14, 0xa0, 0, 4]);
    let packet = dss(3, 0, 0x1443, &[(0x1404, &[0x14, 3, 0, 3])]);
    if fragmented {
        // The final fragment has only an LL; it has no type or correlation of its own.
        socket.write_all(&[0x80, 11, 0xd0, 3, 0, 0]).await.unwrap();
        socket.write_all(&packet[6..11]).await.unwrap();
        socket
            .write_all(&((packet.len() - 9) as u16).to_be_bytes())
            .await
            .unwrap();
        socket.write_all(&packet[11..]).await.unwrap();
    } else {
        socket.write_all(&packet).await.unwrap();
    }
}

async fn checked_seed(socket: &mut TcpStream, level: PasswordLevel) -> Seed {
    let sent = request(socket, 0x106d).await;
    let mode = if level.number() < 2 { 6 } else { 8 };
    assert_eq!(sent.len(), 28);
    assert_eq!(sent[10..20], [0, 6, 0x11, 0xa2, 0, mode, 0, 12, 0x11, 0xdc]);
    socket
        .write_all(&dss(
            3,
            0,
            0x14ac,
            &[(0x11a2, &[0, mode]), (0x11dc, &SERVER_SEED)],
        ))
        .await
        .unwrap();
    Seed::new(sent[20..28].try_into().unwrap())
}

async fn checked_auth(
    socket: &mut TcpStream,
    level: PasswordLevel,
    seed: &Seed,
    factor: Option<&str>,
) {
    let sent = request(socket, 0x106e).await;
    let mode = if level.number() < 2 { 6 } else { 8 };
    assert_eq!(sent[10..20], [0, 6, 0x11, 0xa2, 0, mode, 0, 14, 0x11, 0xa0]);
    assert_eq!(&sent[20..30], credentials().user_id().expose_wire());
    let expected =
        password_substitute(&credentials(), level, seed, &Seed::new(SERVER_SEED)).unwrap();
    let tail = 34 + expected.expose().len();
    assert_eq!(
        sent[30..34],
        [0, (expected.expose().len() + 4) as u8, 0x11, 0xa1]
    );
    assert_eq!(&sent[34..tail], expected.expose());
    if let Some(factor) = factor {
        assert_eq!(
            &sent[tail..tail + 12],
            &[
                0,
                (factor.len() + 12) as u8,
                0xd1,
                0x42,
                0,
                0,
                0,
                0,
                4,
                0xb8,
                0,
                factor.len() as u8
            ]
        );
        assert_eq!(&sent[tail + 12..], factor.as_bytes());
    } else {
        assert_eq!(sent.len(), tail);
    }
    socket
        .write_all(&dss(2, 0, 0x1219, &[(0x1149, &[0, 0]), (0x11a4, &[0])]))
        .await
        .unwrap();
}

#[tokio::test]
async fn complete_handshake_uses_all_levels_and_explicit_mfa_on_the_dedicated_peer() {
    for number in 0..=4 {
        let level = PasswordLevel::try_from(number).unwrap();
        let factor = (number == 4).then_some("MFA-テスト");
        let (client, auth, ddm) = created(Timeouts::default()).await;
        let host = tokio::spawn(async move {
            signon(&auth, level, factor.map(|_| true)).await;
            let mut socket = accepted(&ddm).await;
            exchange(&mut socket, number == 3).await;
            let seed = checked_seed(&mut socket, level).await;
            checked_auth(&mut socket, level, &seed, factor).await;
            closed(&mut socket).await;
        });
        let options = DdmOptions::new(273)
            .unwrap()
            .with_timeout(Duration::from_secs(12))
            .unwrap();
        let factor = factor.map(|text| AdditionalFactor::new(text.to_owned()).unwrap());
        let ddm = client
            .connect_ddm(options, credentials(), factor)
            .await
            .unwrap();
        assert!(ddm.is_open());
        assert_eq!(ddm.metadata().password_level(), level);
        assert_eq!(ddm.metadata().version(), 0x00070500);
        assert_eq!(ddm.metadata().name_ccsid(), 273);
        assert_eq!(ddm.metadata().operation_timeout(), Duration::from_secs(12));
        assert_eq!(ddm.metadata().frame_bytes(), 1_048_576);
        ddm.close().await.unwrap();
        host.await.unwrap();
    }
}

#[tokio::test]
async fn a_supplied_factor_requires_the_signon_support_indicator_before_ddm_dial() {
    for mfa in [None, Some(false)] {
        let (client, auth, ddm) = created(Timeouts::default()).await;
        let host = tokio::spawn(async move { signon(&auth, PasswordLevel::Level2, mfa).await });
        let error = client
            .connect_ddm(
                DdmOptions::new(37).unwrap(),
                credentials(),
                Some(AdditionalFactor::new("test".into()).unwrap()),
            )
            .await
            .unwrap_err();
        assert_eq!(error.kind(), K::UnsupportedCapability);
        assert_eq!(error.phase(), Phase::Authenticate);
        assert_eq!(error.delivery(), Delivery::NotSent);
        assert!(
            tokio::time::timeout(Duration::from_millis(30), ddm.accept())
                .await
                .is_err()
        );
        host.await.unwrap();
    }
}

#[tokio::test]
async fn invalid_affinity_security_parameters_or_status_never_publish_a_socket() {
    let level = PasswordLevel::Level2;
    for case in 0..9 {
        let (client, auth, ddm) = created(Timeouts::default()).await;
        let host = tokio::spawn(async move {
            signon(&auth, level, None).await;
            let mut socket = accepted(&ddm).await;
            if case < 3 {
                request(&mut socket, 0x1041).await;
                let bytes = match case {
                    0 => dss(3, 1, 0x1443, &[]),
                    1 => dss(2, 0, 0x1443, &[]),
                    _ => dss(3, 0, 0x1443, &[(0x1404, &[0x14, 3, 0])]),
                };
                socket.write_all(&bytes).await.unwrap();
            } else {
                exchange(&mut socket, false).await;
                if case < 7 {
                    request(&mut socket, 0x106d).await;
                    let bytes = match case {
                        3 => dss(3, 0, 0x14ac, &[(0x11a2, &[0, 9]), (0x11dc, &[0; 64])]),
                        4 => dss(3, 0, 0x14ac, &[(0x11a2, &[0, 8]), (0x11dc, &[0; 7])]),
                        5 => dss(
                            3,
                            0,
                            0x14ac,
                            &[
                                (0x11a2, &[0, 8]),
                                (0x11dc, &SERVER_SEED),
                                (0x11dc, &SERVER_SEED),
                            ],
                        ),
                        _ => dss(3, 0, 0x14ac, &[(0x11a4, &[15])]),
                    };
                    socket.write_all(&bytes).await.unwrap();
                } else {
                    checked_seed(&mut socket, level).await;
                    request(&mut socket, 0x106e).await;
                    let fields: &[(u16, &[u8])] = match case {
                        7 => &[(0x1149, &[0, 8]), (0x11a4, &[15])],
                        _ => &[(0x1149, &[0, 0])],
                    };
                    socket.write_all(&dss(2, 0, 0x1219, fields)).await.unwrap();
                }
            }
            closed(&mut socket).await;
        });
        let error = client
            .connect_ddm(DdmOptions::new(273).unwrap(), credentials(), None)
            .await
            .unwrap_err();
        match case {
            0 => assert_eq!(error.kind(), K::CorrelationMismatch),
            3 => assert_eq!(error.kind(), K::UnsupportedCapability),
            6 | 7 => {
                assert_eq!(error.kind(), K::HostRejected);
                assert_eq!(error.host_return_code(), Some(15));
                assert_eq!(error.delivery(), Delivery::ReplyReceived);
            }
            _ => assert_eq!(error.kind(), K::InvalidFrame),
        }
        host.await.unwrap();
    }
}

#[tokio::test]
async fn incomplete_or_oversized_physical_frames_never_wait_for_or_admit_unbounded_bodies() {
    for bad_limit in [false, true] {
        let (mut client, auth, ddm) = created(Timeouts::default()).await;
        client.config = client
            .config
            .clone()
            .with_wire_limits(WireLimits::new(256, 16, 4).unwrap())
            .unwrap();
        let host = tokio::spawn(async move {
            signon(&auth, PasswordLevel::Level2, None).await;
            let mut socket = accepted(&ddm).await;
            request(&mut socket, 0x1041).await;
            if bad_limit {
                socket.write_all(&[1, 1, 0xd0, 3, 0, 0]).await.unwrap();
                closed(&mut socket).await;
            } else {
                socket.write_all(&[0, 12, 0xd0, 3, 0, 0, 0]).await.unwrap();
                socket.shutdown().await.unwrap();
            }
        });
        let error = client
            .connect_ddm(DdmOptions::new(273).unwrap(), credentials(), None)
            .await
            .unwrap_err();
        assert_eq!(
            error.kind(),
            if bad_limit {
                K::Limit
            } else {
                K::UnexpectedEof
            }
        );
        assert_eq!(error.delivery(), Delivery::PossiblySent);
        host.await.unwrap();
    }
}

#[tokio::test]
async fn timeout_or_cancellation_after_ddm_dispatch_closes_this_conversation() {
    for cancel in [false, true] {
        let timeouts = Timeouts::new(
            TIMEOUT,
            TIMEOUT,
            TIMEOUT,
            TIMEOUT,
            Duration::from_millis(400),
            TIMEOUT,
            TIMEOUT,
        )
        .unwrap();
        let (client, auth, ddm) = created(timeouts).await;
        let signon_task =
            tokio::spawn(async move { signon(&auth, PasswordLevel::Level2, None).await });
        if cancel {
            let mut socket = None;
            {
                let operation =
                    client.connect_ddm(DdmOptions::new(273).unwrap(), credentials(), None);
                tokio::pin!(operation);
                tokio::select! {
                    _ = async {
                        let mut accepted = accepted(&ddm).await;
                        request(&mut accepted, 0x1041).await;
                        socket = Some(accepted);
                    } => {}
                    outcome = &mut operation => panic!("returned before peer response: {outcome:?}"),
                }
            }
            closed(&mut socket.unwrap()).await;
        } else {
            let host = async {
                let mut socket = accepted(&ddm).await;
                request(&mut socket, 0x1041).await;
                closed(&mut socket).await;
            };
            let (outcome, ()) = tokio::join!(
                client.connect_ddm(DdmOptions::new(273).unwrap(), credentials(), None),
                host
            );
            let error = outcome.unwrap_err();
            assert_eq!(error.kind(), K::Timeout);
            assert_eq!(error.delivery(), Delivery::PossiblySent);
        }
        signon_task.await.unwrap();
    }
}

#[test]
fn direct_ports_use_the_configured_security_mode_and_explicit_override() {
    let host = Host::new("127.0.0.1").unwrap();
    let plaintext = ClientConfig::plaintext(host.clone());
    let ca = include_bytes!("../../../tests/data/client_tls/ca.der");
    let tls = ClientConfig::tls(
        host,
        crate::client::TlsTrust::from_der(&[ca.to_vec()]).unwrap(),
    )
    .unwrap();
    assert_eq!(plaintext.ddm_port(), 446);
    assert_eq!(tls.ddm_port(), 448);
    let override_port = NonZeroU16::new(5555).unwrap();
    assert_eq!(plaintext.with_ddm_port(override_port).ddm_port(), 5555);
    assert_eq!(tls.with_ddm_port(override_port).ddm_port(), 5555);
}

mod member;
mod write;
