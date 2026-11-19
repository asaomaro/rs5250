//! A fixed File peer checks explicit mutation intent and acknowledged byte ranges.
use super::{
    transfer::{HANDLE, PATH, connect_peer, expected_close, opened, path, receive, status},
    *,
};
use crate::ifs::{IfsPath, IfsWriteMode, IfsWriteOptions};
use ts5250_ebcdic::strict::StrictError;

#[derive(Clone, Copy, Debug)]
struct OpenSpec {
    duplicate: u16,
    share: u16,
    tag: u16,
}

const CREATE: OpenSpec = OpenSpec {
    duplicate: 4,
    share: 0,
    tag: 0,
};
const REPLACE: OpenSpec = OpenSpec {
    duplicate: 16,
    share: u16::MAX,
    tag: 0,
};
const UPDATE: OpenSpec = OpenSpec {
    duplicate: 8,
    share: u16::MAX,
    tag: 0,
};

async fn expected_open(peer: &mut TcpStream, level: u16, corr: u32, spec: OpenSpec) -> usize {
    let width = if level < 16 { 36 } else { 44 };
    let payload = receive(peer, corr, 2, width).await;
    let mut template = vec![0; width];
    template[2..4].copy_from_slice(&1200_u16.to_be_bytes());
    template[4..8].copy_from_slice(&1_u32.to_be_bytes());
    template[8..10].copy_from_slice(&spec.tag.to_be_bytes());
    template[10..12].copy_from_slice(&2_u16.to_be_bytes());
    template[12..14].copy_from_slice(&spec.share.to_be_bytes());
    template[16..18].copy_from_slice(&spec.duplicate.to_be_bytes());
    template[26..28].copy_from_slice(&1_u16.to_be_bytes());
    assert_eq!(payload[..width], template);
    let name: Vec<_> = PATH.encode_utf16().flat_map(u16::to_be_bytes).collect();
    assert_eq!(
        payload[width..width + 4],
        ((name.len() + 6) as u32).to_be_bytes()
    );
    assert_eq!(payload[width + 4..width + 6], [0, 2]);
    assert_eq!(payload[width + 6..], name);
    20 + payload.len()
}

struct ExpectedWrite<'a> {
    level: u16,
    offset: u64,
    more: bool,
    force: bool,
    data: &'a [u8],
}

async fn expected_write(peer: &mut TcpStream, corr: u32, spec: ExpectedWrite<'_>) {
    let width = if spec.level < 16 { 18 } else { 34 };
    let payload = receive(peer, corr, 4, width).await;
    let mut template = vec![0; width];
    template[1] = u8::from(spec.more);
    template[2..6].copy_from_slice(&HANDLE);
    if spec.level < 16 {
        template[10..14].copy_from_slice(&(spec.offset as u32).to_be_bytes());
    } else {
        template[26..34].copy_from_slice(&spec.offset.to_be_bytes());
    }
    template[14..16].copy_from_slice(&(2 + u16::from(spec.force)).to_be_bytes());
    template[16..18].copy_from_slice(&u16::MAX.to_be_bytes());
    assert_eq!(payload[..width], template);
    assert_eq!(
        payload[width..width + 4],
        ((spec.data.len() + 6) as u32).to_be_bytes()
    );
    assert_eq!(payload[width + 4..width + 6], [0, 32]);
    assert_eq!(&payload[width + 6..], spec.data);
}

async fn written(peer: &mut TcpStream, corr: u32, rc: u16, unwritten: u32) {
    let mut template = [0; 12];
    template[2..4].copy_from_slice(&rc.to_be_bytes());
    template[8..12].copy_from_slice(&unwritten.to_be_bytes());
    send(peer, corr, 0x800b, &template, &[]).await;
}

