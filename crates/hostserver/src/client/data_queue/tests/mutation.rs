use super::*;
use crate::data_queue::{DataQueueAuthority, DataQueueCreateOptions, DataQueueKey, DataQueueOrder};

async fn mutation_request(
    peer: &mut TcpStream,
    correlation: u8,
    request_id: u8,
    fixed_suffix: &[u8],
    parameters: &[u8],
) {
    let total = 40 + fixed_suffix.len() + parameters.len();
    let mut actual = vec![0; total];
    tokio::time::timeout(Duration::from_secs(3), peer.read_exact(&mut actual))
        .await
        .unwrap()
        .unwrap();
    let mut expected = Vec::from([
        0,
        0,
        (total >> 8) as u8,
        total as u8,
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
        (20 + fixed_suffix.len()) as u8,
        0,
        request_id,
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
    ]);
    expected.extend_from_slice(fixed_suffix);
    expected.extend_from_slice(parameters);
    assert_eq!(actual, expected);
}

fn common_fields(correlation: u32) -> HeaderFields {
    HeaderFields {
        correlation,
        request_id: 0x8002,
        ..fields()
    }
}

async fn acknowledged(peer: &mut TcpStream, correlation: u32) {
    reply(peer, common_fields(correlation), &[0xf0, 0], &[]).await;
}

#[tokio::test]
async fn send_requests_acknowledgment_and_preserves_cp_order_under_wire_limit() {
    let (connection, mut peer) = connected(Service::DataQueue, WireLimits::default()).await;
    let host = tokio::spawn(async move {
        bootstrap(&mut peer).await;
        mutation_request(&mut peer, 2, 5, &[0xf0, 0xf1], &[0, 0, 0, 6, 0x50, 0x01]).await;
        acknowledged(&mut peer, 2).await;

        let body = [0x6b; 64_512];
        let key = [0x7e; 256];
        let mut parameters = Vec::from([0, 0, 0xfc, 0x06, 0x50, 0x01]);
        parameters.extend_from_slice(&body);
        parameters.extend([0, 0, 1, 6, 0x50, 2]);
        parameters.extend_from_slice(&key);
        mutation_request(&mut peer, 3, 5, &[0xf1, 0xf1], &parameters).await;
        acknowledged(&mut peer, 3).await;
        closed(&mut peer).await;
    });
    let mut client = open(connection).await;
    let target = target();
    assert!(matches!(
        client.send(&target, b"", None).await,
        DataQueueMutationOutcome::Acknowledged
    ));
    let key = DataQueueKey::new(SecretBytes::new(vec![0x7e; 256])).unwrap();
    assert!(matches!(
        client.send(&target, &[0x6b; 64_512], Some(&key)).await,
        DataQueueMutationOutcome::Acknowledged
    ));
    client.close().await.unwrap();
    host.await.unwrap();
}

