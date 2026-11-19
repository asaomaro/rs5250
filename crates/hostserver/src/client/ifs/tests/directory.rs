//! Fixed File peers verify the entire directory exchange, without the production wire encoder.
use super::*;
use crate::ifs::{IfsListOptions, IfsNotFound, IfsObjectKind, IfsPageEnd, IfsPath, IfsStat};

const FIRST: [u8; 4] = [1, 2, 3, 4];
const SECOND: [u8; 4] = [0, 0, 1, 7];
const THIRD: [u8; 4] = [0, 0, 1, 8];

fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_be_bytes).collect()
}

pub(super) async fn bootstrap(peer: &mut TcpStream, level: u16) {
    request(peer, 16, &[1200, 13488, 61952]).await;
    send(
        peer,
        1,
        0x8009,
        &attributes(level, 0, 1_073_741_824),
        &[(10, &1200_u16.to_be_bytes())],
    )
    .await;
}

async fn list_request(
    peer: &mut TcpStream,
    corr: u32,
    target: &str,
    max: u16,
    restart: Option<[u8; 4]>,
) {
    let mut header = [0; 20];
    tokio::time::timeout(Duration::from_secs(3), peer.read_exact(&mut header))
        .await
        .unwrap()
        .unwrap();
    let total = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
    assert!((46..1024).contains(&total));
    assert_eq!(&header[4..12], &[0, 0, 0xe0, 2, 0, 0, 0, 0]);
    assert_eq!(&header[12..16], &corr.to_be_bytes());
    assert_eq!(&header[16..20], &[0, 20, 0, 10]);
    let mut frame = header.to_vec();
    frame.resize(total, 0);
    peer.read_exact(&mut frame[20..]).await.unwrap();
    let mut expected = [0; 20];
    expected[6..8].copy_from_slice(&1200_u16.to_be_bytes());
    expected[8..12].copy_from_slice(&1_u32.to_be_bytes());
    expected[14..16].copy_from_slice(&max.to_be_bytes());
    expected[16..18].copy_from_slice(&1_u16.to_be_bytes());
    assert_eq!(frame[20..40], expected);
    let view = FrameView::parse_exact(&frame, WireLimits::default()).unwrap();
    let params = view
        .parameters()
        .unwrap()
        .map(|p| (p.code_point(), p.expose_data().to_vec()))
        .collect::<Vec<_>>();
    let mut expected = vec![(2, utf16(target))];
    if let Some(restart) = restart {
        expected.push((14, restart.to_vec()));
    }
    assert_eq!(params, expected);
}

fn row_template(restart: [u8; 4], level: u16, kind: u16) -> Vec<u8> {
    let mut template = vec![0; if level >= 8 { 93 } else { 61 }];
    template[..2].copy_from_slice(&1_u16.to_be_bytes());
    template[2..6].copy_from_slice(&(-60_i32).to_be_bytes());
    template[6..10].copy_from_slice(&437_u32.to_be_bytes());
    template[10..14].copy_from_slice(&3000_i32.to_be_bytes());
    template[14..18].copy_from_slice(&10_u32.to_be_bytes());
    template[18..22].copy_from_slice(&2000_i32.to_be_bytes());
    template[26..30].copy_from_slice(&0xf000_0011_u32.to_be_bytes());
    template[30..34].copy_from_slice(&0x0050_0000_u32.to_be_bytes());
    template[34..36].copy_from_slice(&kind.to_be_bytes());
    template[57..61].copy_from_slice(&restart);
    if level >= 8 {
        template[61..69].copy_from_slice(&0x0000_0067_89ab_cdef_i64.to_be_bytes());
        template[69..71].copy_from_slice(&17_u16.to_be_bytes());
        template[71] = u8::from(kind == 3);
    }
    template
}
async fn row(peer: &mut TcpStream, corr: u32, name: &str, restart: [u8; 4], level: u16, kind: u16) {
    send(
        peer,
        corr,
        0x8005,
        &row_template(restart, level, kind),
        &[(2, &utf16(name))],
    )
    .await;
}
async fn terminal(peer: &mut TcpStream, corr: u32, code: u16) {
    let code = code.to_be_bytes();
    send(peer, corr, 0x8001, &[0, 0, code[0], code[1]], &[]).await;
}

