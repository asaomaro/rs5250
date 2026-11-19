//! Synthetic QGY counterpart exercises the public CommandClient entry and exact socket ownership.
use super::super::tests::{peer_closed, ready_fixture};
use super::*;
use crate::{
    limits::WireLimits,
    lists::{
        JobFilter, JobInformation, JobNumber, JobStatus, JobType, Membership, NameSelection,
        ObjectLibraries, ProfileKind, UserSelection,
    },
    program::names::ObjectName,
    wire::{HeaderFields, encode_frame},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

const HANDLE: [u8; 4] = [0x00, 0xff, 0x55, 0xaa];
pub(super) const API_OK: [u8; 8] = [0; 8];

pub(super) fn ebcdic(text: &str, size: usize) -> Vec<u8> {
    let mut out = vec![0x40; size];
    StrictCodec::new(37)
        .unwrap()
        .encode_into(text, &mut out)
        .unwrap();
    out
}

fn query() -> ObjectQuery {
    ObjectQuery {
        name: NameSelection::Prefix(ObjectName::new("ABC").unwrap()),
        libraries: ObjectLibraries::Named(ObjectName::new("LIB").unwrap()),
        object_type: Some(ObjectName::new("PGM").unwrap()),
    }
}

fn data(total: i32, status: u8, first: i32, returned: i32) -> [u8; 80] {
    data_with_width(total, status, first, returned, qgy::OBJECT_LEN as i32)
}

pub(super) fn data_with_width(
    total: i32,
    status: u8,
    first: i32,
    returned: i32,
    width: i32,
) -> [u8; 80] {
    let mut output = [0; 80];
    output[..4].copy_from_slice(&total.to_be_bytes());
    output[4..8].copy_from_slice(&returned.to_be_bytes());
    output[8..12].copy_from_slice(&HANDLE);
    output[12..16].copy_from_slice(&width.to_be_bytes());
    output[16] = 0xc3;
    output[30] = status;
    output[32..36].copy_from_slice(&(returned * width).to_be_bytes());
    output[36..40].copy_from_slice(&first.to_be_bytes());
    output
}

fn row(name: &str) -> Vec<u8> {
    let mut result = ebcdic(name, 10);
    result.extend_from_slice(&ebcdic("LIB", 10));
    result.extend_from_slice(&ebcdic("*PGM", 10));
    result.extend_from_slice(&[0xf0, 0, 0, 0, 0, 0]);
    result
}

pub(super) async fn request(
    peer: &mut TcpStream,
    name: &str,
    correlation: u32,
) -> Vec<(u16, usize, Vec<u8>)> {
    let mut header = [0; 20];
    tokio::time::timeout(Duration::from_secs(3), peer.read_exact(&mut header))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        u32::from_be_bytes(header[12..16].try_into().unwrap()),
        correlation
    );
    assert_eq!(&header[18..20], &0x1003_u16.to_be_bytes());
    let mut body = vec![0; u32::from_be_bytes(header[..4].try_into().unwrap()) as usize - 20];
    peer.read_exact(&mut body).await.unwrap();
    assert_eq!(&body[..10], ebcdic(name, 10));
    assert_eq!(&body[10..20], ebcdic("QSYS", 10));
    let count = u16::from_be_bytes(body[21..23].try_into().unwrap());
    let mut records = Vec::new();
    let mut bytes = &body[23..];
    for _ in 0..count {
        let length = u32::from_be_bytes(bytes[..4].try_into().unwrap()) as usize;
        assert_eq!(&bytes[4..6], &0x1103_u16.to_be_bytes());
        let mut data = bytes[12..length].to_vec();
        let declared = u32::from_be_bytes(bytes[6..10].try_into().unwrap()) as usize;
        let usage = u16::from_be_bytes(bytes[10..12].try_into().unwrap());
        if usage == 11 {
            data.resize(declared, 0);
        }
        records.push((usage, declared, data));
        bytes = &bytes[length..];
    }
    assert!(bytes.is_empty());
    records
}

pub(super) async fn reply(peer: &mut TcpStream, correlation: u32, rc: u16, bodies: &[&[u8]]) {
    let fields = HeaderFields {
        attributes: 0,
        server_id: 0xe008,
        instance: 0,
        correlation,
        request_id: if rc == 0 { 0x8003 } else { 0x9003 },
    };
    let mut template = rc.to_be_bytes().to_vec();
    template.extend_from_slice(&(bodies.len() as u16).to_be_bytes());
    let records = bodies
        .iter()
        .map(|body| {
            let mut value = (body.len() as u32).to_be_bytes().to_vec();
            value.extend_from_slice(&12_u16.to_be_bytes());
            let used = body
                .iter()
                .rposition(|&byte| byte != 0)
                .map_or(0, |last| last + 1);
            value.extend_from_slice(&body[..used]);
            (0x1103, value)
        })
        .collect::<Vec<_>>();
    let refs = records
        .iter()
        .map(|(code, v)| (*code, v.as_slice()))
        .collect::<Vec<_>>();
    let frame = encode_frame(fields, &template, &refs, WireLimits::default()).unwrap();
    peer.write_all(frame.expose()).await.unwrap();
}