#[tokio::test]
async fn create_encodes_each_authority_order_and_storage_setting() {
    let cases = [
        (
            DataQueueAuthority::All,
            0xf0,
            DataQueueOrder::Fifo,
            0xf0,
            [0, 0],
        ),
        (
            DataQueueAuthority::Change,
            0xf1,
            DataQueueOrder::Lifo,
            0xf1,
            [0, 0],
        ),
        (
            DataQueueAuthority::Exclude,
            0xf2,
            DataQueueOrder::Keyed { key_bytes: 1 },
            0xf2,
            [0, 1],
        ),
        (
            DataQueueAuthority::Use,
            0xf3,
            DataQueueOrder::Keyed { key_bytes: 256 },
            0xf2,
            [1, 0],
        ),
        (
            DataQueueAuthority::LibraryCreateAuthority,
            0xf4,
            DataQueueOrder::Fifo,
            0xf0,
            [0, 0],
        ),
    ];
    let (connection, mut peer) = connected(Service::DataQueue, WireLimits::default()).await;
    let host = tokio::spawn(async move {
        bootstrap(&mut peer).await;
        for (index, (_, authority, _, order, key)) in cases.into_iter().enumerate() {
            let correlation = index as u8 + 2;
            let mut expected = [0x40; 60];
            let (length, saves_sender, forces_storage) = if index == 4 {
                ([0, 0, 0, 1], 0xf0, 0xf0)
            } else {
                ([0, 0, 0xfc, 0x00], 0xf1, 0xf1)
            };
            expected[..4].copy_from_slice(&length);
            expected[4..10].copy_from_slice(&[
                authority,
                saves_sender,
                order,
                key[0],
                key[1],
                forces_storage,
            ]);
            if index == 0 {
                expected[10..].fill(0xc1);
            } else if index != 4 {
                expected[10..13].copy_from_slice(&[0xc1, 0xc2, 0xc3]);
            }
            mutation_request(&mut peer, correlation, 3, &expected, &[]).await;
            acknowledged(&mut peer, correlation.into()).await;
        }
        closed(&mut peer).await;
    });
    let mut client = open(connection).await;
    let target = target();
    let full_description = "A".repeat(50);
    for (index, (authority, _, order, _, _)) in cases.into_iter().enumerate() {
        let options = if index == 4 {
            DataQueueCreateOptions::new(1, order).unwrap()
        } else {
            DataQueueCreateOptions::new(64_512, order)
                .unwrap()
                .with_authority(authority)
                .with_sender_information(true)
                .with_forced_storage(true)
                .with_description(if index == 0 { &full_description } else { "ABC" })
        };
        assert!(!format!("{options:?}").contains("ABC"));
        assert!(matches!(
            client.create(&target, options).await,
            DataQueueMutationOutcome::Acknowledged
        ));
    }
    client.close().await.unwrap();
    host.await.unwrap();
}

#[tokio::test]
async fn deletion_and_both_clear_scopes_only_send_the_selected_request() {
    let (connection, mut peer) = connected(Service::DataQueue, WireLimits::default()).await;
    let host = tokio::spawn(async move {
        bootstrap(&mut peer).await;
        mutation_request(&mut peer, 2, 6, &[0xf0], &[]).await;
        acknowledged(&mut peer, 2).await;
        mutation_request(&mut peer, 3, 6, &[0xf1], &[0, 0, 0, 7, 0x50, 2, 0x7e]).await;
        acknowledged(&mut peer, 3).await;
        mutation_request(&mut peer, 4, 4, &[], &[]).await;
        acknowledged(&mut peer, 4).await;
        closed(&mut peer).await;
    });
    let mut client = open(connection).await;
    let target = target();
    let key = DataQueueKey::new(SecretBytes::new(vec![0x7e])).unwrap();
    assert!(matches!(
        client.clear_all(&target).await,
        DataQueueMutationOutcome::Acknowledged
    ));
    assert!(matches!(
        client.clear_key(&target, &key).await,
        DataQueueMutationOutcome::Acknowledged
    ));
    assert!(matches!(
        client.delete(&target).await,
        DataQueueMutationOutcome::Acknowledged
    ));
    client.close().await.unwrap();
    host.await.unwrap();
}

#[tokio::test]
async fn invalid_payload_description_and_create_dimensions_do_not_send() {
    for (max, order) in [
        (0, DataQueueOrder::Fifo),
        (64_513, DataQueueOrder::Lifo),
        (1, DataQueueOrder::Keyed { key_bytes: 0 }),
        (1, DataQueueOrder::Keyed { key_bytes: 257 }),
    ] {
        assert_eq!(
            DataQueueCreateOptions::new(max, order).unwrap_err().kind(),
            E::InvalidLength
        );
    }
    let (connection, mut peer) = connected(Service::DataQueue, WireLimits::default()).await;
    let host = tokio::spawn(async move {
        bootstrap(&mut peer).await;
        mutation_request(&mut peer, 2, 4, &[], &[]).await;
        acknowledged(&mut peer, 2).await;
        closed(&mut peer).await;
    });
    let mut client = open(connection).await;
    let target = target();
    let result = client.send(&target, &[0; 64_513], None).await;
    let DataQueueMutationOutcome::NotSent(error) = result else {
        panic!("{result:?}")
    };
    assert_eq!(error.stage(), DataQueueStage::Send);
    assert_eq!(error.delivery(), Delivery::NotSent);
    assert!(
        matches!(error.kind(), DataQueueFailureKind::Input(error) if error.kind() == E::InvalidLength)
    );

    for description in ["A".repeat(51), "😀".to_owned()] {
        let options = DataQueueCreateOptions::new(1, DataQueueOrder::Fifo)
            .unwrap()
            .with_description(&description);
        let result = client.create(&target, options).await;
        let DataQueueMutationOutcome::NotSent(error) = result else {
            panic!("{result:?}")
        };
        assert_eq!(error.stage(), DataQueueStage::Create);
        assert_eq!(error.delivery(), Delivery::NotSent);
        assert!(
            matches!(error.kind(), DataQueueFailureKind::Input(error) if error.kind() == E::InvalidField)
        );
    }
    assert!(matches!(
        client.delete(&target).await,
        DataQueueMutationOutcome::Acknowledged
    ));
    client.close().await.unwrap();
    host.await.unwrap();
}

