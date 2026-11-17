//! PCML consumes the same one-exchange lease as other Command operations.
//! 20261116-native-hostserver-program child04 T6: schema is borrowed, original input owners die in pure preparation.
use super::*;
use crate::program::pcml::{self, CompiledProgram, InputValues, PcmlReply};

/// Raw terminal and atomic typed values remain separate from conversation reuse and business success.
pub struct PcmlOperationReply<'s> {
    reply: PcmlReply<'s>,
    disposition: ReplyDisposition,
}
impl<'s> PcmlOperationReply<'s> {
    /// Borrow the one raw/typed owner explicitly, including local interpretation failure.
    pub fn reply(&self) -> &PcmlReply<'s> {
        &self.reply
    }
    /// Inspect whether the existing authenticated conversation can be reused.
    pub const fn disposition(&self) -> ReplyDisposition {
        self.disposition
    }
    /// A typed refusal does not undo receipt of a valid terminal envelope.
    pub const fn delivery(&self) -> Delivery {
        Delivery::ReplyReceived
    }
    /// Transfer ownership without copying values, schema or frame content.
    pub fn into_parts(self) -> (PcmlReply<'s>, ReplyDisposition) {
        (self.reply, self.disposition)
    }
}
impl fmt::Debug for PcmlOperationReply<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PcmlOperationReply { redacted }")
    }
}
impl fmt::Display for PcmlOperationReply<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PcmlOperationReply { redacted }")
    }
}
impl CommandClient {
    /// Prepare and execute one native PCML program on this socket, without retry or retained original input values.
    pub async fn execute_pcml<'s>(
        &mut self,
        program: CompiledProgram<'s>,
        inputs: InputValues<'s>,
        messages: MessageOption,
    ) -> Result<PcmlOperationReply<'s>, OperationError> {
        let phase = Phase::Pcml;
        let (deadline, options, capabilities) = self.start(phase)?;
        let mut budget = Budget::new(options.limits);
        let prepared = capabilities
            .ok_or_else(|| ProgramError::new(P::UnsupportedCcsid))
            .and_then(|caps| pcml::prepare(program, inputs, caps, messages, &mut budget));
        self.after_preflight(deadline, phase)?;
        let (plan, frame) = prepared.map_err(OperationError::Input)?.into_parts();
        let mut guard = OperationGuard::take(&mut self.ready, phase)?;
        let operation = guard
            .execute(
                frame,
                plan.program_reply_plan(),
                deadline,
                phase,
                &mut budget,
            )
            .await?;
        finish_pcml(
            guard,
            operation,
            deadline,
            &mut budget,
            move |raw, budget| plan.decode(raw, budget),
        )
    }
}
/// The common finalizer keeps the socket until real typed decoding and its final CPU deadline check finish.
fn finish_pcml<'s>(
    guard: OperationGuard<'_>,
    operation: OperationReply,
    deadline: Deadline,
    budget: &mut Budget,
    interpret: impl FnOnce(CallReply, &mut Budget) -> PcmlReply<'s>,
) -> Result<PcmlOperationReply<'s>, OperationError> {
    let (reply, disposition) = finish_typed(guard, operation, deadline, Phase::Pcml, move |raw| {
        interpret(raw, budget)
    })?;
    Ok(PcmlOperationReply { reply, disposition })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        limits::WireLimits,
        program::{
            pcml::{CompiledSchema, PcmlSchema},
            xml::Document,
        },
        secret::SecretBytes,
        wire::{HeaderFields, encode_frame},
    };
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// Compile an independent bounded synthetic output, without a public transport escape hatch.
    fn graph() -> CompiledSchema {
        let mut b = Budget::new(ProgramLimits::default());
        let xml=b"<pcml version='4.0'><program name='P'><data name='O' type='byte' length='1' usage='output'/></program></pcml>";
        let doc = Document::parse(SecretBytes::new(xml.to_vec()), &mut b).unwrap();
        CompiledSchema::compile(PcmlSchema::parse(doc, &mut b).unwrap(), &mut b).unwrap()
    }
    /// A fixed numeric one-byte terminal is unrelated to the request emitter's schema/layout algorithm.
    fn terminal() -> SecretBytes {
        encode_frame(
            HeaderFields {
                attributes: 0,
                server_id: 0xe008,
                instance: 0,
                correlation: 1,
                request_id: 0x8003,
            },
            &[0, 0, 0, 1],
            &[(0x1103, &[0, 0, 0, 1, 0, 12, 7])],
            WireLimits::default(),
        )
        .unwrap()
    }
    #[tokio::test]
    async fn real_pcml_decoder_stays_inside_guard_through_post_cpu_deadline() {
        let g = graph();
        let (mut client, mut peer) = super::super::tests::ready_fixture().await;
        let mut budget = Budget::new(ProgramLimits::default());
        let inputs = InputValues::new(g.programs().next().unwrap(), vec![], &mut budget).unwrap();
        let (plan, _) = pcml::prepare(
            g.programs().next().unwrap(),
            inputs,
            client.ready.as_ref().unwrap().capabilities.unwrap(),
            MessageOption::All,
            &mut budget,
        )
        .unwrap()
        .into_parts();
        let call =
            wire::decode_call(terminal(), 1, plan.program_reply_plan(), &mut budget).unwrap();
        let operation = OperationReply {
            reply: call,
            disposition: ReplyDisposition::Ready,
        };
        let guard = OperationGuard::take(&mut client.ready, Phase::Pcml).unwrap();
        let interpreted = std::cell::Cell::new(false);
        let result = finish_pcml(
            guard,
            operation,
            Deadline::after(Duration::from_millis(100)),
            &mut budget,
            |raw, budget| {
                let result = plan.decode(raw, budget);
                let tree = result.value_result().unwrap().unwrap();
                assert_eq!(tree.roots().count(), 1);
                let node = g
                    .programs()
                    .next()
                    .unwrap()
                    .node()
                    .children()
                    .next()
                    .unwrap();
                assert!(
                    matches!(tree.get(&node,&[]).unwrap().unwrap().value(),Some(crate::program::values::Value::Raw(value)) if value.expose()==[7])
                );
                interpreted.set(true);
                std::thread::sleep(Duration::from_millis(130));
                result
            },
        );
        assert!(interpreted.get());
        assert!(
            matches!(result.unwrap_err(),OperationError::Conversation(e)if e.kind()==K::Timeout&&e.phase()==Phase::Pcml&&e.delivery()==Delivery::ReplyReceived)
        );
        assert!(client.is_closed());
        super::super::tests::peer_closed(&mut peer).await;
    }
    #[tokio::test]
    async fn unknown_capabilities_leave_pcml_unsent_and_normal_counter_available() {
        let g = graph();
        let (mut client, mut peer) = super::super::tests::ready_fixture().await;
        let caps = client.ready.as_ref().unwrap().capabilities;
        client.ready.as_mut().unwrap().capabilities = None;
        let values = || {
            InputValues::new(
                g.programs().next().unwrap(),
                vec![],
                &mut Budget::new(ProgramLimits::default()),
            )
            .unwrap()
        };
        let e = client
            .execute_pcml(g.programs().next().unwrap(), values(), MessageOption::All)
            .await
            .unwrap_err();
        assert!(matches!(e,OperationError::Input(e)if e.kind()==P::UnsupportedCcsid));
        assert!(!client.is_closed());
        client.ready.as_mut().unwrap().capabilities = caps;
        let task = tokio::spawn(async move {
            let mut header = [0; 20];
            tokio::time::timeout(Duration::from_secs(2), peer.read_exact(&mut header))
                .await
                .unwrap()
                .unwrap();
            assert_eq!(u32::from_be_bytes(header[12..16].try_into().unwrap()), 1);
            assert_eq!(
                u16::from_be_bytes(header[18..20].try_into().unwrap()),
                0x1003
            );
            let mut body =
                vec![0; u32::from_be_bytes(header[..4].try_into().unwrap()) as usize - 20];
            peer.read_exact(&mut body).await.unwrap();
            peer.write_all(terminal().expose()).await.unwrap();
            peer
        });
        let reply = client
            .execute_pcml(g.programs().next().unwrap(), values(), MessageOption::All)
            .await
            .unwrap();
        assert!(reply.reply().value_result().unwrap().is_some());
        let mut peer = task.await.unwrap();
        drop(client);
        super::super::tests::peer_closed(&mut peer).await;
    }
}
