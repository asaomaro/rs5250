//! The fixed peer checks the spool role and qualified identity independently of production requests.
use super::*;
use crate::{
    lists::JobNumber,
    program::names::ObjectName,
    spool::{SpoolCreatedAt, SpoolDecodeError, SpoolId, SpoolReadOptions},
};
use ts5250_scs::model::ScsLimits;

const HANDLE: &[u8] = b"CANARY123";

pub(super) fn id() -> SpoolId {
    let name = |value| ObjectName::new(value).unwrap();
    SpoolId::new(
        name("QPRINT"),
        7,
        name("SPOOLJOB"),
        name("TESTUSER"),
        JobNumber::new("000123").unwrap(),
        name("TESTSYS"),
        SpoolCreatedAt::new("1261101", "012345").unwrap(),
    )
    .unwrap()
}

pub(super) async fn bootstrap(peer: &mut TcpStream) {
    request(peer, 1, 15).await;
    reply(peer, 1, 15, 0, 0, &[(8, &ccsid_payload(273))]).await;
    request(peer, 2, 14).await;
    reply(peer, 2, 14, 0, 28, &[]).await;
    request(peer, 3, 15).await;
    reply(peer, 3, 15, 0, 0, &[(8, &details())]).await;
}

pub(super) async fn spool_reply(
    peer: &mut TcpStream,
    seq: u32,
    verb: u16,
    rc: u16,
    cps: &[(u16, &[u8])],
) {
    reply_for(peer, seq, (1, verb), 0, rc, cps).await;
}

pub(super) fn fixture_identity() -> Vec<u8> {
    values(&[
        (104, 5, &encode_text("QPRINT")),
        (105, 3, &7_i32.to_be_bytes()),
        (59, 5, &encode_text("SPOOLJOB")),
        (62, 5, &encode_text("TESTUSER")),
        (60, 5, &encode_text("000123")),
        (251, 5, &encode_text("TESTSYS")),
        (34, 5, &encode_text("1261101")),
        (110, 5, &encode_text("012345")),
    ])
}

fn scs_attributes() -> Vec<u8> {
    values(&[
        (90, 5, &encode_text("*SCS")),
        (125, 3, &i32::MAX.to_be_bytes()),
        (334, 3, &273_i32.to_be_bytes()),
    ])
}

async fn open(peer: &mut TcpStream, seq: u32) {
    let request = request_for(peer, seq, 1, 2).await;
    assert_eq!(
        request,
        [
            (1, fixture_identity()),
            (6, values(&[(184, 5, &encode_text("*YES"))])),
        ]
    );
    spool_reply(peer, seq, 2, 0, &[(12, HANDLE)]).await;
}

async fn attrs(peer: &mut TcpStream, seq: u32, metadata: &[u8]) {
    let request = request_for(peer, seq, 1, 15).await;
    assert_eq!(
        request,
        [
            (1, fixture_identity()),
            (7, vec![0, 3, 0, 2, 0, 90, 0, 125, 1, 78])
        ]
    );
    spool_reply(peer, seq, 15, 0, &[(8, metadata)]).await;
}

async fn read(peer: &mut TcpStream, seq: u32, count: i32) {
    assert_eq!(
        request_for(peer, seq, 1, 3).await,
        [
            (8, values(&[(125, 3, &count.to_be_bytes())])),
            (12, HANDLE.to_vec())
        ]
    );
}

async fn close(peer: &mut TcpStream, seq: u32, rc: u16, cps: &[(u16, &[u8])]) {
    assert_eq!(request_for(peer, seq, 1, 5).await, [(12, HANDLE.to_vec())]);
    spool_reply(peer, seq, 5, rc, cps).await;
}