#[tokio::test]
async fn known_create_refusal_is_terminal_and_does_not_replace_the_target() {
    let (connection, mut peer) = connected(Service::DataQueue, WireLimits::default()).await;
    let host = tokio::spawn(async move {
        bootstrap(&mut peer).await;
        let mut fixed = [0x40; 60];
        fixed[..10].copy_from_slice(&[0, 0, 0, 1, 0xf4, 0xf0, 0xf0, 0, 0, 0xf0]);
        mutation_request(&mut peer, 2, 3, &fixed, &[]).await;
        let existing = [0xc3, 0xd7, 0xc6, 0xf9, 0xf8, 0xf7, 0xf0];
        reply(
            &mut peer,
            common_fields(2),
            &[0xf0, 1],
            &[(0x5000, &existing)],
        )
        .await;
        closed(&mut peer).await;
    });
    let mut client = open(connection).await;
    let options = DataQueueCreateOptions::new(1, DataQueueOrder::Fifo).unwrap();
    let result = client.create(&target(), options).await;
    let DataQueueMutationOutcome::Refused(error) = result else {
        panic!("{result:?}")
    };
    assert_eq!(error.stage(), DataQueueStage::Create);
    assert_eq!(error.delivery(), Delivery::ReplyReceived);
    assert_eq!(
        error.kind(),
        DataQueueFailureKind::HostRefused {
            return_code: 0xf001,
            reason: DataQueueRefusal::AlreadyExists,
        }
    );
    assert!(client.is_open());
    client.close().await.unwrap();
    host.await.unwrap();
}

#[tokio::test]
async fn contradictory_wrong_stage_and_lost_replies_cannot_confirm_a_mutation() {
    for case in 0..6 {
        let (connection, mut peer) = connected(Service::DataQueue, WireLimits::default()).await;
        let options = DataQueueOptions::new(273)
            .unwrap()
            .with_timeout(Duration::from_millis(400))
            .unwrap();
        let host = tokio::spawn(async move {
            bootstrap(&mut peer).await;
            mutation_request(&mut peer, 2, 4, &[], &[]).await;
            match case {
                0 => return,
                1 => {
                    reply(
                        &mut peer,
                        common_fields(2),
                        &[0xf0, 0],
                        &[(0x5000, b"unexpected")],
                    )
                    .await
                }
                2 => reply(&mut peer, common_fields(2), &[0xf0, 6], &[]).await,
                3 => reply(&mut peer, common_fields(3), &[0xf0, 0], &[]).await,
                4 => {
                    let fields = HeaderFields {
                        request_id: 0x8003,
                        ..common_fields(2)
                    };
                    reply(&mut peer, fields, &[0xf0, 0], &[]).await;
                }
                _ => {}
            }
            closed(&mut peer).await;
        });
        let mut client = DataQueueClient::open(connection, options).await.unwrap();
        let result = client.delete(&target()).await;
        let DataQueueMutationOutcome::Unknown(error) = result else {
            panic!("{result:?}")
        };
        assert_eq!(error.stage(), DataQueueStage::Delete);
        assert_eq!(
            error.delivery(),
            if case == 2 {
                Delivery::ReplyReceived
            } else {
                Delivery::PossiblySent
            }
        );
        if case == 5 {
            assert!(
                matches!(error.kind(), DataQueueFailureKind::Transport(error) if error.kind() == ClientErrorKind::Timeout)
            );
        }
        assert!(!client.is_open());
        assert!(matches!(
            client.delete(&target()).await,
            DataQueueMutationOutcome::NotSent(_)
        ));
        host.await.unwrap();
    }
}
