//! The File peer validates offsets and affinity independently of the production packet builders.
use super::*;
use crate::ifs::{IfsPath, IfsReadLimit, IfsReadOptions};

const HANDLE: [u8; 4] = [0x31, 0x42, 0x53, 0x64];
const PATH: &str = "/fixture/bytes";

async fn receive(peer: &mut TcpStream, corr: u32, id: u16, width: usize) -> Vec<u8> {
    let mut header = [0; 20];
    tokio::time::timeout(Duration::from_secs(3), peer.read_exact(&mut header))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(header[4..12], [0, 0, 0xe0, 2, 0, 0, 0, 0]);
    assert_eq!(header[12..16], corr.to_be_bytes());
    assert_eq!(header[16..18], (width as u16).to_be_bytes());
    assert_eq!(header[18..], id.to_be_bytes());
    let size = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
    assert!((20 + width..1024).contains(&size));
    let mut body = vec![0; size - 20];
    peer.read_exact(&mut body).await.unwrap();
    body
}

async fn expected_open(peer: &mut TcpStream, level: u16, corr: u32) {
    let width = if level < 16 { 36 } else { 44 };
    let body = receive(peer, corr, 2, width).await;
    assert_eq!(
        body[..18],
        [0, 0, 4, 176, 0, 0, 0, 1, 4, 176, 0, 1, 255, 255, 0, 0, 0, 8]
    );
    assert_eq!(body[26..28], [0, 1]);
    let name: Vec<u8> = PATH.encode_utf16().flat_map(u16::to_be_bytes).collect();
    assert_eq!(
        body[width..width + 4],
        ((name.len() + 6) as u32).to_be_bytes()
    );
    assert_eq!(body[width + 4..width + 6], [0, 2]);
    assert_eq!(body[width + 6..], name);
}

async fn opened(peer: &mut TcpStream, level: u16, corr: u32) {
    let mut reply = vec![0; if level < 16 { 46 } else { 77 }];
    reply[2..6].copy_from_slice(&HANDLE);
    if level < 16 {
        reply[42..46].copy_from_slice(&0xf000_0001_u32.to_be_bytes());
    } else {
        reply[69..77].copy_from_slice(&0x1_f000_0001_u64.to_be_bytes());
    }
    send(peer, corr, 0x8002, &reply, &[]).await;
}

async fn expected_read(peer: &mut TcpStream, level: u16, corr: u32, offset: u64, size: u32) {
    let width = if level < 16 { 22 } else { 38 };
    let body = receive(peer, corr, 3, width).await;
    assert_eq!(body.len(), width);
    assert_eq!(body[..2], [0, 0]);
    assert_eq!(body[2..6], HANDLE);
    assert_eq!(body[14..18], size.to_be_bytes());
    if level < 16 {
        assert_eq!(body[10..14], (offset as u32).to_be_bytes());
    } else {
        assert_eq!(body[10..14], [0; 4]);
        assert_eq!(body[30..38], offset.to_be_bytes());
    }
}

async fn expected_close(peer: &mut TcpStream, corr: u32) {
    let body = receive(peer, corr, 9, 21).await;
    assert_eq!(body.len(), 21);
    assert_eq!(body[2..6], HANDLE);
    assert_eq!(body[6..12], [0, 2, 255, 255, 0, 100]);
    assert_eq!(body[12..], [0; 9]);
}

async fn data(peer: &mut TcpStream, corr: u32, more: bool, body: &[u8]) {
    send(
        peer,
        corr,
        0x8003,
        &[0, u8::from(more), 0, 0],
        &[(0x20, body)],
    )
    .await;
}

async fn status(peer: &mut TcpStream, corr: u32, kind: u16, rc: u8) {
    send(peer, corr, kind, &[0, 0, 0, rc], &[]).await;
}

async fn connect_peer() -> (Connection, TcpStream) {
    connected(Service::File, 0x70500, WireLimits::default()).await
}

fn path() -> IfsPath {
    IfsPath::new(PATH).unwrap()
}

#[tokio::test]
async fn wide_offsets_follow_validated_progress_in_the_same_handle() {
    let (connection, mut peer) = connect_peer().await;
    let start = 0x1020_3040_5060;
    let host = tokio::spawn(async move {
        directory::bootstrap(&mut peer, 24).await;
        expected_open(&mut peer, 24, 2).await;
        opened(&mut peer, 24, 2).await;
        expected_read(&mut peer, 24, 3, start, 4).await;
        data(&mut peer, 3, true, b"ab").await;
        data(&mut peer, 3, true, b"c").await;
        status(&mut peer, 3, 0x8001, 0).await;
        expected_read(&mut peer, 24, 4, start + 3, 1).await;
        data(&mut peer, 4, false, b"d").await;
        expected_close(&mut peer, 5).await;
        status(&mut peer, 5, 0x8004, 0).await;
        closed(&mut peer).await;
    });
    let mut client = IfsClient::open(connection, IfsOptions::default())
        .await
        .unwrap();
    let result = client
        .read_file(&path(), IfsReadOptions::range(start, 4).unwrap())
        .await;
    assert_eq!(result.body().expose(), b"abcd");
    assert_eq!(result.open_attributes().unwrap().size_bytes, 0x1_f000_0001);
    assert!(matches!(result.end(), IfsReadEnd::RangeComplete));
    assert!(matches!(result.cleanup(), IfsFileCleanup::Acknowledged));
    assert!(client.is_open());
    assert!(!format!("{result:?}").contains("abcd"));
    client.close().await.unwrap();
    host.await.unwrap();
}

