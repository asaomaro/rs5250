//! Queue receive is one normal program exchange under the existing operation guard.
//! 20261116-native-hostserver-program architecture C7/C9, child03 T6/T7: host wait never replaces the local deadline.
use super::*;
use crate::program::{
    message_queue::{self, QueueReply, ReceiveOptions},
    names::QueueName,
};

/// A decoded queue terminal keeps raw/typed interpretation independent from connection reuse and business content.
pub struct QueueOperationReply {
    reply: QueueReply,
    disposition: ReplyDisposition,
}
impl QueueOperationReply {
    /// Borrow raw outputs, typed message/API result and diagnostics explicitly.
    pub fn reply(&self) -> &QueueReply {
        &self.reply
    }
    /// Inspect whether this exact authenticated conversation may be used again.
    pub const fn disposition(&self) -> ReplyDisposition {
        self.disposition
    }
    /// Typed refusal cannot erase the fact that a full terminal was received and decoded.
    pub const fn delivery(&self) -> Delivery {
        Delivery::ReplyReceived
    }
    /// Transfer the one raw/typed owner and disposition without allocating or copying content.
    pub fn into_parts(self) -> (QueueReply, ReplyDisposition) {
        (self.reply, self.disposition)
    }
}
impl fmt::Debug for QueueOperationReply {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("QueueOperationReply { redacted }")
    }
}
impl fmt::Display for QueueOperationReply {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("QueueOperationReply { redacted }")
    }
}
impl CommandClient {
    /// Send one explicit queue receive; cancellation or timeout never retries a Same/Old/Remove request.
    pub async fn receive_message(
        &mut self,
        name: QueueName,
        receive: ReceiveOptions,
    ) -> Result<QueueOperationReply, OperationError> {
        let phase = Phase::Queue;
        let (deadline, options, capabilities) = self.start(phase)?;
        let mut budget = Budget::new(options.limits);
        let prepared = capabilities
            .ok_or_else(|| ProgramError::new(P::UnsupportedCcsid))
            .and_then(|caps| message_queue::prepare_receive(name, receive, caps, &mut budget));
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
        finish_queue(
            guard,
            operation,
            deadline,
            phase,
            &mut budget,
            move |raw, budget| plan.decode(raw, budget),
        )
    }
}
/// Keep the real decoder and optional returned image allocation inside the socket owner until the final CPU check.
fn finish_queue(
    guard: OperationGuard<'_>,
    operation: OperationReply,
    deadline: Deadline,
    phase: Phase,
    budget: &mut Budget,
    interpret: impl FnOnce(CallReply, &mut Budget) -> QueueReply,
) -> Result<QueueOperationReply, OperationError> {
    let (reply, disposition) = finish_typed(guard, operation, deadline, phase, move |raw| {
        interpret(raw, budget)
    })?;
    Ok(QueueOperationReply { reply, disposition })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        limits::WireLimits,
        program::{
            message_queue::{Action, KeySelection, Part, Selector, Wait},
            names::{Library, ObjectName, QualifiedObject},
        },
        wire::{HeaderFields, encode_frame},
    };
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    /// Fixed validated synthetic owners require no public stream/counter construction API.
    fn name() -> QueueName {
        QueueName::new(QualifiedObject::new(
            Library::Current,
            ObjectName::new("QUEUE").unwrap(),
        ))
    }
    fn options() -> ReceiveOptions {
        ReceiveOptions::new(
            256,
            Selector::Any,
            KeySelection::Absent,
            Wait::NoWait,
            Action::Same,
        )
        .unwrap()
    }
    #[tokio::test]
    async fn queue_typed_image_decode_cannot_finish_a_ready_socket_after_its_cpu_deadline() {
        let (mut client, mut peer) = super::super::tests::ready_fixture().await;
        let mut budget = Budget::new(ProgramLimits::default());
        let caps = client.ready.as_ref().unwrap().capabilities.unwrap();
        let (plan, _) = message_queue::prepare_receive(name(), options(), caps, &mut budget)
            .unwrap()
            .into_parts();
        let mut receiver = vec![0; 177];
        receiver[..4].copy_from_slice(&179u32.to_be_bytes());
        receiver[4..8].copy_from_slice(&179u32.to_be_bytes());
        receiver[152..156].copy_from_slice(&3u32.to_be_bytes());
        receiver[156..160].copy_from_slice(&3u32.to_be_bytes());
        receiver[176] = b'a';
        let mut output = 256u32.to_be_bytes().to_vec();
        output.extend_from_slice(&12u16.to_be_bytes());
        output.extend_from_slice(&receiver);
        let mut error = 8u32.to_be_bytes().to_vec();
        error.extend_from_slice(&12u16.to_be_bytes());
        let raw = encode_frame(
            HeaderFields {
                attributes: 0,
                server_id: 0xE008,
                instance: 0,
                correlation: 1,
                request_id: 0x8003,
            },
            &[0, 0, 0, 2],
            &[(0x1103, output.as_slice()), (0x1103, error.as_slice())],
            WireLimits::default(),
        )
        .unwrap();
        let call = wire::decode_call(raw, 1, plan.program_reply_plan(), &mut budget).unwrap();
        let operation = OperationReply {
            reply: call,
            disposition: ReplyDisposition::Ready,
        };
        let guard = OperationGuard::take(&mut client.ready, Phase::Queue).unwrap();
        let interpreted = std::cell::Cell::new(false);
        let before = budget.used(Resource::TotalBytes);
        let result = finish_queue(
            guard,
            operation,
            Deadline::after(Duration::from_millis(100)),
            Phase::Queue,
            &mut budget,
            |raw, budget| {
                let typed = plan.decode(raw, budget);
                assert!(
                    typed
                        .value_result()
                        .unwrap()
                        .unwrap()
                        .message()
                        .unwrap()
                        .expose_part(Part::Data)
                        == [b'a', 0, 0]
                );
                assert_eq!(budget.used(Resource::TotalBytes) - before, 179);
                interpreted.set(true);
                std::thread::sleep(Duration::from_millis(130));
                typed
            },
        );
        assert!(interpreted.get());
        assert!(
            matches!(result.unwrap_err(),OperationError::Conversation(e)if e.kind()==K::Timeout&&e.phase()==Phase::Queue&&e.delivery()==Delivery::ReplyReceived)
        );
        assert!(client.is_closed());
        super::super::tests::peer_closed(&mut peer).await;
    }
    #[tokio::test]
    async fn unknown_capability_rejection_leaves_the_counter_and_socket_untouched() {
        let (mut client, mut peer) = super::super::tests::ready_fixture().await;
        let capabilities = client.ready.as_ref().unwrap().capabilities;
        client.ready.as_mut().unwrap().capabilities = None;
        let error = client.receive_message(name(), options()).await.unwrap_err();
        assert!(matches!(error,OperationError::Input(e)if e.kind()==P::UnsupportedCcsid));
        assert!(!client.is_closed());
        client.ready.as_mut().unwrap().capabilities = capabilities;
        let task = tokio::spawn(async move {
            let mut header = [0; 20];
            tokio::time::timeout(Duration::from_secs(2), peer.read_exact(&mut header))
                .await
                .unwrap()
                .unwrap();
            assert_eq!(u32::from_be_bytes(header[12..16].try_into().unwrap()), 1);
            assert_eq!(
                u16::from_be_bytes(header[18..20].try_into().unwrap()),
                0x1002
            );
            let n = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
            assert!(n <= 1024);
            let mut rest = vec![0; n - 20];
            peer.read_exact(&mut rest).await.unwrap();
            let raw = encode_frame(
                HeaderFields {
                    attributes: 0,
                    server_id: 0xE008,
                    instance: 0,
                    correlation: 1,
                    request_id: 0x8002,
                },
                &[0; 4],
                &[],
                WireLimits::default(),
            )
            .unwrap();
            peer.write_all(raw.expose()).await.unwrap();
            peer
        });
        client
            .run_command("X".into(), MessageOption::All)
            .await
            .unwrap();
        let mut peer = task.await.unwrap();
        drop(client);
        super::super::tests::peer_closed(&mut peer).await;
    }
}
