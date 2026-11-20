//! The dedicated socket admits each DSS prefix before allocating its body (DDM D2).
use crate::{
    client::{
        ClientError, ClientErrorKind as K, Delivery, Phase,
        config::Deadline,
        error::codec,
        transport::{Stream, io_error},
    },
    ddm::wire::{
        DSS_HEADER_BYTES, DssBoundary, DssHeader, DssKind, DssReplyAllowance, DssReplyBudget,
    },
    secret::{SecretBytes, extend_zeroizing},
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use zeroize::Zeroizing;

pub(super) struct ReplyFrame {
    pub(super) kind: DssKind,
    pub(super) body: SecretBytes,
}

pub(super) async fn send(
    stream: &mut Stream,
    packet: &SecretBytes,
    deadline: Deadline,
    phase: Phase,
) -> Result<(), ClientError> {
    let mut attempted = false;
    let result = deadline
        .run(phase, Delivery::NotSent, async {
            attempted = true;
            stream
                .write_all(packet.expose())
                .await
                .map_err(|error| io_error(error, phase, Delivery::PossiblySent))?;
            stream
                .flush()
                .await
                .map_err(|error| io_error(error, phase, Delivery::PossiblySent))
        })
        .await;
    result.map_err(|error| {
        if attempted {
            error.at_least(Delivery::PossiblySent)
        } else {
            error
        }
    })
}

pub(super) async fn reply_chain(
    stream: &mut Stream,
    correlation: u16,
    logical_limit: usize,
    receive_remaining: &mut DssReplyAllowance,
    deadline: Deadline,
    phase: Phase,
) -> Result<Vec<ReplyFrame>, ClientError> {
    let wire_error = |error| codec(error, phase, Delivery::PossiblySent);
    let mut budget = DssReplyBudget::new(correlation, logical_limit)
        .map_err(wire_error)?
        .with_allowance(*receive_remaining);
    let mut replies = Vec::new();
    while budget.next() != DssBoundary::Complete {
        budget.admit_prefix(DSS_HEADER_BYTES).map_err(wire_error)?;
        let mut raw = [0; DSS_HEADER_BYTES];
        read(stream, &mut raw, deadline, phase).await?;
        let header = DssHeader::parse(raw).map_err(wire_error)?;
        if header.correlation() != correlation {
            return Err(ClientError::new(
                K::CorrelationMismatch,
                phase,
                Delivery::PossiblySent,
            ));
        }
        let first = budget.admit_header(header).map_err(wire_error)?;
        let mut body = Zeroizing::new(Vec::new());
        append(
            stream,
            &mut body,
            first.body_bytes(),
            logical_limit,
            deadline,
            phase,
        )
        .await?;
        while budget.next() == DssBoundary::Continuation {
            budget.admit_prefix(2).map_err(wire_error)?;
            let mut length = [0; 2];
            read(stream, &mut length, deadline, phase).await?;
            let continuation = budget.admit_continuation(length).map_err(wire_error)?;
            append(
                stream,
                &mut body,
                continuation.body_bytes(),
                logical_limit,
                deadline,
                phase,
            )
            .await?;
        }
        replies
            .try_reserve(1)
            .map_err(|_| ClientError::new(K::Allocation, phase, Delivery::PossiblySent))?;
        replies.push(ReplyFrame {
            kind: header.kind(),
            body: SecretBytes::new(std::mem::take(&mut *body)),
        });
    }
    *receive_remaining = budget.remaining();
    Ok(replies)
}

async fn append(
    stream: &mut Stream,
    body: &mut Zeroizing<Vec<u8>>,
    count: usize,
    limit: usize,
    deadline: Deadline,
    phase: Phase,
) -> Result<(), ClientError> {
    deadline.check(phase, Delivery::PossiblySent)?;
    let mut segment = Zeroizing::new(Vec::new());
    segment
        .try_reserve_exact(count)
        .map_err(|_| ClientError::new(K::Allocation, phase, Delivery::PossiblySent))?;
    segment.resize(count, 0);
    read(stream, &mut segment, deadline, phase).await?;
    extend_zeroizing(body, &segment, limit)
        .map_err(|error| codec(error, phase, Delivery::PossiblySent))?;
    deadline.check(phase, Delivery::PossiblySent)
}

async fn read(
    stream: &mut Stream,
    output: &mut [u8],
    deadline: Deadline,
    phase: Phase,
) -> Result<(), ClientError> {
    deadline
        .run(phase, Delivery::PossiblySent, async {
            stream
                .read_exact(output)
                .await
                .map(|_| ())
                .map_err(|error| io_error(error, phase, Delivery::PossiblySent))
        })
        .await
}