async fn opened(peer: &mut TcpStream, total: i32, status: u8) {
    let args = request(peer, "QGYOLOBJ", 1).await;
    assert_eq!(args.len(), 12);
    assert_eq!(args[0], (11, 0, vec![]));
    assert_eq!(args[1], (11, 4, vec![0; 4]));
    assert_eq!(args[2], (22, 80, vec![]));
    assert_eq!(args[3], (11, 4, vec![0xff; 4]));
    assert_eq!(args[4].2, [0; 4]);
    assert_eq!(&args[5].2[..10], ebcdic("ABC*", 10));
    assert_eq!(&args[5].2[10..], ebcdic("LIB", 10));
    assert_eq!(args[6].2, ebcdic("*PGM", 10));
    assert_eq!(
        args[7].2,
        [
            0, 0, 0, 28, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
        ]
    );
    assert_eq!(
        args[8].2,
        [
            0, 0, 0, 21, 0, 0, 0, 0, 0, 0, 0, 20, 0, 0, 0, 1, 0, 0, 0, 0, 0x5c
        ]
    );
    assert_eq!(args[9].2, [0; 4]);
    assert_eq!(args[10], (11, 0, vec![]));
    assert_eq!(args[11], (33, 8, vec![]));
    reply(peer, 1, 0, &[&data(total, status, 0, 0), &API_OK]).await;
}

async fn get(peer: &mut TcpStream, correlation: u32, first: i32, count: i32) {
    get_with_width(peer, correlation, first, count, qgy::OBJECT_LEN).await;
}

pub(super) async fn get_with_width(
    peer: &mut TcpStream,
    correlation: u32,
    first: i32,
    count: i32,
    width: usize,
) {
    let args = request(peer, "QGYGTLE", correlation).await;
    assert_eq!(args.len(), 7);
    let amount = count as usize * width;
    assert_eq!(args[0], (if count == 0 { 11 } else { 22 }, amount, vec![]));
    assert_eq!(args[1].2, (amount as i32).to_be_bytes());
    assert_eq!(args[2].2, HANDLE);
    assert_eq!(args[3], (22, 80, vec![]));
    assert_eq!(args[4].2, count.to_be_bytes());
    assert_eq!(args[5].2, first.to_be_bytes());
    assert_eq!(args[6], (33, 8, vec![]));
}

pub(super) async fn close(peer: &mut TcpStream, correlation: u32, api: &[u8]) {
    let args = request(peer, "QGYCLST", correlation).await;
    assert_eq!(args, [(11, 4, HANDLE.to_vec()), (33, 8, vec![])]);
    reply(peer, correlation, 0, &[api]).await;
}

#[tokio::test]
async fn two_pages_use_same_socket_and_validate_wire_before_returning_rows() {
    let (mut client, mut peer) = ready_fixture().await;
    let host = async {
        opened(&mut peer, 2, 0xf2).await;
        get(&mut peer, 2, 1, 1).await;
        reply(
            &mut peer,
            2,
            0,
            &[&row("ABC1"), &data(2, 0xf2, 1, 1), &API_OK],
        )
        .await;
        get(&mut peer, 3, 2, 1).await;
        reply(
            &mut peer,
            3,
            0,
            &[&row("ABC2"), &data(2, 0xf2, 2, 1), &API_OK],
        )
        .await;
        close(&mut peer, 4, &API_OK).await;
    };
    let (result, ()) = tokio::join!(
        client.list_objects(query(), ListOptions::new(2, 1).unwrap()),
        host
    );
    assert!(
        matches!(result.completion, ListCompletion::Complete),
        "{result:?}"
    );
    assert!(matches!(result.cleanup, ListCleanup::Acknowledged));
    assert_eq!(result.entries.len(), 2);
    assert_eq!(result.entries[0].name.expose(), "ABC1");
    assert_eq!(result.entries[1].name.expose(), "ABC2");
    assert_eq!(result.entries[0].library.expose(), "LIB");
    assert_eq!(result.entries[0].object_type.expose(), "PGM");
    assert!(!format!("{result:?}").contains("ABC"));
    assert!(!client.is_closed());
}