#[tokio::test]
async fn exact_stat_admits_decoded_metadata_and_distinguishes_both_missing_codes() {
    for level in [2, 24] {
        let (conn, mut peer) = connected(Service::File, 0x70501, WireLimits::default()).await;
        let host = async {
            bootstrap(&mut peer, level).await;
            list_request(&mut peer, 2, "/directory/帳票.canary", 2, None).await;
            row(&mut peer, 2, "帳票.CaseCanary", FIRST, level, 3).await;
            terminal(&mut peer, 2, 18).await;
            for (corr, code) in [(3, 2), (4, 3)] {
                list_request(&mut peer, corr, "/directory/absent", 2, None).await;
                terminal(&mut peer, corr, code).await;
            }
            closed(&mut peer).await;
        };
        let call = async {
            let mut ifs = IfsClient::open(conn, IfsOptions::default()).await.unwrap();
            let path = IfsPath::new("/directory/帳票.canary").unwrap();
            let IfsStat::Present(item) = ifs.stat(&path).await.unwrap() else {
                panic!("expected one entry")
            };
            assert_eq!(item.name(), "帳票.CaseCanary");
            assert_eq!(item.kind, IfsObjectKind::SymbolicLink);
            assert_eq!(item.attributes, 0x0050_0000);
            assert_eq!(item.created.seconds, -60);
            assert_eq!(item.created.microseconds, 437);
            assert_eq!(item.modified.seconds, 3000);
            assert_eq!(item.accessed.seconds, 2000);
            assert_eq!(
                item.size_bytes,
                if level >= 8 {
                    0x0000_0067_89ab_cdef
                } else {
                    0xf000_0011
                }
            );
            assert_eq!(item.symbolic_link, (level >= 8).then_some(true));
            assert_eq!(item.filesystem_type, (level >= 8).then_some(17));
            assert!(!format!("{item:?}").contains("CaseCanary"));
            let missing = IfsPath::new("/directory/absent").unwrap();
            assert!(matches!(
                ifs.stat(&missing).await.unwrap(),
                IfsStat::Missing(IfsNotFound::Entry)
            ));
            assert!(matches!(
                ifs.stat(&missing).await.unwrap(),
                IfsStat::Missing(IfsNotFound::ParentPath)
            ));
            ifs.close().await.unwrap();
        };
        tokio::join!(call, host);
    }
}

#[tokio::test]
async fn dot_rows_keep_the_wire_restart_and_empty_rc18_is_complete() {
    let (conn, mut peer) = connected(Service::File, 0x70501, WireLimits::default()).await;
    let host = async {
        bootstrap(&mut peer, 24).await;
        list_request(&mut peer, 2, "/*", 2, None).await;
        row(&mut peer, 2, ".", FIRST, 24, 2).await;
        row(&mut peer, 2, "..", SECOND, 24, 2).await;
        terminal(&mut peer, 2, 0).await;
        list_request(&mut peer, 3, "/*", 2, Some(SECOND)).await;
        row(&mut peer, 3, "NEXT", THIRD, 24, 90).await;
        terminal(&mut peer, 3, 0).await;
        list_request(&mut peer, 4, "/*", 2, Some(THIRD)).await;
        terminal(&mut peer, 4, 18).await;
        closed(&mut peer).await;
    };
    let call = async {
        let mut ifs = IfsClient::open(conn, IfsOptions::default()).await.unwrap();
        let root = IfsPath::new("/").unwrap();
        let options = IfsListOptions::new(2, 3, 4096).unwrap();
        {
            let mut cursor = ifs.list_directory(&root, options).unwrap();
            assert_eq!(format!("{cursor:?}"), "DirectoryCursor { redacted }");
            let page = cursor.next_page().await.unwrap().unwrap();
            assert!(page.entries.is_empty());
            assert_eq!(page.end, IfsPageEnd::More);
            let page = cursor.next_page().await.unwrap().unwrap();
            assert_eq!(page.end, IfsPageEnd::More);
            assert_eq!(page.entries[0].name(), "NEXT");
            assert_eq!(page.entries[0].kind, IfsObjectKind::Unknown(90));
            let page = cursor.next_page().await.unwrap().unwrap();
            assert_eq!(page.end, IfsPageEnd::Complete);
            assert!(page.entries.is_empty());
            assert!(cursor.next_page().await.unwrap().is_none());
        }
        ifs.close().await.unwrap();
    };
    tokio::join!(call, host);
}

