use super::*;
use ts5250_hostserver::{
    client::DefinitionPolicy,
    program::{
        HostCapabilities,
        limits::Budget,
        message_queue::{
            self, Action, Field, KeySelection, Part, ReceiveOptions, ReturnedKey, Selector, Wait,
        },
        names::QueueName,
    },
};
/// Synthetic queue identity is an explicit native purpose, independent from returned key bytes.
fn name() -> QueueName {
    QueueName::new(QualifiedObject::new(
        Library::Name(ObjectName::new("TESTLIB").unwrap()),
        ObjectName::new("QUEUE").unwrap(),
    ))
}
fn receive(action: Action, wait: Wait) -> ReceiveOptions {
    ReceiveOptions::new(256, Selector::Any, KeySelection::Absent, wait, action).unwrap()
}
/// An independently specified receiver has partial binary data, no text fallback, and an opaque raw key.
fn message() -> Vec<u8> {
    let mut raw = vec![0; 177];
    raw[..4].copy_from_slice(&179u32.to_be_bytes());
    raw[4..8].copy_from_slice(&200u32.to_be_bytes());
    raw[12..19].copy_from_slice(b"MSG0001");
    raw[21..25].copy_from_slice(&[9, 8, 0, 0]);
    raw[144..148].copy_from_slice(&65535u32.to_be_bytes());
    raw[148..152].copy_from_slice(&65535u32.to_be_bytes());
    raw[152..156].copy_from_slice(&3u32.to_be_bytes());
    raw[156..160].copy_from_slice(&9u32.to_be_bytes());
    raw[176] = b'a';
    raw
}
/// Error and receiver are the only two outputs, mapped to original arguments zero and eight.
fn queue_terminal(corr: u32, rc: u16, declared: u32, receiver: &[u8], api: &[u8]) -> Vec<u8> {
    if rc != 0 {
        return terminal(0x9003, rc, 0, &[], corr);
    }
    let mut records = output(declared, receiver);
    records.extend_from_slice(&output(8, api));
    terminal(0x8003, 0, 2, &records, corr)
}
/// Examine request tokens, wait and default error input without sharing the production request builder.
fn check_request(raw: &[u8], action: Action, wait: Wait) {
    assert_eq!(u16::from_be_bytes(raw[41..43].try_into().unwrap()), 9);
    let token: &[u8] = match action {
        Action::Same => &[0x5C, 0xE2, 0xC1, 0xD4, 0xC5, 0x40, 0x40, 0x40, 0x40, 0x40],
        Action::Old => &[0x5C, 0xD6, 0xD3, 0xC4, 0x40, 0x40, 0x40, 0x40, 0x40, 0x40],
        Action::Remove => &[0x5C, 0xD9, 0xC5, 0xD4, 0xD6, 0xE5, 0xC5, 0x40, 0x40, 0x40],
    };
    let mut at = 43;
    for index in 0..9 {
        let n = u32::from_be_bytes(raw[at..at + 4].try_into().unwrap()) as usize;
        if index == 6 {
            let expected = wait.wire_value().unwrap().to_be_bytes();
            assert!(raw[at + 12..at + n] == expected[..n - 12]);
        }
        if index == 7 {
            assert!(raw[at + 12..at + n] == *token);
        }
        if index == 8 {
            assert_eq!(n, 12);
            assert_eq!(
                u32::from_be_bytes(raw[at + 6..at + 10].try_into().unwrap()),
                8
            );
            assert_eq!(
                u16::from_be_bytes(raw[at + 10..at + 12].try_into().unwrap()),
                33
            );
        }
        at += n;
    }
}

#[tokio::test]
async fn all_actions_share_one_authenticated_socket_and_preserve_partial_binary_message_semantics()
{
    let (mut client, mut peer) =
        opened(11, 37, 0, WireLimits::default(), CommandOptions::default()).await;
    let task = tokio::spawn(async move {
        for (index, action) in [Action::Same, Action::Old, Action::Remove]
            .into_iter()
            .enumerate()
        {
            let corr = 2 + index as u32;
            let raw = request(&mut peer, 0x1003, corr).await;
            check_request(&raw, action, Wait::NoWait);
            let terminal = queue_terminal(corr, 0, 256, &message(), &[]);
            for chunk in terminal.chunks(7) {
                peer.write_all(chunk).await.unwrap();
                tokio::task::yield_now().await;
            }
        }
        peer
    });
    for action in [Action::Same, Action::Old, Action::Remove] {
        let result = client
            .receive_message(name(), receive(action, Wait::NoWait))
            .await
            .unwrap();
        assert_eq!(result.disposition(), ReplyDisposition::Ready);
        assert_eq!(result.delivery(), Delivery::ReplyReceived);
        let value = result.reply().value_result().unwrap().unwrap();
        let message = value.message().unwrap();
        assert!(message.partial());
        assert!(message.expose_part(Part::Data) == [b'a', 0, 0]);
        assert!(message.expose_part(Part::Text).is_empty());
        assert!(message.expose_field(Field::Id) == b"MSG0001");
        assert!(message.expose_raw_key() == &[9, 8, 0, 0]);
        match message.key() {
            ReturnedKey::Invalidated => assert_eq!(action, Action::Remove),
            ReturnedKey::Usable(_) => assert!(action != Action::Remove),
        }
    }
    let mut peer = task.await.unwrap();
    drop(client);
    closed(&mut peer).await;
}