#[tokio::test]
async fn empty_and_capped_lists_both_wait_for_close_ack() {
    for total in [0, 4200] {
        let (mut client, mut peer) = ready_fixture().await;
        let host = async {
            opened(&mut peer, total, 0xf2).await;
            let close_correlation = if total == 0 {
                2
            } else {
                get(&mut peer, 2, 1, 1).await;
                reply(
                    &mut peer,
                    2,
                    0,
                    &[&row("ABC"), &data(total, 0xf2, 1, 1), &API_OK],
                )
                .await;
                3
            };
            close(&mut peer, close_correlation, &API_OK).await;
        };
        let (result, ()) = tokio::join!(
            client.list_objects(query(), ListOptions::new(1, 2).unwrap()),
            host
        );
        if total == 0 {
            assert!(matches!(result.completion, ListCompletion::Complete));
            assert!(result.entries.is_empty());
        } else {
            assert!(matches!(
                result.completion,
                ListCompletion::MaxEntries { host_total: 4200 }
            ));
            assert_eq!(result.entries.len(), 1);
        }
        assert!(matches!(result.cleanup, ListCleanup::Acknowledged));
        assert!(!client.is_closed());
    }
}

#[tokio::test]
async fn malformed_page_is_atomic_and_previous_page_survives() {
    for mode in 0..6 {
        let (mut client, mut peer) = ready_fixture().await;
        let host = async {
            opened(&mut peer, 3, 0xf2).await;
            get(&mut peer, 2, 1, 1).await;
            reply(
                &mut peer,
                2,
                0,
                &[&row("ABC1"), &data(3, 0xf2, 1, 1), &API_OK],
            )
            .await;
            get(&mut peer, 3, 2, 1).await;
            let mut info = data(3, 0xf2, 2, 1);
            let mut object = row("ABC2");
            let mut api = API_OK;
            match mode {
                0 => info[12..16].copy_from_slice(&35_i32.to_be_bytes()),
                1 => info[36..40].copy_from_slice(&1_i32.to_be_bytes()),
                2 => object[35] = 1,
                3 => api[7] = 8,
                4 => info[8] ^= 1,
                5 => info[32..36].copy_from_slice(&35_i32.to_be_bytes()),
                _ => unreachable!(),
            }
            reply(&mut peer, 3, 0, &[&object, &info, &api]).await;
            close(&mut peer, 4, &API_OK).await;
        };
        let (result, ()) = tokio::join!(
            client.list_objects(query(), ListOptions::new(3, 1).unwrap()),
            host
        );
        assert!(matches!(result.completion, ListCompletion::Failed(ref f)
            if f.delivery() == Delivery::ReplyReceived && f.reply().is_some() &&
            if mode == 3 { f.kind() == ListFailureKind::ApiRefused } else { matches!(f.kind(), ListFailureKind::InvalidResponse(_)) }));
        assert!(matches!(result.cleanup, ListCleanup::Acknowledged));
        assert_eq!(result.entries.len(), 1);
        assert_eq!(result.entries[0].name.expose(), "ABC1");
        assert!(!client.is_closed());
    }
}

#[tokio::test]
async fn open_without_verified_handle_cannot_close_and_refuses_reuse() {
    for rc in [0, 256] {
        let (mut client, mut peer) = ready_fixture().await;
        let host = async {
            request(&mut peer, "QGYOLOBJ", 1).await;
            if rc == 0 {
                let mut api = API_OK;
                api[7] = 8;
                reply(&mut peer, 1, rc, &[&data(1, 0xf2, 0, 0), &api]).await;
            } else {
                reply(&mut peer, 1, rc, &[]).await;
            }
            peer_closed(&mut peer).await;
        };
        let (result, ()) = tokio::join!(client.list_objects(query(), ListOptions::default()), host);
        let ListCompletion::Failed(failure) = result.completion else {
            panic!("open unexpectedly succeeded")
        };
        assert_eq!(
            failure.kind(),
            if rc == 0 {
                ListFailureKind::ApiRefused
            } else {
                ListFailureKind::ProgramRefused { return_code: rc }
            }
        );
        assert_eq!(failure.delivery(), Delivery::ReplyReceived);
        assert!(failure.reply().is_some());
        assert!(matches!(result.cleanup, ListCleanup::Unknown(None)));
        assert!(client.is_closed());
    }
}

#[tokio::test]
async fn close_api_refusal_drops_the_socket_but_preserves_entries() {
    let (mut client, mut peer) = ready_fixture().await;
    let host = async {
        opened(&mut peer, 1, 0xf2).await;
        get(&mut peer, 2, 1, 1).await;
        reply(
            &mut peer,
            2,
            0,
            &[&row("ABC"), &data(1, 0xf2, 1, 1), &API_OK],
        )
        .await;
        close(&mut peer, 3, &[0, 0, 0, 0, 0, 0, 0, 8]).await;
        peer_closed(&mut peer).await;
    };
    let (result, ()) = tokio::join!(client.list_objects(query(), ListOptions::default()), host);
    assert!(matches!(result.completion, ListCompletion::Complete));
    assert!(
        matches!(result.cleanup, ListCleanup::Failed(ref f) if f.kind() == ListFailureKind::ApiRefused)
    );
    assert_eq!(result.entries.len(), 1);
    assert!(client.is_closed());
}

