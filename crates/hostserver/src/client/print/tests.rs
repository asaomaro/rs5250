//! Print bootstrap tests use an authenticated handoff fixture and an independent TCP counterpart.
mod message;
mod transfer;

use super::*;
use crate::{
    client::{PreparedContext, transport::Stream},
    handshake::{Service, decode_start_service},
    wire::{FrameView, HeaderFields, encode_frame},
};
use std::{net::Ipv4Addr, sync::Arc};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

async fn connected(service: Service, limits: WireLimits) -> (Connection, TcpStream) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let stream = TcpStream::connect(listener.local_addr().unwrap())
        .await
        .unwrap();
    let (peer, _) = listener.accept().await.unwrap();
    let server_id = service.server_id();
    let raw = encode_frame(
        HeaderFields {
            attributes: 0,
            server_id,
            instance: 0,
            correlation: 0,
            request_id: 0xf002,
        },
        &[0; 4],
        &[],
        WireLimits::default(),
    )
    .unwrap();
    let metadata = decode_start_service(raw, service, 0, WireLimits::default()).unwrap();
    let connection = Connection::new(
        FramedConnection::new(Stream::Plain(stream), server_id, limits),
        service,
        Ipv4Addr::LOCALHOST.into(),
        metadata,
        0x70501,
        Duration::from_secs(2),
        Arc::new(PreparedContext),
    );
    (connection, peer)
}

fn encode_text(text: &str) -> Vec<u8> {
    let codec = StrictCodec::new(273).unwrap();
    let mut bytes = vec![0; codec.encoded_len(text).unwrap() + 1];
    codec.encode_into(text, &mut bytes).unwrap();
    bytes
}

fn values(fields: &[(u16, u16, &[u8])]) -> Vec<u8> {
    let table_end = 4 + fields.len() * 12;
    let mut out = vec![0; table_end];
    out[..2].copy_from_slice(&(fields.len() as u16).to_be_bytes());
    out[2..4].copy_from_slice(&12_u16.to_be_bytes());
    for (index, &(id, kind, bytes)) in fields.iter().enumerate() {
        let at = 4 + index * 12;
        out[at..at + 2].copy_from_slice(&id.to_be_bytes());
        out[at + 2..at + 4].copy_from_slice(&kind.to_be_bytes());
        out[at + 4..at + 8].copy_from_slice(&(bytes.len() as u32).to_be_bytes());
        let offset = (out.len() + 6) as u32;
        out[at + 8..at + 12].copy_from_slice(&offset.to_be_bytes());
        out.extend_from_slice(bytes);
    }
    out
}

async fn request(peer: &mut TcpStream, correlation: u32, action: u16) -> Vec<(u16, Vec<u8>)> {
    request_for(peer, correlation, 8, action).await
}

async fn request_for(
    peer: &mut TcpStream,
    correlation: u32,
    role: u16,
    action: u16,
) -> Vec<(u16, Vec<u8>)> {
    let mut header = [0; 20];
    tokio::time::timeout(Duration::from_secs(3), peer.read_exact(&mut header))
        .await
        .unwrap()
        .unwrap();
    let len = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
    assert!((32..512).contains(&len));
    let mut bytes = header.to_vec();
    bytes.resize(len, 0);
    peer.read_exact(&mut bytes[20..]).await.unwrap();
    assert_eq!(&bytes[4..6], &[0; 2]);
    assert_eq!(&bytes[6..8], &0xe003_u16.to_be_bytes());
    assert_eq!(&bytes[8..12], &[0; 4]);
    assert_eq!(&bytes[12..16], &correlation.to_be_bytes());
    assert_eq!(&bytes[16..18], &12_u16.to_be_bytes());
    assert_eq!(&bytes[18..20], &role.to_be_bytes());
    assert_eq!(&bytes[20..22], &action.to_be_bytes());
    assert_eq!(&bytes[22..32], &[0; 10]);
    FrameView::parse_exact(&bytes, WireLimits::default())
        .unwrap()
        .parameters()
        .unwrap()
        .map(|p| (p.code_point(), p.expose_data().to_vec()))
        .collect()
}

async fn reply(
    peer: &mut TcpStream,
    correlation: u32,
    action: u16,
    flags: u32,
    rc: u16,
    cps: &[(u16, &[u8])],
) {
    reply_for(peer, correlation, (8, action), flags, rc, cps).await;
}