#[tokio::test]
async fn separate_attributes_and_short_positive_reads_use_exact_identity_until_eof() {
    let (conn, mut peer) = connected(Service::Print, WireLimits::default()).await;
    let host = async {
        bootstrap(&mut peer).await;
        attrs(&mut peer, 4, &scs_attributes()).await;
        open(&mut peer, 5).await;
        attrs(&mut peer, 6, &scs_attributes()).await;
        read(&mut peer, 7, 8).await;
        reply_for(&mut peer, 7, (1, 3), 0x4000_0000, 0, &[(9, &[0xc1])]).await;
        read(&mut peer, 8, 8).await;
        spool_reply(&mut peer, 8, 3, 18, &[(9, &[0xc2])]).await;
        read(&mut peer, 9, 8).await;
        reply_for(&mut peer, 9, (1, 3), 0x4000_0000, 19, &[]).await;
        close(&mut peer, 10, 0, &[]).await;
        let extra = values(&[(1002, 17, b"EXTRA_CANARY")]);
        attrs(&mut peer, 11, &extra).await;
        closed(&mut peer).await;
    };
    let call = async {
        let mut print = PrintClient::open(conn, PrintOptions::default())
            .await
            .unwrap();
        let identity = id();
        let attr = print.retrieve_spool_attributes(&identity).await.unwrap();
        assert_eq!(attr.available_bytes(), Some(i32::MAX as u32));
        let result = print
            .read_spooled_file(&identity, SpoolReadOptions::new(64, 8, 8).unwrap())
            .await;
        assert!(matches!(result.end(), SpoolTransferEnd::Eof));
        assert!(matches!(result.cleanup(), SpoolCleanup::Acknowledged));
        assert_eq!(result.body(), &[0xc1, 0xc2]);
        assert_eq!(result.attributes().unwrap().job_ccsid(), Some(273));
        let decoded = result.decode_scs(None, ScsLimits::default()).unwrap();
        assert!(!decoded.truncated_tail);
        assert_eq!(decoded.pages[0].lines, ["AB"]);
        let small = ScsLimits {
            max_input_bytes: 1,
            ..ScsLimits::default()
        };
        assert!(matches!(
            result.decode_scs(None, small),
            Err(SpoolDecodeError::Decoder(_))
        ));
        let extra = print.retrieve_spool_attributes(&identity).await.unwrap();
        assert!(extra.format().is_none());
        assert_eq!(
            extra.expose_unknown_attribute(1002),
            Some((17, b"EXTRA_CANARY".as_slice()))
        );
        assert!(!format!("{extra:?}").contains("EXTRA_CANARY"));
        print.close().await.unwrap();
    };
    tokio::join!(call, host);
}

#[tokio::test]
async fn exact_body_limit_uses_one_byte_eof_probe_and_keeps_only_admitted_bytes() {
    for excess in [false, true] {
        let (conn, mut peer) = connected(Service::Print, WireLimits::default()).await;
        let host = async {
            bootstrap(&mut peer).await;
            open(&mut peer, 4).await;
            attrs(&mut peer, 5, &scs_attributes()).await;
            read(&mut peer, 6, 2).await;
            spool_reply(&mut peer, 6, 3, 0, &[(9, &[0xc1, 0xc2])]).await;
            read(&mut peer, 7, 1).await;
            if excess {
                spool_reply(&mut peer, 7, 3, 0, &[(9, &[0xe9])]).await;
            } else {
                spool_reply(&mut peer, 7, 3, 19, &[]).await;
            }
            close(&mut peer, 8, 0, &[]).await;
            closed(&mut peer).await;
        };
        let call = async {
            let mut print = PrintClient::open(conn, PrintOptions::default())
                .await
                .unwrap();
            let result = print
                .read_spooled_file(&id(), SpoolReadOptions::new(2, 8, 2).unwrap())
                .await;
            assert_eq!(result.body(), &[0xc1, 0xc2]);
            assert!(matches!(result.cleanup(), SpoolCleanup::Acknowledged));
            if excess {
                assert!(matches!(result.end(), SpoolTransferEnd::Failed(e)
                    if matches!(e.kind(), PrintFailureKind::WorkLimit)
                    && e.delivery() == Delivery::ReplyReceived));
                assert!(matches!(
                    result.decode_scs(None, ScsLimits::default()),
                    Err(SpoolDecodeError::TransferIncomplete)
                ));
            } else {
                assert!(matches!(result.end(), SpoolTransferEnd::Eof));
            }
            print.close().await.unwrap();
        };
        tokio::join!(call, host);
    }
}