#[tokio::test]
async fn cumulative_ceiling_keeps_first_page_and_allows_separate_close() {
    let (mut client, mut peer) = ready_fixture().await;
    client.ready.as_mut().unwrap().options.limits = ProgramLimits::default()
        .with_limit(Resource::TotalBytes, 765)
        .unwrap();
    let host = async {
        opened(&mut peer, 2, 0xf2).await;
        get(&mut peer, 2, 1, 1).await;
        reply(
            &mut peer,
            2,
            0,
            &[&row("ABC1"), &data(2, 0xf2, 1, 1), &API_OK],
        )
        .await;
        get(&mut peer, 3, 2, 1).await;
        reply(
            &mut peer,
            3,
            0,
            &[&row("ABC2"), &data(2, 0xf2, 2, 1), &API_OK],
        )
        .await;
        close(&mut peer, 4, &API_OK).await;
    };
    let (result, ()) = tokio::join!(
        client.list_objects(query(), ListOptions::new(2, 1).unwrap()),
        host
    );
    assert!(matches!(result.completion, ListCompletion::Failed(ref f)
        if f.kind() == ListFailureKind::WorkLimit && f.delivery() == Delivery::ReplyReceived));
    assert_eq!(result.entries.len(), 1);
    assert!(matches!(result.cleanup, ListCleanup::Acknowledged));
    assert!(!client.is_closed());
}

#[tokio::test]
async fn actual_status_poll_precedes_page_while_drop_in_status_sleep_closes() {
    let (mut client, mut peer) = ready_fixture().await;
    let host = async {
        opened(&mut peer, 0, 0xf0).await;
        get(&mut peer, 2, 0, 0).await;
        reply(&mut peer, 2, 0, &[&data(1, 0xf2, 0, 0), &API_OK]).await;
        get(&mut peer, 3, 1, 1).await;
        reply(
            &mut peer,
            3,
            0,
            &[&row("ABC"), &data(1, 0xf2, 1, 1), &API_OK],
        )
        .await;
        close(&mut peer, 4, &API_OK).await;
    };
    let (result, ()) = tokio::join!(client.list_objects(query(), ListOptions::default()), host);
    assert!(matches!(result.completion, ListCompletion::Complete));
    assert!(matches!(result.cleanup, ListCleanup::Acknowledged));
    assert!(!client.is_closed());

    let (mut client, mut peer) = ready_fixture().await;
    {
        let work = client.list_objects(query(), ListOptions::default());
        tokio::pin!(work);
        tokio::select! {
            () = async {
                opened(&mut peer, 0, 0xf1).await;
                tokio::time::sleep(Duration::from_millis(30)).await;
            } => {}
            result = &mut work => panic!("pending operation completed: {result:?}"),
        }
    }
    assert!(client.is_closed());
    peer_closed(&mut peer).await;
}

#[tokio::test]
async fn drop_after_open_send_and_disconnect_on_page_never_reconnect() {
    let (mut client, mut peer) = ready_fixture().await;
    {
        let work = client.list_objects(query(), ListOptions::default());
        tokio::pin!(work);
        tokio::select! {
            _ = request(&mut peer, "QGYOLOBJ", 1) => {}
            result = &mut work => panic!("open unexpectedly completed: {result:?}"),
        }
    }
    assert!(client.is_closed());
    peer_closed(&mut peer).await;

    let (mut client, mut peer) = ready_fixture().await;
    let host = async move {
        opened(&mut peer, 1, 0xf2).await;
        get(&mut peer, 2, 1, 1).await;
    };
    let (result, ()) = tokio::join!(client.list_objects(query(), ListOptions::default()), host);
    assert!(
        matches!(result.completion, ListCompletion::Failed(ref f) if f.delivery() == Delivery::PossiblySent)
    );
    assert!(matches!(result.cleanup, ListCleanup::Unknown(None)));
    assert!(client.is_closed());
}

#[tokio::test]
async fn input_rejection_preserves_existing_owner_without_sending_open() {
    let (mut client, mut peer) = ready_fixture().await;
    let mut query = query();
    query.name = NameSelection::Prefix(ObjectName::new("ABCDEFGHIJ").unwrap());
    let result = client.list_objects(query, ListOptions::default()).await;
    assert!(
        matches!(result.completion, ListCompletion::Failed(ref f) if f.delivery() == Delivery::NotSent)
    );
    assert!(matches!(result.cleanup, ListCleanup::NoList));
    assert!(!client.is_closed());
    drop(client);
    peer_closed(&mut peer).await;
    for (entry, page) in [(0, 1), (4097, 1), (1, 0), (1, 129)] {
        assert!(ListOptions::new(entry, page).is_err());
    }
}

