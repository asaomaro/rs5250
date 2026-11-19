use super::*;
use crate::{data_queue::DataQueueOrder, program::names::ObjectName};

fn target() -> DataQueueName {
    DataQueueName::new(
        ObjectName::new("LIB").unwrap(),
        ObjectName::new("QUEUE").unwrap(),
    )
}

async fn attribute_request(peer: &mut TcpStream, correlation: u8) {
    let mut actual = [0; 40];
    tokio::time::timeout(Duration::from_secs(3), peer.read_exact(&mut actual))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        actual,
        [
            0,
            0,
            0,
            40,
            0,
            0,
            0xe0,
            7,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            correlation,
            0,
            20,
            0,
            1,
            0xd8,
            0xe4,
            0xc5,
            0xe4,
            0xc5,
            0x40,
            0x40,
            0x40,
            0x40,
            0x40,
            0xd3,
            0xc9,
            0xc2,
            0x40,
            0x40,
            0x40,
            0x40,
            0x40,
            0x40,
            0x40,
        ]
    );
}

fn attribute_fields(correlation: u32, request_id: u16) -> HeaderFields {
    HeaderFields {
        correlation,
        request_id,
        ..fields()
    }
}

fn normal(order: u8, key_bytes: u16, maximum: u32) -> [u8; 61] {
    let mut value = [0x40; 61];
    value[2..6].copy_from_slice(&maximum.to_be_bytes());
    value[6] = 0xf1;
    value[7] = 0xf0 | order;
    value[8..10].copy_from_slice(&key_bytes.to_be_bytes());
    value[10] = 0xf0;
    value[11..17].copy_from_slice(b"SECRET");
    value
}

async fn open(connection: Connection) -> DataQueueClient {
    DataQueueClient::open(connection, DataQueueOptions::new(273).unwrap())
        .await
        .unwrap()
}

#[tokio::test]
async fn attributes_validate_typed_values_and_keep_description_private() {
    let cases = [
        (0, 0, 1, DataQueueOrder::Fifo),
        (1, 0, 64_512, DataQueueOrder::Lifo),
        (2, 1, 80, DataQueueOrder::Keyed { key_bytes: 1 }),
        (2, 256, 81, DataQueueOrder::Keyed { key_bytes: 256 }),
    ];
    let (connection, mut peer) = connected(Service::DataQueue, WireLimits::default()).await;
    let host = tokio::spawn(async move {
        bootstrap(&mut peer).await;
        for (index, (order, key, length, _)) in cases.into_iter().enumerate() {
            let correlation = index as u8 + 2;
            attribute_request(&mut peer, correlation).await;
            let mut body = normal(order, key, length);
            if index % 2 == 1 {
                body[6] = 0xf0;
                body[10] = 0xf1;
            }
            reply(
                &mut peer,
                attribute_fields(correlation.into(), 0x8001),
                &body,
                &[],
            )
            .await;
        }
        closed(&mut peer).await;
    });
    let mut client = open(connection).await;
    for (index, (_, _, length, order)) in cases.into_iter().enumerate() {
        let attrs = client.attributes(&target()).await.unwrap();
        assert_eq!(attrs.order(), order);
        assert_eq!(attrs.maximum_entry_bytes(), length);
        assert_eq!(attrs.saves_sender(), index % 2 == 0);
        assert_eq!(attrs.forces_storage(), index % 2 == 1);
        assert_eq!(&attrs.expose_description()[..6], b"SECRET");
        assert!(!format!("{attrs:?}").contains("SECRET"));
        assert!(client.is_open());
    }
    client.close().await.unwrap();
    host.await.unwrap();
}

