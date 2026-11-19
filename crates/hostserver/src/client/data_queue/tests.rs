//! A fixed peer validates exchange ownership independently of the service request builder.
use super::*;
use crate::{
    client::{ClientErrorKind, PreparedContext, transport::Stream},
    handshake::{Service, decode_start_service},
    limits::WireLimits,
    program::names::ObjectName,
    wire::{HeaderFields, encode_frame},
};
use std::{net::Ipv4Addr, sync::Arc};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

const NORMAL: [u8; 10] = [0xf0, 0, 0xe5, 0xf7, 0xd9, 0xf5, 0xd4, 0xf0, 0, 0];

pub(super) async fn connected(service: Service, limits: WireLimits) -> (Connection, TcpStream) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let local = TcpStream::connect(listener.local_addr().unwrap())
        .await
        .unwrap();
    let (peer, _) = listener.accept().await.unwrap();
    let start = encode_frame(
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
    .unwrap();
    let metadata = decode_start_service(start, service, 0, WireLimits::default()).unwrap();
    let framed = FramedConnection::new(Stream::Plain(local), service.server_id(), limits);
    let connection = Connection::new(
        framed,
        service,
        Ipv4Addr::LOCALHOST.into(),
        metadata,
        0x70500,
        Duration::from_secs(2),
        Arc::new(PreparedContext),
    );
    (connection, peer)
}

async fn request(peer: &mut TcpStream) {
    let mut bytes = [0; 26];
    tokio::time::timeout(Duration::from_secs(3), peer.read_exact(&mut bytes))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        bytes,
        [
            0, 0, 0, 26, 0, 0, 0xe0, 7, 0, 0, 0, 0, 0, 0, 0, 1, 0, 6, 0, 0, 0, 0, 0, 1, 0, 0,
        ]
    );
}

async fn reply(peer: &mut TcpStream, fields: HeaderFields, fixed: &[u8], cps: &[(u16, &[u8])]) {
    let bytes = encode_frame(fields, fixed, cps, WireLimits::default()).unwrap();
    peer.write_all(bytes.expose()).await.unwrap();
}

async fn closed(peer: &mut TcpStream) {
    let mut one = [0];
    let outcome = tokio::time::timeout(Duration::from_secs(3), peer.read(&mut one))
        .await
        .unwrap();
    assert!(matches!(outcome, Ok(0)) || outcome.is_err());
}

fn fields() -> HeaderFields {
    HeaderFields {
        attributes: 0,
        server_id: 0xe007,
        instance: 0,
        correlation: 1,
        request_id: 0x8000,
    }
}

async fn bootstrap(peer: &mut TcpStream) {
    request(peer).await;
    reply(peer, fields(), &NORMAL, &[]).await;
}

#[tokio::test]
async fn authenticated_exchange_records_level_release_and_effective_frame_limit() {
    for (frame_cap, expected) in [(262144, 65536), (1024, 1024)] {
        let limits = WireLimits::new(frame_cap, 16, 4).unwrap();
        let (connection, mut peer) = connected(Service::DataQueue, limits).await;
        let host = tokio::spawn(async move {
            bootstrap(&mut peer).await;
            closed(&mut peer).await;
        });
        let options = DataQueueOptions::new(273)
            .unwrap()
            .with_timeout(Duration::from_secs(8))
            .unwrap();
        let client = DataQueueClient::open(connection, options).await.unwrap();
        let metadata = client.metadata();
        assert_eq!(metadata.datastream_level(), 0);
        assert_eq!(
            metadata.release(),
            DataQueueRelease {
                version: 7,
                release: 5,
                modification: 0
            }
        );
        assert_eq!(metadata.name_ccsid(), 273);
        assert_eq!(metadata.frame_bytes(), expected);
        assert_eq!(metadata.operation_timeout(), Duration::from_secs(8));
        assert!(client.is_open());
        client.close().await.unwrap();
        host.await.unwrap();
    }
}

#[tokio::test]
async fn wrong_service_or_insufficient_frame_ceiling_closes_before_exchange() {
    for (service, minimum) in [(Service::File, 256), (Service::DataQueue, 29)] {
        let limits = WireLimits::new(minimum, 16, 4).unwrap();
        let (connection, mut peer) = connected(service, limits).await;
        let error = DataQueueClient::open(connection, DataQueueOptions::new(37).unwrap())
            .await
            .unwrap_err();
        assert_eq!(error.stage(), DataQueueStage::Exchange);
        assert_eq!(error.delivery(), Delivery::NotSent);
        assert!(
            matches!(error.kind(), DataQueueFailureKind::Transport(error) if error.kind() == ClientErrorKind::InvalidConfig)
        );
        closed(&mut peer).await;
    }
    assert!(DataQueueOptions::new(1208).is_err());
    assert!(DataQueueOptions::new(65535).is_err());
    assert!(
        DataQueueOptions::new(273)
            .unwrap()
            .with_timeout(Duration::ZERO)
            .is_err()
    );
    assert!(
        DataQueueOptions::new(273)
            .unwrap()
            .with_timeout(Duration::from_secs(301))
            .is_err()
    );
}