async fn reply_for(
    peer: &mut TcpStream,
    correlation: u32,
    (role, action): (u16, u16),
    flags: u32,
    rc: u16,
    cps: &[(u16, &[u8])],
) {
    let mut template = [0; 12];
    template[..2].copy_from_slice(&action.to_be_bytes());
    template[2..6].copy_from_slice(&flags.to_be_bytes());
    template[6..8].copy_from_slice(&rc.to_be_bytes());
    let frame = encode_frame(
        HeaderFields {
            attributes: 0,
            server_id: 0xe003,
            instance: 0,
            correlation,
            request_id: role | 0x8000,
        },
        &template,
        cps,
        WireLimits::default(),
    )
    .unwrap();
    peer.write_all(frame.expose()).await.unwrap();
}

async fn closed(peer: &mut TcpStream) {
    let mut data = [0; 1];
    let count = tokio::time::timeout(Duration::from_secs(3), peer.read(&mut data))
        .await
        .unwrap();
    assert!(matches!(count, Ok(0)) || count.is_err());
}

fn ccsid_payload(ccsid: i32) -> Vec<u8> {
    values(&[(138, 3, &ccsid.to_be_bytes())])
}

fn details() -> Vec<u8> {
    values(&[
        (62, 5, &encode_text("USERCANARY")),
        (141, 5, &encode_text("V7R5M0")),
        (59, 5, &encode_text("JOBCANARY")),
        (60, 5, &encode_text("000123")),
    ])
}

#[tokio::test]
async fn print_owner_negotiates_three_exact_requests_and_closes_locally() {
    for language in [
        PrintLanguage::Selected(Nlv::default()),
        PrintLanguage::Unavailable,
    ] {
        let limits = WireLimits::new(4096, 7, 3).unwrap();
        let (connection, mut peer) = connected(Service::Print, limits).await;
        let host = async {
            assert_eq!(
                request(&mut peer, 1, 15).await,
                [(7, vec![0, 1, 0, 2, 0, 138]), (8, ccsid_payload(13488)),]
            );
            reply(&mut peer, 1, 15, 0, 0, &[(8, &ccsid_payload(273))]).await;
            assert_eq!(
                request(&mut peer, 2, 14).await,
                [
                    (7, vec![0, 1, 0, 2, 0, 180]),
                    (8, values(&[(180, 5, &encode_text("2924"))])),
                ]
            );
            match language {
                PrintLanguage::Selected(_) => {
                    reply(
                        &mut peer,
                        2,
                        14,
                        0,
                        0,
                        &[(8, &values(&[(180, 5, &encode_text("2924"))]))],
                    )
                    .await
                }
                PrintLanguage::Unavailable => reply(&mut peer, 2, 14, 0, 28, &[]).await,
            }
            assert_eq!(
                request(&mut peer, 3, 15).await,
                [(7, vec![0, 4, 0, 2, 0, 59, 0, 60, 0, 62, 0, 141]),]
            );
            reply(&mut peer, 3, 15, 0, 0, &[(8, &details())]).await;
            closed(&mut peer).await;
        };
        let call = async {
            let client = PrintClient::open(connection, PrintOptions::default())
                .await
                .unwrap();
            let metadata = client.metadata().unwrap();
            assert_eq!(metadata.ccsid(), 273);
            assert_eq!(metadata.language(), language);
            assert_eq!(metadata.frame_cap(), 4096);
            assert_eq!(metadata.operation_timeout(), Duration::from_secs(30));
            assert!(!format!("{client:?} {metadata:?}").contains("USERCANARY"));
            client.close().await.unwrap();
        };
        tokio::join!(call, host);
    }
}

#[tokio::test]
async fn wrong_service_and_unusable_limits_never_send_print_requests() {
    for (service, cap) in [
        (Service::Command, 4096),
        (Service::Print, 30),
        (Service::Print, 32),
    ] {
        let (connection, mut peer) = connected(service, WireLimits::new(cap, 8, 8).unwrap()).await;
        let result = PrintClient::open(connection, PrintOptions::default())
            .await
            .unwrap_err();
        assert_eq!(result.stage(), PrintStage::Ccsid);
        assert_eq!(result.delivery(), Delivery::NotSent);
        assert!(result.expose_response().is_none());
        closed(&mut peer).await;
    }
}