#[tokio::test]
async fn legacy_offsets_and_both_eof_forms_keep_close_separate() {
    for empty_data in [false, true] {
        let (connection, mut peer) = connect_peer().await;
        let host = tokio::spawn(async move {
            directory::bootstrap(&mut peer, 8).await;
            expected_open(&mut peer, 8, 2).await;
            opened(&mut peer, 8, 2).await;
            expected_read(&mut peer, 8, 3, 0x1020_3040, 8).await;
            data(&mut peer, 3, false, b"x").await;
            expected_read(&mut peer, 8, 4, 0x1020_3041, 8).await;
            if empty_data {
                data(&mut peer, 4, false, b"").await;
            } else {
                status(&mut peer, 4, 0x8001, 22).await;
            }
            expected_close(&mut peer, 5).await;
            status(&mut peer, 5, 0x8001, 5).await;
            closed(&mut peer).await;
        });
        let mut client = IfsClient::open(connection, IfsOptions::default())
            .await
            .unwrap();
        let invalid = client
            .read_file(&path(), IfsReadOptions::range(i32::MAX as u64, 1).unwrap())
            .await;
        assert!(
            matches!(invalid.end(), IfsReadEnd::Failed(error) if error.delivery() == Delivery::NotSent)
        );
        let options = IfsReadOptions::from_offset(0x1020_3040)
            .unwrap()
            .with_limits(32, 8, 4, 1024)
            .unwrap();
        let result = client.read_file(&path(), options).await;
        assert_eq!(result.body().expose(), b"x");
        assert_eq!(result.open_attributes().unwrap().size_bytes, 0xf000_0001);
        assert!(matches!(result.end(), IfsReadEnd::Eof));
        assert!(
            matches!(result.cleanup(), IfsFileCleanup::Refused(error) if error.kind() == IfsFailureKind::HostRefused { return_code: 5 })
        );
        assert!(!client.is_open());
        host.await.unwrap();
    }
}

#[tokio::test]
async fn no_progress_overlength_and_lost_chain_have_distinct_prefixes() {
    for mode in 0..3 {
        let (connection, mut peer) = connect_peer().await;
        let host = tokio::spawn(async move {
            directory::bootstrap(&mut peer, 24).await;
            expected_open(&mut peer, 24, 2).await;
            opened(&mut peer, 24, 2).await;
            expected_read(&mut peer, 24, 3, 0, 3).await;
            match mode {
                0 => status(&mut peer, 3, 0x8001, 0).await,
                1 => {
                    data(&mut peer, 3, true, b"ab").await;
                    data(&mut peer, 3, false, b"cd").await;
                }
                _ => {
                    data(&mut peer, 3, true, b"ab").await;
                    peer.shutdown().await.unwrap();
                }
            }
            closed(&mut peer).await;
        });
        let mut client = IfsClient::open(connection, IfsOptions::default())
            .await
            .unwrap();
        let result = client
            .read_file(&path(), IfsReadOptions::range(0, 3).unwrap())
            .await;
        let expected = if mode == 0 {
            b"".as_slice()
        } else {
            b"ab".as_slice()
        };
        assert_eq!(result.body().expose(), expected);
        assert!(
            matches!(result.end(), IfsReadEnd::Failed(error) if error.stage() == IfsStage::Read)
        );
        assert!(matches!(result.cleanup(), IfsFileCleanup::Unknown(None)));
        assert!(!client.is_open());
        host.await.unwrap();
    }
}

#[tokio::test]
async fn finite_read_budget_closes_a_known_handle_without_asking_for_more_data() {
    for (cap, expected) in [(3, IfsReadLimit::BodyBytes), (4, IfsReadLimit::Requests)] {
        let (connection, mut peer) = connect_peer().await;
        let host = tokio::spawn(async move {
            directory::bootstrap(&mut peer, 24).await;
            expected_open(&mut peer, 24, 2).await;
            opened(&mut peer, 24, 2).await;
            expected_read(&mut peer, 24, 3, 0, 3).await;
            data(&mut peer, 3, false, b"abc").await;
            expected_close(&mut peer, 4).await;
            status(&mut peer, 4, 0x8004, 0).await;
            closed(&mut peer).await;
        });
        let mut client = IfsClient::open(connection, IfsOptions::default())
            .await
            .unwrap();
        let options = IfsReadOptions::default()
            .with_limits(cap, 3, 1, 1024)
            .unwrap();
        let result = client.read_file(&path(), options).await;
        assert_eq!(result.body().expose(), b"abc");
        assert!(matches!(result.end(), IfsReadEnd::Limit(limit) if *limit == expected));
        assert!(matches!(result.cleanup(), IfsFileCleanup::Acknowledged));
        client.close().await.unwrap();
        host.await.unwrap();
    }
}

