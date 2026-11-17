use super::*;
use ts5250_hostserver::{
    client::{DefinitionFailure, DefinitionPolicy},
    program::{
        cl::{ClArgument, ClValue},
        limits::Budget,
        names::CommandName,
    },
};
/// Independently authored CDML contains no observed XML or host-specific names.
pub(super) fn xml() -> Vec<u8> {
    b"<QcdCLCmd DTDVersion='1.0'><Cmd CmdName='SAMPLE' CmdLib='TESTLIB'><Parm Kwd='TEXT' Type='CHAR' Len='8' Min='0' Max='1' Rstd='NO' AlwUnprt='NO'/></Cmd></QcdCLCmd>".to_vec()
}
/// Requested identity is separate from the returned definition and from its requested search selector.
pub(super) fn target() -> CommandName {
    CommandName::new(QualifiedObject::new(
        Library::Name(ObjectName::new("TESTLIB").unwrap()),
        ObjectName::new("SAMPLE").unwrap(),
    ))
}
/// Typed values own erasure before the public async operation is polled.
fn arguments(value: &str) -> Vec<ClArgument> {
    let mut b = Budget::new(ProgramLimits::default());
    let v = ClValue::text(value.to_owned(), &mut b).unwrap();
    vec![ClArgument::new("TEXT".into(), v, &mut b).unwrap()]
}
/// Reply receiver fields are literal BE dimensions, not inferred from generic record declarations.
fn receiver_bytes(returned: u32, available: u32, xml: &[u8]) -> Vec<u8> {
    let mut b = returned.to_be_bytes().to_vec();
    b.extend_from_slice(&available.to_be_bytes());
    b.extend_from_slice(xml);
    b
}
/// Check the output ordinal's original argument is the fourth one and inspect the requested capacity independently.
fn capacity(request: &[u8]) -> usize {
    assert_eq!(u16::from_be_bytes(request[41..43].try_into().unwrap()), 6);
    let mut at = 43;
    for index in 0..6 {
        let n = u32::from_be_bytes(request[at..at + 4].try_into().unwrap()) as usize;
        if index == 3 {
            assert_eq!(
                u16::from_be_bytes(request[at + 10..at + 12].try_into().unwrap()),
                22
            );
            return u32::from_be_bytes(request[at + 6..at + 10].try_into().unwrap()) as usize;
        }
        at += n;
    }
    unreachable!()
}
/// Two explicit program terminals model retrieval; there is no third-query success path.
pub(super) async fn retrieval(peer: &mut TcpStream, corr: u32, data: &[u8]) {
    let first = request(peer, 0x1003, corr).await;
    assert_eq!(capacity(&first), 8);
    let available = (data.len() + 8) as u32;
    let header = receiver_bytes(0, available, &[]);
    peer.write_all(&terminal(0x8003, 0, 1, &output(8, &header), corr))
        .await
        .unwrap();
    let full = request(peer, 0x1003, corr + 1).await;
    assert_eq!(capacity(&full), data.len() + 16);
    let receiver = receiver_bytes(data.len() as u32, available, data);
    peer.write_all(&terminal(
        0x8003,
        0,
        1,
        &output(capacity(&full) as u32, &receiver),
        corr + 1,
    ))
    .await
    .unwrap();
}
/// Cached-only operations must not create even a partial business request.
async fn no_request(peer: &mut TcpStream) {
    let mut byte = [0; 1];
    assert!(
        tokio::time::timeout(Duration::from_millis(40), peer.read(&mut byte))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn refresh_and_reuse_share_snapshot_but_any_business_send_invalidates_before_the_next_lookup()
{
    let (mut client, mut peer) =
        opened(11, 37, 0, WireLimits::default(), CommandOptions::default()).await;
    let task = tokio::spawn(async move {
        retrieval(&mut peer, 2, &xml()).await;
        peer
    });
    let first = client.retrieve_definition(target()).await.unwrap();
    let snapshot = std::sync::Arc::clone(first.snapshot().unwrap().unwrap());
    assert!(!first.cached());
    assert_eq!(first.delivery(), Delivery::ReplyReceived);
    assert!(first.size_reply().is_some());
    assert!(first.full_reply().is_some());
    let mut peer = task.await.unwrap();
    let second = client
        .retrieve_definition_with_policy(target(), DefinitionPolicy::ReuseSnapshot)
        .await
        .unwrap();
    assert!(second.cached());
    assert_eq!(second.delivery(), Delivery::NotSent);
    assert!(second.size_reply().is_none());
    assert!(std::sync::Arc::ptr_eq(
        &snapshot,
        second.snapshot().unwrap().unwrap()
    ));
    no_request(&mut peer).await;
    let bad = client
        .run_defined_with_policy(
            target(),
            arguments("way too long"),
            MessageOption::All,
            DefinitionPolicy::ReuseSnapshot,
        )
        .await
        .unwrap();
    assert!(bad.retrieval().cached());
    assert!(bad.build_result().unwrap().is_err());
    assert_eq!(bad.delivery(), Delivery::NotSent);
    assert!(!client.is_closed());
    no_request(&mut peer).await;
    let error = client
        .run_command("X".repeat(32703), MessageOption::All)
        .await
        .unwrap_err();
    assert!(matches!(error,OperationError::Input(e) if e.kind()==P::Limit));
    let still_cached = client
        .retrieve_definition_with_policy(target(), DefinitionPolicy::ReuseSnapshot)
        .await
        .unwrap();
    assert!(still_cached.cached());
    no_request(&mut peer).await;
    let task = tokio::spawn(async move {
        request(&mut peer, 0x1002, 4).await;
        peer.write_all(&terminal(0x8002, 1024, 0, &[], 4))
            .await
            .unwrap();
        retrieval(&mut peer, 5, &xml()).await;
        peer
    });
    assert_eq!(
        client
            .run_command("SAMPLE".into(), MessageOption::All)
            .await
            .unwrap()
            .reply()
            .return_code(),
        1024
    );
    let refreshed = client
        .retrieve_definition_with_policy(target(), DefinitionPolicy::ReuseSnapshot)
        .await
        .unwrap();
    assert!(!refreshed.cached());
    assert!(!std::sync::Arc::ptr_eq(
        &snapshot,
        refreshed.snapshot().unwrap().unwrap()
    ));
    let mut peer = task.await.unwrap();
    drop(client);
    closed(&mut peer).await;
}

#[tokio::test]
async fn refresh_build_and_cl_use_one_socket_with_monotonic_correlations_and_last_delivery() {
    let (mut client, mut peer) =
        opened(11, 37, 0, WireLimits::default(), CommandOptions::default()).await;
    let task = tokio::spawn(async move {
        retrieval(&mut peer, 2, &xml()).await;
        let command = request(&mut peer, 0x1002, 4).await;
        let text = "TESTLIB/SAMPLE TEXT('a''b')";
        let expected: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
        assert!(command[31..] == expected);
        peer.write_all(&terminal(0x8002, 771, 0, &[], 4))
            .await
            .unwrap();
        peer
    });
    let result = client
        .run_defined(target(), arguments("a'b"), MessageOption::All)
        .await
        .unwrap();
    assert!(result.build_result().unwrap().is_ok());
    assert_eq!(result.execution().unwrap().reply().return_code(), 771);
    assert_eq!(result.disposition(), ReplyDisposition::Ready);
    assert_eq!(result.delivery(), Delivery::ReplyReceived);
    assert_eq!(result.retrieval().delivery(), Delivery::ReplyReceived);
    let mut peer = task.await.unwrap();
    // The CL send invalidated the snapshot inserted immediately before it.
    let task = tokio::spawn(async move {
        retrieval(&mut peer, 5, &xml()).await;
        peer
    });
    let result = client
        .retrieve_definition_with_policy(target(), DefinitionPolicy::ReuseSnapshot)
        .await
        .unwrap();
    assert!(!result.cached());
    let mut peer = task.await.unwrap();
    drop(client);
    closed(&mut peer).await;
}

#[tokio::test]
async fn fresh_build_failure_keeps_both_raw_queries_and_cached_retry_sends_no_definition_requests()
{
    let (mut client, mut peer) =
        opened(11, 37, 0, WireLimits::default(), CommandOptions::default()).await;
    let task = tokio::spawn(async move {
        retrieval(&mut peer, 2, &xml()).await;
        peer
    });
    let result = client
        .run_defined(
            target(),
            arguments("too long for field"),
            MessageOption::All,
        )
        .await
        .unwrap();
    assert!(result.build_result().unwrap().is_err());
    assert!(result.execution().is_none());
    assert!(result.retrieval().size_reply().is_some());
    assert!(result.retrieval().full_reply().is_some());
    assert_eq!(result.delivery(), Delivery::ReplyReceived);
    let mut peer = task.await.unwrap();
    no_request(&mut peer).await;
    let task = tokio::spawn(async move {
        request(&mut peer, 0x1002, 4).await;
        peer.write_all(&terminal(0x8002, 0, 0, &[], 4))
            .await
            .unwrap();
        peer
    });
    let result = client
        .run_defined_with_policy(
            target(),
            arguments("ok"),
            MessageOption::All,
            DefinitionPolicy::ReuseSnapshot,
        )
        .await
        .unwrap();
    assert!(result.retrieval().cached());
    assert_eq!(result.retrieval().delivery(), Delivery::NotSent);
    assert_eq!(result.delivery(), Delivery::ReplyReceived);
    let mut peer = task.await.unwrap();
    drop(client);
    closed(&mut peer).await;
}

#[tokio::test]
async fn malformed_or_redirected_definitions_keep_both_raw_replies_without_sending_cl() {
    for (data, expected) in [
        (b"<broken>".to_vec(), P::InvalidXml),
        (
            String::from_utf8(xml())
                .unwrap()
                .replace("CmdName='SAMPLE'", "CmdName='OTHER'")
                .into_bytes(),
            P::InvalidDefinition,
        ),
        (
            String::from_utf8(xml())
                .unwrap()
                .replace("CmdLib='TESTLIB'", "CmdLib='OTHER'")
                .into_bytes(),
            P::InvalidDefinition,
        ),
    ] {
        let (mut client, mut peer) =
            opened(11, 37, 0, WireLimits::default(), CommandOptions::default()).await;
        let task = tokio::spawn(async move {
            retrieval(&mut peer, 2, &data).await;
            peer
        });
        let result = client
            .run_defined(target(), arguments("ok"), MessageOption::All)
            .await
            .unwrap();
        assert!(
            matches!(result.retrieval().snapshot(),Err(DefinitionFailure::Program(e)) if e.kind()==expected)
        );
        assert!(result.build_result().is_none());
        assert!(result.execution().is_none());
        assert!(result.retrieval().full_reply().is_some());
        assert_eq!(result.disposition(), ReplyDisposition::Ready);
        let mut peer = task.await.unwrap();
        no_request(&mut peer).await;
        let task = tokio::spawn(async move {
            retrieval(&mut peer, 4, &xml()).await;
            peer
        });
        let result = client
            .retrieve_definition_with_policy(target(), DefinitionPolicy::ReuseSnapshot)
            .await
            .unwrap();
        assert!(!result.cached());
        let mut peer = task.await.unwrap();
        drop(client);
        closed(&mut peer).await;
    }
}

#[tokio::test]
async fn size_refusal_is_reusable_and_full_fatal_reply_is_retained_with_closed_disposition() {
    for fatal in [false, true] {
        let (mut client, mut peer) =
            opened(11, 37, 0, WireLimits::default(), CommandOptions::default()).await;
        let task = tokio::spawn(async move {
            request(&mut peer, 0x1003, 2).await;
            if fatal {
                let header = receiver_bytes(0, 12, &[]);
                peer.write_all(&terminal(0x8003, 0, 1, &output(8, &header), 2))
                    .await
                    .unwrap();
                request(&mut peer, 0x1003, 3).await;
                peer.write_all(&terminal(0x9003, 257, 0, &[], 3))
                    .await
                    .unwrap();
            } else {
                peer.write_all(&terminal(0x9003, 1024, 0, &[], 2))
                    .await
                    .unwrap();
            }
            peer
        });
        let result = client.retrieve_definition(target()).await.unwrap();
        assert!(result.snapshot().unwrap().is_none());
        assert!(result.size_reply().is_some());
        assert_eq!(result.full_reply().is_some(), fatal);
        assert_eq!(client.is_closed(), fatal);
        let mut peer = task.await.unwrap();
        if fatal {
            assert_eq!(result.disposition(), ReplyDisposition::Closed);
            closed(&mut peer).await;
        } else {
            let task = tokio::spawn(async move {
                request(&mut peer, 0x1002, 3).await;
                peer.write_all(&terminal(0x8002, 0, 0, &[], 3))
                    .await
                    .unwrap();
                peer
            });
            client
                .run_command("SAMPLE".into(), MessageOption::All)
                .await
                .unwrap();
            let mut peer = task.await.unwrap();
            drop(client);
            closed(&mut peer).await;
        }
    }
}

#[tokio::test]
async fn own_timeout_and_stale_second_reply_do_not_inherit_first_reply_received_delivery() {
    for stale in [false, true] {
        let options = CommandOptions::default()
            .with_timeout(Duration::from_millis(300))
            .unwrap();
        let (mut client, mut peer) = opened(11, 37, 0, WireLimits::default(), options).await;
        let task = tokio::spawn(async move {
            request(&mut peer, 0x1003, 2).await;
            peer.write_all(&terminal(
                0x8003,
                0,
                1,
                &output(8, &receiver_bytes(0, 12, &[])),
                2,
            ))
            .await
            .unwrap();
            request(&mut peer, 0x1003, 3).await;
            if stale {
                peer.write_all(&terminal(
                    0x8003,
                    0,
                    1,
                    &output(20, &receiver_bytes(4, 12, b"<r/>")),
                    2,
                ))
                .await
                .unwrap();
            } else {
                let raw = terminal(
                    0x8003,
                    0,
                    1,
                    &output(20, &receiver_bytes(4, 12, b"<r/>")),
                    3,
                );
                peer.write_all(&raw[..10]).await.unwrap();
            }
            closed(&mut peer).await;
        });
        let error = client.retrieve_definition(target()).await.unwrap_err();
        let OperationError::Conversation(error) = error else {
            panic!("expected conversation failure")
        };
        assert_eq!(error.phase(), Phase::Definition);
        assert_eq!(error.delivery(), Delivery::PossiblySent);
        assert_eq!(
            error.kind(),
            if stale {
                K::CorrelationMismatch
            } else {
                K::Timeout
            }
        );
        assert!(client.is_closed());
        task.await.unwrap();
    }
}

#[tokio::test]
async fn outer_cancellation_between_definition_replies_drops_the_single_conversation() {
    let (mut client, mut peer) =
        opened(11, 37, 0, WireLimits::default(), CommandOptions::default()).await;
    let (sent, received) = tokio::sync::oneshot::channel();
    let task = tokio::spawn(async move {
        request(&mut peer, 0x1003, 2).await;
        peer.write_all(&terminal(
            0x8003,
            0,
            1,
            &output(8, &receiver_bytes(0, 12, &[])),
            2,
        ))
        .await
        .unwrap();
        request(&mut peer, 0x1003, 3).await;
        sent.send(()).unwrap();
        closed(&mut peer).await;
    });
    {
        let future = client.retrieve_definition(target());
        tokio::pin!(future);
        tokio::select! {result=&mut future=>{let _=result;panic!("reply unexpectedly completed")}, result=received=>result.unwrap()}
    }
    assert!(client.is_closed());
    task.await.unwrap();
}

#[tokio::test]
async fn reply_and_parser_cost_are_cumulative_and_parser_limit_is_a_raw_preserving_typed_failure() {
    let limits = ProgramLimits::default()
        .with_limit(Resource::TotalBytes, 100)
        .unwrap();
    let (mut client, mut peer) = opened(
        11,
        37,
        0,
        WireLimits::default(),
        CommandOptions::default().with_limits(limits),
    )
    .await;
    let task = tokio::spawn(async move {
        let request = request(&mut peer, 0x1002, 2).await;
        assert_eq!(request.len(), 91);
        peer.write_all(&terminal(0x8002, 0, 0, &[], 2))
            .await
            .unwrap();
        closed(&mut peer).await;
    });
    let error = client
        .run_command("X".repeat(30), MessageOption::All)
        .await
        .unwrap_err();
    assert!(
        matches!(error,OperationError::Conversation(e) if e.kind()==K::Limit && e.delivery()==Delivery::PossiblySent)
    );
    assert!(client.is_closed());
    task.await.unwrap();
    let limits = ProgramLimits::default()
        .with_limit(Resource::XmlNodes, 2)
        .unwrap();
    let (mut client, mut peer) = opened(
        11,
        37,
        0,
        WireLimits::default(),
        CommandOptions::default().with_limits(limits),
    )
    .await;
    let task = tokio::spawn(async move {
        retrieval(&mut peer, 2, &xml()).await;
        peer
    });
    let result = client.retrieve_definition(target()).await.unwrap();
    assert!(matches!(result.snapshot(),Err(DefinitionFailure::Program(e)) if e.kind()==P::Limit));
    assert!(result.full_reply().is_some());
    assert!(!client.is_closed());
    let mut peer = task.await.unwrap();
    drop(client);
    closed(&mut peer).await;
}

#[tokio::test]
async fn current_library_snapshot_can_be_acquired_but_build_does_not_invent_a_working_cl_fallback()
{
    let (mut client, mut peer) =
        opened(11, 37, 0, WireLimits::default(), CommandOptions::default()).await;
    let data = String::from_utf8(xml())
        .unwrap()
        .replace("CmdLib='TESTLIB'", "CmdLib='*CURLIB'")
        .into_bytes();
    let task = tokio::spawn(async move {
        retrieval(&mut peer, 2, &data).await;
        peer
    });
    let target = CommandName::new(QualifiedObject::new(
        Library::Current,
        ObjectName::new("SAMPLE").unwrap(),
    ));
    let result = client
        .run_defined(target, arguments("ok"), MessageOption::All)
        .await
        .unwrap();
    assert!(result.retrieval().snapshot().unwrap().is_some());
    assert!(matches!(result.build_result(),Some(Err(e)) if e.kind()==P::Unsupported));
    assert!(result.retrieval().full_reply().is_some());
    assert!(result.execution().is_none());
    let mut peer = task.await.unwrap();
    no_request(&mut peer).await;
    drop(client);
    closed(&mut peer).await;
}

/// Observe erasure while the real peer withholds the CL reply, before cancellation could erase inputs.
#[tokio::test]
async fn original_cl_argument_is_erased_before_waiting_for_the_command_reply() {
    let (mut client, mut peer) =
        opened(11, 37, 0, WireLimits::default(), CommandOptions::default()).await;
    let (seen_tx, seen_rx) = tokio::sync::oneshot::channel();
    let (release_tx, release_rx) = tokio::sync::oneshot::channel();
    let task = tokio::spawn(async move {
        retrieval(&mut peer, 2, &xml()).await;
        request(&mut peer, 0x1002, 4).await;
        seen_tx.send(()).unwrap();
        release_rx.await.unwrap();
        peer.write_all(&terminal(0x8002, 0, 0, &[], 4))
            .await
            .unwrap();
        peer
    });
    let mut budget = Budget::new(ProgramLimits::default());
    let text = String::from("canary");
    let pointer = text.as_ptr() as usize;
    let length = text.len();
    let value = ClValue::text(text, &mut budget).unwrap();
    let arguments = vec![ClArgument::new("TEXT".into(), value, &mut budget).unwrap()];
    ERASE.with(|watch| watch.set((pointer, length, false)));
    let result = {
        let future = client.run_defined(target(), arguments, MessageOption::All);
        tokio::pin!(future);
        tokio::select! {
            result = &mut future => { let _ = result; panic!("peer has not released a CL reply"); },
            seen = seen_rx => seen.unwrap(),
        }
        assert!(ERASE.with(|watch| watch.get().2));
        release_tx.send(()).unwrap();
        future.await.unwrap()
    };
    assert_eq!(result.delivery(), Delivery::ReplyReceived);
    let mut peer = task.await.unwrap();
    drop(client);
    closed(&mut peer).await;
}

/// A cache hit needs the snapshot identity, not the original caller-owned target during the CL reply wait.
#[tokio::test]
async fn cached_target_is_erased_before_waiting_for_the_command_reply() {
    let (mut client, mut peer) =
        opened(11, 37, 0, WireLimits::default(), CommandOptions::default()).await;
    let (seen_tx, seen_rx) = tokio::sync::oneshot::channel();
    let (release_tx, release_rx) = tokio::sync::oneshot::channel();
    let task = tokio::spawn(async move {
        retrieval(&mut peer, 2, &xml()).await;
        request(&mut peer, 0x1002, 4).await;
        seen_tx.send(()).unwrap();
        release_rx.await.unwrap();
        peer.write_all(&terminal(0x8002, 0, 0, &[], 4))
            .await
            .unwrap();
        peer
    });
    client.retrieve_definition(target()).await.unwrap();
    let target = target();
    let name = target.object().name().expose();
    let pointer = name.as_ptr() as usize;
    let length = name.len();
    ERASE.with(|watch| watch.set((pointer, length, false)));
    let result = {
        let future = client.run_defined_with_policy(
            target,
            arguments("canary"),
            MessageOption::All,
            DefinitionPolicy::ReuseSnapshot,
        );
        tokio::pin!(future);
        tokio::select! {
            result = &mut future => { let _ = result; panic!("peer has not released a CL reply"); },
            seen = seen_rx => seen.unwrap(),
        }
        assert!(ERASE.with(|watch| watch.get().2));
        release_tx.send(()).unwrap();
        future.await.unwrap()
    };
    assert!(result.retrieval().cached());
    assert_eq!(result.delivery(), Delivery::ReplyReceived);
    let mut peer = task.await.unwrap();
    drop(client);
    closed(&mut peer).await;
}
