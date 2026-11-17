use super::*;
use ts5250_hostserver::program::{
    limits::Budget,
    pcml::{CompiledSchema, InputValues, PcmlSchema},
    xml::Document,
};

/// Synthetic declarations exercise the public consumer without source XML or live identifiers.
fn schema(service: bool) -> CompiledSchema {
    let text = if service {
        "<pcml version='4.0'><program name='P' path='/QSYS.LIB/P.SRVPGM' entrypoint='proc' returnvalue='integer'><data name='O' type='byte' length='2' usage='output'/></program></pcml>"
    } else {
        "<pcml version='4.0'><program name='P'><data name='O' type='byte' length='2' usage='output'/></program></pcml>"
    };
    let mut budget = Budget::new(ProgramLimits::default());
    let doc = Document::parse(SecretBytes::new(text.as_bytes().to_vec()), &mut budget).unwrap();
    CompiledSchema::compile(PcmlSchema::parse(doc, &mut budget).unwrap(), &mut budget).unwrap()
}
/// A separate constructor budget cannot stand in for the operation's admission policy.
fn inputs(schema: &CompiledSchema) -> InputValues<'_> {
    InputValues::new(
        schema.programs().next().unwrap(),
        vec![],
        &mut Budget::new(ProgramLimits::default()),
    )
    .unwrap()
}

#[tokio::test]
async fn split_terminal_typed_failure_and_host_refusal_preserve_raw_and_monotonic_reuse() {
    let g = schema(false);
    let (mut client, mut peer) =
        opened(11, 37, 0, WireLimits::default(), CommandOptions::default()).await;
    let task = tokio::spawn(async move {
        for corr in 2..=4 {
            request(&mut peer, 0x1003, corr).await;
            let reply = match corr {
                2 => terminal(0x8003, 0, 1, &output(2, &[7, 8]), corr),
                3 => terminal(0x8003, 0, 1, &output(1, &[7]), corr),
                _ => terminal(0x9003, 1024, 0, &[], corr),
            };
            for chunk in reply.chunks(3) {
                peer.write_all(chunk).await.unwrap();
                tokio::task::yield_now().await;
            }
        }
        peer
    });
    for index in 0..3 {
        let reply = client
            .execute_pcml(g.programs().next().unwrap(), inputs(&g), MessageOption::All)
            .await
            .unwrap();
        assert_eq!(reply.disposition(), ReplyDisposition::Ready);
        assert_eq!(reply.delivery(), Delivery::ReplyReceived);
        assert!(!reply.reply().reply().expose_raw().is_empty());
        match index {
            0 => assert_eq!(
                reply
                    .reply()
                    .value_result()
                    .unwrap()
                    .unwrap()
                    .roots()
                    .count(),
                1
            ),
            // A wire-valid short scalar is a typed failure, not a transport failure.
            1 => assert!(reply.reply().value_result().is_err()),
            _ => assert!(reply.reply().value_result().unwrap().is_none()),
        }
        assert_eq!(format!("{reply:?}"), "PcmlOperationReply { redacted }");
    }
    let mut peer = task.await.unwrap();
    drop(client);
    closed(&mut peer).await;
}

#[tokio::test]
async fn fatal_and_unknown_terminal_keep_raw_but_close_without_retry() {
    let g = schema(false);
    for rc in [257, 0x1234] {
        let (mut client, mut peer) =
            opened(11, 37, 0, WireLimits::default(), CommandOptions::default()).await;
        let task = tokio::spawn(async move {
            request(&mut peer, 0x1003, 2).await;
            peer.write_all(&terminal(0x9003, rc, 0, &[], 2))
                .await
                .unwrap();
            closed(&mut peer).await;
        });
        let result = client
            .execute_pcml(g.programs().next().unwrap(), inputs(&g), MessageOption::All)
            .await
            .unwrap();
        assert_eq!(result.reply().reply().return_code(), rc);
        assert_eq!(result.disposition(), ReplyDisposition::Closed);
        assert_eq!(result.delivery(), Delivery::ReplyReceived);
        assert!(client.is_closed());
        task.await.unwrap();
    }
}

#[tokio::test]
async fn truncated_body_and_stale_correlation_are_conversation_failures_not_completed_pcml() {
    let g = schema(false);
    for stale in [false, true] {
        let (mut client, mut peer) =
            opened(11, 37, 0, WireLimits::default(), CommandOptions::default()).await;
        let task = tokio::spawn(async move {
            request(&mut peer, 0x1003, 2).await;
            let bytes = terminal(0x8003, 0, 1, &output(2, &[1, 2]), if stale { 1 } else { 2 });
            if stale {
                peer.write_all(&bytes).await.unwrap();
                closed(&mut peer).await;
            } else {
                peer.write_all(&bytes[..25]).await.unwrap();
                peer.shutdown().await.unwrap();
                closed(&mut peer).await;
            }
        });
        let e = client
            .execute_pcml(g.programs().next().unwrap(), inputs(&g), MessageOption::All)
            .await
            .unwrap_err();
        assert!(
            matches!(e, OperationError::Conversation(e) if e.phase()==Phase::Pcml && e.delivery()==Delivery::PossiblySent)
        );
        assert!(client.is_closed());
        task.await.unwrap();
    }
}