#[tokio::test]
async fn malformed_attributes_or_affinity_retire_the_conversation() {
    for case in 0..11 {
        let (connection, mut peer) = connected(Service::DataQueue, WireLimits::default()).await;
        let host = tokio::spawn(async move {
            bootstrap(&mut peer).await;
            attribute_request(&mut peer, 2).await;
            let mut header = attribute_fields(2, 0x8001);
            let mut body = match case {
                0 => normal(0, 0, 0),
                1 => normal(0, 0, 64_513),
                2 => normal(1, 1, 8),
                3 => normal(2, 0, 8),
                4 => normal(2, 257, 8),
                5 => normal(3, 0, 8),
                _ => normal(0, 0, 8),
            };
            let mut size = body.len();
            match case {
                6 => body[6] = 0,
                7 => body[10] = 0,
                8 => size -= 1,
                9 => header.correlation = 3,
                _ => {}
            }
            let params = [(0x5000, b"abcdefg".as_slice())];
            let params = if case == 10 { params.as_slice() } else { &[] };
            reply(&mut peer, header, &body[..size], params).await;
            closed(&mut peer).await;
        });
        let mut client = open(connection).await;
        let error = client.attributes(&target()).await.unwrap_err();
        assert_eq!(error.stage(), DataQueueStage::Attributes);
        assert_eq!(error.delivery(), Delivery::PossiblySent);
        if case == 9 {
            assert!(matches!(
                error.kind(),
                DataQueueFailureKind::Transport(error)
                    if error.kind() == ClientErrorKind::CorrelationMismatch
            ));
        } else {
            assert!(matches!(
                error.kind(),
                DataQueueFailureKind::InvalidResponse(_)
            ));
        }
        assert!(error.expose_response().is_none());
        assert!(!client.is_open());
        host.await.unwrap();
    }
}

// The independent fixture uses literal EBCDIC CPF identifiers in the diagnostic data.
const QUEUE_ABSENT: &[u8] = &[0xc3, 0xd7, 0xc6, 0xf9, 0xf8, 0xf0, 0xf1];
const LIBRARY_ABSENT: &[u8] = &[0xc3, 0xd7, 0xc6, 0xf9, 0xf8, 0xf1, 0xf0];
const NO_AUTHORITY: &[u8] = &[0xc3, 0xd7, 0xc6, 0xf2, 0xf1, 0xf8, 0xf9];
const ALREADY_EXISTS: &[u8] = &[0xc3, 0xd7, 0xc6, 0xf9, 0xf8, 0xf7, 0xf0];
const KEY_MODE: &[u8] = &[0xc3, 0xd7, 0xc6, 0xf9, 0xf5, 0xf0, 0xf2];

#[tokio::test]
async fn matched_business_refusals_preserve_the_socket_without_exposing_diagnostics() {
    let cases = [
        (QUEUE_ABSENT, DataQueueRefusal::QueueNotFound),
        (LIBRARY_ABSENT, DataQueueRefusal::LibraryNotFound),
        (NO_AUTHORITY, DataQueueRefusal::Authority),
    ];
    let (connection, mut peer) = connected(Service::DataQueue, WireLimits::default()).await;
    let host = tokio::spawn(async move {
        bootstrap(&mut peer).await;
        for (index, (cpf, _)) in cases.into_iter().enumerate() {
            let correlation = index as u8 + 2;
            attribute_request(&mut peer, correlation).await;
            let diagnostic = [cpf, b"SECRET"].concat();
            reply(
                &mut peer,
                attribute_fields(correlation.into(), 0x8002),
                &[0xf0, 1],
                &[(0x5000, &diagnostic)],
            )
            .await;
        }
        attribute_request(&mut peer, 5).await;
        reply(
            &mut peer,
            attribute_fields(5, 0x8001),
            &normal(0, 0, 8),
            &[],
        )
        .await;
        closed(&mut peer).await;
    });
    let mut client = open(connection).await;
    for (cpf, reason) in cases {
        let error = client.attributes(&target()).await.unwrap_err();
        assert_eq!(
            error.kind(),
            DataQueueFailureKind::HostRefused {
                return_code: 0xf001,
                reason
            }
        );
        assert_eq!(error.delivery(), Delivery::ReplyReceived);
        assert!(
            error
                .expose_response()
                .unwrap()
                .ends_with(&[cpf, b"SECRET"].concat())
        );
        assert!(!format!("{error:?} {error}").contains("SECRET"));
        assert!(client.is_open());
    }
    assert_eq!(
        client.attributes(&target()).await.unwrap().order(),
        DataQueueOrder::Fifo
    );
    client.close().await.unwrap();
    host.await.unwrap();
}

