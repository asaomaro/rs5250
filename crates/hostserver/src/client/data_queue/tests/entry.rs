use super::*;
use crate::data_queue::{DataQueueKey, DataQueueSearch};

async fn read_request(
    peer: &mut TcpStream,
    correlation: u8,
    peek: bool,
    wait: i32,
    selection: Option<([u8; 2], &[u8])>,
) {
    let len = selection.map_or(48, |(_, key)| 54 + key.len());
    let mut actual = vec![0; len];
    tokio::time::timeout(Duration::from_secs(3), peer.read_exact(&mut actual))
        .await
        .unwrap()
        .unwrap();
    let mut expected = Vec::from([
        0,
        0,
        (len >> 8) as u8,
        len as u8,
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
        28,
        0,
        2,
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
    let (search, key) = selection.unwrap_or(([0, 0], &[]));
    expected.push(if selection.is_some() { 0xf1 } else { 0xf0 });
    expected.extend(search);
    expected.extend(wait.to_be_bytes());
    expected.push(if peek { 0xf1 } else { 0xf0 });
    if selection.is_some() {
        expected.extend(((key.len() + 6) as u32).to_be_bytes());
        expected.extend([0x50, 0x02]);
        expected.extend(key);
    }
    assert_eq!(actual, expected);
}

fn read_fields(correlation: u32, request_id: u16) -> HeaderFields {
    HeaderFields {
        correlation,
        request_id,
        ..fields()
    }
}

fn body_template(keyed: bool, sender: Option<&[u8]>) -> [u8; 38] {
    let mut fixed = [0x40; 38];
    fixed[0] = if keyed { 0xf1 } else { 0xf0 };
    if let Some(sender) = sender {
        fixed[2..2 + sender.len()].copy_from_slice(sender);
    }
    fixed
}

#[tokio::test]
async fn non_consuming_peek_and_receive_distinguish_a_zero_byte_entry_from_empty() {
    let (connection, mut peer) = connected(Service::DataQueue, WireLimits::default()).await;
    let host = tokio::spawn(async move {
        bootstrap(&mut peer).await;
        read_request(&mut peer, 2, true, 0, None).await;
        reply(
            &mut peer,
            read_fields(2, 0x8003),
            &body_template(false, None),
            &[(0x5001, b"")],
        )
        .await;
        read_request(&mut peer, 3, false, 11, None).await;
        reply(
            &mut peer,
            read_fields(3, 0x8003),
            &body_template(false, Some(b"fixture-sender")),
            &[(0x5001, b"fixture-body")],
        )
        .await;
        read_request(&mut peer, 4, true, 0, None).await;
        reply(&mut peer, read_fields(4, 0x8002), &[0xf0, 6], &[]).await;
        closed(&mut peer).await;
    });
    let mut client = open(connection).await;
    let name = target();
    let result = client
        .peek(&name, DataQueueSelector::Unkeyed, DataQueueWait::IMMEDIATE)
        .await
        .unwrap();
    let DataQueueRead::Entry(entry) = result else {
        panic!("zero-byte entry lost")
    };
    assert_eq!(entry.expose_body(), b"");
    assert!(entry.expose_key().is_none());
    assert!(entry.expose_sender().is_none());

    let result = client
        .receive(
            &name,
            DataQueueSelector::Unkeyed,
            DataQueueWait::seconds(11).unwrap(),
        )
        .await
        .unwrap();
    let DataQueueRead::Entry(entry) = result else {
        panic!("missing consumed entry")
    };
    assert_eq!(entry.expose_body(), b"fixture-body");
    assert_eq!(&entry.expose_sender().unwrap()[..14], b"fixture-sender");
    assert!(!format!("{entry:?}").contains("fixture"));
    assert!(entry.expose_key().is_none());

    let result = client
        .peek(&name, DataQueueSelector::Unkeyed, DataQueueWait::IMMEDIATE)
        .await
        .unwrap();
    assert!(matches!(result, DataQueueRead::Empty));
    assert!(client.is_open());
    client.close().await.unwrap();
    host.await.unwrap();
}

#[tokio::test]
async fn keyed_search_preserves_literal_wait_and_key_and_accepts_maximum_reply() {
    let searches = [
        (DataQueueSearch::Equal, [0xc5, 0xd8]),
        (DataQueueSearch::NotEqual, [0xd5, 0xc5]),
        (DataQueueSearch::LessThan, [0xd3, 0xe3]),
        (DataQueueSearch::LessOrEqual, [0xd3, 0xc5]),
        (DataQueueSearch::GreaterThan, [0xc7, 0xe3]),
        (DataQueueSearch::GreaterOrEqual, [0xc7, 0xc5]),
    ];
    let short_key = [0, 0xf1, 0x40];
    let long_key = [0x7e; 256];
    let (connection, mut peer) = connected(Service::DataQueue, WireLimits::default()).await;
    let host = tokio::spawn(async move {
        bootstrap(&mut peer).await;
        for (index, (_, search_bytes)) in searches.into_iter().enumerate() {
            let correlation = index as u8 + 2;
            let key = if index == 5 {
                long_key.as_slice()
            } else {
                short_key.as_slice()
            };
            let wait = match index {
                0 => -1,
                5 => i32::MAX,
                _ => 0,
            };
            read_request(
                &mut peer,
                correlation,
                true,
                wait,
                Some((search_bytes, key)),
            )
            .await;
            if index == 5 {
                let payload = vec![0x6b; 64_512];
                reply(
                    &mut peer,
                    read_fields(correlation.into(), 0x8003),
                    &body_template(true, None),
                    &[(0x5002, &long_key), (0x5001, &payload)],
                )
                .await;
            } else {
                reply(
                    &mut peer,
                    read_fields(correlation.into(), 0x8002),
                    &[0xf0, 6],
                    &[],
                )
                .await;
            }
        }
        closed(&mut peer).await;
    });
    let mut client = open(connection).await;
    let short_key = DataQueueKey::new(SecretBytes::new(short_key.to_vec())).unwrap();
    let long_key = DataQueueKey::new(SecretBytes::new(long_key.to_vec())).unwrap();
    let name = target();
    for (index, (search, _)) in searches.into_iter().enumerate() {
        let key = if index == 5 { &long_key } else { &short_key };
        let wait = match index {
            0 => DataQueueWait::HOST_UNTIL_ENTRY,
            5 => DataQueueWait::seconds(i32::MAX as u32).unwrap(),
            _ => DataQueueWait::IMMEDIATE,
        };
        let outcome = client
            .peek(&name, DataQueueSelector::Keyed { search, key }, wait)
            .await
            .unwrap();
        if index == 5 {
            let DataQueueRead::Entry(entry) = outcome else {
                panic!("missing keyed entry")
            };
            assert_eq!(entry.expose_body(), [0x6b; 64_512].as_slice());
            assert_eq!(entry.expose_key(), Some(long_key.expose()));
            assert!(entry.expose_sender().is_none());
        } else {
            assert!(matches!(outcome, DataQueueRead::Empty));
        }
    }
    let key = DataQueueKey::new(SecretBytes::new(b"diagnostic-key".to_vec())).unwrap();
    let selection = DataQueueSelector::Keyed {
        search: DataQueueSearch::Equal,
        key: &key,
    };
    assert!(!format!("{selection:?}").contains("diagnostic-key"));
    client.close().await.unwrap();
    host.await.unwrap();
}

#[test]
fn invalid_key_and_wait_limits_are_rejected_by_value_constructors() {
    for size in [0, 257] {
        assert_eq!(
            DataQueueKey::new(SecretBytes::new(vec![0; size]))
                .unwrap_err()
                .kind(),
            E::InvalidLength
        );
    }
    for wait in [0, i32::MAX as u32 + 1, u32::MAX] {
        assert_eq!(
            DataQueueWait::seconds(wait).unwrap_err().kind(),
            E::InvalidLimit
        );
    }
}

#[tokio::test]
async fn malformed_entry_cannot_confirm_the_effect_of_a_consume() {
    for case in 0..12 {
        let (connection, mut peer) = connected(Service::DataQueue, WireLimits::default()).await;
        let host = tokio::spawn(async move {
            bootstrap(&mut peer).await;
            let keyed = (6..=9).contains(&case);
            let selection = keyed.then_some(([0xc5, 0xd8], b"k".as_slice()));
            read_request(&mut peer, 2, false, 0, selection).await;
            let fixed = body_template(if case == 2 { !keyed } else { keyed }, None);
            let oversized = vec![0x6b; 64_513];
            let oversized_key = [0x6b; 257];
            let fixed = if case == 1 { &fixed[..37] } else { &fixed };
            let parameters: &[(u16, &[u8])] = match case {
                0 | 6 => &[(0x5002, b"key")],
                3 => &[(0x5001, b"a"), (0x5001, b"b")],
                4 => &[(0x5001, b"a"), (0x5000, b"unknown")],
                5 => &[(0x5001, b"a"), (0x5002, b"k")],
                7 => &[(0x5001, b"a"), (0x5002, b"")],
                8 => &[(0x5001, b"a"), (0x5002, &oversized_key)],
                10 => &[(0x5001, &oversized)],
                _ => &[(0x5001, b"a")],
            };
            if case == 11 {
                reply(
                    &mut peer,
                    read_fields(2, 0x8002),
                    &[0xf0, 6],
                    &[(0x5000, b"contradiction")],
                )
                .await;
            } else {
                reply(&mut peer, read_fields(2, 0x8003), fixed, parameters).await;
            }
            closed(&mut peer).await;
        });
        let mut client = open(connection).await;
        let key = DataQueueKey::new(SecretBytes::new(b"k".to_vec())).unwrap();
        let selection = if (6..=9).contains(&case) {
            DataQueueSelector::Keyed {
                search: DataQueueSearch::Equal,
                key: &key,
            }
        } else {
            DataQueueSelector::Unkeyed
        };
        let error = client
            .receive(&target(), selection, DataQueueWait::IMMEDIATE)
            .await
            .unwrap_err();
        assert_eq!(error.stage(), DataQueueStage::Receive);
        assert_eq!(error.delivery(), Delivery::PossiblySent);
        assert!(
            matches!(error.kind(), DataQueueFailureKind::InvalidResponse(_)),
            "case {case}: {error:?}"
        );
        assert!(!client.is_open());
        host.await.unwrap();
    }
}

#[tokio::test]
async fn mode_refusal_requires_the_diagnostic_to_match_the_requested_key_mode() {
    let for_keyed = [0xc3, 0xd7, 0xc6, 0xf9, 0xf5, 0xf0, 0xf2];
    let for_unkeyed = [0xc3, 0xd7, 0xc6, 0xf9, 0xf5, 0xf0, 0xf6];
    for case in 0..4 {
        let keyed = case % 2 == 0;
        let matches = case < 2;
        let diagnostic = if keyed == matches {
            for_keyed
        } else {
            for_unkeyed
        };
        let (connection, mut peer) = connected(Service::DataQueue, WireLimits::default()).await;
        let host = tokio::spawn(async move {
            bootstrap(&mut peer).await;
            let key = keyed.then_some(([0xc5, 0xd8], b"k".as_slice()));
            read_request(&mut peer, 2, true, 0, key).await;
            reply(
                &mut peer,
                read_fields(2, 0x8002),
                &[0xf0, 1],
                &[(0x5000, &diagnostic)],
            )
            .await;
            if matches {
                read_request(&mut peer, 3, true, 0, key).await;
                reply(&mut peer, read_fields(3, 0x8002), &[0xf0, 6], &[]).await;
            }
            closed(&mut peer).await;
        });
        let mut client = open(connection).await;
        let name = target();
        let key = DataQueueKey::new(SecretBytes::new(b"k".to_vec())).unwrap();
        let selection = if keyed {
            DataQueueSelector::Keyed {
                search: DataQueueSearch::Equal,
                key: &key,
            }
        } else {
            DataQueueSelector::Unkeyed
        };
        let error = client
            .peek(&name, selection, DataQueueWait::IMMEDIATE)
            .await
            .unwrap_err();
        assert_eq!(error.delivery(), Delivery::ReplyReceived);
        let expected = if matches {
            DataQueueFailureKind::HostRefused {
                return_code: 0xf001,
                reason: DataQueueRefusal::QueueTypeMismatch,
            }
        } else {
            DataQueueFailureKind::UnconfirmedStatus {
                return_code: 0xf001,
            }
        };
        assert_eq!(error.kind(), expected);
        assert_eq!(client.is_open(), matches);
        if matches {
            assert!(matches!(
                client
                    .peek(&name, selection, DataQueueWait::IMMEDIATE)
                    .await
                    .unwrap(),
                DataQueueRead::Empty
            ));
            client.close().await.unwrap();
        }
        host.await.unwrap();
    }
}

#[tokio::test]
async fn pending_consume_timeout_and_cancellation_do_not_resend() {
    for cancel in [false, true] {
        let (connection, mut peer) = connected(Service::DataQueue, WireLimits::default()).await;
        let options = DataQueueOptions::new(273)
            .unwrap()
            .with_timeout(Duration::from_millis(400))
            .unwrap();
        let (opened, ()) = tokio::join!(
            DataQueueClient::open(connection, options),
            bootstrap(&mut peer)
        );
        let mut client = opened.unwrap();
        let name = target();
        let selection = DataQueueSelector::Unkeyed;
        let wait = DataQueueWait::HOST_UNTIL_ENTRY;
        if cancel {
            let receive = client.receive(&name, selection, wait);
            tokio::pin!(receive);
            tokio::select! {
                _ = read_request(&mut peer, 2, false, -1, None) => {},
                result = &mut receive => panic!("consume returned before a reply: {result:?}"),
            }
        } else {
            let host = async {
                read_request(&mut peer, 2, false, -1, None).await;
                closed(&mut peer).await;
            };
            let (outcome, ()) = tokio::join!(client.receive(&name, selection, wait), host);
            let error = outcome.unwrap_err();
            assert_eq!(error.stage(), DataQueueStage::Receive);
            assert_eq!(error.delivery(), Delivery::PossiblySent);
            assert!(
                matches!(error.kind(), DataQueueFailureKind::Transport(error)
                if error.kind() == ClientErrorKind::Timeout)
            );
        }
        assert!(!client.is_open());
        let retry = client
            .receive(&name, selection, DataQueueWait::IMMEDIATE)
            .await
            .unwrap_err();
        assert_eq!(retry.delivery(), Delivery::NotSent);
        if cancel {
            closed(&mut peer).await;
        }
    }
}