#[tokio::test]
async fn maximum_page_leaves_the_sixty_fourth_frame_for_its_terminal() {
    for extra in [false, true] {
        let (conn, mut peer) = connected(Service::File, 0x70501, WireLimits::default()).await;
        let host = async {
            bootstrap(&mut peer, 24).await;
            list_request(&mut peer, 2, "/folder/*", 63, None).await;
            for count in 0_u32..63 {
                row(&mut peer, 2, "ENTRY", count.to_be_bytes(), 24, 1).await;
            }
            if extra {
                row(&mut peer, 2, "OVERFLOW", THIRD, 24, 1).await;
            } else {
                terminal(&mut peer, 2, 18).await;
            }
            closed(&mut peer).await;
        };
        let call = async {
            assert!(IfsListOptions::new(64, 1, 4096).is_err());
            let mut ifs = IfsClient::open(conn, IfsOptions::default()).await.unwrap();
            let path = IfsPath::new("/folder").unwrap();
            {
                let mut cursor = ifs
                    .list_directory(&path, IfsListOptions::default())
                    .unwrap();
                let result = cursor.next_page().await;
                if extra {
                    assert!(
                        matches!(result.unwrap_err().kind(), IfsFailureKind::InvalidResponse(e)
                        if e.kind() == ErrorKind::ParameterLimit)
                    );
                } else {
                    let page = result.unwrap().unwrap();
                    assert_eq!(page.entries.len(), 63);
                    assert_eq!(page.end, IfsPageEnd::Complete);
                }
                assert!(cursor.next_page().await.unwrap().is_none());
            }
            assert_ne!(ifs.is_open(), extra);
            if !extra {
                ifs.close().await.unwrap();
            }
        };
        tokio::join!(call, host);
    }
}

#[tokio::test]
async fn bounded_cursor_stops_after_confirmed_page_and_preserves_usable_socket() {
    let (conn, mut peer) = connected(Service::File, 0x70501, WireLimits::default()).await;
    let host = async {
        bootstrap(&mut peer, 24).await;
        list_request(&mut peer, 2, "/home/*", 1, None).await;
        row(&mut peer, 2, "ROW", FIRST, 24, 1).await;
        terminal(&mut peer, 2, 0).await;
        list_request(&mut peer, 3, "/home/ROW", 2, None).await;
        terminal(&mut peer, 3, 2).await;
        closed(&mut peer).await;
    };
    let call = async {
        let mut ifs = IfsClient::open(conn, IfsOptions::default()).await.unwrap();
        let path = IfsPath::new("/home").unwrap();
        {
            let mut cursor = ifs
                .list_directory(&path, IfsListOptions::new(1, 1, 4096).unwrap())
                .unwrap();
            let page = cursor.next_page().await.unwrap().unwrap();
            assert_eq!(page.entries.len(), 1);
            assert_eq!(page.end, IfsPageEnd::PageLimit);
            assert!(cursor.next_page().await.unwrap().is_none());
        }
        assert!(matches!(
            ifs.stat(&IfsPath::new("/home/ROW").unwrap()).await.unwrap(),
            IfsStat::Missing(IfsNotFound::Entry)
        ));
        ifs.close().await.unwrap();
    };
    tokio::join!(call, host);
}

