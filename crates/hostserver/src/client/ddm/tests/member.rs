use super::*;
use crate::{
    ddm::{DdmColumn, DdmFieldType, DdmMemberName, DdmOpenOptions, DdmRecordLayout},
    program::names::ObjectName,
};

const FILE: [u8; 10] = [0xc6, 0xc9, 0xe7, 0xc6, 0xc9, 0xd3, 0xc5, 0x40, 0x40, 0x40];
const LIBRARY: [u8; 10] = [0xc6, 0xc9, 0xe7, 0xd3, 0xc9, 0xc2, 0x40, 0x40, 0x40, 0x40];
const MEMBER: [u8; 10] = [0xc6, 0xc9, 0xe7, 0xd4, 0xc5, 0xd4, 0x40, 0x40, 0x40, 0x40];
const FORMAT: [u8; 10] = [0xe5, 0xc5, 0xd9, 0xc9, 0xc6, 0xe8, 0xc6, 0xd4, 0xe3, 0x40];
const OBJECT_MISSING: [u8; 7] = [0xc3, 0xd7, 0xc6, 0xf9, 0xf8, 0xf1, 0xf2];

pub(super) fn target() -> DdmMemberName {
    DdmMemberName::new(
        ObjectName::new("FIXLIB").unwrap(),
        ObjectName::new("FIXFILE").unwrap(),
        ObjectName::new("FIXMEM").unwrap(),
    )
}

pub(super) fn layout() -> DdmRecordLayout {
    let columns = [2, 3, 4].map(|bytes| DdmColumn {
        field_type: DdmFieldType::Character { bytes, ccsid: 273 },
        nullable: bytes == 4,
    });
    DdmRecordLayout::new(ObjectName::new("VERIFYFMT").unwrap(), &columns).unwrap()
}

pub(super) fn options() -> DdmOpenOptions {
    DdmOpenOptions::default().with_blocking_factor(NonZeroU16::new(2).unwrap())
}

pub(super) async fn connected(limits: WireLimits) -> (DdmClient, TcpStream) {
    let listen = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let client = TcpStream::connect(listen.local_addr().unwrap())
        .await
        .unwrap();
    let socket = accepted(&listen).await;
    (
        DdmClient {
            stream: Some(Stream::Plain(client)),
            next_correlation: 1,
            limits,
            metadata: DdmMetadata {
                ccsid: 273,
                version: 0x70500,
                password_level: PasswordLevel::Level2,
                timeout: Duration::from_secs(2),
                frame_bytes: limits.max_frame_bytes().min(1_048_576),
            },
            close_timeout: Duration::from_secs(2),
        },
        socket,
    )
}

pub(super) async fn member_request(
    socket: &mut TcpStream,
    size: usize,
    correlation: u16,
    flags: u8,
    code_point: u16,
) -> Vec<u8> {
    let mut bytes = vec![0; size];
    read_exact(socket, &mut bytes).await;
    assert_eq!(bytes[..2], (size as u16).to_be_bytes());
    assert_eq!(bytes[2..4], [0xd0, flags]);
    assert_eq!(bytes[4..6], correlation.to_be_bytes());
    assert_eq!(bytes[6..8], ((size - 6) as u16).to_be_bytes());
    assert_eq!(bytes[8..10], code_point.to_be_bytes());
    bytes
}

fn check_declaration(bytes: &[u8], seq: u8) {
    assert_eq!(
        bytes,
        [
            0,
            12,
            0x11,
            0x36,
            0xf0,
            0xf0,
            0xf0,
            0xf0,
            0xf0,
            0xf0,
            0xf0,
            0xf0 + seq
        ]
    );
}

