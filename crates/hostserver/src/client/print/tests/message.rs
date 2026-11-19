//! Mutating requests are exercised only against a fixed loopback peer.
use super::{
    transfer::{bootstrap, fixture_identity, id, spool_reply},
    *,
};

const FIRST: &[u8] = b"TOKEN_CANARY1";
const SECOND: &[u8] = b"TOKEN_CANARY2";

fn message_payload(kind: &str) -> Vec<u8> {
    values(&[
        (128, 5, &encode_text("PAPER CANARY")),
        (129, 5, &encode_text("HELP CANARY")),
        (130, 5, &encode_text("C")),
        (142, 5, &encode_text(kind)),
        (147, 5, &encode_text("CPF0001")),
        (159, 3, &40_i32.to_be_bytes()),
    ])
}

async fn message_request(peer: &mut TcpStream, seq: u32) {
    assert_eq!(
        request_for(peer, seq, 1, 17).await,
        [
            (1, fixture_identity()),
            (
                7,
                vec![
                    0, 8, 0, 2, 0, 34, 0, 110, 0, 128, 0, 129, 0, 130, 0, 142, 0, 147, 0, 159
                ]
            ),
        ]
    );
}

async fn waiting(peer: &mut TcpStream, seq: u32, handle: &[u8]) {
    message_request(peer, seq).await;
    spool_reply(
        peer,
        seq,
        17,
        0,
        &[(8, &message_payload("05")), (13, handle)],
    )
    .await;
}

async fn answer_request(peer: &mut TcpStream, seq: u32, handle: &[u8], expected: &str) {
    assert_eq!(
        request_for(peer, seq, 1, 18).await,
        [
            (8, values(&[(130, 5, &encode_text(expected))])),
            (13, handle.to_vec())
        ]
    );
}

async fn delete_request(peer: &mut TcpStream, seq: u32) {
    assert_eq!(
        request_for(peer, seq, 1, 10).await,
        [(1, fixture_identity())]
    );
}

#[tokio::test]
async fn no_waiting_message_and_abandoned_token_authorize_no_reply() {
    let (conn, mut peer) = connected(Service::Print, WireLimits::default()).await;
    let host = async {
        bootstrap(&mut peer).await;
        message_request(&mut peer, 4).await;
        spool_reply(&mut peer, 4, 17, 14, &[]).await;
        waiting(&mut peer, 5, FIRST).await;
        waiting(&mut peer, 6, SECOND).await;
        answer_request(&mut peer, 7, SECOND, "READY").await;
        spool_reply(&mut peer, 7, 18, 0, &[]).await;
        closed(&mut peer).await;
    };
    let call = async {
        let mut print = PrintClient::open(conn, PrintOptions::default())
            .await
            .unwrap();
        assert!(
            print
                .retrieve_waiting_message(&id())
                .await
                .unwrap()
                .is_none()
        );
        let original = print
            .retrieve_waiting_message(&id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(original.id(), "CPF0001");
        assert_eq!(original.text(), "PAPER CANARY");
        assert_eq!(original.default_reply(), Some("C"));
        assert_eq!(original.message_type(), 5);
        assert_eq!(original.severity(), 40);
        assert_eq!(
            original.expose_unknown_attribute(129),
            Some((5, encode_text("HELP CANARY").as_slice()))
        );
        let debug = format!("{original:?}");
        assert!(!debug.contains("CANARY") && !debug.contains("CPF0001"));
        drop(original);
        let message = print
            .retrieve_waiting_message(&id())
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(
            message.answer("ready").await,
            SpoolMutationOutcome::Acknowledged
        ));
        print.close().await.unwrap();
    };
    tokio::join!(call, host);
}

