//! IBM 3270 display records. Host mutations and pending effects share one
//! commit boundary so a truncated record cannot publish an earlier write.

mod inbound;
mod outbound;
mod query;
mod structured;

pub use inbound::{Applied, Effect, ReadKind, RecordError, RecordErrorKind, Request, apply_record};
pub use outbound::{Aid, FunctionKey, HostEvent, apply_host_record, submit_aid};
pub use structured::{QueryRequest, QuerySelection};

const MAX_RECORD_BYTES: usize = 64 * 1024;
const MAX_STRUCTURED_FIELDS: usize = 256;
const MAX_WORK_CELLS: usize = 1024 * 1024;

// Match the operand syntax to the DBCS repertoire reported by Query (F4, F6).
const fn dbcs_lead_max(ccsid: u32) -> u8 {
    if ccsid == 1399 { 0xfe } else { 0x7f }
}

#[cfg(test)]
mod reply_tests;
#[cfg(test)]
mod tests;