pub(super) async fn open_request(socket: &mut TcpStream, correlation: u8, blocking: u16) {
    let bytes = member_request(socket, 132, correlation.into(), 1, 0xd011).await;
    check_declaration(&bytes[10..22], correlation);
    assert_eq!(bytes[22..26], [0, 110, 0xd1, 0x1f]);
    let mut expected = [0; 106];
    expected[..10].copy_from_slice(&FILE);
    expected[10..12].copy_from_slice(&[0, 72]);
    expected[12..22].copy_from_slice(&LIBRARY);
    expected[22..24].copy_from_slice(&[0, 73]);
    expected[24..34].copy_from_slice(&MEMBER);
    expected[46..52].copy_from_slice(&[0x10, 0x12, 0xf0, 0xf1, 0xf0, 0xf0]);
    expected[56] = 0x20;
    expected[60] = 2;
    expected[80..86].copy_from_slice(&[0, 6, 0, 0, 58, 0xc0]);
    expected[86..88].copy_from_slice(&blocking.to_be_bytes());
    expected[88..94].copy_from_slice(&[0, 9, 0, 1, 0, 1]);
    expected[94..104].copy_from_slice(&FORMAT);
    expected[104..].copy_from_slice(&[0x7f, 0xff]);
    assert_eq!(bytes[26..], expected);
}

pub(super) async fn close_request(socket: &mut TcpStream, correlation: u16, original: u8) {
    let bytes = member_request(socket, 27, correlation, 1, 0xd004).await;
    check_declaration(&bytes[10..22], original);
    assert_eq!(bytes[22..], [0, 5, 0xd1, 0x21, 2]);
}

pub(super) fn feedback() -> [u8; 90] {
    let mut field = [0; 90];
    field[0] = 0x20;
    field[1..11].copy_from_slice(&FILE);
    field[11..21].copy_from_slice(&LIBRARY);
    field[21..31].copy_from_slice(&MEMBER);
    field[31..33].copy_from_slice(&[0, 9]);
    field[61..63].copy_from_slice(&[0, 3]);
    field[63..65].copy_from_slice(&[0, 14]);
    field[79] = 0x40;
    field[80..82].copy_from_slice(&[0, 11]);
    field[88..90].copy_from_slice(&273_u16.to_be_bytes());
    field
}

pub(super) async fn reply(
    socket: &mut TcpStream,
    kind: u8,
    correlation: u16,
    id: u16,
    data: &[u8],
) {
    let bytes = record(id, data);
    socket
        .write_all(&((6 + bytes.len()) as u16).to_be_bytes())
        .await
        .unwrap();
    socket.write_all(&[0xd0, kind]).await.unwrap();
    socket.write_all(&correlation.to_be_bytes()).await.unwrap();
    socket.write_all(&bytes).await.unwrap();
}

pub(super) async fn successful_open(socket: &mut TcpStream, correlation: u8, blocking: u16) {
    open_request(socket, correlation, blocking).await;
    reply(socket, 3, correlation.into(), 0xd404, &feedback()).await;
}

pub(super) async fn close_ack(socket: &mut TcpStream, correlation: u16) {
    socket
        .write_all(&dss(2, correlation, 0xd201, &[(0x1149, &[0, 0])]))
        .await
        .unwrap();
}

#[tokio::test]
async fn matched_open_clamps_blocks_and_close_reuses_the_same_local_conversation() {
    let (mut client, mut socket) = connected(WireLimits::default()).await;
    let host = tokio::spawn(async move {
        open_request(&mut socket, 1, 2).await;
        // A same-correlator warning may precede the sole positive open feedback.
        socket
            .write_all(&dss(0x42, 1, 0xd201, &[(0x1149, &[0, 4])]))
            .await
            .unwrap();
        reply(&mut socket, 3, 1, 0xd404, &feedback()).await;
        close_request(&mut socket, 2, 1).await;
        close_ack(&mut socket, 2).await;

        open_request(&mut socket, 3, 100).await;
        reply(&mut socket, 2, 3, 0xd404, &feedback()).await;
        close_request(&mut socket, 4, 3).await;
        close_ack(&mut socket, 4).await;
        closed(&mut socket).await;
    });
    let target = target();
    let layout = layout();
    for (selection, effective) in [(options(), 2), (DdmOpenOptions::default(), 3)] {
        let file = client
            .open_member(&target, &layout, selection)
            .await
            .unwrap();
        assert!(file.is_open());
        assert!(std::ptr::eq(file.layout(), &layout));
        let info = file.metadata();
        assert_eq!(info.record_bytes(), 9);
        assert_eq!(info.stride_bytes(), 14);
        assert_eq!(info.null_map_offset(), 11);
        assert_eq!(info.content_ccsid(), 273);
        assert_eq!(info.block_count(), effective);
        assert!(!format!("{file:?} {target:?}").contains("FIXMEM"));
        file.close().await.unwrap();
    }
    assert!(client.is_open());
    client.close().await.unwrap();
    host.await.unwrap();
}