#[tokio::test]
async fn empty_api_refusal_and_valid_terminal_typed_failure_remain_distinct_and_reusable() {
    let (mut client, mut peer) =
        opened(11, 37, 0, WireLimits::default(), CommandOptions::default()).await;
    let task = tokio::spawn(async move {
        for index in 0..3 {
            let corr = 2 + index;
            request(&mut peer, 0x1003, corr).await;
            let reply = match index {
                0 => queue_terminal(corr, 0, 256, &[0, 0, 0, 8], &[]),
                1 => queue_terminal(corr, 0, 1, &[0xFF], &[0, 0, 0, 0, 0, 0, 0, 24]),
                _ => queue_terminal(corr, 0, 256, &[0, 0, 0, 1, 0, 0, 0, 1], &[]),
            };
            peer.write_all(&reply).await.unwrap();
        }
        peer
    });
    let empty = client
        .receive_message(name(), receive(Action::Same, Wait::NoWait))
        .await
        .unwrap();
    assert!(empty.reply().value_result().unwrap().unwrap().is_empty());
    let api = client
        .receive_message(name(), receive(Action::Old, Wait::NoWait))
        .await
        .unwrap();
    assert!(
        api.reply()
            .value_result()
            .unwrap()
            .unwrap()
            .is_api_failure()
    );
    assert_eq!(api.reply().api_error().unwrap().available, 24);
    assert_eq!(api.reply().api_error().unwrap().provided, 0);
    let malformed = client
        .receive_message(name(), receive(Action::Remove, Wait::NoWait))
        .await
        .unwrap();
    assert!(malformed.reply().value_result().is_err());
    assert_eq!(malformed.disposition(), ReplyDisposition::Ready);
    assert!(!malformed.reply().reply().expose_raw().is_empty());
    assert!(!client.is_closed());
    let mut peer = task.await.unwrap();
    drop(client);
    closed(&mut peer).await;
}

#[tokio::test]
async fn reusable_host_refusal_and_fatal_or_unknown_host_rc_keep_raw_with_exact_disposition() {
    for rc in [1024u16, 257, 0x1234] {
        let (mut client, mut peer) =
            opened(11, 37, 0, WireLimits::default(), CommandOptions::default()).await;
        let task = tokio::spawn(async move {
            request(&mut peer, 0x1003, 2).await;
            peer.write_all(&queue_terminal(2, rc, 0, &[], &[]))
                .await
                .unwrap();
            peer
        });
        let result = client
            .receive_message(name(), receive(Action::Same, Wait::NoWait))
            .await
            .unwrap();
        assert_eq!(result.reply().reply().return_code(), rc);
        assert!(result.reply().value_result().unwrap().is_none());
        assert_eq!(
            result.disposition(),
            if rc == 1024 {
                ReplyDisposition::Ready
            } else {
                ReplyDisposition::Closed
            }
        );
        assert_eq!(client.is_closed(), rc != 1024);
        let mut peer = task.await.unwrap();
        drop(client);
        closed(&mut peer).await;
    }
}

#[tokio::test]
async fn forever_wait_has_one_request_and_keeps_the_local_deadline_and_outer_cancel_close_rules() {
    for cancel in [false, true] {
        let options = CommandOptions::default()
            .with_timeout(Duration::from_millis(300))
            .unwrap();
        let (mut client, mut peer) = opened(11, 37, 0, WireLimits::default(), options).await;
        let (tx, rx) = tokio::sync::oneshot::channel();
        let task = tokio::spawn(async move {
            let raw = request(&mut peer, 0x1003, 2).await;
            check_request(&raw, Action::Remove, Wait::Forever);
            let _ = tx.send(());
            closed(&mut peer).await;
        });
        if cancel {
            {
                let future = client.receive_message(name(), receive(Action::Remove, Wait::Forever));
                tokio::pin!(future);
                tokio::select! {result=&mut future=>{let _=result;panic!("unexpected terminal")},result=rx=>result.unwrap()}
            }
        } else {
            let error = client
                .receive_message(name(), receive(Action::Remove, Wait::Forever))
                .await
                .unwrap_err();
            assert!(
                matches!(error,OperationError::Conversation(e)if e.kind()==K::Timeout&&e.phase()==Phase::Queue&&e.delivery()==Delivery::PossiblySent)
            );
        }
        assert!(client.is_closed());
        task.await.unwrap();
    }
}

