use super::{
    member::{
        close_ack, close_request, connected, feedback, member_request, options, reply,
        successful_open, target,
    },
    *,
};
use crate::{
    client::{DdmMemberFailureKind, DdmMemberOperation, DdmWriteReport},
    ddm::{DdmColumn, DdmFieldType, DdmFieldValue as Value, DdmRecord, DdmRecordLayout},
    program::names::ObjectName,
};

const REGION: [u8; 14] = [
    0xe7, 0x40, 0xe8, 0x40, 0x40, 0x40, 0x40, 0x40, 0x40, 0, 0, 0xf0, 0xf0, 0xf1,
];

fn row(layout: &DdmRecordLayout) -> DdmRecord<'_> {
    layout
        .encode(&[Value::Text("X"), Value::Text("Y"), Value::Null])
        .unwrap()
}

async fn command(socket: &mut TcpStream, correlation: u16) {
    let bytes = member_request(socket, 22, correlation, 0x51, 0xd013).await;
    assert_eq!(
        &bytes[10..],
        &[
            0, 12, 0x11, 0x36, 0xf0, 0xf0, 0xf0, 0xf0, 0xf0, 0xf0, 0xf0, 0xf1
        ]
    );
}

async fn batch(socket: &mut TcpStream, correlation: u16, rows: usize) {
    command(socket, correlation).await;
    let data = member_request(socket, 10 + REGION.len() * rows, correlation, 3, 0xd405).await;
    assert_eq!(data[10..], REGION.repeat(rows));
}

fn outcome(
    report: &DdmWriteReport,
    confirmed: usize,
    uncertain: Option<std::ops::Range<usize>>,
    unsent: std::ops::Range<usize>,
) {
    assert_eq!(report.confirmed_rows(), confirmed);
    assert_eq!(report.uncertain_range(), uncertain);
    assert_eq!(report.unsent_range(), unsent);
}

#[tokio::test]
async fn empty_single_and_multiple_batches_use_the_same_member_and_layout() {
    let (mut client, mut socket) = connected(WireLimits::default()).await;
    let host = tokio::spawn(async move {
        successful_open(&mut socket, 1, 2).await;
        for (correlation, count, reply_kind) in [(2, 1, 2), (3, 2, 3), (4, 1, 2)] {
            batch(&mut socket, correlation, count).await;
            reply(&mut socket, reply_kind, correlation, 0xd402, &[0; 64]).await;
        }
        close_request(&mut socket, 5, 1).await;
        close_ack(&mut socket, 5).await;
    });
    let layout = member::layout();
    let mut member = client
        .open_member(&target(), &layout, options())
        .await
        .unwrap();
    let foreign = member::layout();
    let report = member
        .write_many(&[row(&layout), row(&layout), row(&foreign)])
        .await;
    outcome(&report, 0, None, 0..3);
    assert!(matches!(
        report.failure().unwrap().kind(),
        DdmMemberFailureKind::Input(_)
    ));
    let report = member.write_many(&[]).await;
    outcome(&report, 0, None, 0..0);
    assert!(report.failure().is_none());
    let report = member.write_one(&row(&layout)).await;
    outcome(&report, 1, None, 1..1);
    assert!(report.failure().is_none());
    let report = member
        .write_many(&[row(&layout), row(&layout), row(&layout)])
        .await;
    outcome(&report, 3, None, 3..3);
    assert!(report.failure().is_none());
    member.close().await.unwrap();
    host.await.unwrap();
}

#[tokio::test]
async fn trailing_refusal_leaves_the_whole_second_batch_uncertain_and_sends_no_third() {
    let (mut client, mut socket) = connected(WireLimits::default()).await;
    let host = tokio::spawn(async move {
        successful_open(&mut socket, 1, 2).await;
        batch(&mut socket, 2, 2).await;
        reply(&mut socket, 3, 2, 0xd402, &[0; 64]).await;
        batch(&mut socket, 3, 2).await;
        reply(&mut socket, 0x43, 3, 0xd402, &[0; 64]).await;
        socket
            .write_all(&dss(2, 3, 0xd201, &[(0x1149, &[0, 8])]))
            .await
            .unwrap();
        closed(&mut socket).await;
    });
    let layout = member::layout();
    let mut member = client
        .open_member(&target(), &layout, options())
        .await
        .unwrap();
    let rows = (0..5).map(|_| row(&layout)).collect::<Vec<_>>();
    let report = member.write_many(&rows).await;
    outcome(&report, 2, Some(2..4), 4..5);
    let failure = report.failure().unwrap();
    assert_eq!(failure.operation(), DdmMemberOperation::Write);
    assert_eq!(failure.delivery(), Delivery::ReplyReceived);
    assert_eq!(
        failure.kind(),
        DdmMemberFailureKind::Refused {
            severity: 8,
            file_missing: false
        }
    );
    assert!(!member.is_open());
    let report = member.write_one(&rows[0]).await;
    outcome(&report, 0, None, 0..1);
    assert_eq!(report.failure().unwrap().delivery(), Delivery::NotSent);
    host.await.unwrap();
}

#[tokio::test]
async fn invalid_or_lost_ack_never_confirms_a_row() {
    for invalid in [0, 1, 2, 3] {
        let (mut client, mut socket) = connected(WireLimits::default()).await;
        let host = tokio::spawn(async move {
            successful_open(&mut socket, 1, 2).await;
            batch(&mut socket, 2, 1).await;
            match invalid {
                0 => reply(&mut socket, 3, 3, 0xd402, &[0; 64]).await,
                1 => close_ack(&mut socket, 2).await,
                2 => socket
                    .write_all(&[0, 10, 0xd0, 3, 0, 2, 0, 5, 0xd4, 2])
                    .await
                    .unwrap(),
                _ => {}
            }
            if invalid != 3 {
                closed(&mut socket).await;
            }
        });
        let layout = member::layout();
        let mut member = client
            .open_member(&target(), &layout, options())
            .await
            .unwrap();
        let report = member.write_one(&row(&layout)).await;
        outcome(&report, 0, Some(0..1), 1..1);
        assert!(report.failure().is_some());
        assert!(!member.is_open());
        host.await.unwrap();
    }
}