#[tokio::test]
async fn unclassified_or_wrong_stage_common_replies_retire_the_socket() {
    let displaced = [b"0000000".as_slice(), QUEUE_ABSENT].concat();
    let cases = [
        (0xf001_u16, Some(displaced.as_slice())),
        (0xf001, None),
        (0xf001, Some(ALREADY_EXISTS)),
        (0xf001, Some(KEY_MODE)),
        (0xf002, Some(KEY_MODE)),
        (0xf003, None),
        (0xf007, None),
        (0xf008, None),
        (0xf00d, None),
        (0xffff, None),
        (0xf000, None),
        (0xf006, None),
    ];
    for (status, diagnostic) in cases {
        let (connection, mut peer) = connected(Service::DataQueue, WireLimits::default()).await;
        let host = async {
            bootstrap(&mut peer).await;
            attribute_request(&mut peer, 2).await;
            let params = diagnostic.map(|value| (0x5000, value));
            reply(
                &mut peer,
                attribute_fields(2, 0x8002),
                &status.to_be_bytes(),
                params.as_slice(),
            )
            .await;
            closed(&mut peer).await;
        };
        let caller = async {
            let mut client = open(connection).await;
            let error = client.attributes(&target()).await.unwrap_err();
            assert_eq!(
                error.kind(),
                DataQueueFailureKind::UnconfirmedStatus {
                    return_code: status
                }
            );
            assert_eq!(error.delivery(), Delivery::ReplyReceived);
            assert!(!client.is_open());
        };
        tokio::join!(host, caller);
    }
}

#[tokio::test]
async fn malformed_diagnostic_never_validates_a_business_refusal() {
    let cases = [
        vec![(0x5001, QUEUE_ABSENT)],
        vec![(0x5000, &QUEUE_ABSENT[..6])],
        vec![(0x5000, QUEUE_ABSENT), (0x5000, NO_AUTHORITY)],
    ];
    for params in cases {
        let (connection, mut peer) = connected(Service::DataQueue, WireLimits::default()).await;
        let host = tokio::spawn(async move {
            bootstrap(&mut peer).await;
            attribute_request(&mut peer, 2).await;
            reply(&mut peer, attribute_fields(2, 0x8002), &[0xf0, 1], &params).await;
            closed(&mut peer).await;
        });
        let mut client = open(connection).await;
        let error = client.attributes(&target()).await.unwrap_err();
        assert!(
            matches!(error.kind(), DataQueueFailureKind::InvalidResponse(error) if error.kind() == E::InvalidDiagnostic)
        );
        assert_eq!(error.delivery(), Delivery::PossiblySent);
        assert!(error.expose_response().is_none());
        assert!(!client.is_open());
        host.await.unwrap();
    }
}

#[tokio::test]
async fn common_reply_to_exchange_never_publishes_a_client() {
    let (connection, mut peer) = connected(Service::DataQueue, WireLimits::default()).await;
    let host = tokio::spawn(async move {
        request(&mut peer).await;
        reply(&mut peer, attribute_fields(1, 0x8002), &[0xf0, 9], &[]).await;
        closed(&mut peer).await;
    });
    let error = DataQueueClient::open(connection, DataQueueOptions::new(273).unwrap())
        .await
        .unwrap_err();
    assert_eq!(error.stage(), DataQueueStage::Exchange);
    assert_eq!(error.delivery(), Delivery::ReplyReceived);
    assert_eq!(
        error.kind(),
        DataQueueFailureKind::HostRefused {
            return_code: 0xf009,
            reason: DataQueueRefusal::ExitRejected,
        }
    );
    host.await.unwrap();
}

#[tokio::test]
async fn attribute_request_over_the_local_ceiling_sends_nothing_and_keeps_the_socket() {
    let (connection, mut peer) =
        connected(Service::DataQueue, WireLimits::new(30, 16, 4).unwrap()).await;
    let host = tokio::spawn(async move {
        bootstrap(&mut peer).await;
        closed(&mut peer).await;
    });
    let mut client = open(connection).await;
    let error = client.attributes(&target()).await.unwrap_err();
    assert!(matches!(error.kind(), DataQueueFailureKind::Input(_)));
    assert_eq!(error.delivery(), Delivery::NotSent);
    assert!(client.is_open());
    client.close().await.unwrap();
    host.await.unwrap();
}