#[tokio::test]
async fn stale_correlation_and_eof_after_partial_header_close_without_a_retry() {
    for stale in [true, false] {
        let (mut client, mut peer) =
            opened(11, 37, 0, WireLimits::default(), CommandOptions::default()).await;
        let task = tokio::spawn(async move {
            request(&mut peer, 0x1003, 2).await;
            let raw = queue_terminal(if stale { 1 } else { 2 }, 0, 256, &[0, 0, 0, 8], &[]);
            if stale {
                peer.write_all(&raw).await.unwrap();
                closed(&mut peer).await;
            } else {
                peer.write_all(&raw[..10]).await.unwrap();
            }
        });
        let error = client
            .receive_message(name(), receive(Action::Old, Wait::NoWait))
            .await
            .unwrap_err();
        let expected = if stale {
            K::CorrelationMismatch
        } else {
            K::UnexpectedEof
        };
        assert!(
            matches!(error,OperationError::Conversation(e)if e.kind()==expected&&e.phase()==Phase::Queue&&e.delivery()==Delivery::PossiblySent)
        );
        assert!(client.is_closed());
        task.await.unwrap();
    }
}

#[tokio::test]
async fn queue_input_limit_preserves_snapshot_and_counter_while_a_queue_send_invalidates_the_cache()
{
    use super::definition_tests::{retrieval, target, xml};
    let limits = ProgramLimits::default()
        .with_limit(Resource::ArgumentBytes, 128)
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
        retrieval(
            &mut peer,
            2,
            b"<QcdCLCmd><Cmd CmdName='SAMPLE' CmdLib='TESTLIB'/></QcdCLCmd>",
        )
        .await;
        peer
    });
    client.retrieve_definition(target()).await.unwrap();
    let mut peer = task.await.unwrap();
    let error = client
        .receive_message(name(), receive(Action::Same, Wait::NoWait))
        .await
        .unwrap_err();
    assert!(matches!(error,OperationError::Input(e)if e.kind()==P::Limit));
    assert!(!client.is_closed());
    let snapshot = client
        .retrieve_definition_with_policy(target(), DefinitionPolicy::ReuseSnapshot)
        .await
        .unwrap();
    assert!(snapshot.cached());
    assert_eq!(snapshot.delivery(), Delivery::NotSent);
    let task = tokio::spawn(async move {
        request(&mut peer, 0x1002, 4).await;
        peer.write_all(&terminal(0x8002, 0, 0, &[], 4))
            .await
            .unwrap();
        peer
    });
    client
        .run_command("X".into(), MessageOption::All)
        .await
        .unwrap();
    let mut peer = task.await.unwrap();
    drop(client);
    closed(&mut peer).await;
    let (mut client, mut peer) =
        opened(11, 37, 0, WireLimits::default(), CommandOptions::default()).await;
    let task = tokio::spawn(async move {
        retrieval(&mut peer, 2, &xml()).await;
        request(&mut peer, 0x1003, 4).await;
        peer.write_all(&queue_terminal(4, 0, 256, &[0, 0, 0, 8], &[]))
            .await
            .unwrap();
        retrieval(&mut peer, 5, &xml()).await;
        peer
    });
    client.retrieve_definition(target()).await.unwrap();
    assert!(
        client
            .receive_message(name(), receive(Action::Same, Wait::NoWait))
            .await
            .unwrap()
            .reply()
            .value_result()
            .unwrap()
            .unwrap()
            .is_empty()
    );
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
async fn returned_zero_image_limit_is_a_raw_preserving_typed_error_and_next_operation_still_works()
{
    let raw = queue_terminal(2, 0, 256, &message(), &[]);
    let mut measured = Budget::new(ProgramLimits::default());
    let prepared = message_queue::prepare_receive(
        name(),
        receive(Action::Same, Wait::NoWait),
        HostCapabilities {
            version: 0x70501,
            data_stream_level: 11,
            job_ccsid: 37,
        },
        &mut measured,
    )
    .unwrap();
    let (plan, _) = prepared.into_parts();
    let decoded = ts5250_hostserver::program::wire::decode_call(
        SecretBytes::new(raw.clone()),
        2,
        plan.program_reply_plan(),
        &mut measured,
    )
    .unwrap();
    let before = measured.used(Resource::TotalBytes);
    let _ = plan.decode(decoded, &mut measured);
    assert_eq!(measured.used(Resource::TotalBytes) - before, 179);
    let limits = ProgramLimits::default()
        .with_limit(Resource::TotalBytes, before + 178)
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
        request(&mut peer, 0x1003, 2).await;
        peer.write_all(&raw).await.unwrap();
        request(&mut peer, 0x1003, 3).await;
        peer.write_all(&queue_terminal(3, 0, 256, &[0, 0, 0, 8], &[]))
            .await
            .unwrap();
        peer
    });
    let result = client
        .receive_message(name(), receive(Action::Same, Wait::NoWait))
        .await
        .unwrap();
    assert!(matches!(result.reply().value_result(),Err(e)if e.kind()==P::Limit));
    assert_eq!(result.disposition(), ReplyDisposition::Ready);
    assert_eq!(result.delivery(), Delivery::ReplyReceived);
    assert!(!result.reply().reply().expose_raw().is_empty());
    assert!(result.reply().api_error().is_some());
    assert!(
        client
            .receive_message(name(), receive(Action::Old, Wait::NoWait))
            .await
            .unwrap()
            .reply()
            .value_result()
            .unwrap()
            .unwrap()
            .is_empty()
    );
    let mut peer = task.await.unwrap();
    drop(client);
    closed(&mut peer).await;
}
