//! The File bootstrap uses independent wire assertions on an authenticated socket fixture.
mod directory;
mod mutation;
mod transfer;
mod write;
use super::*;
use crate::{
    client::{ClientErrorKind, PreparedContext, transport::Stream},
    handshake::{Service, decode_start_service},
    limits::WireLimits,
    wire::{FrameView, HeaderFields, encode_frame},
};
use std::{net::Ipv4Addr, sync::Arc};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

async fn connected(service: Service, version: u32, limits: WireLimits) -> (Connection, TcpStream) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let stream = TcpStream::connect(listener.local_addr().unwrap())
        .await
        .unwrap();
    let (peer, _) = listener.accept().await.unwrap();
    let metadata = decode_start_service(
        encode_frame(
            HeaderFields {
                attributes: 0,
                server_id: service.server_id(),
                instance: 0,
                correlation: 0,
                request_id: 0xf002,
            },
            &[0; 4],
            &[],
            WireLimits::default(),
        )
        .unwrap(),
        service,
        0,
        WireLimits::default(),
    )
    .unwrap();
    let conn = Connection::new(
        FramedConnection::new(Stream::Plain(stream), service.server_id(), limits),
        service,
        Ipv4Addr::LOCALHOST.into(),
        metadata,
        version,
        Duration::from_secs(2),
        Arc::new(PreparedContext),
    );
    (conn, peer)
}

async fn request(peer: &mut TcpStream, level: u16, offered: &[u16]) {
    let mut header = [0; 20];
    tokio::time::timeout(Duration::from_secs(3), peer.read_exact(&mut header))
        .await
        .unwrap()
        .unwrap();
    let size = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
    assert_eq!(size, 36 + 2 * offered.len());
    assert_eq!(
        &header[4..],
        &[0, 0, 0xe0, 2, 0, 0, 0, 0, 0, 0, 0, 1, 0, 10, 0, 0x16]
    );
    let mut remainder = vec![0; size - 20];
    peer.read_exact(&mut remainder).await.unwrap();
    assert_eq!(&remainder[..2], &[0, 0]);
    assert_eq!(&remainder[2..4], &level.to_be_bytes());
    assert_eq!(&remainder[4..10], &[0, 6, 255, 255, 255, 255]);
    let frame = [header.as_slice(), &remainder].concat();
    let view = FrameView::parse_exact(&frame, WireLimits::default()).unwrap();
    let mut cps = view.parameters().unwrap();
    let encoding = cps.next().unwrap();
    assert_eq!(encoding.code_point(), 10);
    assert_eq!(
        encoding.expose_data(),
        offered
            .iter()
            .flat_map(|n| n.to_be_bytes())
            .collect::<Vec<_>>()
    );
    assert!(cps.next().is_none());
}

fn attributes(level: u16, flags: u16, block: u32) -> [u8; 10] {
    let mut template = [0; 10];
    template[2..4].copy_from_slice(&level.to_be_bytes());
    template[4..6].copy_from_slice(&flags.to_be_bytes());
    template[6..10].copy_from_slice(&block.to_be_bytes());
    template
}

async fn send(
    peer: &mut TcpStream,
    correlation: u32,
    id: u16,
    template: &[u8],
    points: &[(u16, &[u8])],
) {
    let frame = encode_frame(
        HeaderFields {
            attributes: 0,
            server_id: 0xe002,
            instance: 0,
            correlation,
            request_id: id,
        },
        template,
        points,
        WireLimits::default(),
    )
    .unwrap();
    peer.write_all(frame.expose()).await.unwrap();
}

async fn closed(peer: &mut TcpStream) {
    let mut byte = [0];
    let read = tokio::time::timeout(Duration::from_secs(3), peer.read(&mut byte))
        .await
        .unwrap();
    assert!(matches!(read, Ok(0)) || read.is_err());
}