#[tokio::test]
async fn unusable_open_status_preserves_diagnostics_and_closes_known_handle() {
    let (mut client, mut peer) = ready_fixture().await;
    let host = async {
        opened(&mut peer, 2, 0xf3).await;
        close(&mut peer, 2, &API_OK).await;
    };
    let (result, ()) = tokio::join!(client.list_objects(query(), ListOptions::default()), host);
    assert!(matches!(result.completion, ListCompletion::Failed(ref f)
        if matches!(f.kind(), ListFailureKind::InvalidResponse(_)) && f.reply().is_some()));
    assert!(result.entries.is_empty());
    assert!(matches!(result.cleanup, ListCleanup::Acknowledged));
    assert!(!client.is_closed());
}

#[tokio::test]
async fn last_pending_status_is_kept_at_the_poll_limit_before_close() {
    let (mut client, mut peer) = ready_fixture().await;
    client.ready.as_mut().unwrap().options.timeout = Duration::from_secs(45);
    let host = async {
        opened(&mut peer, 0, 0xf1).await;
        for correlation in 2..=33 {
            get(&mut peer, correlation, 0, 0).await;
            reply(&mut peer, correlation, 0, &[&data(0, 0xf1, 0, 0), &API_OK]).await;
        }
        close(&mut peer, 34, &API_OK).await;
    };
    let (result, ()) = tokio::join!(client.list_objects(query(), ListOptions::default()), host);
    assert!(matches!(result.completion, ListCompletion::Failed(ref f)
        if f.kind() == ListFailureKind::WorkLimit
            && f.reply().is_some_and(|reply| reply.header().correlation() == 33)));
    assert!(result.entries.is_empty());
    assert!(matches!(result.cleanup, ListCleanup::Acknowledged));
    assert!(!client.is_closed());
}

fn user_row(codec: StrictCodec, count: i32) -> [u8; 228] {
    let mut row = [0; 228];
    row[..10].copy_from_slice(&ebcdic("TESTUSER", 10));
    row[10] = 0xf1;
    row[11] = 0xf0;
    row[12..62].fill(0x40);
    codec
        .encode_into("  A PRIVATE  DESCRIPTION  ", &mut row[12..62])
        .unwrap();
    row[64..68].copy_from_slice(&count.to_be_bytes());
    for (index, group) in row[68..].as_chunks_mut::<10>().0.iter_mut().enumerate() {
        group.copy_from_slice(&ebcdic(&format!("GROUP{index:02}"), 10));
    }
    row
}

#[test]
fn user_format_validates_bounds_flags_and_description() {
    let codec = StrictCodec::new(37).unwrap();
    for count in [0, 16] {
        let bytes = user_row(codec, count);
        let row = qgy::user(codec, &bytes).unwrap();
        assert_eq!(row.name().expose(), "TESTUSER");
        assert_eq!(row.kind(), ProfileKind::Group);
        assert!(!row.has_members());
        assert_eq!(row.description(), "A PRIVATE  DESCRIPTION");
        assert_eq!(row.groups().len(), count as usize);
        if count == 16 {
            assert_eq!(row.groups()[0].expose(), "GROUP00");
            assert_eq!(row.groups()[15].expose(), "GROUP15");
        }
        let rendered = format!("{row:?}");
        assert!(!rendered.contains("TESTUSER"));
        assert!(!rendered.contains("GROUP00"));
        assert!(!rendered.contains("PRIVATE"));
    }
    for count in [-1, 17, i32::MAX] {
        assert!(qgy::user(codec, &user_row(codec, count)).is_err());
    }
    let mut invalid = user_row(codec, 1);
    assert!(qgy::user(codec, &invalid[..227]).is_err());
    invalid[11] = 0xf2;
    assert!(qgy::user(codec, &invalid).is_err());
    invalid[11] = 0xf1;
    invalid[68] = 0x40;
    assert!(qgy::user(codec, &invalid).is_err());

    let codec = StrictCodec::new(939).unwrap();
    let mut dbcs = user_row(codec, 0);
    dbcs[12..62].fill(0x40);
    codec.encode_into("日本語", &mut dbcs[12..62]).unwrap();
    assert_eq!(qgy::user(codec, &dbcs).unwrap().description(), "日本語");
    dbcs[61] = 0x0e;
    assert!(qgy::user(codec, &dbcs).is_err());
}

