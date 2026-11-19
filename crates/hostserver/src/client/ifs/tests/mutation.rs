//! Fixed peers inspect the path CP family and a single dispatch per mutation.
use super::{
    transfer::{connect_peer, receive, status},
    *,
};
use crate::ifs::IfsPath;

const FROM: &str = "/example/古い";
const INTO: &str = "/example/新しい";

fn bytes(path: &str) -> Vec<u8> {
    path.encode_utf16().flat_map(u16::to_be_bytes).collect()
}

fn assert_point(parameter: &[u8], cp: u16, expected: &[u8]) -> usize {
    let n = u32::from_be_bytes(parameter[..4].try_into().unwrap()) as usize;
    assert_eq!(n, expected.len() + 6);
    assert_eq!(&parameter[4..6], &cp.to_be_bytes());
    assert_eq!(&parameter[6..n], expected);
    n
}

async fn expected_path(peer: &mut TcpStream, corr: u32, id: u16, width: usize, cp: u16) {
    let payload = receive(peer, corr, id, width).await;
    let fixed = [0, 0, 4, 176, 0, 0, 0, 1, 0, 0];
    assert_eq!(payload[..width], fixed[..width]);
    let name = bytes(FROM);
    let n = assert_point(&payload[width..], cp, &name);
    assert_eq!(payload.len(), width + n);
}

async fn expected_rename(peer: &mut TcpStream, corr: u32, replace: bool) {
    let payload = receive(peer, corr, 15, 16).await;
    let fixed = [
        0,
        0,
        4,
        176,
        4,
        176,
        0,
        0,
        0,
        1,
        0,
        0,
        0,
        1,
        0,
        u8::from(replace),
    ];
    assert_eq!(payload[..16], fixed);
    let source = bytes(FROM);
    let destination = bytes(INTO);
    let n = assert_point(&payload[16..], 3, &source);
    let m = assert_point(&payload[16 + n..], 4, &destination);
    assert_eq!(payload.len(), 16 + n + m);
}

#[tokio::test]
async fn direct_operations_use_distinct_templates_and_explicit_replacement() {
    let (connection, mut peer) = connect_peer().await;
    let host = tokio::spawn(async move {
        directory::bootstrap(&mut peer, 24).await;
        for (corr, id, width, cp) in [(2, 13, 8, 1), (3, 12, 8, 2), (4, 14, 10, 1)] {
            expected_path(&mut peer, corr, id, width, cp).await;
            status(&mut peer, corr, 0x8001, 0).await;
        }
        expected_rename(&mut peer, 5, false).await;
        status(&mut peer, 5, 0x8001, 4).await;
        expected_rename(&mut peer, 6, true).await;
        status(&mut peer, 6, 0x8001, 0).await;
        closed(&mut peer).await;
    });
    let mut client = IfsClient::open(connection, IfsOptions::default())
        .await
        .unwrap();
    let from = IfsPath::new(FROM).unwrap();
    let into = IfsPath::new(INTO).unwrap();
    assert!(matches!(
        client.create_directory(&from).await,
        IfsMutationOutcome::Acknowledged
    ));
    assert!(matches!(
        client.delete_file(&from).await,
        IfsMutationOutcome::Acknowledged
    ));
    assert!(matches!(
        client.remove_directory(&from).await,
        IfsMutationOutcome::Acknowledged
    ));
    let first = client.rename(&from, &into).await;
    assert!(matches!(first, IfsMutationOutcome::Refused(ref error)
        if error.stage() == IfsStage::Rename && error.kind() == IfsFailureKind::HostRefused { return_code: 4 }));
    assert!(!format!("{first:?}").contains(FROM));
    let second = client
        .rename_with_policy(&from, &into, IfsRenamePolicy::Replace)
        .await;
    assert!(matches!(second, IfsMutationOutcome::Acknowledged));
    client.close().await.unwrap();
    host.await.unwrap();
}

#[tokio::test]
async fn exact_no_op_and_root_are_unsent_and_known_refusal_keeps_connection_ready() {
    let (connection, mut peer) = connect_peer().await;
    let host = tokio::spawn(async move {
        directory::bootstrap(&mut peer, 24).await;
        expected_path(&mut peer, 2, 12, 8, 2).await;
        status(&mut peer, 2, 0x8001, 2).await;
        expected_path(&mut peer, 3, 14, 10, 1).await;
        status(&mut peer, 3, 0x8001, 5).await;
        closed(&mut peer).await;
    });
    let mut client = IfsClient::open(connection, IfsOptions::default())
        .await
        .unwrap();
    let root = IfsPath::new("/").unwrap();
    let target = IfsPath::new(FROM).unwrap();
    let duplicate = IfsPath::new(FROM).unwrap();
    for (stage, outcome) in [
        (
            IfsStage::CreateDirectory,
            client.create_directory(&root).await,
        ),
        (IfsStage::DeleteFile, client.delete_file(&root).await),
        (
            IfsStage::RemoveDirectory,
            client.remove_directory(&root).await,
        ),
        (IfsStage::Rename, client.rename(&root, &target).await),
        (IfsStage::Rename, client.rename(&target, &root).await),
        (
            IfsStage::Rename,
            client
                .rename_with_policy(&target, &duplicate, IfsRenamePolicy::Replace)
                .await,
        ),
    ] {
        assert!(matches!(outcome, IfsMutationOutcome::NotSent(error) if error.stage() == stage));
    }
    let missing = client.delete_file(&target).await;
    assert!(
        matches!(missing, IfsMutationOutcome::Refused(error) if error.expose_response().is_some_and(|raw| raw.len() == 24))
    );
    let denied = client.remove_directory(&target).await;
    assert!(
        matches!(denied, IfsMutationOutcome::Refused(error) if error.stage() == IfsStage::RemoveDirectory)
    );
    assert!(client.is_open());
    client.close().await.unwrap();
    host.await.unwrap();
}