#[tokio::test]
async fn an_open_refusal_classifies_file_absence_without_retaining_message_data() {
    let (mut client, mut socket) = connected(WireLimits::default()).await;
    let host = tokio::spawn(async move {
        open_request(&mut socket, 1, 2).await;
        socket
            .write_all(&dss(
                2,
                1,
                0xd201,
                &[
                    (0x1149, &[0, 8]),
                    (0xd112, &OBJECT_MISSING),
                    (0xd117, b"CANARY"),
                ],
            ))
            .await
            .unwrap();
        closed(&mut socket).await;
    });
    let failure = client
        .open_member(&target(), &layout(), options())
        .await
        .unwrap_err();
    assert_eq!(failure.operation(), crate::client::DdmMemberOperation::Open);
    assert_eq!(failure.delivery(), Delivery::ReplyReceived);
    assert_eq!(
        failure.kind(),
        crate::client::DdmMemberFailureKind::Refused {
            severity: 8,
            file_missing: true
        }
    );
    assert!(!format!("{failure:?} {failure}").contains("CANARY"));
    assert!(!client.is_open());
    host.await.unwrap();
}

#[tokio::test]
async fn short_foreign_and_inconsistent_feedback_cannot_publish_a_member() {
    for case in 0..14 {
        let (mut client, mut socket) = connected(WireLimits::default()).await;
        let host = tokio::spawn(async move {
            open_request(&mut socket, 1, 2).await;
            let mut data = feedback();
            match case {
                0 => data[0] = 0x40,
                1 => data[10] = 0xf1,
                2 => data[11] = 0xf1,
                3 => data[21] = 0xf1,
                4 => data[32] = 10,
                5 => data[62] = 0,
                6 => data[64] = 10,
                7 => data[65] = 0x80,
                8 => data[79] = 0x80,
                9 => data[81] = 10,
                _ => {}
            }
            if case == 12 {
                // An earlier hard error is incompatible with a later positive member.
                socket
                    .write_all(&dss(0x42, 1, 0xd201, &[(0x1149, &[0, 8])]))
                    .await
                    .unwrap();
            }
            if case == 13 {
                // A feedback-sized request DSS is rejected before its advertised body.
                socket.write_all(&[0, 100, 0xd0, 1, 0, 1]).await.unwrap();
            } else {
                let bytes = if case == 10 { &data[..89] } else { &data };
                reply(
                    &mut socket,
                    3,
                    if case == 11 { 2 } else { 1 },
                    0xd404,
                    bytes,
                )
                .await;
            }
            closed(&mut socket).await;
        });
        let error = client
            .open_member(&target(), &layout(), options())
            .await
            .unwrap_err();
        assert_eq!(error.delivery(), Delivery::PossiblySent);
        assert!(!client.is_open());
        host.await.unwrap();
    }
}