#[tokio::test]
async fn authorized_user_selection_and_group_arguments_are_exact() {
    for (selection, criteria, group) in [
        (UserSelection::All, "*ALL", "*NONE"),
        (UserSelection::Users, "*USER", "*NONE"),
        (UserSelection::Groups, "*GROUP", "*NONE"),
        (
            UserSelection::Members(Membership::Group(ObjectName::new("TARGET").unwrap())),
            "*MEMBER",
            "TARGET",
        ),
        (
            UserSelection::Members(Membership::NoGroup),
            "*MEMBER",
            "*NOGROUP",
        ),
    ] {
        let (mut client, mut peer) = ready_fixture().await;
        let host = async {
            let args = request(&mut peer, "QGYOLAUS", 1).await;
            assert_eq!(
                args,
                [
                    (11, 0, vec![]),
                    (11, 4, vec![0; 4]),
                    (22, 80, vec![]),
                    (11, 4, vec![0xff; 4]),
                    (11, 8, ebcdic("AUTU0250", 8)),
                    (11, 10, ebcdic(criteria, 10)),
                    (11, 10, ebcdic(group, 10)),
                    (33, 8, vec![]),
                    (11, 10, ebcdic("TEST*", 10)),
                ]
            );
            let info = data_with_width(1, 0xf2, 0, 0, 228);
            reply(&mut peer, 1, 0, &[&info, &API_OK]).await;
            get_with_width(&mut peer, 2, 1, 1, 228).await;
            let info = data_with_width(1, 0xf2, 1, 1, 228);
            let data = user_row(StrictCodec::new(37).unwrap(), 1);
            reply(&mut peer, 2, 0, &[&data, &info, &API_OK]).await;
            close(&mut peer, 3, &API_OK).await;
        };
        let query = UserQuery {
            name: NameSelection::Prefix(ObjectName::new("TEST").unwrap()),
            selection,
        };
        let (result, ()) = tokio::join!(client.list_users(query, ListOptions::default()), host);
        assert!(
            matches!(result.completion, ListCompletion::Complete),
            "{result:?}"
        );
        assert!(matches!(result.cleanup, ListCleanup::Acknowledged));
        assert_eq!(result.entries.len(), 1);
        assert_eq!(result.entries[0].name().expose(), "TESTUSER");
        assert_eq!(result.entries[0].groups()[0].expose(), "GROUP00");
        assert!(!client.is_closed());
    }
}

#[tokio::test]
async fn one_invalid_user_in_a_page_prevents_publication_of_every_row_in_that_page() {
    let (mut client, mut peer) = ready_fixture().await;
    let host = async {
        let args = request(&mut peer, "QGYOLAUS", 1).await;
        assert_eq!(args[8].2, ebcdic("*ALL", 10));
        let info = data_with_width(2, 0xf2, 0, 0, 228);
        reply(&mut peer, 1, 0, &[&info, &API_OK]).await;
        get_with_width(&mut peer, 2, 1, 2, 228).await;
        let info = data_with_width(2, 0xf2, 1, 2, 228);
        let codec = StrictCodec::new(37).unwrap();
        let mut bytes = user_row(codec, 0).to_vec();
        bytes.extend_from_slice(&user_row(codec, 17));
        reply(&mut peer, 2, 0, &[&bytes, &info, &API_OK]).await;
        close(&mut peer, 3, &API_OK).await;
    };
    let query = UserQuery {
        name: NameSelection::All,
        selection: UserSelection::All,
    };
    let (result, ()) = tokio::join!(client.list_users(query, ListOptions::default()), host);
    assert!(matches!(result.completion, ListCompletion::Failed(ref f)
        if matches!(f.kind(), ListFailureKind::InvalidResponse(_)) && f.reply().is_some()));
    assert!(result.entries.is_empty());
    assert!(matches!(result.cleanup, ListCleanup::Acknowledged));
    assert!(!client.is_closed());
}

fn job_identity_fixture() -> Vec<u8> {
    let mut identity = ebcdic("TCPJOB", 10);
    identity.extend_from_slice(&ebcdic("TESTUSER", 10));
    identity.extend_from_slice(&ebcdic("001234", 6));
    identity
}

fn job_anchor_receiver() -> [u8; 128] {
    let mut payload = [0; 128];
    payload[..4].copy_from_slice(&86_i32.to_be_bytes());
    payload[4..8].copy_from_slice(&86_i32.to_be_bytes());
    payload[8..34].copy_from_slice(&job_identity_fixture());
    payload
}

async fn anchor_request(peer: &mut TcpStream) {
    let args = request(peer, "QUSRJOBI", 1).await;
    assert_eq!(
        args,
        [
            (22, 128, vec![]),
            (11, 4, 128_i32.to_be_bytes().to_vec()),
            (11, 8, ebcdic("JOBI0100", 8)),
            (11, 26, ebcdic("*", 26)),
            (11, 16, ebcdic("", 16)),
            (33, 8, vec![]),
        ]
    );
}

async fn job_open(peer: &mut TcpStream, correlation: u32, expected_selection: &[u8]) {
    let args = request(peer, "QGYOLJOB", correlation).await;
    assert_eq!(
        args,
        [
            (11, 0, vec![]),
            (11, 4, vec![0; 4]),
            (11, 8, ebcdic("OLJB0200", 8)),
            (22, 4, vec![]),
            (11, 4, 4_i32.to_be_bytes().to_vec()),
            (22, 80, vec![]),
            (11, 4, vec![0xff; 4]),
            (11, 4, vec![0; 4]),
            (11, 108, expected_selection.to_vec()),
            (11, 4, 108_i32.to_be_bytes().to_vec()),
            (11, 4, vec![0; 4]),
            (11, 0, vec![]),
            (33, 8, vec![]),
            (11, 8, ebcdic("OLJS0200", 8)),
        ]
    );
}