#[tokio::test]
async fn unexpected_exchange_shapes_and_affinity_are_not_published() {
    for case in 0..8 {
        let (connection, mut peer) = connected(Service::DataQueue, WireLimits::default()).await;
        let host = tokio::spawn(async move {
            request(&mut peer).await;
            let mut fields = fields();
            let mut fixed = NORMAL;
            match case {
                0 => fields.correlation = 3,
                1 => fields.server_id = Service::File.server_id(),
                2 => fields.instance = 1,
                3 => fields.request_id = 0x8001,
                4 => fixed[9] = 1,
                5 => fixed[0] = 0,
                6 => fixed[2] = 0x40,
                _ => {}
            }
            let cps = [(0x5000, b"test".as_slice())];
            reply(
                &mut peer,
                fields,
                &fixed,
                if case == 7 { &cps } else { &[] },
            )
            .await;
            closed(&mut peer).await;
        });
        let error = DataQueueClient::open(connection, DataQueueOptions::new(273).unwrap())
            .await
            .unwrap_err();
        assert_eq!(error.delivery(), Delivery::PossiblySent);
        if case == 4 {
            assert!(
                matches!(error.kind(), DataQueueFailureKind::InvalidResponse(error) if error.kind()==E::UnsupportedLevel)
            );
        }
        host.await.unwrap();
    }
}

#[tokio::test]
async fn physical_reply_limit_rejects_prefix_without_waiting_for_the_body() {
    let (connection, mut peer) = connected(Service::DataQueue, WireLimits::default()).await;
    let host = tokio::spawn(async move {
        request(&mut peer).await;
        let mut header = [0; 20];
        header[..4].copy_from_slice(&(65_537_u32.to_be_bytes()));
        header[6..8].copy_from_slice(&0xe007_u16.to_be_bytes());
        header[12..16].copy_from_slice(&1_u32.to_be_bytes());
        header[16..18].copy_from_slice(&10_u16.to_be_bytes());
        header[18..20].copy_from_slice(&0x8000_u16.to_be_bytes());
        peer.write_all(&header).await.unwrap();
        closed(&mut peer).await;
    });
    let error = DataQueueClient::open(connection, DataQueueOptions::new(273).unwrap())
        .await
        .unwrap_err();
    assert!(
        matches!(error.kind(), DataQueueFailureKind::Transport(error) if error.kind()==ClientErrorKind::Limit)
    );
    host.await.unwrap();
}

#[tokio::test]
async fn exchange_timeout_and_cancellation_drop_the_owned_socket() {
    let (connection, mut peer) = connected(Service::DataQueue, WireLimits::default()).await;
    let options = DataQueueOptions::new(273)
        .unwrap()
        .with_timeout(Duration::from_millis(400))
        .unwrap();
    let host = async {
        request(&mut peer).await;
        closed(&mut peer).await;
    };
    let (outcome, ()) = tokio::join!(DataQueueClient::open(connection, options), host);
    assert!(
        matches!(outcome.unwrap_err().kind(), DataQueueFailureKind::Transport(error)
        if error.kind()==ClientErrorKind::Timeout && error.delivery()==Delivery::PossiblySent)
    );

    let (connection, mut peer) = connected(Service::DataQueue, WireLimits::default()).await;
    {
        let open = DataQueueClient::open(connection, DataQueueOptions::new(273).unwrap());
        tokio::pin!(open);
        tokio::select! {
            _ = request(&mut peer) => {},
            result = &mut open => panic!("service returned before the reply: {result:?}"),
        }
    }
    closed(&mut peer).await;
}

fn target() -> DataQueueName {
    DataQueueName::new(
        ObjectName::new("LIB").unwrap(),
        ObjectName::new("QUEUE").unwrap(),
    )
}

async fn open(connection: Connection) -> DataQueueClient {
    DataQueueClient::open(connection, DataQueueOptions::new(273).unwrap())
        .await
        .unwrap()
}

mod attributes;
mod entry;
mod mutation;