#[tokio::test]
async fn exclusive_empty_creation_and_wide_updates_have_distinct_wire_intents() {
    let (connection, mut peer) = connect_peer().await;
    let offset = 0x1000_1234_5678;
    let host = tokio::spawn(async move {
        directory::bootstrap(&mut peer, 24).await;
        expected_open(&mut peer, 24, 2, CREATE).await;
        opened(&mut peer, 24, 2).await;
        expected_close(&mut peer, 3).await;
        status(&mut peer, 3, 0x8004, 0).await;
        expected_open(&mut peer, 24, 4, UPDATE).await;
        opened(&mut peer, 24, 4).await;
        expected_write(
            &mut peer,
            5,
            ExpectedWrite {
                level: 24,
                offset,
                more: true,
                force: true,
                data: b"abc",
            },
        )
        .await;
        written(&mut peer, 5, 0, 0).await;
        expected_write(
            &mut peer,
            6,
            ExpectedWrite {
                level: 24,
                offset: offset + 3,
                more: false,
                force: true,
                data: b"de",
            },
        )
        .await;
        written(&mut peer, 6, 0, 0).await;
        expected_close(&mut peer, 7).await;
        status(&mut peer, 7, 0x8004, 0).await;
        closed(&mut peer).await;
    });
    let mut client = IfsClient::open(connection, IfsOptions::default())
        .await
        .unwrap();
    let creation = client.create_file(&path()).await;
    assert_eq!(creation.mode(), IfsWriteMode::CreateNew);
    assert_eq!(creation.requested_bytes(), Some(0));
    assert_eq!(creation.acknowledged_bytes(), 0);
    assert!(matches!(creation.open(), IfsWriteOpen::Acknowledged(_)));
    assert!(matches!(creation.end(), IfsWriteEnd::Complete));
    assert!(matches!(creation.cleanup(), IfsFileCleanup::Acknowledged));
    let mode = IfsWriteMode::UpdateExisting { offset };
    let options = IfsWriteOptions::new(mode)
        .with_limits(16, 3, 2, 1024)
        .unwrap()
        .with_force_to_storage(true);
    let outcome = client.write_file(&path(), b"abcde", options).await;
    assert_eq!(outcome.mode().offset(), offset);
    assert_eq!(outcome.acknowledged_bytes(), 5);
    assert_eq!(outcome.requested_bytes(), Some(5));
    assert!(matches!(outcome.end(), IfsWriteEnd::Complete));
    assert!(matches!(outcome.cleanup(), IfsFileCleanup::Acknowledged));
    assert!(client.is_open());
    client.close().await.unwrap();
    host.await.unwrap();
}

#[tokio::test]
async fn narrow_replace_stops_at_the_partial_count_and_closes_without_retry() {
    let (connection, mut peer) = connect_peer().await;
    let secret = b"some bytes";
    let host = tokio::spawn(async move {
        directory::bootstrap(&mut peer, 8).await;
        expected_open(&mut peer, 8, 2, REPLACE).await;
        opened(&mut peer, 8, 2).await;
        expected_write(
            &mut peer,
            3,
            ExpectedWrite {
                level: 8,
                offset: 0,
                more: true,
                force: false,
                data: &secret[..4],
            },
        )
        .await;
        written(&mut peer, 3, 0, 3).await;
        expected_close(&mut peer, 4).await;
        status(&mut peer, 4, 0x8001, 0).await;
        closed(&mut peer).await;
    });
    let mut client = IfsClient::open(connection, IfsOptions::default())
        .await
        .unwrap();
    let options = IfsWriteOptions::new(IfsWriteMode::ReplaceExisting)
        .with_limits(16, 4, 3, 1024)
        .unwrap();
    let outcome = client.write_file(&path(), secret, options).await;
    assert_eq!(outcome.acknowledged_bytes(), 1);
    assert_eq!(outcome.requested_bytes(), Some(10));
    assert!(matches!(outcome.open(), IfsWriteOpen::Acknowledged(_)));
    assert!(matches!(
        outcome.end(),
        IfsWriteEnd::Partial {
            unwritten_in_last_request: 3
        }
    ));
    assert!(matches!(outcome.cleanup(), IfsFileCleanup::Acknowledged));
    assert!(!format!("{outcome:?}").contains("some bytes"));
    client.close().await.unwrap();
    host.await.unwrap();
}