#[tokio::test]
async fn known_missing_open_keeps_socket_and_never_uses_a_handle() {
    let (connection, mut peer) = connect_peer().await;
    let host = tokio::spawn(async move {
        directory::bootstrap(&mut peer, 24).await;
        for corr in [2, 3] {
            expected_open(&mut peer, 24, corr).await;
            status(&mut peer, corr, 0x8001, 2).await;
        }
        closed(&mut peer).await;
    });
    let mut client = IfsClient::open(connection, IfsOptions::default())
        .await
        .unwrap();
    let tight = IfsReadOptions::default().with_limits(8, 4, 1, 64).unwrap();
    let result = client.read_file(&path(), tight).await;
    assert!(
        matches!(result.end(), IfsReadEnd::Failed(error) if error.delivery() == Delivery::NotSent)
    );
    for _ in 0..2 {
        let result = client.read_file(&path(), IfsReadOptions::default()).await;
        assert!(result.open_attributes().is_none());
        assert!(matches!(result.cleanup(), IfsFileCleanup::NotOpened));
        assert!(
            matches!(result.end(), IfsReadEnd::Failed(error) if error.kind() == IfsFailureKind::HostRefused { return_code: 2 })
        );
        assert!(client.is_open());
    }
    client.close().await.unwrap();
    host.await.unwrap();
}

#[tokio::test]
async fn read_wire_budget_reserves_handle_cleanup_after_open() {
    let (connection, mut peer) = connect_peer().await;
    let host = tokio::spawn(async move {
        directory::bootstrap(&mut peer, 24).await;
        expected_open(&mut peer, 24, 2).await;
        opened(&mut peer, 24, 2).await;
        expected_close(&mut peer, 3).await;
        status(&mut peer, 3, 0x8004, 0).await;
        closed(&mut peer).await;
    });
    let mut client = IfsClient::open(connection, IfsOptions::default())
        .await
        .unwrap();
    // The entire OPEN and reserved CLOSE fit, leaving no bytes for a READ.
    let wire = (20 + 44 + 6 + 2 * PATH.len()) + (20 + 77) + (41 + 24);
    let options = IfsReadOptions::default()
        .with_limits(8, 4, 1, wire)
        .unwrap();
    let result = client.read_file(&path(), options).await;
    assert!(
        matches!(result.end(), IfsReadEnd::Failed(error) if error.kind() == IfsFailureKind::WorkLimit && error.stage() == IfsStage::Read && error.delivery() == Delivery::NotSent)
    );
    assert!(matches!(result.cleanup(), IfsFileCleanup::Acknowledged));
    client.close().await.unwrap();
    host.await.unwrap();
}

#[tokio::test]
async fn dropping_a_read_future_retires_the_socket_with_the_live_handle() {
    let (connection, mut peer) = connect_peer().await;
    let (dispatched, observed) = tokio::sync::oneshot::channel();
    let host = tokio::spawn(async move {
        directory::bootstrap(&mut peer, 24).await;
        expected_open(&mut peer, 24, 2).await;
        opened(&mut peer, 24, 2).await;
        expected_read(&mut peer, 24, 3, 0, 3).await;
        dispatched.send(()).unwrap();
        closed(&mut peer).await;
    });
    let mut client = IfsClient::open(connection, IfsOptions::default())
        .await
        .unwrap();
    {
        let path = path();
        let read = client.read_file(&path, IfsReadOptions::range(0, 3).unwrap());
        tokio::pin!(read);
        tokio::select! {
            result = &mut read => panic!("READ unexpectedly completed: {result:?}"),
            signal = observed => signal.unwrap(),
        }
    }
    assert!(!client.is_open());
    host.await.unwrap();
}

#[tokio::test]
async fn missing_close_acknowledgement_preserves_confirmed_eof() {
    let (connection, mut peer) = connect_peer().await;
    let host = tokio::spawn(async move {
        directory::bootstrap(&mut peer, 24).await;
        expected_open(&mut peer, 24, 2).await;
        opened(&mut peer, 24, 2).await;
        expected_read(&mut peer, 24, 3, 0, 3).await;
        data(&mut peer, 3, true, b"ab").await;
        status(&mut peer, 3, 0x8001, 22).await;
        expected_close(&mut peer, 4).await;
        peer.shutdown().await.unwrap();
    });
    let mut client = IfsClient::open(connection, IfsOptions::default())
        .await
        .unwrap();
    let result = client
        .read_file(&path(), IfsReadOptions::range(0, 3).unwrap())
        .await;
    assert_eq!(result.body().expose(), b"ab");
    assert!(matches!(result.end(), IfsReadEnd::Eof));
    assert!(
        matches!(result.cleanup(), IfsFileCleanup::Unknown(Some(error)) if error.stage() == IfsStage::Close)
    );
    assert!(!client.is_open());
    host.await.unwrap();
}