#[tokio::test]
async fn invalid_read_payload_does_not_extend_prefix_and_closes_known_handle() {
    for (rc, points) in [
        (0, vec![]),
        (18, vec![(9, &[][..])]),
        (19, vec![(9, &[7][..])]),
        (0, vec![(9, &[0; 9][..])]),
    ] {
        let (conn, mut peer) = connected(Service::Print, WireLimits::default()).await;
        let host = async {
            bootstrap(&mut peer).await;
            open(&mut peer, 4).await;
            attrs(&mut peer, 5, &scs_attributes()).await;
            read(&mut peer, 6, 8).await;
            spool_reply(&mut peer, 6, 3, 0, &[(9, &[0xc1])]).await;
            read(&mut peer, 7, 8).await;
            spool_reply(&mut peer, 7, 3, rc, &points).await;
            close(&mut peer, 8, 0, &[]).await;
            closed(&mut peer).await;
        };
        let call = async {
            let mut print = PrintClient::open(conn, PrintOptions::default())
                .await
                .unwrap();
            let result = print
                .read_spooled_file(&id(), SpoolReadOptions::new(64, 8, 8).unwrap())
                .await;
            assert_eq!(result.body(), &[0xc1]);
            assert!(matches!(result.end(), SpoolTransferEnd::Failed(e)
                if matches!(e.kind(), PrintFailureKind::InvalidResponse(_))
                && e.stage() == PrintStage::SpoolRead && e.expose_response().is_some()));
            assert!(matches!(result.cleanup(), SpoolCleanup::Acknowledged));
            assert!(print.metadata().is_none());
        };
        tokio::join!(call, host);
    }
}

#[tokio::test]
async fn wire_budget_counts_request_and_reply_and_reserves_one_close() {
    let (conn, mut peer) = connected(Service::Print, WireLimits::default()).await;
    let host = async {
        bootstrap(&mut peer).await;
        open(&mut peer, 4).await;
        close(&mut peer, 5, 0, &[]).await;
        closed(&mut peer).await;
    };
    let call = async {
        let mut print = PrintClient::open(conn, PrintOptions::default())
            .await
            .unwrap();
        let untransformed = values(&[(184, 5, &encode_text("*YES"))]);
        let open_bytes = 32 + 12 + fixture_identity().len() + untransformed.len();
        let options = SpoolReadOptions::default()
            .with_wire_bytes(open_bytes)
            .unwrap();
        let result = print.read_spooled_file(&id(), options).await;
        assert!(matches!(result.end(), SpoolTransferEnd::Failed(e)
            if matches!(e.kind(), PrintFailureKind::WorkLimit)
            && e.stage() == PrintStage::SpoolOpen && e.delivery() == Delivery::ReplyReceived));
        assert!(matches!(result.cleanup(), SpoolCleanup::Acknowledged));
        assert!(result.body().is_empty());
        print.close().await.unwrap();
    };
    tokio::join!(call, host);
}