#[tokio::test]
async fn invalid_entire_write_preflight_leaves_mutating_open_unsent() {
    let (connection, mut peer) = connect_peer().await;
    let host = tokio::spawn(async move {
        directory::bootstrap(&mut peer, 8).await;
        expected_open(&mut peer, 8, 2, CREATE).await;
        status(&mut peer, 2, 0x8001, 4).await;
        closed(&mut peer).await;
    });
    let mut client = IfsClient::open(connection, IfsOptions::default())
        .await
        .unwrap();
    let explicit = IfsWriteOptions::new(IfsWriteMode::ReplaceExisting);
    let target = path();
    for (options, data) in [
        (
            IfsWriteOptions::new(IfsWriteMode::UpdateExisting {
                offset: i32::MAX as u64 - 1,
            }),
            &b"ab"[..],
        ),
        (
            IfsWriteOptions::new(IfsWriteMode::UpdateExisting { offset: 0 }),
            &b""[..],
        ),
        (explicit.with_limits(5, 4, 4, 2048).unwrap(), &b"abcdef"[..]),
        (
            explicit.with_limits(16, 4, 1, 2048).unwrap(),
            &b"abcdef"[..],
        ),
        (explicit.with_limits(16, 4, 2, 160).unwrap(), &b"abcdef"[..]),
    ] {
        let rejected = client.write_file(&target, data, options).await;
        assert_eq!(rejected.open(), IfsWriteOpen::NotSent);
        assert!(
            matches!(rejected.end(), IfsWriteEnd::Failed(error) if error.delivery() == Delivery::NotSent)
        );
    }
    let rejected = client
        .write_file(&IfsPath::new("/").unwrap(), b"x", explicit)
        .await;
    assert_eq!(rejected.open(), IfsWriteOpen::NotSent);
    for (text, ccsid, kind) in [
        ("A日本", 819, StrictError::Unmappable),
        ("abc", 65535, StrictError::Unsupported),
    ] {
        let rejected = client.write_text_file(&target, text, ccsid, explicit).await;
        assert_eq!(rejected.requested_bytes(), None);
        assert_eq!(rejected.open(), IfsWriteOpen::NotSent);
        assert!(
            matches!(rejected.end(), IfsWriteEnd::Failed(error) if error.kind() == IfsFailureKind::TextEncoding(kind))
        );
    }
    let outcome = client.create_file(&path()).await;
    assert!(
        matches!(outcome.end(), IfsWriteEnd::Failed(error) if error.delivery() == Delivery::ReplyReceived)
    );
    assert_eq!(outcome.open(), IfsWriteOpen::Refused);
    assert!(matches!(outcome.cleanup(), IfsFileCleanup::NotOpened));
    assert!(client.is_open());
    client.close().await.unwrap();
    host.await.unwrap();
}

#[tokio::test]
async fn accepted_replace_survives_a_later_known_unsent_write() {
    let (connection, mut peer) = connect_peer().await;
    let host = tokio::spawn(async move {
        directory::bootstrap(&mut peer, 24).await;
        expected_open(&mut peer, 24, 2, REPLACE).await;
        let mut reply = [0; 77];
        reply[2..6].copy_from_slice(&HANDLE);
        send(&mut peer, 2, 0x8002, &reply, &[(0x38, &[0, 0])]).await;
        expected_close(&mut peer, 3).await;
        status(&mut peer, 3, 0x8004, 0).await;
        closed(&mut peer).await;
    });
    let mut client = IfsClient::open(connection, IfsOptions::default())
        .await
        .unwrap();
    let wire = (20 + 44 + 6 + 2 * PATH.len()) + (20 + 77) + (60 + 3 + 32) + (41 + 28);
    let options = IfsWriteOptions::new(IfsWriteMode::ReplaceExisting)
        .with_limits(8, 3, 1, wire)
        .unwrap();
    let outcome = client.write_file(&path(), b"abc", options).await;
    assert_eq!(outcome.acknowledged_bytes(), 0);
    assert!(matches!(outcome.open(), IfsWriteOpen::Acknowledged(_)));
    assert!(
        matches!(outcome.end(), IfsWriteEnd::Failed(error) if error.stage() == IfsStage::Write && error.delivery() == Delivery::NotSent)
    );
    assert!(matches!(outcome.cleanup(), IfsFileCleanup::Acknowledged));
    client.close().await.unwrap();
    host.await.unwrap();
}

