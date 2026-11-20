//! Confirm only complete S38IOFB terminal replies; report an ambiguous batch as a whole (DDM D5).
use super::member::single_object;
use super::*;
use crate::ddm::{
    DdmRecord,
    wire::{member as member_packets, write as packets},
};
use std::ops::Range;
use ts5250_ebcdic::strict::StrictCodec;

/// Confirmed, uncertain and unsent row ranges are zero-based half-open intervals.
///
/// The confirmed prefix may be followed by one uncertain batch and an unsent suffix.
/// An uncertain batch may have been applied in whole or in part.
#[must_use]
#[derive(Debug)]
pub struct DdmWriteReport {
    confirmed_rows: usize,
    total_rows: usize,
    uncertain: Option<Range<usize>>,
    failure: Option<DdmMemberFailure>,
}

impl DdmWriteReport {
    pub const fn confirmed_rows(&self) -> usize {
        self.confirmed_rows
    }

    pub fn uncertain_range(&self) -> Option<Range<usize>> {
        self.uncertain.clone()
    }

    pub fn unsent_range(&self) -> Range<usize> {
        self.uncertain
            .as_ref()
            .map_or(self.confirmed_rows, |range| range.end)..self.total_rows
    }

    pub const fn failure(&self) -> Option<DdmMemberFailure> {
        self.failure
    }

    fn failed(mut self, error: DdmMemberFailure, stop: usize) -> Self {
        if error.delivery() != Delivery::NotSent {
            self.uncertain = Some(self.confirmed_rows..stop);
        }
        self.failure = Some(error);
        self
    }
}

impl DdmMember<'_> {
    /// Append one prepared row through the same path as a batch.
    pub async fn write_one(&mut self, row: &DdmRecord<'_>) -> DdmWriteReport {
        self.write_many(std::slice::from_ref(row)).await
    }

    /// Append validated rows, stopping after the first failed confirmation or exhausted limit.
    ///
    /// All batches share one deadline and the operation's receive allowance, so a later batch
    /// can remain unsent even if every previously sent batch succeeded.
    pub async fn write_many(&mut self, rows: &[DdmRecord<'_>]) -> DdmWriteReport {
        let operation = DdmMemberOperation::Write;
        let deadline = Deadline::after(self.client.metadata.timeout);
        let mut report = DdmWriteReport {
            confirmed_rows: 0,
            total_rows: rows.len(),
            uncertain: None,
            failure: None,
        };
        if let Err(error) = self.client.correlation(operation) {
            return report.failed(error, 0);
        }
        if let Err(error) = self.check_rows(rows) {
            return report.failed(DdmMemberFailure::input(operation, error), 0);
        }

        let metadata = self.metadata();
        let block = usize::from(metadata.block_count());
        let limits = self.client.limits;
        let codec = self.client.name_codec();
        let mut receive_remaining = DssReplyAllowance::default();
        for group in rows.chunks(block) {
            let stop = report.confirmed_rows + group.len();
            let correlation = match self.client.correlation(operation) {
                Ok(value) => value,
                Err(error) => return report.failed(error, stop),
            };
            let requests =
                match packets::batch(correlation, &self.declaration, metadata, group, limits) {
                    Ok(value) => value,
                    Err(error) => {
                        return report.failed(DdmMemberFailure::input(operation, error), stop);
                    }
                };
            let result = self
                .client
                .exchange(
                    operation,
                    deadline,
                    &requests,
                    &mut receive_remaining,
                    |frames| write_reply(frames, codec, limits),
                )
                .await;
            if let Err(error) = result {
                return report.failed(error, stop);
            }
            report.confirmed_rows = stop;
        }
        report
    }

    fn check_rows(&self, rows: &[DdmRecord<'_>]) -> Result<(), Error> {
        let metadata = self.metadata();
        let blocks = rows.len().div_ceil(usize::from(metadata.block_count()));
        let bytes = rows
            .len()
            .checked_mul(usize::from(metadata.stride_bytes()))
            .and_then(|body| {
                blocks
                    .checked_mul(packets::BATCH_OVERHEAD)
                    .and_then(|overhead| body.checked_add(overhead))
            });
        if bytes.is_none_or(|bytes| bytes > packets::WRITE_WIRE_LIMIT) {
            return Err(Error::new(E::FrameLimit));
        }
        if rows
            .iter()
            .any(|row| !std::ptr::eq(row.layout(), self.layout()))
        {
            return Err(Error::new(E::InvalidField));
        }
        Ok(())
    }
}

fn write_reply(
    frames: &[io::ReplyFrame],
    codec: StrictCodec,
    limits: WireLimits,
) -> Result<(), DdmMemberFailure> {
    let operation = DdmMemberOperation::Write;
    let invalid = |error| DdmMemberFailure::invalid(operation, error);
    let mut refusal = None;
    for frame in frames {
        let object = single_object(frame, limits).map_err(invalid)?;
        match (frame.kind, object.code_point()) {
            (DssKind::Reply | DssKind::Object, packets::WRITE_FEEDBACK) if frames.len() == 1 => {
                return Ok(());
            }
            (DssKind::Reply | DssKind::Object, packets::WRITE_FEEDBACK) => {}
            (DssKind::Reply, member_packets::MESSAGE) => {
                let message = member_packets::message(object.expose_data(), codec, limits)
                    .map_err(invalid)?;
                if message.severity >= 8 && refusal.replace(message).is_some() {
                    return Err(invalid(Error::new(E::UnexpectedReply)));
                }
            }
            _ => return Err(invalid(Error::new(E::UnexpectedReply))),
        }
    }
    if let Some(message) = refusal {
        Err(DdmMemberFailure::refused(operation, message))
    } else {
        Err(invalid(Error::new(E::UnexpectedReply)))
    }
}