#[tokio::test]
async fn empty_eof_survives_failed_close_on_a_retired_socket() {
    for mode in 0..4 {
        let (conn, mut peer) = connected(Service::Print, WireLimits::default()).await;
        let host = async {
            bootstrap(&mut peer).await;
            open(&mut peer, 4).await;
            attrs(&mut peer, 5, &scs_attributes()).await;
            read(&mut peer, 6, 8).await;
            spool_reply(&mut peer, 6, 3, 19, &[]).await;
            match mode {
                0 => close(&mut peer, 7, 3, &[]).await,
                1 => close(&mut peer, 7, 0, &[(12, HANDLE)]).await,
                2 => {
                    assert_eq!(
                        request_for(&mut peer, 7, 1, 5).await,
                        [(12, HANDLE.to_vec())]
                    );
                    peer.shutdown().await.unwrap();
                    return;
                }
                _ => close(&mut peer, 7, 9, &[(8, &bad_diagnostic())]).await,
            }
            closed(&mut peer).await;
        };
        let call = async {
            let mut print = PrintClient::open(conn, PrintOptions::default())
                .await
                .unwrap();
            let result = print
                .read_spooled_file(&id(), SpoolReadOptions::new(64, 8, 8).unwrap())
                .await;
            assert!(matches!(result.end(), SpoolTransferEnd::Eof));
            assert!(result.body().is_empty());
            assert!(
                result
                    .decode_scs(None, ScsLimits::default())
                    .unwrap()
                    .pages
                    .is_empty()
            );
            assert!(if mode == 0 {
                matches!(result.cleanup(), SpoolCleanup::Failed(e)
                    if matches!(e.kind(), PrintFailureKind::HostRefused { return_code: 3 }))
            } else {
                matches!(result.cleanup(), SpoolCleanup::Unknown(Some(_)))
            });
            if mode == 3 {
                assert!(matches!(result.cleanup(), SpoolCleanup::Unknown(Some(e))
                    if matches!(e.kind(), PrintFailureKind::InvalidResponse(_))
                    && e.delivery() == Delivery::ReplyReceived));
            }
            assert!(print.metadata().is_none());
        };
        tokio::join!(call, host);
    }
}

#[tokio::test]
async fn dropping_pending_read_does_not_send_close_or_restore_the_socket() {
    let (conn, mut peer) = connected(Service::Print, WireLimits::default()).await;
    let (client, ()) = tokio::join!(
        PrintClient::open(conn, PrintOptions::default()),
        bootstrap(&mut peer)
    );
    let mut client = client.unwrap();
    {
        let id = id();
        let future = client.read_spooled_file(&id, SpoolReadOptions::new(64, 8, 8).unwrap());
        let host = async {
            open(&mut peer, 4).await;
            attrs(&mut peer, 5, &scs_attributes()).await;
            read(&mut peer, 6, 8).await;
        };
        tokio::pin!(future);
        tokio::select! {
            _ = host => {}
            result = &mut future => panic!("read unexpectedly completed: {result:?}"),
        }
    }
    closed(&mut peer).await;
    assert!(client.metadata().is_none());
}

#[tokio::test]
async fn format_and_job_encoding_are_independent_and_truncated_scs_preserves_prefix() {
    let cases = [
        (values(&[]), None),
        (values(&[(90, 5, &encode_text("*AFPDS"))]), Some(false)),
        (values(&[(90, 5, &encode_text("*SCS"))]), Some(true)),
    ];
    for (metadata, format) in cases {
        let (conn, mut peer) = connected(Service::Print, WireLimits::default()).await;
        let host = async {
            bootstrap(&mut peer).await;
            open(&mut peer, 4).await;
            attrs(&mut peer, 5, &metadata).await;
            read(&mut peer, 6, 8).await;
            spool_reply(&mut peer, 6, 3, 0, &[(9, &[0xc1, 0x2b])]).await;
            read(&mut peer, 7, 8).await;
            spool_reply(&mut peer, 7, 3, 19, &[]).await;
            close(&mut peer, 8, 0, &[]).await;
            closed(&mut peer).await;
        };
        let call = async {
            let mut print = PrintClient::open(conn, PrintOptions::default())
                .await
                .unwrap();
            let result = print
                .read_spooled_file(&id(), SpoolReadOptions::new(64, 8, 8).unwrap())
                .await;
            assert!(matches!(result.end(), SpoolTransferEnd::Eof));
            assert_eq!(result.body(), &[0xc1, 0x2b]);
            match format {
                None => assert!(matches!(
                    result.decode_scs(Some(273), ScsLimits::default()),
                    Err(SpoolDecodeError::FormatUnavailable)
                )),
                Some(false) => assert!(matches!(
                    result.decode_scs(Some(273), ScsLimits::default()),
                    Err(SpoolDecodeError::UnsupportedFormat)
                )),
                Some(true) => {
                    assert!(matches!(
                        result.decode_scs(None, ScsLimits::default()),
                        Err(SpoolDecodeError::CcsidUnavailable)
                    ));
                    let decoded = result.decode_scs(Some(273), ScsLimits::default()).unwrap();
                    assert!(decoded.truncated_tail);
                    assert_eq!(decoded.pages[0].lines, ["A"]);
                }
            }
            print.close().await.unwrap();
        };
        tokio::join!(call, host);
    }
}