#[tokio::test]
async fn unaffiliated_and_malformed_replies_never_authorize_another_mutation() {
    for case in 0..7 {
        let (connection, mut peer) = connect_peer().await;
        let host = tokio::spawn(async move {
            directory::bootstrap(&mut peer, 24).await;
            expected_path(&mut peer, 2, 13, 8, 1).await;
            match case {
                0 => status(&mut peer, 2, 0x8001, 18).await,
                1 => send(&mut peer, 2, 0x8001, &[0, 0, 0, 0], &[(15, &[1, 2])]).await,
                2 => status(&mut peer, 3, 0x8001, 0).await,
                3 => send(&mut peer, 2, 0x8001, &[0, 1, 0, 0], &[]).await,
                4 => status(&mut peer, 2, 0x8005, 0).await,
                5 => peer.shutdown().await.unwrap(),
                _ => status(&mut peer, 2, 0x8001, 15).await,
            }
            closed(&mut peer).await;
        });
        let mut client = IfsClient::open(connection, IfsOptions::default())
            .await
            .unwrap();
        let name = IfsPath::new(FROM).unwrap();
        let outcome = client.create_directory(&name).await;
        match case {
            0 => assert!(matches!(outcome, IfsMutationOutcome::Unknown(error)
                if error.kind() == IfsFailureKind::UnexpectedReturnCode { return_code: 18 } && error.delivery() == Delivery::ReplyReceived)),
            6 => assert!(matches!(outcome, IfsMutationOutcome::Refused(error)
                if error.kind() == IfsFailureKind::HostRefused { return_code: 15 })),
            _ => assert!(matches!(outcome, IfsMutationOutcome::Unknown(error)
                if error.stage() == IfsStage::CreateDirectory && error.delivery() == Delivery::PossiblySent)),
        }
        assert!(!client.is_open());
        assert!(matches!(
            client.delete_file(&name).await,
            IfsMutationOutcome::NotSent(_)
        ));
        host.await.unwrap();
    }
}

#[tokio::test]
async fn cancellation_and_deadline_after_dispatch_close_without_retry() {
    for cancel in [false, true] {
        let (connection, mut peer) = connect_peer().await;
        let (dispatched, observed) = tokio::sync::oneshot::channel();
        let host = tokio::spawn(async move {
            directory::bootstrap(&mut peer, 24).await;
            expected_rename(&mut peer, 2, false).await;
            dispatched.send(()).unwrap();
            closed(&mut peer).await;
        });
        let mut client = IfsClient::open(connection, IfsOptions::default())
            .await
            .unwrap();
        if !cancel {
            client.metadata.operation_timeout = Duration::from_millis(400);
        }
        let source = IfsPath::new(FROM).unwrap();
        let destination = IfsPath::new(INTO).unwrap();
        {
            let rename = client.rename(&source, &destination);
            tokio::pin!(rename);
            tokio::select! {
                ready = observed => ready.unwrap(),
                result = &mut rename => panic!("RENAME completed before peer observed dispatch: {result:?}"),
            }
            if !cancel {
                let outcome = rename.await;
                assert!(matches!(outcome, IfsMutationOutcome::Unknown(error)
                    if matches!(error.kind(), IfsFailureKind::Transport(wire) if wire.kind() == ClientErrorKind::Timeout)
                    && error.delivery() == Delivery::PossiblySent));
            }
        }
        assert!(!client.is_open());
        host.await.unwrap();
    }
}

#[tokio::test]
async fn both_names_and_parameters_must_fit_before_rename_is_dispatched() {
    for parameters in [1, 2] {
        let limits = WireLimits::new(128, parameters, 1).unwrap();
        let (connection, mut peer) = connected(Service::File, 0x70500, limits).await;
        let host = tokio::spawn(async move {
            directory::bootstrap(&mut peer, 24).await;
            expected_path(&mut peer, 2, 13, 8, 1).await;
            status(&mut peer, 2, 0x8001, 0).await;
            closed(&mut peer).await;
        });
        let mut client = IfsClient::open(connection, IfsOptions::default())
            .await
            .unwrap();
        let from = IfsPath::new(FROM).unwrap();
        let second = if parameters == 1 {
            IfsPath::new(INTO).unwrap()
        } else {
            IfsPath::new(&format!("/{}", "n".repeat(90))).unwrap()
        };
        assert!(
            matches!(client.rename(&from, &second).await, IfsMutationOutcome::NotSent(error)
            if error.stage() == IfsStage::Rename && matches!(error.kind(), IfsFailureKind::Input(_)))
        );
        assert!(matches!(
            client.create_directory(&from).await,
            IfsMutationOutcome::Acknowledged
        ));
        client.close().await.unwrap();
        host.await.unwrap();
    }
}