fn current_job_selection() -> Vec<u8> {
    let mut selection = job_identity_fixture();
    selection.extend_from_slice(&ebcdic("*", 1));
    selection.resize(108, 0);
    selection
}

fn job_row() -> [u8; 60] {
    let mut row = [0; 60];
    row[..26].copy_from_slice(&job_identity_fixture());
    row[26..42].fill(0xff);
    row[42..52].copy_from_slice(&ebcdic("*ACTIVE", 10));
    row[52] = ebcdic("B", 1)[0];
    row[53] = ebcdic("J", 1)[0];
    row[56] = 0x40;
    row
}

#[test]
fn job_basic_row_preserves_numbers_and_distinguishes_missing_information() {
    let codec = StrictCodec::new(37).unwrap();
    let mut row = job_row();
    let job = qgy::job(codec, &row, None).unwrap();
    assert_eq!(job.name.expose(), "TCPJOB");
    assert_eq!(job.user.expose(), "TESTUSER");
    assert_eq!(job.number.expose(), "001234");
    assert!(!format!("{job:?}").contains("001234"));
    assert_eq!(
        job.information,
        JobInformation::Available {
            job_type: Some(JobType::Batch),
            status: Some(JobStatus::Active),
            subtype: Some('J'),
        }
    );
    row[42..54].fill(0x40);
    assert_eq!(
        qgy::job(codec, &row, None).unwrap().information,
        JobInformation::Available {
            job_type: None,
            status: None,
            subtype: None,
        }
    );
    row[56] = 0xd3;
    assert_eq!(
        qgy::job(codec, &row, None).unwrap().information,
        JobInformation::Unavailable
    );
    row[56] = 0xc1;
    assert!(qgy::job(codec, &row, None).is_err());
    assert!(qgy::job(codec, &row[..59], None).is_err());
    for number in ["01234", "0123456", "１２３４５６", "01A234"] {
        assert!(JobNumber::new(number).is_err());
    }
}

#[tokio::test]
async fn current_job_uses_exact_anchor_with_same_socket_from_lookup_to_close() {
    let (mut client, mut peer) = ready_fixture().await;
    let host = async {
        anchor_request(&mut peer).await;
        reply(&mut peer, 1, 0, &[&job_anchor_receiver(), &API_OK]).await;
        job_open(&mut peer, 2, &current_job_selection()).await;
        reply(
            &mut peer,
            2,
            0,
            &[&[0; 4], &data_with_width(1, 0xf2, 0, 0, 60), &API_OK],
        )
        .await;
        get_with_width(&mut peer, 3, 1, 1, 60).await;
        reply(
            &mut peer,
            3,
            0,
            &[&job_row(), &data_with_width(1, 0xf2, 1, 1, 60), &API_OK],
        )
        .await;
        close(&mut peer, 4, &API_OK).await;
    };
    let (result, ()) = tokio::join!(
        client.list_jobs(JobQuery::Current, ListOptions::default()),
        host
    );
    assert!(
        matches!(result.completion, ListCompletion::Complete),
        "{result:?}"
    );
    assert!(matches!(result.cleanup, ListCleanup::Acknowledged));
    assert_eq!(result.entries.len(), 1);
    assert_eq!(result.entries[0].number.expose(), "001234");
    assert!(!client.is_closed());
}

#[tokio::test]
async fn current_job_closes_without_fetching_when_scope_or_definition_is_wrong() {
    for (mode, total, def, expected_failure_correlation) in [
        (0, 0, [0; 4], 2),
        (0, 2, [0; 4], 2),
        (1, 2, [0; 4], 3),
        (0, 1, [0, 0, 0, 1], 2),
    ] {
        let (mut client, mut peer) = ready_fixture().await;
        let host = async {
            anchor_request(&mut peer).await;
            reply(&mut peer, 1, 0, &[&job_anchor_receiver(), &API_OK]).await;
            job_open(&mut peer, 2, &current_job_selection()).await;
            let info = if mode == 0 {
                data_with_width(total, 0xf2, 0, 0, 60)
            } else {
                data_with_width(0, 0xf1, 0, 0, 0)
            };
            reply(&mut peer, 2, 0, &[&def, &info, &API_OK]).await;
            if mode == 1 {
                get_with_width(&mut peer, 3, 0, 0, 60).await;
                reply(
                    &mut peer,
                    3,
                    0,
                    &[&data_with_width(total, 0xf2, 0, 0, 60), &API_OK],
                )
                .await;
            }
            close(&mut peer, expected_failure_correlation + 1, &API_OK).await;
        };
        let (result, ()) = tokio::join!(
            client.list_jobs(JobQuery::Current, ListOptions::default()),
            host
        );
        assert!(matches!(result.completion, ListCompletion::Failed(ref f)
            if matches!(f.kind(), ListFailureKind::InvalidResponse(_)) &&
                f.reply().is_some_and(|reply| reply.header().correlation() == expected_failure_correlation)));
        assert!(matches!(result.cleanup, ListCleanup::Acknowledged));
        assert!(result.entries.is_empty());
        assert!(!client.is_closed());
    }
}