#[tokio::test]
async fn quoted_answer_and_explicit_refusal_follow_the_same_socket() {
    let (conn, mut peer) = connected(Service::Print, WireLimits::default()).await;
    let host = async {
        bootstrap(&mut peer).await;
        waiting(&mut peer, 4, FIRST).await;
        answer_request(&mut peer, 5, FIRST, "\"Abc\"").await;
        spool_reply(&mut peer, 5, 18, 14, &[]).await;
        delete_request(&mut peer, 6).await;
        spool_reply(&mut peer, 6, 10, 0, &[(8, &values(&[]))]).await;
        closed(&mut peer).await;
    };
    let call = async {
        let mut print = PrintClient::open(conn, PrintOptions::default())
            .await
            .unwrap();
        let message = print
            .retrieve_waiting_message(&id())
            .await
            .unwrap()
            .unwrap();
        let failure = match message.answer("\"Abc\"").await {
            SpoolMutationOutcome::Refused(failure) => failure,
            other => panic!("expected a known refusal: {other:?}"),
        };
        assert_eq!(failure.stage(), PrintStage::SpoolAnswer);
        assert_eq!(failure.delivery(), Delivery::ReplyReceived);
        assert!(matches!(
            failure.kind(),
            PrintFailureKind::HostRefused { return_code: 14 }
        ));
        assert!(matches!(
            print.delete_spooled_file(&id()).await,
            SpoolMutationOutcome::Acknowledged
        ));
        print.close().await.unwrap();
    };
    tokio::join!(call, host);
}

#[tokio::test]
async fn unencodable_nul_and_excess_reply_are_never_transmitted() {
    let (conn, mut peer) = connected(Service::Print, WireLimits::default()).await;
    let host = async {
        bootstrap(&mut peer).await;
        for sequence in 4..7 {
            waiting(&mut peer, sequence, FIRST).await;
        }
        delete_request(&mut peer, 7).await;
        spool_reply(&mut peer, 7, 10, 30, &[]).await;
        closed(&mut peer).await;
    };
    let call = async {
        let mut print = PrintClient::open(conn, PrintOptions::default())
            .await
            .unwrap();
        let oversized = "z".repeat(4097);
        for invalid in ["a\0b", "😃", &oversized] {
            let message = print
                .retrieve_waiting_message(&id())
                .await
                .unwrap()
                .unwrap();
            assert!(
                matches!(message.answer(invalid).await, SpoolMutationOutcome::NotSent(failure)
                if failure.stage() == PrintStage::SpoolAnswer
                && failure.delivery() == Delivery::NotSent
                && matches!(failure.kind(), PrintFailureKind::Input(_)))
            );
        }
        assert!(
            matches!(print.delete_spooled_file(&id()).await, SpoolMutationOutcome::Refused(e)
            if matches!(e.kind(), PrintFailureKind::HostRefused { return_code: 30 }))
        );
        print.close().await.unwrap();
    };
    tokio::join!(call, host);
}

#[tokio::test]
async fn positive_message_needs_complete_metadata_and_a_single_checked_token() {
    for mode in 0..7 {
        let (conn, mut peer) = connected(Service::Print, WireLimits::default()).await;
        let host = async {
            bootstrap(&mut peer).await;
            message_request(&mut peer, 4).await;
            let metadata = message_payload("05");
            let attr = (8, metadata.as_slice());
            let token = (13, FIRST);
            let bad_kind = message_payload("5a");
            let no_severity = values(&[
                (147, 5, &encode_text("CPF0001")),
                (142, 5, &encode_text("05")),
                (128, 5, &encode_text("PAPER")),
            ]);
            match mode {
                0 => spool_reply(&mut peer, 4, 17, 14, &[token]).await,
                1 => spool_reply(&mut peer, 4, 17, 0, &[attr]).await,
                2 => spool_reply(&mut peer, 4, 17, 0, &[attr, (13, &[0; 65])]).await,
                3 => spool_reply(&mut peer, 4, 17, 0, &[attr, (13, &[])]).await,
                4 => spool_reply(&mut peer, 4, 17, 0, &[attr, token, token]).await,
                5 => spool_reply(&mut peer, 4, 17, 0, &[(8, &bad_kind), token]).await,
                _ => spool_reply(&mut peer, 4, 17, 0, &[(8, &no_severity), token]).await,
            }
            closed(&mut peer).await;
        };
        let call = async {
            let mut print = PrintClient::open(conn, PrintOptions::default())
                .await
                .unwrap();
            let failure = print.retrieve_waiting_message(&id()).await.unwrap_err();
            assert!(matches!(
                failure.kind(),
                PrintFailureKind::InvalidResponse(_)
            ));
            assert_eq!(
                failure.delivery(),
                if mode == 4 {
                    Delivery::PossiblySent
                } else {
                    Delivery::ReplyReceived
                }
            );
            assert!(print.metadata().is_none());
            assert!(matches!(
                print.delete_spooled_file(&id()).await,
                SpoolMutationOutcome::NotSent(_)
            ));
        };
        tokio::join!(call, host);
    }
}

