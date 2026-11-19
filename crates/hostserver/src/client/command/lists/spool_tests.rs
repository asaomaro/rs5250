//! Exercises the spool entry through the shared public QGY conversation.
use super::super::tests::{peer_closed, ready_fixture};
use super::{
    tests::{API_OK, close, data_with_width, ebcdic, get_with_width, reply, request},
    *,
};
use crate::{
    program::names::ObjectName,
    spool::{SpoolForm, SpoolQueue, SpoolStatus, SpoolText, SpoolUsers},
};
use tokio::net::TcpStream;

const ROW_LEN: usize = 136;

fn spool(number: i32, status: i32) -> [u8; ROW_LEN] {
    let mut row = [0; ROW_LEN];
    for (from, to, text) in [
        (0, 10, "TCPJOB"),
        (10, 20, "TESTUSER"),
        (20, 26, "001234"),
        (26, 36, "QPRINT"),
        (44, 51, "1260101"),
        (51, 57, "123456"),
        (58, 68, "TESTSYS"),
        (68, 78, "PRIVATE"),
        (78, 88, "*STD"),
        (88, 98, "TESTOUT"),
        (98, 108, "TESTLIB"),
        (128, 129, "5"),
    ] {
        row[from..to].copy_from_slice(&ebcdic(text, to - from));
    }
    for (from, value) in [
        (36, number),
        (40, status),
        (112, 4),
        (116, 1024),
        (120, 7),
        (124, 3),
    ] {
        row[from..from + 4].copy_from_slice(&value.to_be_bytes());
    }
    row
}

async fn open(peer: &mut TcpStream, total: i32, fields: [&str; 7]) {
    let args = request(peer, "QGYOLSPL", 1).await;
    assert_eq!(args.len(), 9);
    assert_eq!(args[0], (11, 0, vec![]));
    assert_eq!(args[1], (11, 4, vec![0; 4]));
    assert_eq!(args[2], (22, 80, vec![]));
    assert_eq!(args[3], (11, 4, vec![0xff; 4]));
    assert_eq!(args[4], (11, 4, vec![0; 4]));
    assert_eq!(args[5].1, 92);
    assert_eq!(args[5].2.len(), 92);
    let filter = &args[5].2;
    for offset in [0, 16, 60, 76] {
        assert_eq!(filter[offset..offset + 4], 1_i32.to_be_bytes());
    }
    for offset in [14, 74, 90] {
        assert_eq!(filter[offset..offset + 2], [0; 2]);
    }
    for (offset, value) in [4, 20, 30, 40, 50, 64, 80].into_iter().zip(fields) {
        assert_eq!(filter[offset..offset + 10], ebcdic(value, 10));
    }
    assert_eq!(args[6], (11, 26, ebcdic("", 26)));
    assert_eq!(args[7], (11, 8, ebcdic("OSPL0300", 8)));
    assert_eq!(args[8], (33, 8, vec![]));
    reply(
        peer,
        1,
        0,
        &[&data_with_width(total, 0xf2, 0, 0, ROW_LEN as i32), &API_OK],
    )
    .await;
}

#[tokio::test]
async fn spool_defaults_select_current_owner_and_close_empty_list() {
    let (mut client, mut peer) = ready_fixture().await;
    let host = async {
        open(
            &mut peer,
            0,
            ["*CURRENT", "*ALL", "", "*ALL", "*ALL", "*ALL", "*ALL"],
        )
        .await;
        close(&mut peer, 2, &API_OK).await;
    };
    let (result, ()) = tokio::join!(
        client.list_spooled_files(SpoolQuery::default(), ListOptions::default()),
        host
    );
    assert!(
        matches!(result.completion, ListCompletion::Complete),
        "{result:?}"
    );
    assert!(matches!(result.cleanup, ListCleanup::Acknowledged));
    assert!(result.entries.is_empty());
    assert!(!client.is_closed());
}

