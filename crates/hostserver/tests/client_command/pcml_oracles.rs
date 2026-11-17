//! Independent public-client ownership/budget/cache oracles; real authentication is synthetic loopback only.
use super::*;
use ts5250_hostserver::program::{
    HostCapabilities,
    limits::Budget,
    pcml::{self, CompiledNode, CompiledSchema, InputValue, InputValues, PcmlSchema},
    values::Value,
    xml::Document,
};
fn budget() -> Budget {
    Budget::new(ProgramLimits::default())
}
fn graph(fields: &str) -> CompiledSchema {
    let xml = format!("<pcml version='4.0'><program name='p'>{fields}</program></pcml>");
    let mut b = budget();
    let document = Document::parse(SecretBytes::new(xml.into_bytes()), &mut b).unwrap();
    CompiledSchema::compile(PcmlSchema::parse(document, &mut b).unwrap(), &mut b).unwrap()
}
fn field(g: &CompiledSchema, index: usize) -> CompiledNode<'_> {
    g.programs()
        .next()
        .unwrap()
        .node()
        .children()
        .nth(index)
        .unwrap()
}
fn empty(g: &CompiledSchema) -> InputValues<'_> {
    InputValues::new(g.programs().next().unwrap(), vec![], &mut budget()).unwrap()
}
fn raw_input(g: &CompiledSchema, bytes: Vec<u8>) -> InputValues<'_> {
    let mut b = budget();
    let v = InputValue::scalar(field(g, 0), Value::Raw(SecretBytes::new(bytes)), &mut b).unwrap();
    InputValues::new(g.programs().next().unwrap(), vec![v], &mut b).unwrap()
}
#[tokio::test]
async fn same_socket_accepts_split_pcml_then_typed_failure_refusal_and_normal_command() {
    let g = graph(
        "<data name='n' type='int' length='4' usage='output'/><data type='byte' length='n' outputsize='8' usage='output'/>",
    );
    let bad = graph("<data type='packed' length='1' usage='output'/>");
    let (mut client, mut peer) =
        opened(11, 37, 0, WireLimits::default(), CommandOptions::default()).await;
    let task = tokio::spawn(async move {
        let first = request(&mut peer, 0x1003, 2).await;
        assert_eq!(u16::from_be_bytes(first[41..43].try_into().unwrap()), 2);
        let mut records = output(4, &[0, 0, 0, 2]);
        records.extend_from_slice(&output(8, &[7, 8]));
        let reply = terminal(0x8003, 0, 2, &records, 2);
        for chunk in reply.chunks(3) {
            peer.write_all(chunk).await.unwrap();
            tokio::task::yield_now().await;
        }
        request(&mut peer, 0x1003, 3).await;
        peer.write_all(&terminal(0x8003, 0, 1, &output(1, &[0xfa]), 3))
            .await
            .unwrap();
        request(&mut peer, 0x1003, 4).await;
        peer.write_all(&terminal(0x9003, 1024, 0, &[], 4))
            .await
            .unwrap();
        request(&mut peer, 0x1002, 5).await;
        peer.write_all(&terminal(0x8002, 0, 0, &[], 5))
            .await
            .unwrap();
        peer
    });
    let reply = client
        .execute_pcml(g.programs().next().unwrap(), empty(&g), MessageOption::All)
        .await
        .unwrap();
    assert_eq!(reply.disposition(), ReplyDisposition::Ready);
    assert_eq!(reply.delivery(), Delivery::ReplyReceived);
    let tree = reply.reply().value_result().unwrap().unwrap();
    let item = tree.get(&field(&g, 1), &[]).unwrap().unwrap();
    assert!(matches!(item.value(),Some(Value::Raw(v)) if v.expose()==[7,8]));
    let reply = client
        .execute_pcml(
            bad.programs().next().unwrap(),
            empty(&bad),
            MessageOption::All,
        )
        .await
        .unwrap();
    assert!(reply.reply().value_result().is_err());
    assert_eq!(reply.disposition(), ReplyDisposition::Ready);
    assert_eq!(
        reply.reply().reply().output(0).unwrap().expose_body(),
        [0xfa]
    );
    let reply = client
        .execute_pcml(
            bad.programs().next().unwrap(),
            empty(&bad),
            MessageOption::All,
        )
        .await
        .unwrap();
    assert!(reply.reply().value_result().unwrap().is_none());
    assert_eq!(reply.disposition(), ReplyDisposition::Ready);
    client
        .run_command("X".into(), MessageOption::All)
        .await
        .unwrap();
    let mut peer = task.await.unwrap();
    drop(client);
    closed(&mut peer).await;
}
#[tokio::test]
async fn fresh_client_policy_readmits_input_spare_capacity_without_a_counter_or_socket_change() {
    let g = graph("<data type='byte' length='1' usage='input'/>");
    let limits = ProgramLimits::default()
        .with_limit(Resource::TotalBytes, 1023)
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
        request(&mut peer, 0x1002, 2).await;
        peer.write_all(&terminal(0x8002, 0, 0, &[], 2))
            .await
            .unwrap();
        peer
    });
    let mut bytes = Vec::with_capacity(4096);
    bytes.push(7);
    let inputs = raw_input(&g, bytes);
    let error = tokio::time::timeout(
        Duration::from_secs(2),
        client.execute_pcml(g.programs().next().unwrap(), inputs, MessageOption::All),
    )
    .await
    .unwrap()
    .unwrap_err();
    assert!(matches!(error,OperationError::Input(e) if e.kind()==P::Limit));
    assert!(!client.is_closed());
    client
        .run_command("X".into(), MessageOption::All)
        .await
        .unwrap();
    let mut peer = task.await.unwrap();
    drop(client);
    closed(&mut peer).await;
}
#[tokio::test]
async fn original_input_is_erased_before_reply_wait_and_outer_cancellation_closes_the_owner() {
    let g = graph("<data type='byte' length='6' usage='input'/>");
    let (mut client, mut peer) =
        opened(11, 37, 0, WireLimits::default(), CommandOptions::default()).await;
    let inputs = raw_input(&g, b"CANARY".to_vec());
    let (pointer, length) = {
        let item = inputs.roots().next().unwrap();
        let Value::Raw(raw) = item.value().unwrap() else {
            panic!("expected raw")
        };
        (raw.expose().as_ptr() as usize, raw.len())
    };
    ERASE.with(|watch| watch.set((pointer, length, false)));
    let (received, notice) = tokio::sync::oneshot::channel();
    let task = tokio::spawn(async move {
        request(&mut peer, 0x1003, 2).await;
        received.send(()).unwrap();
        closed(&mut peer).await;
    });
    let mut pending =
        Box::pin(client.execute_pcml(g.programs().next().unwrap(), inputs, MessageOption::All));
    tokio::select! {result=&mut pending=>panic!("unexpected completed synthetic call: {result:?}"),result=notice=>result.unwrap()}
    assert!(ERASE.with(|watch| watch.get().2));
    drop(pending);
    assert!(client.is_closed());
    task.await.unwrap();
}
#[tokio::test]
async fn dropping_an_unpolled_pcml_future_erases_inputs_without_starting_an_operation() {
    let g = graph("<data type='byte' length='6' usage='input'/>");
    let inputs = raw_input(&g, b"CANARY".to_vec());
    let (pointer, length) = {
        let item = inputs.roots().next().unwrap();
        let Value::Raw(raw) = item.value().unwrap() else {
            panic!("expected raw")
        };
        (raw.expose().as_ptr() as usize, raw.len())
    };
    let (mut client, mut peer) =
        opened(11, 37, 0, WireLimits::default(), CommandOptions::default()).await;
    ERASE.with(|watch| watch.set((pointer, length, false)));
    drop(client.execute_pcml(g.programs().next().unwrap(), inputs, MessageOption::All));
    assert!(ERASE.with(|watch| watch.get().2));
    assert!(!client.is_closed());
    let task = tokio::spawn(async move {
        request(&mut peer, 0x1002, 2).await;
        peer.write_all(&terminal(0x8002, 0, 0, &[], 2))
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
}
#[tokio::test]
async fn preflight_rejection_preserves_definition_cache_but_actual_pcml_send_invalidates_it() {
    use super::definition_tests::{retrieval, target, xml};
    use ts5250_hostserver::client::DefinitionPolicy;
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
    let task = tokio::spawn(async move {
        request(&mut peer, 0x1002, 4).await;
        peer.write_all(&terminal(0x8002, 0, 0, &[], 4))
            .await
            .unwrap();
        peer
    });
    let g = graph("<data type='byte' length='129' usage='input'/>");
    let error = tokio::time::timeout(
        Duration::from_secs(2),
        client.execute_pcml(
            g.programs().next().unwrap(),
            raw_input(&g, vec![9; 129]),
            MessageOption::All,
        ),
    )
    .await
    .unwrap()
    .unwrap_err();
    assert!(matches!(error,OperationError::Input(e)if e.kind()==P::Limit));
    let snapshot = client
        .retrieve_definition_with_policy(target(), DefinitionPolicy::ReuseSnapshot)
        .await
        .unwrap();
    assert!(snapshot.cached());
    assert_eq!(snapshot.delivery(), Delivery::NotSent);
    client
        .run_command("X".into(), MessageOption::All)
        .await
        .unwrap();
    let mut peer = task.await.unwrap();
    drop(client);
    closed(&mut peer).await;
    let g = graph("<data type='byte' length='1' usage='output'/>");
    let (mut client, mut peer) =
        opened(11, 37, 0, WireLimits::default(), CommandOptions::default()).await;
    let task = tokio::spawn(async move {
        retrieval(&mut peer, 2, &xml()).await;
        request(&mut peer, 0x1003, 4).await;
        peer.write_all(&terminal(0x8003, 0, 1, &output(1, &[7]), 4))
            .await
            .unwrap();
        retrieval(&mut peer, 5, &xml()).await;
        peer
    });
    client.retrieve_definition(target()).await.unwrap();
    client
        .execute_pcml(g.programs().next().unwrap(), empty(&g), MessageOption::All)
        .await
        .unwrap();
    let snapshot = client
        .retrieve_definition_with_policy(target(), DefinitionPolicy::ReuseSnapshot)
        .await
        .unwrap();
    assert!(!snapshot.cached());
    let mut peer = task.await.unwrap();
    drop(client);
    closed(&mut peer).await;
}
/// Measure the public pure components independently from the async wrapper, using exact synthetic response ownership.
fn standalone_cost(g: &CompiledSchema, typed_only: bool) -> usize {
    let mut b = budget();
    let (plan, _) = pcml::prepare(
        g.programs().next().unwrap(),
        empty(g),
        HostCapabilities {
            version: 0x70501,
            data_stream_level: 11,
            job_ccsid: 37,
        },
        MessageOption::All,
        &mut b,
    )
    .unwrap()
    .into_parts();
    let raw = terminal(0x8003, 0, 1, &output(4096, &[9]), 2)
        .into_boxed_slice()
        .into_vec();
    let raw = ts5250_hostserver::program::wire::decode_call(
        SecretBytes::new(raw),
        2,
        plan.program_reply_plan(),
        &mut b,
    )
    .unwrap();
    if typed_only {
        let mut typed = budget();
        let result = plan.decode(raw, &mut typed);
        assert!(result.value_result().unwrap().is_some());
        typed.used(Resource::TotalBytes)
    } else {
        let result = plan.decode(raw, &mut b);
        assert!(result.value_result().unwrap().is_some());
        b.used(Resource::TotalBytes)
    }
}
#[tokio::test]
async fn request_raw_and_typed_work_share_one_budget_and_typed_limit_keeps_the_socket_ready() {
    let g = graph("<data type='byte' length='4096' usage='output'/>");
    let total = standalone_cost(&g, false);
    let typed = standalone_cost(&g, true);
    let limit = total - 1;
    assert!(limit >= typed);
    let limits = ProgramLimits::default()
        .with_limit(Resource::TotalBytes, limit)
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
        peer.write_all(&terminal(0x8003, 0, 1, &output(4096, &[9]), 2))
            .await
            .unwrap();
        request(&mut peer, 0x1002, 3).await;
        peer.write_all(&terminal(0x8002, 0, 0, &[], 3))
            .await
            .unwrap();
        peer
    });
    let reply = client
        .execute_pcml(g.programs().next().unwrap(), empty(&g), MessageOption::All)
        .await
        .unwrap();
    assert_eq!(reply.reply().value_result().unwrap_err().kind(), P::Limit);
    assert_eq!(reply.disposition(), ReplyDisposition::Ready);
    assert_eq!(reply.delivery(), Delivery::ReplyReceived);
    assert!(!client.is_closed());
    assert_eq!(
        reply.reply().reply().output(0).unwrap().actual_len(),
        Some(4096)
    );
    client
        .run_command("X".into(), MessageOption::All)
        .await
        .unwrap();
    let mut peer = task.await.unwrap();
    drop(client);
    closed(&mut peer).await;
}