#[tokio::test]
async fn missing_close_ack_or_dropped_handle_never_releases_the_session_for_another_open() {
    for case in 0..5 {
        let (mut client, mut socket) = connected(WireLimits::default()).await;
        let host = tokio::spawn(async move {
            successful_open(&mut socket, 1, 2).await;
            if case != 0 {
                close_request(&mut socket, 2, 1).await;
                let response = match case {
                    1 => dss(2, 2, 0xd201, &[(0x1149, &[0, 8])]),
                    2 => dss(
                        2,
                        2,
                        0xd201,
                        &[(0x1149, &[0, 0]), (0xd112, &OBJECT_MISSING)],
                    ),
                    3 => dss(2, 3, 0xd201, &[(0x1149, &[0, 0])]),
                    _ => dss(2, 2, 0xd201, &[(0x1149, &[0, 0]), (0xd116, &[0, 8, 0x40])]),
                };
                socket.write_all(&response).await.unwrap();
            }
            closed(&mut socket).await;
        });
        let layout = layout();
        let file = client
            .open_member(&target(), &layout, options())
            .await
            .unwrap();
        if case == 0 {
            drop(file);
        } else {
            let failure = file.close().await.unwrap_err();
            assert_eq!(
                failure.operation(),
                crate::client::DdmMemberOperation::Close
            );
            if case == 1 {
                assert_eq!(failure.delivery(), Delivery::ReplyReceived);
            }
        }
        assert!(!client.is_open());
        assert_eq!(
            client
                .open_member(&target(), &layout, options())
                .await
                .unwrap_err()
                .delivery(),
            Delivery::NotSent
        );
        host.await.unwrap();
    }
}

#[tokio::test]
async fn invalid_local_size_preserves_the_session_and_correlation_exhaustion_retires_it() {
    for exhausted in [false, true] {
        let (mut client, mut socket) = connected(WireLimits::new(128, 16, 4).unwrap()).await;
        if exhausted {
            client.next_correlation = 0x8000;
        }
        let host = tokio::spawn(async move { closed(&mut socket).await });
        let error = client
            .open_member(&target(), &layout(), options())
            .await
            .unwrap_err();
        assert_eq!(error.delivery(), Delivery::NotSent);
        assert_eq!(client.is_open(), !exhausted);
        if !exhausted {
            assert_eq!(client.next_correlation, 1);
            client.close().await.unwrap();
        }
        host.await.unwrap();
    }
}

#[tokio::test]
async fn open_feedback_accepts_trailing_s38iofb_and_rejects_unknown_trailing_object() {
    for (trailing_cp, expect_ok) in [(0xd402u16, true), (0xd405u16, false)] {
        let (mut client, mut socket) = connected(WireLimits::default()).await;
        let host = tokio::spawn(async move {
            open_request(&mut socket, 1, 2).await;
            let fb = feedback();
            let iofb = [0u8; 59];
            let body_len = (4 + fb.len()) + (4 + iofb.len());
            let mut frame = Vec::with_capacity(6 + body_len);
            frame.extend_from_slice(&((6 + body_len) as u16).to_be_bytes());
            frame.extend_from_slice(&[0xd0, 3, 0, 1]);
            frame.extend_from_slice(&((4 + fb.len()) as u16).to_be_bytes());
            frame.extend_from_slice(&0xd404u16.to_be_bytes());
            frame.extend_from_slice(&fb);
            frame.extend_from_slice(&((4 + iofb.len()) as u16).to_be_bytes());
            frame.extend_from_slice(&trailing_cp.to_be_bytes());
            frame.extend_from_slice(&iofb);
            socket.write_all(&frame).await.unwrap();
            if expect_ok {
                close_request(&mut socket, 2, 1).await;
                close_ack(&mut socket, 2).await;
            }
            closed(&mut socket).await;
        });
        let target = target();
        let layout = layout();
        let res = client.open_member(&target, &layout, options()).await;
        if expect_ok {
            let file = res.unwrap();
            assert_eq!(file.metadata().record_bytes(), 9);
            file.close().await.unwrap();
            client.close().await.unwrap();
        } else {
            let _ = res.unwrap_err();
            assert!(!client.is_open());
        }
        host.await.unwrap();
    }
}