#[tokio::test]
async fn authenticated_file_admits_larger_server_block_without_raising_local_capacity() {
    for (cap, block, chunk) in [
        (1_048_576, 1_073_741_824, 32_768),
        (256, 128, 128),
        (512, 1_073_741_824, 512),
    ] {
        let (conn, mut peer) =
            connected(Service::File, 0x70501, WireLimits::new(cap, 12, 4).unwrap()).await;
        let host = async {
            request(&mut peer, 16, &[1200, 13488, 61952]).await;
            send(
                &mut peer,
                1,
                0x8009,
                &attributes(24, 0, block),
                &[(10, &1200_u16.to_be_bytes())],
            )
            .await;
            closed(&mut peer).await;
        };
        let call = async {
            let client = IfsClient::open(conn, IfsOptions::default()).await.unwrap();
            let metadata = client.metadata();
            assert_eq!(metadata.datastream_level(), 24);
            assert_eq!(metadata.path_ccsid(), 1200);
            assert_eq!(metadata.server_block_bytes(), block);
            assert_eq!(metadata.frame_bytes(), cap.min(262_144));
            assert_eq!(metadata.chunk_bytes(), chunk);
            assert_eq!(metadata.operation_timeout(), Duration::from_secs(30));
            assert_eq!(format!("{client:?}"), "IfsClient { redacted }");
            client.close().await.unwrap();
        };
        tokio::join!(call, host);
    }
}

#[tokio::test]
async fn authenticated_version_controls_each_attribute_offer() {
    for (version, level, offered, selected, supported) in [
        (0x404ff, 0, &[61952][..], 61952_u16, false),
        (0x40500, 2, &[13488, 61952][..], 13488, true),
        (0x50300, 8, &[1200, 13488, 61952][..], 13488, true),
        (0x60100, 16, &[1200, 13488, 61952][..], 1200, true),
    ] {
        let (conn, mut peer) = connected(Service::File, version, WireLimits::default()).await;
        let host = async {
            request(&mut peer, level, offered).await;
            send(
                &mut peer,
                1,
                0x8009,
                &attributes(level, 0, 4096),
                &[(10, &selected.to_be_bytes())],
            )
            .await;
            closed(&mut peer).await;
        };
        let call = async {
            let result = IfsClient::open(conn, IfsOptions::default()).await;
            if supported {
                let client = result.unwrap();
                assert_eq!(client.metadata().path_ccsid(), selected);
                assert_eq!(client.metadata().datastream_level(), level);
                client.close().await.unwrap();
            } else {
                assert!(
                    matches!(result.unwrap_err().kind(), IfsFailureKind::InvalidResponse(e)
                    if e.kind() == ErrorKind::UnsupportedLevel)
                );
            }
        };
        tokio::join!(call, host);
    }
}

#[tokio::test]
async fn wrong_service_and_caller_limits_reject_bootstrap_without_writing() {
    for (service, cap, parameters) in [
        (Service::Print, 4096, 4),
        (Service::File, 41, 4),
        (Service::File, 4096, 0),
    ] {
        let (conn, mut peer) = connected(
            service,
            0x70501,
            WireLimits::new(cap, parameters, 4).unwrap(),
        )
        .await;
        let failure = IfsClient::open(conn, IfsOptions::default())
            .await
            .unwrap_err();
        assert_eq!(failure.stage(), IfsStage::Attributes);
        assert_eq!(failure.delivery(), Delivery::NotSent);
        assert!(failure.expose_response().is_none());
        closed(&mut peer).await;
    }
}