#[tokio::test]
async fn two_spool_pages_return_exact_identity_and_bounded_status() {
    let (mut client, mut peer) = ready_fixture().await;
    let host = async {
        open(
            &mut peer,
            3,
            [
                "TESTUSER", "TESTOUT", "TESTLIB", "*STD", "TARGET", "*MESSAGE", "*ALL",
            ],
        )
        .await;
        for (correlation, first, number, status) in [(2, 1, 5, 7), (3, 2, 6, 777)] {
            get_with_width(&mut peer, correlation, first, 1, ROW_LEN).await;
            reply(
                &mut peer,
                correlation,
                0,
                &[
                    &spool(number, status),
                    &data_with_width(3, 0xf2, first, 1, ROW_LEN as i32),
                    &API_OK,
                ],
            )
            .await;
        }
        close(&mut peer, 4, &API_OK).await;
    };
    let name = |value| ObjectName::new(value).unwrap();
    let query = SpoolQuery {
        users: SpoolUsers::Named(name("TESTUSER")),
        queue: Some(SpoolQueue {
            name: name("TESTOUT"),
            library: name("TESTLIB"),
        }),
        status: Some(SpoolStatus::MessageWaiting),
        form: SpoolForm::Standard,
        user_data: Some(SpoolText::new("TARGET").unwrap()),
    };
    let (result, ()) = tokio::join!(
        client.list_spooled_files(query, ListOptions::new(2, 1).unwrap()),
        host
    );
    assert!(
        matches!(
            result.completion,
            ListCompletion::MaxEntries { host_total: 3 }
        ),
        "{result:?}"
    );
    assert!(matches!(result.cleanup, ListCleanup::Acknowledged));
    let row = &result.entries[0];
    assert_eq!(row.id.file().expose(), "QPRINT");
    assert_eq!(row.id.number(), 5);
    assert_eq!(row.id.job_name().expose(), "TCPJOB");
    assert_eq!(row.id.job_user().expose(), "TESTUSER");
    assert_eq!(row.id.job_number().expose(), "001234");
    assert_eq!(row.id.system().expose(), "TESTSYS");
    assert_eq!(row.id.created().date(), "1260101");
    assert_eq!(row.id.created().time(), "123456");
    assert_eq!(row.queue.name.expose(), "TESTOUT");
    assert_eq!(row.queue.library.expose(), "TESTLIB");
    assert_eq!(row.status, SpoolStatus::MessageWaiting);
    assert_eq!(row.form.expose(), "*STD");
    assert_eq!(row.user_data.expose(), "PRIVATE");
    assert_eq!(row.size_bytes, 4096);
    assert_eq!(row.total_pages, 7);
    assert_eq!(row.copies_left, 3);
    assert_eq!(row.priority, Some(5));
    assert_eq!(result.entries[1].status, SpoolStatus::Unknown(777));
    let rendered = format!("{row:?} {result:?}");
    for value in ["PRIVATE", "QPRINT", "TESTUSER", "123456"] {
        assert!(!rendered.contains(value));
    }
    assert!(!client.is_closed());
}

#[tokio::test]
async fn spool_unusable_identity_rejects_the_complete_page_and_closes() {
    let (mut client, mut peer) = ready_fixture().await;
    let host = async {
        open(
            &mut peer,
            2,
            ["*CURRENT", "*ALL", "", "TICKET", "*ALL", "*ALL", "*ALL"],
        )
        .await;
        get_with_width(&mut peer, 2, 1, 2, ROW_LEN).await;
        let mut records = spool(1, 6).to_vec();
        records.extend_from_slice(&spool(0, 1));
        reply(
            &mut peer,
            2,
            0,
            &[
                &records,
                &data_with_width(2, 0xf2, 1, 2, ROW_LEN as i32),
                &API_OK,
            ],
        )
        .await;
        close(&mut peer, 3, &API_OK).await;
    };
    let query = SpoolQuery {
        form: SpoolForm::Exact(SpoolText::new("TICKET").unwrap()),
        ..SpoolQuery::default()
    };
    let (result, ()) = tokio::join!(
        client.list_spooled_files(query, ListOptions::default()),
        host
    );
    assert!(matches!(result.completion, ListCompletion::Failed(ref f)
        if matches!(f.kind(), ListFailureKind::InvalidResponse(_)) && f.delivery() == Delivery::ReplyReceived));
    assert!(result.entries.is_empty());
    assert!(matches!(result.cleanup, ListCleanup::Acknowledged));
    assert!(!client.is_closed());
}

#[tokio::test]
async fn exact_spool_text_cannot_insert_an_all_selector() {
    let (mut client, mut peer) = ready_fixture().await;
    for query in [
        SpoolQuery {
            user_data: Some(SpoolText::new("*ALL").unwrap()),
            ..SpoolQuery::default()
        },
        SpoolQuery {
            status: Some(SpoolStatus::Unknown(99)),
            ..SpoolQuery::default()
        },
    ] {
        let result = client
            .list_spooled_files(query, ListOptions::default())
            .await;
        assert!(
            matches!(result.completion, ListCompletion::Failed(ref f) if f.delivery() == Delivery::NotSent)
        );
        assert!(matches!(result.cleanup, ListCleanup::NoList));
        assert!(!client.is_closed());
    }
    drop(client);
    peer_closed(&mut peer).await;
}