#[tokio::test]
async fn invalid_or_unrelated_dispositions_leave_deletion_unknown() {
    for mode in 0..6 {
        let (conn, mut peer) = connected(Service::Print, WireLimits::default()).await;
        let host = async {
            bootstrap(&mut peer).await;
            delete_request(&mut peer, 4).await;
            match mode {
                0 => spool_reply(&mut peer, 4, 10, 0, &[(13, FIRST)]).await,
                1 => spool_reply(&mut peer, 4, 10, 34, &[]).await,
                2 => spool_reply(&mut peer, 4, 10, 19, &[]).await,
                3 => spool_reply(&mut peer, 4, 10, 9, &[]).await,
                4 => spool_reply(&mut peer, 5, 10, 0, &[]).await,
                _ => {
                    peer.shutdown().await.unwrap();
                    return;
                }
            }
            closed(&mut peer).await;
        };
        let call = async {
            let mut print = PrintClient::open(conn, PrintOptions::default())
                .await
                .unwrap();
            let failure = match print.delete_spooled_file(&id()).await {
                SpoolMutationOutcome::Unknown(failure) => failure,
                other => panic!("expected unknown mutation: {other:?}"),
            };
            assert_eq!(failure.stage(), PrintStage::SpoolDelete);
            assert_eq!(
                failure.delivery(),
                if mode < 4 {
                    Delivery::ReplyReceived
                } else {
                    Delivery::PossiblySent
                }
            );
            if mode == 1 || mode == 2 {
                assert!(matches!(
                    failure.kind(),
                    PrintFailureKind::UnexpectedReturnCode { .. }
                ));
            }
            assert!(print.metadata().is_none());
            assert!(matches!(
                print.delete_spooled_file(&id()).await,
                SpoolMutationOutcome::NotSent(_)
            ));
        };
        tokio::join!(call, host);
    }
}

#[tokio::test]
async fn cancelled_answer_drops_the_socket_and_never_retrieves_or_replies_again() {
    let (conn, mut peer) = connected(Service::Print, WireLimits::default()).await;
    let (client, ()) = tokio::join!(
        PrintClient::open(conn, PrintOptions::default()),
        bootstrap(&mut peer)
    );
    let mut client = client.unwrap();
    let identity = id();
    let (message, ()) = tokio::join!(
        client.retrieve_waiting_message(&identity),
        waiting(&mut peer, 4, FIRST)
    );
    {
        let called = message.unwrap().unwrap().answer("R");
        tokio::pin!(called);
        tokio::select! {
            _ = answer_request(&mut peer, 5, FIRST, "R") => {}
            result = &mut called => panic!("answer returned before disposition: {result:?}"),
        }
    }
    closed(&mut peer).await;
    assert!(client.metadata().is_none());
    assert!(matches!(
        client.delete_spooled_file(&id()).await,
        SpoolMutationOutcome::NotSent(_)
    ));
}