#[tokio::test]
async fn current_job_rejects_mismatched_row_identity_and_closes_the_verified_list() {
    let (mut client, mut peer) = ready_fixture().await;
    let host = async {
        anchor_request(&mut peer).await;
        reply(&mut peer, 1, 0, &[&job_anchor_receiver(), &API_OK]).await;
        job_open(&mut peer, 2, &current_job_selection()).await;
        reply(
            &mut peer,
            2,
            0,
            &[&[0; 4], &data_with_width(1, 0xf2, 0, 0, 60), &API_OK],
        )
        .await;
        get_with_width(&mut peer, 3, 1, 1, 60).await;
        let mut wrong = job_row();
        wrong[25] = 0xf5;
        reply(
            &mut peer,
            3,
            0,
            &[&wrong, &data_with_width(1, 0xf2, 1, 1, 60), &API_OK],
        )
        .await;
        close(&mut peer, 4, &API_OK).await;
    };
    let (result, ()) = tokio::join!(
        client.list_jobs(JobQuery::Current, ListOptions::default()),
        host
    );
    assert!(matches!(result.completion, ListCompletion::Failed(ref f)
        if matches!(f.kind(), ListFailureKind::InvalidResponse(_))));
    assert!(result.entries.is_empty());
    assert!(matches!(result.cleanup, ListCleanup::Acknowledged));
    assert!(!client.is_closed());
}

#[tokio::test]
async fn malformed_current_job_anchor_does_not_open_broad_list_or_mark_cleanup_unknown() {
    for (available, delivery) in [
        (10_i32, Delivery::ReplyReceived),
        (86, Delivery::PossiblySent),
    ] {
        let (mut client, mut peer) = ready_fixture().await;
        let host = async move {
            anchor_request(&mut peer).await;
            if delivery == Delivery::ReplyReceived {
                let mut anchor = job_anchor_receiver();
                anchor[4..8].copy_from_slice(&available.to_be_bytes());
                reply(&mut peer, 1, 0, &[&anchor, &API_OK]).await;
            }
            peer
        };
        let (result, mut peer) = tokio::join!(
            client.list_jobs(JobQuery::Current, ListOptions::default()),
            async {
                let mut peer = host.await;
                if delivery == Delivery::PossiblySent {
                    peer.shutdown().await.unwrap();
                }
                peer
            }
        );
        assert!(
            matches!(result.completion, ListCompletion::Failed(ref f) if f.delivery() == delivery)
        );
        assert!(result.entries.is_empty());
        assert!(matches!(result.cleanup, ListCleanup::NoList));
        assert_eq!(client.is_closed(), delivery == Delivery::PossiblySent);
        drop(client);
        peer_closed(&mut peer).await;
    }
}

#[tokio::test]
async fn explicit_job_filter_uses_qualified_selection_and_returns_unavailable_identity() {
    let (mut client, mut peer) = ready_fixture().await;
    let host = async {
        let mut selected = ebcdic("TCP*", 10);
        selected.extend_from_slice(&ebcdic("TESTUSER", 10));
        selected.extend_from_slice(&ebcdic("001234", 6));
        selected.extend_from_slice(&ebcdic("B", 1));
        selected.resize(108, 0);
        job_open(&mut peer, 1, &selected).await;
        reply(
            &mut peer,
            1,
            0,
            &[&[0; 4], &data_with_width(1, 0xf2, 0, 0, 60), &API_OK],
        )
        .await;
        get_with_width(&mut peer, 2, 1, 1, 60).await;
        let mut row = job_row();
        row[42..54].fill(0x40);
        row[56] = 0xd3;
        reply(
            &mut peer,
            2,
            0,
            &[&row, &data_with_width(1, 0xf2, 1, 1, 60), &API_OK],
        )
        .await;
        close(&mut peer, 3, &API_OK).await;
    };
    let query = JobQuery::Matching(JobFilter {
        name: NameSelection::Prefix(ObjectName::new("TCP").unwrap()),
        user: NameSelection::Exact(ObjectName::new("TESTUSER").unwrap()),
        number: Some(JobNumber::new("001234").unwrap()),
        job_type: Some(JobType::Batch),
    });
    let (result, ()) = tokio::join!(client.list_jobs(query, ListOptions::default()), host);
    assert!(
        matches!(result.completion, ListCompletion::Complete),
        "{result:?}"
    );
    assert!(matches!(result.cleanup, ListCleanup::Acknowledged));
    assert_eq!(result.entries.len(), 1);
    assert_eq!(result.entries[0].name.expose(), "TCPJOB");
    assert_eq!(result.entries[0].information, JobInformation::Unavailable);
    assert!(!client.is_closed());
}