#[tokio::test]
async fn block_input_budget_is_checked_before_the_first_put() {
    let (mut client, mut socket) = connected(WireLimits::default()).await;
    let host = tokio::spawn(async move {
        let request = member_request(&mut socket, 132, 1, 1, 0xd011).await;
        assert_eq!(&request[114..120], &[0, 9, 0, 1, 0, 1]);
        let mut data = feedback();
        data[31..33].copy_from_slice(&32756_u16.to_be_bytes());
        data[63..65].copy_from_slice(&32757_u16.to_be_bytes());
        data[80..82].copy_from_slice(&32756_u16.to_be_bytes());
        reply(&mut socket, 3, 1, 0xd404, &data).await;
        close_request(&mut socket, 2, 1).await;
        close_ack(&mut socket, 2).await;
    });
    let layout = DdmRecordLayout::new(
        ObjectName::new("VERIFYFMT").unwrap(),
        &[DdmColumn {
            field_type: DdmFieldType::Character {
                bytes: 32756,
                ccsid: 273,
            },
            nullable: true,
        }],
    )
    .unwrap();
    let mut member = client
        .open_member(&target(), &layout, options())
        .await
        .unwrap();
    assert_eq!(member.metadata().block_count(), 1);
    let rows = (0..128)
        .map(|_| layout.encode(&[Value::Null]).unwrap())
        .collect::<Vec<_>>();
    let report = member.write_many(&rows).await;
    outcome(&report, 0, None, 0..128);
    assert_eq!(
        report.failure().unwrap().kind(),
        DdmMemberFailureKind::Input(Error::new(E::FrameLimit))
    );
    member.close().await.unwrap();
    host.await.unwrap();
}

#[tokio::test]
async fn timeout_or_cancellation_after_the_command_retires_the_conversation() {
    for cancel in [false, true] {
        let (mut client, mut socket) = connected(WireLimits::default()).await;
        let (seen, wait) = tokio::sync::oneshot::channel();
        let host = tokio::spawn(async move {
            successful_open(&mut socket, 1, 2).await;
            command(&mut socket, 2).await;
            seen.send(()).unwrap();
            closed(&mut socket).await;
        });
        let layout = member::layout();
        let mut member = client
            .open_member(&target(), &layout, options())
            .await
            .unwrap();
        let Some(Stream::Plain(stream)) = member.client.stream.take() else {
            panic!("expected plain test stream")
        };
        member.client.stream = Some(Stream::WriteStall {
            stream,
            remaining: 22,
        });
        if !cancel {
            member.client.metadata.timeout = Duration::from_millis(350);
        }
        let rows = [row(&layout), row(&layout), row(&layout)];
        if cancel {
            let mut write = Box::pin(member.write_many(&rows));
            tokio::select! {
                _ = &mut write => panic!("write must wait while the S38BUF socket is stalled"),
                result = wait => result.unwrap(),
            }
            drop(write);
        } else {
            let report = member.write_many(&rows).await;
            wait.await.unwrap();
            outcome(&report, 0, Some(0..2), 2..3);
            assert_eq!(report.failure().unwrap().delivery(), Delivery::PossiblySent);
            let DdmMemberFailureKind::Transport(error) = report.failure().unwrap().kind() else {
                panic!("expected deadline error")
            };
            assert_eq!(error.kind(), K::Timeout);
        }
        assert!(!member.is_open());
        host.await.unwrap();
    }
}

#[tokio::test]
async fn reply_budget_covers_all_batches_and_stops_before_an_impossible_ack() {
    for overflow in [false, true] {
        let (mut client, mut socket) = connected(WireLimits::default()).await;
        socket.set_nodelay(true).unwrap();
        let Some(Stream::Plain(stream)) = &client.stream else {
            panic!("expected plain test stream");
        };
        stream.set_nodelay(true).unwrap();
        let host = tokio::spawn(async move {
            successful_open(&mut socket, 1, 2).await;
            for correlation in 2..17 {
                batch(&mut socket, correlation, 2).await;
                reply(&mut socket, 3, correlation, 0xd402, &[0; 64]).await;
            }
            batch(&mut socket, 17, 2).await;
            if overflow {
                // Only one logical DSS remains. The second chained frame cannot be read.
                reply(&mut socket, 0x43, 17, 0xd402, &[0; 64]).await;
                closed(&mut socket).await;
            } else {
                reply(&mut socket, 3, 17, 0xd402, &[0; 64]).await;
                close_request(&mut socket, 18, 1).await;
                close_ack(&mut socket, 18).await;
            }
        });
        let layout = member::layout();
        let mut member = client
            .open_member(&target(), &layout, options())
            .await
            .unwrap();
        let rows = (0..33).map(|_| row(&layout)).collect::<Vec<_>>();
        let report = member.write_many(&rows).await;
        if overflow {
            outcome(&report, 30, Some(30..32), 32..33);
            assert_eq!(report.failure().unwrap().delivery(), Delivery::PossiblySent);
            assert!(!member.is_open());
        } else {
            outcome(&report, 32, None, 32..33);
            assert_eq!(report.failure().unwrap().delivery(), Delivery::NotSent);
            member.close().await.unwrap();
        }
        host.await.unwrap();
    }
}