#[tokio::test]
async fn service_prefix_api_refusal_and_return_metadata_use_the_same_authenticated_socket() {
    let g = schema(true);
    let (mut client, mut peer) =
        opened(11, 37, 0, WireLimits::default(), CommandOptions::default()).await;
    let task = tokio::spawn(async move {
        for corr in 2..=3 {
            let req = request(&mut peer, 0x1003, corr).await;
            assert_eq!(u16::from_be_bytes(req[41..43].try_into().unwrap()), 8);
            let mut records = output(
                8,
                if corr == 2 {
                    &[0, 0, 0, 0, 0, 0, 0, 24]
                } else {
                    &[0; 8]
                },
            );
            records.extend_from_slice(&output(8, &[0, 0, 0, 3, 0, 0, 0, 9]));
            records.extend_from_slice(&output(2, &[4, 5]));
            peer.write_all(&terminal(0x8003, 0, 3, &records, corr))
                .await
                .unwrap();
        }
        peer
    });
    for corr in 2..=3 {
        let result = client
            .execute_pcml(g.programs().next().unwrap(), inputs(&g), MessageOption::All)
            .await
            .unwrap();
        assert!(result.reply().service_reply().is_some());
        assert_eq!(result.disposition(), ReplyDisposition::Ready);
        assert_eq!(result.reply().value_result().unwrap().is_none(), corr == 2);
    }
    let mut peer = task.await.unwrap();
    drop(client);
    closed(&mut peer).await;
}

#[tokio::test]
async fn own_deadline_and_outer_service_cancellation_close_partial_reply_without_retry() {
    for cancel in [false, true] {
        let g = schema(cancel);
        let options = CommandOptions::default()
            .with_timeout(Duration::from_millis(150))
            .unwrap();
        let (mut client, mut peer) = opened(11, 37, 0, WireLimits::default(), options).await;
        let (sent, arrived) = tokio::sync::oneshot::channel();
        let task = tokio::spawn(async move {
            request(&mut peer, 0x1003, 2).await;
            let reply = terminal(0x8003, 0, 0, &[], 2);
            peer.write_all(&reply[..12]).await.unwrap();
            sent.send(()).unwrap();
            // Any automatic retry or cleanup write would be visible instead of EOF.
            closed(&mut peer).await;
        });
        let mut pending = Box::pin(client.execute_pcml(
            g.programs().next().unwrap(),
            inputs(&g),
            MessageOption::All,
        ));
        if cancel {
            tokio::select! {
                signal=arrived => signal.unwrap(),
                _=&mut pending => panic!("operation completed before cancellation boundary"),
            }
            drop(pending);
        } else {
            let error = pending.await.unwrap_err();
            assert!(
                matches!(error,OperationError::Conversation(e)if e.kind()==K::Timeout&&e.phase()==Phase::Pcml&&e.delivery()==Delivery::PossiblySent)
            );
        }
        assert!(client.is_closed());
        task.await.unwrap();
    }
}

#[tokio::test]
async fn partial_reply_local_deadline_and_outer_cancellation_close_without_second_request() {
    let g = schema(false);
    for cancel in [false, true] {
        let options = CommandOptions::default()
            .with_timeout(Duration::from_millis(70))
            .unwrap();
        let (mut client, mut peer) = opened(11, 37, 0, WireLimits::default(), options).await;
        let (sent, seen) = tokio::sync::oneshot::channel();
        let task = tokio::spawn(async move {
            request(&mut peer, 0x1003, 2).await;
            let reply = terminal(0x8003, 0, 1, &output(2, &[1, 2]), 2);
            peer.write_all(&reply[..9]).await.unwrap();
            sent.send(()).unwrap();
            closed(&mut peer).await;
        });
        let mut future = Box::pin(client.execute_pcml(
            g.programs().next().unwrap(),
            inputs(&g),
            MessageOption::All,
        ));
        if cancel {
            tokio::select! { _=seen=>{}, result=&mut future=>panic!("unexpected completion: {}",result.is_ok()) }
            drop(future);
        } else {
            let e = future.await.unwrap_err();
            assert!(
                matches!(e,OperationError::Conversation(e)if e.kind()==K::Timeout&&e.phase()==Phase::Pcml&&e.delivery()==Delivery::PossiblySent)
            );
        }
        // The pinned owner leaves scope before observing the peer; no background cleanup/retry is spawned.
        task.await.unwrap();
    }
}