#[tokio::test]
async fn unavailable_encoding_and_wrong_attributes_are_distinct_terminal_refusals() {
    for mode in 0..5 {
        let (connection, mut peer) = connected(Service::Print, WireLimits::default()).await;
        let host = async {
            request(&mut peer, 1, 15).await;
            match mode {
                0 => reply(&mut peer, 1, 15, 0, 3, &[]).await,
                1 => reply(&mut peer, 1, 15, 0, 0, &[(8, &ccsid_payload(1208))]).await,
                2 => {
                    reply(
                        &mut peer,
                        1,
                        15,
                        0,
                        0,
                        &[(8, &ccsid_payload(273)), (12, &[1])],
                    )
                    .await
                }
                3 => {
                    reply(
                        &mut peer,
                        1,
                        15,
                        0,
                        0,
                        &[(8, &values(&[(138, 5, &encode_text("273"))]))],
                    )
                    .await
                }
                _ => reply(&mut peer, 1, 15, 0, 0, &[]).await,
            }
            closed(&mut peer).await;
        };
        let (result, ()) =
            tokio::join!(PrintClient::open(connection, PrintOptions::default()), host);
        let failure = result.unwrap_err();
        assert_eq!(failure.delivery(), Delivery::ReplyReceived);
        assert_eq!(failure.stage(), PrintStage::Ccsid);
        assert!(failure.expose_response().is_some());
        assert!(if mode == 0 {
            matches!(
                failure.kind(),
                PrintFailureKind::HostRefused { return_code: 3 }
            )
        } else {
            matches!(failure.kind(), PrintFailureKind::InvalidResponse(_))
        });
    }
}

#[tokio::test]
async fn wrong_correlation_action_and_continuation_abort_before_next_request() {
    for (corr, action, flags) in [(2, 15, 0), (1, 14, 0), (1, 15, 0x8000_0000)] {
        let (connection, mut peer) = connected(Service::Print, WireLimits::default()).await;
        let host = async {
            request(&mut peer, 1, 15).await;
            reply(
                &mut peer,
                corr,
                action,
                flags,
                0,
                &[(8, &ccsid_payload(273))],
            )
            .await;
            closed(&mut peer).await;
        };
        let (result, ()) =
            tokio::join!(PrintClient::open(connection, PrintOptions::default()), host);
        let failure = result.unwrap_err();
        assert_eq!(failure.delivery(), Delivery::PossiblySent);
        assert!(failure.expose_response().is_none());
    }
}

#[tokio::test]
async fn cancelled_bootstrap_closes_an_outstanding_print_exchange() {
    let (connection, mut peer) = connected(Service::Print, WireLimits::default()).await;
    {
        let opening = PrintClient::open(connection, PrintOptions::default());
        tokio::pin!(opening);
        tokio::select! {
            _ = request(&mut peer,1,15) => {}
            result = &mut opening => panic!("bootstrap returned before its reply: {result:?}"),
        }
    }
    closed(&mut peer).await;
}

#[tokio::test]
async fn duplicate_points_and_malformed_attribute_ranges_cannot_satisfy_bootstrap() {
    for mode in 0..6 {
        let (connection, mut peer) = connected(Service::Print, WireLimits::default()).await;
        let host = async {
            request(&mut peer, 1, 15).await;
            let mut body = values(&[
                (138, 3, &273_i32.to_be_bytes()),
                (139, 3, &23_i32.to_be_bytes()),
            ]);
            match mode {
                0 => body[12..16].copy_from_slice(&5_u32.to_be_bytes()),
                1 => body[24..28].copy_from_slice(&34_u32.to_be_bytes()),
                2 => body[16..18].copy_from_slice(&138_u16.to_be_bytes()),
                3 => body[8..12].copy_from_slice(&5_u32.to_be_bytes()),
                4 => body[2..4].copy_from_slice(&11_u16.to_be_bytes()),
                5 => {}
                _ => unreachable!(),
            }
            let point = (8, body.as_slice());
            if mode == 5 {
                reply(&mut peer, 1, 15, 0, 0, &[point, point]).await;
            } else {
                reply(&mut peer, 1, 15, 0, 0, &[point]).await;
            }
            closed(&mut peer).await;
        };
        let (result, ()) =
            tokio::join!(PrintClient::open(connection, PrintOptions::default()), host);
        let failure = result.unwrap_err();
        assert_eq!(failure.stage(), PrintStage::Ccsid);
        assert!(matches!(
            failure.kind(),
            PrintFailureKind::InvalidResponse(_)
        ));
        assert_eq!(failure.expose_response().is_none(), mode == 5);
    }
}

#[tokio::test]
async fn print_deadline_expires_during_second_stage_without_starting_third() {
    let (connection, mut peer) = connected(Service::Print, WireLimits::default()).await;
    let host = async {
        request(&mut peer, 1, 15).await;
        reply(&mut peer, 1, 15, 0, 0, &[(8, &ccsid_payload(273))]).await;
        request(&mut peer, 2, 14).await;
        closed(&mut peer).await;
    };
    let options = PrintOptions::default()
        .with_timeout(Duration::from_millis(400))
        .unwrap();
    let (result, ()) = tokio::join!(PrintClient::open(connection, options), host);
    let failure = result.unwrap_err();
    assert_eq!(failure.stage(), PrintStage::Language);
    assert_eq!(failure.delivery(), Delivery::PossiblySent);
    assert!(matches!(failure.kind(), PrintFailureKind::Conversation(e)
        if e.kind() == super::super::ClientErrorKind::Timeout));
}
