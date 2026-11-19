//! ACS DS5250P supplies record classification and sticky replies (native-tn5250-printer F2–F4/F9).
use crate::{
    Utf16,
    protocol::gds::parse_record_core,
    telnet::startup::{parse_startup_at, startup_names_at},
};
use std::{fmt, num::NonZeroUsize};

const DIAGNOSTIC_OFFSET: usize = 16;
const STARTUP_NAMES_OFFSET: usize = 20;
const STARTUP_NAMES_END: usize = 38;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrinterRecordError {
    Wire,
    StartupShape,
    StartupRequired,
    StartupRejected,
    DeviceInUse,
    UnsupportedParameters,
    JobLimit,
    Allocation,
}
impl fmt::Display for PrinterRecordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TN5250 printer record: {self:?}")
    }
}
impl std::error::Error for PrinterRecordError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrinterReady {
    Undiagnosed,
    Confirmed,
    FewerCapabilities,
}

/// Device information can be consumed explicitly without appearing in automatic diagnostics.
pub enum PrinterStartup {
    Ready { status: PrinterReady, device: Utf16 },
    AwaitingDeviceRequest,
}
impl fmt::Debug for PrinterStartup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ready { status, .. } => f.debug_tuple("Ready").field(status).finish(),
            Self::AwaitingDeviceRequest => f.write_str("AwaitingDeviceRequest"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrinterReply {
    NoError,
    ClearProcessed,
}
impl PrinterReply {
    /// The Telnet owner adds escaping and EOR to this logical record.
    pub const fn record(self) -> &'static [u8; 10] {
        match self {
            Self::NoError => &[0, 10, 0x12, 0xa0, 1, 2, 4, 0, 0, 1],
            Self::ClearProcessed => &[0, 10, 0x12, 0xa0, 1, 2, 4, 0, 0, 2],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrinterJobEnd {
    EndOfJob,
    Cleared,
}

/// A complete GDS boundary transfers ownership of the assembled bytes without copying.
pub struct RawPrinterJob {
    end: PrinterJobEnd,
    bytes: Vec<u8>,
}
impl RawPrinterJob {
    pub const fn end(&self) -> PrinterJobEnd {
        self.end
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}
impl fmt::Debug for RawPrinterJob {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RawPrinterJob")
            .field("end", &self.end)
            .field("bytes", &self.bytes.len())
            .finish()
    }
}

/// A selected reply describes the record only. Its caller owns writing or deferring it.
#[derive(Debug)]
pub struct AppliedPrinterRecord {
    pub startup: Option<PrinterStartup>,
    pub job: Option<RawPrinterJob>,
    pub reply: Option<PrinterReply>,
}

/// Own at most one unfinished job and one reply choice on a single connection.
pub struct PrinterCore {
    ready: bool,
    reply: Option<PrinterReply>,
    bytes: Vec<u8>,
    max_job_bytes: NonZeroUsize,
}
impl PrinterCore {
    pub fn new(max_job_bytes: NonZeroUsize) -> Self {
        Self {
            ready: false,
            reply: None,
            bytes: Vec::new(),
            max_job_bytes,
        }
    }

    /// Validate the whole GDS before touching the job or reporting a reply.
    pub fn apply_record(
        &mut self,
        bytes: &[u8],
        can_retry_device: bool,
    ) -> Result<AppliedPrinterRecord, PrinterRecordError> {
        let gds = parse_record_core(bytes).map_err(|_| PrinterRecordError::Wire)?;
        let mut startup = None;
        let mut job = None;
        match gds.reserved[0] {
            0x40 => {}
            0x80 => {
                let (_, device) = startup_names_at(bytes, STARTUP_NAMES_OFFSET)
                    .ok_or(PrinterRecordError::StartupShape)?;
                startup = Some(PrinterStartup::Ready {
                    status: PrinterReady::Undiagnosed,
                    device,
                });
                self.ready = true;
            }
            0x90 => {
                let decoded = parse_startup_at(bytes, DIAGNOSTIC_OFFSET)
                    .ok_or(PrinterRecordError::StartupShape)?;
                let status = match decoded.code.as_slice() {
                    [73, 57, 48, 50] => PrinterReady::Confirmed,
                    [73, 57, 48, 49] => PrinterReady::FewerCapabilities,
                    [56, 57, 48, 50] if !self.ready && can_retry_device => {
                        return Ok(AppliedPrinterRecord {
                            startup: Some(PrinterStartup::AwaitingDeviceRequest),
                            job: None,
                            reply: self.reply,
                        });
                    }
                    [56, 57, 48, 50] => return Err(PrinterRecordError::DeviceInUse),
                    _ => return Err(PrinterRecordError::StartupRejected),
                };
                if bytes.len() < STARTUP_NAMES_END {
                    return Err(PrinterRecordError::StartupShape);
                }
                startup = Some(PrinterStartup::Ready {
                    status,
                    device: decoded.device,
                });
                self.ready = true;
            }
            _ if !self.ready => return Err(PrinterRecordError::StartupRequired),
            _ => match gds.opcode {
                1 if gds.flag2 & 0x80 != 0 => {
                    return Err(PrinterRecordError::UnsupportedParameters);
                }
                1 if gds.raw_flag1 == 8 && matches!(gds.data, [] | [0]) => {
                    job = self.finish(PrinterJobEnd::EndOfJob);
                }
                1 if !gds.data.is_empty() => {
                    self.append(gds.data)?;
                    self.reply = Some(PrinterReply::NoError);
                }
                2 => {
                    job = self.finish(PrinterJobEnd::Cleared);
                    self.reply = Some(PrinterReply::ClearProcessed);
                }
                _ => {}
            },
        }
        Ok(AppliedPrinterRecord {
            startup,
            job,
            reply: self.reply,
        })
    }

    fn append(&mut self, payload: &[u8]) -> Result<(), PrinterRecordError> {
        let limit = self.max_job_bytes.get();
        let next = self
            .bytes
            .len()
            .checked_add(payload.len())
            .filter(|next| *next <= limit)
            .ok_or(PrinterRecordError::JobLimit)?;
        if next > self.bytes.capacity() {
            // Reserve geometrically for short records while keeping capacity within the job limit.
            let capacity = self.bytes.capacity().saturating_mul(2).max(next).min(limit);
            self.bytes
                .try_reserve_exact(capacity - self.bytes.len())
                .map_err(|_| PrinterRecordError::Allocation)?;
        }
        self.bytes.extend_from_slice(payload);
        Ok(())
    }

    fn finish(&mut self, end: PrinterJobEnd) -> Option<RawPrinterJob> {
        (!self.bytes.is_empty()).then(|| RawPrinterJob {
            end,
            bytes: std::mem::take(&mut self.bytes),
        })
    }
}