#[tokio::test]
async fn unknown_read_code_retires_conversation_even_with_known_handle() {
    let (conn, mut peer) = connected(Service::Print, WireLimits::default()).await;
    let host = async {
        bootstrap(&mut peer).await;
        open(&mut peer, 4).await;
        attrs(&mut peer, 5, &scs_attributes()).await;
        read(&mut peer, 6, 8).await;
        spool_reply(&mut peer, 6, 3, 34, &[]).await;
        closed(&mut peer).await;
    };
    let call = async {
        let mut print = PrintClient::open(conn, PrintOptions::default())
            .await
            .unwrap();
        let result = print
            .read_spooled_file(&id(), SpoolReadOptions::new(64, 8, 8).unwrap())
            .await;
        assert!(matches!(result.end(), SpoolTransferEnd::Failed(e)
            if matches!(e.kind(), PrintFailureKind::UnexpectedReturnCode { return_code: 34 })));
        assert!(matches!(result.cleanup(), SpoolCleanup::Unknown(None)));
        assert!(print.metadata().is_none());
    };
    tokio::join!(call, host);
}

#[tokio::test]
async fn frame_ceiling_lowers_read_size_and_request_ceiling_still_requires_eof() {
    let limits = WireLimits::new(256, 8, 8).unwrap();
    let (conn, mut peer) = connected(Service::Print, limits).await;
    let host = async {
        bootstrap(&mut peer).await;
        open(&mut peer, 4).await;
        attrs(&mut peer, 5, &scs_attributes()).await;
        read(&mut peer, 6, 218).await;
        spool_reply(&mut peer, 6, 3, 0, &[(9, &[0xc1])]).await;
        close(&mut peer, 7, 0, &[]).await;
        closed(&mut peer).await;
    };
    let call = async {
        let mut print = PrintClient::open(conn, PrintOptions::default())
            .await
            .unwrap();
        let result = print
            .read_spooled_file(&id(), SpoolReadOptions::new(1024, 1024, 1).unwrap())
            .await;
        assert!(matches!(result.end(), SpoolTransferEnd::Failed(e)
            if matches!(e.kind(), PrintFailureKind::WorkLimit)
            && e.stage() == PrintStage::SpoolRead
            && e.delivery() == Delivery::ReplyReceived));
        assert!(matches!(result.cleanup(), SpoolCleanup::Acknowledged));
        assert_eq!(result.body(), &[0xc1]);
        print.close().await.unwrap();
    };
    tokio::join!(call, host);
}

#[tokio::test]
async fn invalid_standalone_attribute_reply_retires_the_socket() {
    let (conn, mut peer) = connected(Service::Print, WireLimits::default()).await;
    let host = async {
        bootstrap(&mut peer).await;
        let mut invalid = scs_attributes();
        invalid[12..16].copy_from_slice(&5_u32.to_be_bytes());
        attrs(&mut peer, 4, &invalid).await;
        closed(&mut peer).await;
    };
    let call = async {
        let mut print = PrintClient::open(conn, PrintOptions::default())
            .await
            .unwrap();
        let failure = print.retrieve_spool_attributes(&id()).await.unwrap_err();
        assert!(matches!(
            failure.kind(),
            PrintFailureKind::InvalidResponse(_)
        ));
        assert_eq!(failure.delivery(), Delivery::ReplyReceived);
        assert!(print.metadata().is_none());
        let next = print.retrieve_spool_attributes(&id()).await.unwrap_err();
        assert_eq!(next.delivery(), Delivery::NotSent);
    };
    tokio::join!(call, host);
}