#[tokio::test]
async fn cyclic_or_missing_restart_does_not_publish_the_affected_page() {
    for cyclic in [false, true] {
        let (conn, mut peer) = connected(Service::File, 0x70501, WireLimits::default()).await;
        let host = async {
            bootstrap(&mut peer, 24).await;
            list_request(&mut peer, 2, "/folder/*", 1, None).await;
            if cyclic {
                row(&mut peer, 2, "FIRST", FIRST, 24, 1).await;
                terminal(&mut peer, 2, 0).await;
                list_request(&mut peer, 3, "/folder/*", 1, Some(FIRST)).await;
                row(&mut peer, 3, "SECOND", SECOND, 24, 1).await;
                terminal(&mut peer, 3, 0).await;
                list_request(&mut peer, 4, "/folder/*", 1, Some(SECOND)).await;
                row(&mut peer, 4, "INVALID", FIRST, 24, 1).await;
                terminal(&mut peer, 4, 0).await;
            } else {
                terminal(&mut peer, 2, 0).await;
            }
            closed(&mut peer).await;
        };
        let call = async {
            let mut ifs = IfsClient::open(conn, IfsOptions::default()).await.unwrap();
            let path = IfsPath::new("/folder").unwrap();
            {
                let mut cursor = ifs
                    .list_directory(&path, IfsListOptions::new(1, 16, 4096).unwrap())
                    .unwrap();
                if cyclic {
                    for entry in ["FIRST", "SECOND"] {
                        let page = cursor.next_page().await.unwrap().unwrap();
                        assert_eq!(page.entries[0].name(), entry);
                        assert_eq!(page.end, IfsPageEnd::More);
                    }
                }
                let failure = cursor.next_page().await.unwrap_err();
                assert!(matches!(failure.kind(), IfsFailureKind::InvalidResponse(_)));
                assert_eq!(failure.delivery(), Delivery::ReplyReceived);
                assert!(cursor.next_page().await.unwrap().is_none());
            }
            assert!(!ifs.is_open());
        };
        tokio::join!(call, host);
    }
}

#[tokio::test]
async fn stat_and_list_refuse_bad_reply_shapes_before_releasing_the_socket() {
    for mode in 0..6 {
        let (conn, mut peer) = connected(Service::File, 0x70501, WireLimits::default()).await;
        let host = async {
            bootstrap(&mut peer, 24).await;
            list_request(&mut peer, 2, "/folder/file", 2, None).await;
            match mode {
                0 => {
                    row(&mut peer, 2, "ROW", FIRST, 24, 1).await;
                    row(&mut peer, 2, "SECOND", SECOND, 24, 1).await;
                    terminal(&mut peer, 2, 18).await;
                }
                1 => {
                    row(&mut peer, 2, "ROW", FIRST, 24, 1).await;
                    terminal(&mut peer, 2, 2).await;
                }
                2 => {
                    let mut template = row_template(FIRST, 24, 1);
                    template[1] = 0;
                    send(&mut peer, 2, 0x8005, &template, &[(2, &utf16("ROW"))]).await;
                }
                3 => {
                    let values = utf16("ROW");
                    send(
                        &mut peer,
                        2,
                        0x8005,
                        &row_template(FIRST, 24, 1),
                        &[(2, &values), (2, &values)],
                    )
                    .await;
                }
                4 => {
                    send(
                        &mut peer,
                        2,
                        0x8005,
                        &row_template(FIRST, 24, 1),
                        &[(2, &[0xd8, 0])],
                    )
                    .await;
                }
                _ => terminal(&mut peer, 2, 18).await,
            }
            closed(&mut peer).await;
        };
        let call = async {
            let mut ifs = IfsClient::open(conn, IfsOptions::default()).await.unwrap();
            let failure = ifs
                .stat(&IfsPath::new("/folder/file").unwrap())
                .await
                .unwrap_err();
            assert!(matches!(failure.kind(), IfsFailureKind::InvalidResponse(_)));
            assert!(!ifs.is_open());
        };
        tokio::join!(call, host);
    }
}

#[tokio::test]
async fn file_refusals_preserve_valid_lane_only_when_not_a_connection_error() {
    for code in [5, 15, 6666] {
        let (conn, mut peer) = connected(Service::File, 0x70501, WireLimits::default()).await;
        let host = async {
            bootstrap(&mut peer, 24).await;
            list_request(&mut peer, 2, "/folder/file", 2, None).await;
            terminal(&mut peer, 2, code).await;
            if code == 5 {
                list_request(&mut peer, 3, "/folder/file", 2, None).await;
                terminal(&mut peer, 3, 3).await;
            }
            closed(&mut peer).await;
        };
        let call = async {
            let mut ifs = IfsClient::open(conn, IfsOptions::default()).await.unwrap();
            let path = IfsPath::new("/folder/file").unwrap();
            let failure = ifs.stat(&path).await.unwrap_err();
            assert!(failure.expose_response().is_some());
            assert_eq!(failure.delivery(), Delivery::ReplyReceived);
            if code == 6666 {
                assert_eq!(
                    failure.kind(),
                    IfsFailureKind::UnexpectedReturnCode { return_code: code }
                );
            } else {
                assert_eq!(
                    failure.kind(),
                    IfsFailureKind::HostRefused { return_code: code }
                );
            }
            assert_eq!(ifs.is_open(), code == 5);
            if code == 5 {
                assert!(matches!(
                    ifs.stat(&path).await.unwrap(),
                    IfsStat::Missing(IfsNotFound::ParentPath)
                ));
                ifs.close().await.unwrap();
            }
        };
        tokio::join!(call, host);
    }
}