#[tokio::test]
async fn compound_or_unusable_attribute_replies_never_publish_a_file_client() {
    for mode in 0..9 {
        let (conn, mut peer) = connected(Service::File, 0x70501, WireLimits::default()).await;
        let host = async {
            request(&mut peer, 16, &[1200, 13488, 61952]).await;
            let valid = 1200_u16.to_be_bytes();
            let mut template = attributes(24, 0, 4096);
            match mode {
                0 => send(&mut peer, 1, 0x8001, &[0, 0, 0, 5], &[]).await,
                1 => send(&mut peer, 1, 0x8001, &[0, 0, 0, 5], &[(10, &valid)]).await,
                2 => {
                    send(
                        &mut peer,
                        1,
                        0x8009,
                        &template,
                        &[(10, &valid), (10, &valid)],
                    )
                    .await
                }
                3 => send(&mut peer, 1, 0x8009, &template, &[(10, &[4, 176, 0])]).await,
                4 => send(&mut peer, 1, 0x8009, &template, &[(10, &[0, 37])]).await,
                5 => send(&mut peer, 2, 0x8009, &template, &[(10, &valid)]).await,
                6 => {
                    template[1] = 1;
                    send(&mut peer, 1, 0x8009, &template, &[(10, &valid)]).await;
                }
                7 => send(&mut peer, 1, 0x8009, &attributes(24, 0, 0), &[(10, &valid)]).await,
                _ => {
                    send(
                        &mut peer,
                        1,
                        0x8009,
                        &attributes(24, 8, 4096),
                        &[(10, &valid)],
                    )
                    .await
                }
            }
            closed(&mut peer).await;
        };
        let (result, ()) = tokio::join!(IfsClient::open(conn, IfsOptions::default()), host);
        let failure = result.unwrap_err();
        if mode == 0 {
            assert_eq!(failure.delivery(), Delivery::ReplyReceived);
            assert_eq!(
                failure.kind(),
                IfsFailureKind::HostRefused { return_code: 5 }
            );
            assert!(failure.expose_response().is_some());
        } else {
            assert_eq!(failure.delivery(), Delivery::PossiblySent);
            assert!(failure.expose_response().is_none());
            if mode == 5 {
                assert!(matches!(failure.kind(), IfsFailureKind::Transport(e)
                    if e.kind() == ClientErrorKind::CorrelationMismatch));
            } else {
                assert!(matches!(failure.kind(), IfsFailureKind::InvalidResponse(_)));
            }
        }
    }
}

#[tokio::test]
async fn oversized_prefix_is_rejected_before_a_file_body_arrives() {
    let (conn, mut peer) =
        connected(Service::File, 0x70501, WireLimits::new(64, 4, 4).unwrap()).await;
    let host = async {
        request(&mut peer, 16, &[1200, 13488, 61952]).await;
        let mut hypothetical = [0; 20];
        hypothetical[0..4].copy_from_slice(&65_u32.to_be_bytes());
        hypothetical[6..8].copy_from_slice(&0xe002_u16.to_be_bytes());
        hypothetical[12..16].copy_from_slice(&1_u32.to_be_bytes());
        hypothetical[16..18].copy_from_slice(&10_u16.to_be_bytes());
        hypothetical[18..20].copy_from_slice(&0x8009_u16.to_be_bytes());
        peer.write_all(&hypothetical).await.unwrap();
        closed(&mut peer).await;
    };
    let (result, ()) = tokio::join!(IfsClient::open(conn, IfsOptions::default()), host);
    assert!(
        matches!(result.unwrap_err().kind(), IfsFailureKind::Transport(e)
        if e.kind() == ClientErrorKind::Limit)
    );
}

#[tokio::test]
async fn exchange_deadline_and_cancellation_drop_the_authentication_socket() {
    assert!(IfsOptions::default().with_timeout(Duration::ZERO).is_err());
    assert!(
        IfsOptions::default()
            .with_timeout(Duration::from_secs(31))
            .is_err()
    );
    let (conn, mut peer) = connected(Service::File, 0x70501, WireLimits::default()).await;
    let options = IfsOptions::default()
        .with_timeout(Duration::from_millis(400))
        .unwrap();
    let host = async {
        request(&mut peer, 16, &[1200, 13488, 61952]).await;
        closed(&mut peer).await;
    };
    let (result, ()) = tokio::join!(IfsClient::open(conn, options), host);
    assert!(
        matches!(result.unwrap_err().kind(), IfsFailureKind::Transport(e)
        if e.kind() == ClientErrorKind::Timeout && e.delivery() == Delivery::PossiblySent)
    );

    let (conn, mut peer) = connected(Service::File, 0x70501, WireLimits::default()).await;
    {
        let open = IfsClient::open(conn, IfsOptions::default());
        tokio::pin!(open);
        tokio::select! {
            _ = request(&mut peer, 16, &[1200, 13488, 61952]) => {}
            result = &mut open => panic!("attributes returned before a reply: {result:?}"),
        }
    }
    closed(&mut peer).await;
}