#[tokio::test]
async fn read_terminal_bit_cannot_mask_an_additional_reply_flag() {
    let (conn, mut peer) = connected(Service::Print, WireLimits::default()).await;
    let host = async {
        bootstrap(&mut peer).await;
        open(&mut peer, 4).await;
        attrs(&mut peer, 5, &scs_attributes()).await;
        read(&mut peer, 6, 8).await;
        reply_for(&mut peer, 6, (1, 3), 0xc000_0000, 0, &[(9, &[0xc1])]).await;
        closed(&mut peer).await;
    };
    let call = async {
        let mut print = PrintClient::open(conn, PrintOptions::default())
            .await
            .unwrap();
        let result = print
            .read_spooled_file(&id(), SpoolReadOptions::new(64, 8, 8).unwrap())
            .await;
        assert!(matches!(result.end(), SpoolTransferEnd::Failed(e)
            if e.delivery() == Delivery::PossiblySent));
        assert!(matches!(result.cleanup(), SpoolCleanup::Unknown(None)));
        assert!(result.body().is_empty());
        assert!(print.metadata().is_none());
    };
    tokio::join!(call, host);
}

fn bad_diagnostic() -> Vec<u8> {
    let mut reply = values(&[(147, 5, &encode_text("CPF0001"))]);
    reply[12..16].copy_from_slice(&5_u32.to_be_bytes());
    reply
}

#[tokio::test]
async fn standalone_refusal_requires_valid_diagnostic_before_a_socket_can_return() {
    let diagnostic = values(&[(147, 5, &encode_text("CPF0001"))]);
    let malformed = bad_diagnostic();
    for (rc, cps, confirmed) in [
        (3, vec![], true),
        (9, vec![(8, diagnostic.as_slice())], true),
        (9, vec![], false),
        (9, vec![(8, malformed.as_slice())], false),
        (3, vec![(9, &[1][..])], false),
    ] {
        let (conn, mut peer) = connected(Service::Print, WireLimits::default()).await;
        let host = async {
            bootstrap(&mut peer).await;
            request_for(&mut peer, 4, 1, 15).await;
            spool_reply(&mut peer, 4, 15, rc, &cps).await;
            if confirmed {
                attrs(&mut peer, 5, &scs_attributes()).await;
            }
            closed(&mut peer).await;
        };
        let call = async {
            let mut print = PrintClient::open(conn, PrintOptions::default())
                .await
                .unwrap();
            let failure = print.retrieve_spool_attributes(&id()).await.unwrap_err();
            assert_eq!(failure.delivery(), Delivery::ReplyReceived);
            assert!(failure.expose_response().is_some());
            if confirmed {
                assert!(
                    matches!(failure.kind(), PrintFailureKind::HostRefused { return_code } if return_code == rc)
                );
                assert!(print.retrieve_spool_attributes(&id()).await.is_ok());
                print.close().await.unwrap();
            } else {
                assert!(matches!(
                    failure.kind(),
                    PrintFailureKind::InvalidResponse(_)
                ));
                assert!(print.metadata().is_none());
                let next = print.retrieve_spool_attributes(&id()).await.unwrap_err();
                assert_eq!(next.delivery(), Delivery::NotSent);
            }
        };
        tokio::join!(call, host);
    }
}

