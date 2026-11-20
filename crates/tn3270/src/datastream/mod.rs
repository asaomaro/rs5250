//! IBM 3270 display records. Host mutations and pending effects share one
//! commit boundary so a truncated record cannot publish an earlier write.

mod inbound;
mod structured;

pub use inbound::{Applied, Effect, ReadKind, RecordError, RecordErrorKind, Request, apply_record};
pub use structured::{QueryRequest, QuerySelection};

const MAX_RECORD_BYTES: usize = 64 * 1024;
const MAX_STRUCTURED_FIELDS: usize = 256;
const MAX_WORK_CELLS: usize = 1024 * 1024;

#[cfg(test)]
mod tests;