#[tokio::test]
async fn generic_success_bad_count_and_lost_ack_preserve_only_prior_write_bytes() {
    for case in 0..4 {
        let (connection, mut peer) = connect_peer().await;
        let host = tokio::spawn(async move {
            directory::bootstrap(&mut peer, 24).await;
            expected_open(&mut peer, 24, 2, CREATE).await;
            opened(&mut peer, 24, 2).await;
            expected_write(
                &mut peer,
                3,
                ExpectedWrite {
                    level: 24,
                    offset: 0,
                    more: true,
                    force: false,
                    data: b"ab",
                },
            )
            .await;
            written(&mut peer, 3, 0, 0).await;
            expected_write(
                &mut peer,
                4,
                ExpectedWrite {
                    level: 24,
                    offset: 2,
                    more: false,
                    force: false,
                    data: b"c",
                },
            )
            .await;
            match case {
                0 => status(&mut peer, 4, 0x8001, 0).await,
                1 => written(&mut peer, 4, 0, 2).await,
                2 => peer.shutdown().await.unwrap(),
                _ => {
                    written(&mut peer, 4, 5, 1).await;
                    expected_close(&mut peer, 5).await;
                    status(&mut peer, 5, 0x8004, 5).await;
                }
            }
            closed(&mut peer).await;
        });
        let mut client = IfsClient::open(connection, IfsOptions::default())
            .await
            .unwrap();
        let options = IfsWriteOptions::new(IfsWriteMode::CreateNew)
            .with_limits(8, 2, 2, 1024)
            .unwrap();
        let outcome = client.write_file(&path(), b"abc", options).await;
        assert_eq!(outcome.acknowledged_bytes(), 2);
        assert!(matches!(outcome.open(), IfsWriteOpen::Acknowledged(_)));
        let IfsWriteEnd::Failed(error) = outcome.end() else {
            panic!("WRITE lacks a positive count")
        };
        assert_eq!(error.stage(), IfsStage::Write);
        match case {
            0 => assert_eq!(error.kind(), IfsFailureKind::WriteCountUnconfirmed),
            1 => assert!(matches!(error.kind(), IfsFailureKind::InvalidResponse(_))),
            2 => assert_eq!(error.delivery(), Delivery::PossiblySent),
            _ => assert_eq!(error.kind(), IfsFailureKind::HostRefused { return_code: 5 }),
        }
        if case == 3 {
            assert!(matches!(outcome.cleanup(), IfsFileCleanup::Refused(_)));
        } else {
            assert!(matches!(outcome.cleanup(), IfsFileCleanup::Unknown(None)));
        }
        assert!(!client.is_open());
        host.await.unwrap();
    }
}