#[tokio::test]
async fn malformed_read_refusal_allows_one_known_handle_close_but_retires_socket() {
    let (conn, mut peer) = connected(Service::Print, WireLimits::default()).await;
    let host = async {
        bootstrap(&mut peer).await;
        open(&mut peer, 4).await;
        attrs(&mut peer, 5, &scs_attributes()).await;
        read(&mut peer, 6, 8).await;
        spool_reply(&mut peer, 6, 3, 0, &[(9, &[0xc1])]).await;
        read(&mut peer, 7, 8).await;
        spool_reply(&mut peer, 7, 3, 9, &[(8, &bad_diagnostic())]).await;
        close(&mut peer, 8, 0, &[]).await;
        closed(&mut peer).await;
    };
    let call = async {
        let mut print = PrintClient::open(conn, PrintOptions::default())
            .await
            .unwrap();
        let outcome = print
            .read_spooled_file(&id(), SpoolReadOptions::new(64, 8, 8).unwrap())
            .await;
        assert_eq!(outcome.body(), &[0xc1]);
        assert!(matches!(outcome.end(), SpoolTransferEnd::Failed(e)
            if e.delivery() == Delivery::ReplyReceived
            && matches!(e.kind(), PrintFailureKind::InvalidResponse(_))));
        assert!(matches!(outcome.cleanup(), SpoolCleanup::Acknowledged));
        assert!(print.metadata().is_none());
    };
    tokio::join!(call, host);
}

#[tokio::test]
async fn refusal_cannot_treat_an_unsolicited_open_handle_as_confirmed() {
    let (conn, mut peer) = connected(Service::Print, WireLimits::default()).await;
    let host = async {
        bootstrap(&mut peer).await;
        request_for(&mut peer, 4, 1, 2).await;
        spool_reply(&mut peer, 4, 2, 3, &[(12, HANDLE)]).await;
        closed(&mut peer).await;
    };
    let call = async {
        let mut print = PrintClient::open(conn, PrintOptions::default())
            .await
            .unwrap();
        let outcome = print
            .read_spooled_file(&id(), SpoolReadOptions::default())
            .await;
        assert!(matches!(outcome.end(), SpoolTransferEnd::Failed(e)
            if e.stage() == PrintStage::SpoolOpen
            && matches!(e.kind(), PrintFailureKind::InvalidResponse(_))));
        assert!(matches!(outcome.cleanup(), SpoolCleanup::Unknown(None)));
        assert!(print.metadata().is_none());
    };
    tokio::join!(call, host);
}

#[tokio::test]
async fn over_budget_attributes_can_close_the_handle_without_reusing_an_unchecked_socket() {
    let (conn, mut peer) = connected(Service::Print, WireLimits::default()).await;
    let host = async {
        bootstrap(&mut peer).await;
        open(&mut peer, 4).await;
        request_for(&mut peer, 5, 1, 15).await;
        spool_reply(&mut peer, 5, 15, 3, &[(9, &[1])]).await;
        close(&mut peer, 6, 0, &[]).await;
        closed(&mut peer).await;
    };
    let call = async {
        let mut print = PrintClient::open(conn, PrintOptions::default())
            .await
            .unwrap();
        let untransformed = values(&[(184, 5, &encode_text("*YES"))]);
        let open_request = 32 + 12 + fixture_identity().len() + untransformed.len();
        let open_reply = 32 + 6 + HANDLE.len();
        let attr_request = 32 + 12 + fixture_identity().len() + 10;
        let options = SpoolReadOptions::default()
            .with_wire_bytes(open_request + open_reply + attr_request)
            .unwrap();
        let result = print.read_spooled_file(&id(), options).await;
        assert!(matches!(result.end(), SpoolTransferEnd::Failed(e)
            if matches!(e.kind(), PrintFailureKind::WorkLimit)
            && e.stage() == PrintStage::SpoolAttributes && e.delivery() == Delivery::ReplyReceived));
        assert!(matches!(result.cleanup(), SpoolCleanup::Acknowledged));
        assert!(print.metadata().is_none());
    };
    tokio::join!(call, host);
}