#[tokio::test]
async fn cursor_wire_budget_stops_before_allocation_and_does_not_publish_partial_page() {
    let (conn, mut peer) = connected(Service::File, 0x70501, WireLimits::default()).await;
    let host = async {
        bootstrap(&mut peer, 24).await;
        list_request(&mut peer, 2, "/folder/*", 1, None).await;
        row(&mut peer, 2, "ONE", FIRST, 24, 1).await;
        terminal(&mut peer, 2, 0).await;
        list_request(&mut peer, 3, "/folder/*", 1, Some(FIRST)).await;
        let mut header = [0; 20];
        header[..4].copy_from_slice(&29_u32.to_be_bytes());
        header[6..8].copy_from_slice(&0xe002_u16.to_be_bytes());
        header[12..16].copy_from_slice(&3_u32.to_be_bytes());
        header[16..18].copy_from_slice(&4_u16.to_be_bytes());
        header[18..20].copy_from_slice(&0x8001_u16.to_be_bytes());
        peer.write_all(&header).await.unwrap();
        closed(&mut peer).await;
    };
    let call = async {
        let mut ifs = IfsClient::open(conn, IfsOptions::default()).await.unwrap();
        let path = IfsPath::new("/folder").unwrap();
        let request_bytes = 46 + utf16("/folder/*").len();
        let row_bytes = 20 + 93 + 6 + utf16("ONE").len();
        let remaining_for_response = 24;
        let budget = request_bytes + row_bytes + 24 + (request_bytes + 10) + remaining_for_response;
        {
            let mut cursor = ifs
                .list_directory(&path, IfsListOptions::new(1, 3, budget).unwrap())
                .unwrap();
            let page = cursor.next_page().await.unwrap().unwrap();
            assert_eq!(page.entries[0].name(), "ONE");
            assert_eq!(page.end, IfsPageEnd::More);
            let error = cursor.next_page().await.unwrap_err();
            assert!(
                matches!(error.kind(), IfsFailureKind::Transport(e) if e.kind() == ClientErrorKind::Limit)
            );
            assert!(cursor.next_page().await.unwrap().is_none());
        }
        assert!(!ifs.is_open());
    };
    tokio::join!(call, host);
}

#[tokio::test]
async fn cursor_preflight_and_cancellation_keep_distinct_send_and_close_semantics() {
    let (conn, mut peer) = connected(Service::File, 0x70501, WireLimits::default()).await;
    let (ifs, ()) = tokio::join!(
        IfsClient::open(conn, IfsOptions::default()),
        bootstrap(&mut peer, 24)
    );
    let mut ifs = ifs.unwrap();
    let path = IfsPath::new("/folder").unwrap();
    {
        let mut cursor = ifs
            .list_directory(&path, IfsListOptions::new(1, 1, 20).unwrap())
            .unwrap();
        let failure = cursor.next_page().await.unwrap_err();
        assert_eq!(failure.kind(), IfsFailureKind::WorkLimit);
        assert_eq!(failure.delivery(), Delivery::NotSent);
    }
    assert!(ifs.is_open());
    let mut cursor = ifs
        .list_directory(&path, IfsListOptions::new(2, 3, 4096).unwrap())
        .unwrap();
    {
        let next = cursor.next_page();
        let host = async {
            list_request(&mut peer, 2, "/folder/*", 2, None).await;
            row(&mut peer, 2, "FIRST", FIRST, 24, 1).await;
        };
        tokio::pin!(next);
        tokio::select! {
            _ = host => {}
            result = &mut next => panic!("page returned before terminal: {result:?}"),
        }
    }
    assert!(cursor.next_page().await.unwrap().is_none());
    drop(cursor);
    assert!(!ifs.is_open());
    closed(&mut peer).await;
}