#[tokio::test]
async fn explicit_text_uses_a_new_tag_and_the_complete_encoded_bytes() {
    let (connection, mut peer) = connect_peer().await;
    let host = tokio::spawn(async move {
        directory::bootstrap(&mut peer, 24).await;
        expected_open(&mut peer, 24, 2, OpenSpec { tag: 850, ..CREATE }).await;
        opened(&mut peer, 24, 2).await;
        expected_write(
            &mut peer,
            3,
            ExpectedWrite {
                level: 24,
                offset: 0,
                more: false,
                force: false,
                data: &[0x63, 0x82],
            },
        )
        .await;
        written(&mut peer, 3, 0, 0).await;
        expected_close(&mut peer, 4).await;
        status(&mut peer, 4, 0x8004, 0).await;
        expected_open(&mut peer, 24, 5, UPDATE).await;
        opened(&mut peer, 24, 5).await;
        expected_write(
            &mut peer,
            6,
            ExpectedWrite {
                level: 24,
                offset: 3,
                more: false,
                force: false,
                data: &[0xc3, 0xa9],
            },
        )
        .await;
        written(&mut peer, 6, 0, 0).await;
        expected_close(&mut peer, 7).await;
        status(&mut peer, 7, 0x8004, 0).await;
        closed(&mut peer).await;
    });
    let mut client = IfsClient::open(connection, IfsOptions::default())
        .await
        .unwrap();
    let options = IfsWriteOptions::new(IfsWriteMode::CreateNew);
    let outcome = client.write_text_file(&path(), "cé", 850, options).await;
    assert_eq!(outcome.acknowledged_bytes(), 2);
    assert!(matches!(outcome.cleanup(), IfsFileCleanup::Acknowledged));
    let options = IfsWriteOptions::new(IfsWriteMode::UpdateExisting { offset: 3 });
    let outcome = client.write_text_file(&path(), "é", 1208, options).await;
    assert_eq!(outcome.acknowledged_bytes(), 2);
    assert!(matches!(outcome.cleanup(), IfsFileCleanup::Acknowledged));
    client.close().await.unwrap();
    host.await.unwrap();
}

#[tokio::test]
async fn cancelling_after_dispatched_write_drops_the_original_socket() {
    let (connection, mut peer) = connect_peer().await;
    let (dispatched, observed) = tokio::sync::oneshot::channel();
    let host = tokio::spawn(async move {
        directory::bootstrap(&mut peer, 24).await;
        expected_open(&mut peer, 24, 2, REPLACE).await;
        opened(&mut peer, 24, 2).await;
        expected_write(
            &mut peer,
            3,
            ExpectedWrite {
                level: 24,
                offset: 0,
                more: false,
                force: false,
                data: b"abc",
            },
        )
        .await;
        dispatched.send(()).unwrap();
        closed(&mut peer).await;
    });
    let mut client = IfsClient::open(connection, IfsOptions::default())
        .await
        .unwrap();
    {
        let target = path();
        let write = client.write_file(
            &target,
            b"abc",
            IfsWriteOptions::new(IfsWriteMode::ReplaceExisting),
        );
        tokio::pin!(write);
        tokio::select! {
            signal = observed => signal.unwrap(),
            reply = &mut write => panic!("WRITE completed without a reply: {reply:?}"),
        }
    }
    assert!(!client.is_open());
    host.await.unwrap();
}

#[tokio::test]
async fn lost_open_reply_keeps_the_create_effect_unknown() {
    let (connection, mut peer) = connect_peer().await;
    let host = tokio::spawn(async move {
        directory::bootstrap(&mut peer, 24).await;
        expected_open(&mut peer, 24, 2, CREATE).await;
        peer.shutdown().await.unwrap();
        closed(&mut peer).await;
    });
    let mut client = IfsClient::open(connection, IfsOptions::default())
        .await
        .unwrap();
    let outcome = client.create_file(&path()).await;
    assert_eq!(outcome.open(), IfsWriteOpen::Unknown);
    assert_eq!(outcome.acknowledged_bytes(), 0);
    assert!(
        matches!(outcome.end(), IfsWriteEnd::Failed(error) if error.stage() == IfsStage::Open && error.delivery() == Delivery::PossiblySent)
    );
    assert!(matches!(outcome.cleanup(), IfsFileCleanup::Unknown(None)));
    assert!(!client.is_open());
    host.await.unwrap();
}
