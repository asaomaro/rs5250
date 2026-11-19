//! Final printer bytes retain the wire boundary and the SCS completion independently.
use std::fmt;
use ts5250_scs::{
    ScsDecoder,
    model::{LogicalPage, ScsError, ScsLimits},
};

use super::core::{PrinterJobEnd, RawPrinterJob};

#[derive(Debug, PartialEq, Eq)]
pub enum PrinterDecodeError {
    Scs(ScsError),
    IncompleteScs,
    Closed,
}
impl fmt::Display for PrinterDecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TN5250 printer decode: {self:?}")
    }
}
impl std::error::Error for PrinterDecodeError {}

/// HPT is a printer-specific language whose contents are opaque to the SCS owner.
pub enum PrinterContent {
    Scs {
        bytes: Vec<u8>,
        pages: Vec<LogicalPage>,
        truncated_tail: bool,
    },
    HostTransformed {
        bytes: Vec<u8>,
    },
}
impl fmt::Debug for PrinterContent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Scs {
                bytes,
                pages,
                truncated_tail,
            } => f
                .debug_struct("Scs")
                .field("byte_count", &bytes.len())
                .field("page_count", &pages.len())
                .field("truncated_tail", truncated_tail)
                .finish(),
            Self::HostTransformed { bytes } => f
                .debug_struct("HostTransformed")
                .field("byte_count", &bytes.len())
                .finish(),
        }
    }
}

/// The job ended at a GDS boundary. CLEAR keeps the distinction from normal EOJ.
#[derive(Debug)]
pub struct DecodedPrinterJob {
    pub end: PrinterJobEnd,
    pub content: PrinterContent,
}

enum Encoding {
    Scs(ScsDecoder),
    HostTransformed,
}

/// One decoder owns the SPCC carried between successive jobs on the same connection.
pub struct PrinterDecoder {
    encoding: Option<Encoding>,
}
impl PrinterDecoder {
    /// Prepare and validate the codec before the session can open a connection.
    pub fn scs(ccsid: u32, limits: ScsLimits) -> Result<Self, PrinterDecodeError> {
        let decoder = ScsDecoder::with_limits(ccsid, limits).map_err(PrinterDecodeError::Scs)?;
        Ok(Self {
            encoding: Some(Encoding::Scs(decoder)),
        })
    }

    /// Host-transformed bytes have a GDS boundary and no SCS decoding status.
    pub fn host_transformed() -> Self {
        Self {
            encoding: Some(Encoding::HostTransformed),
        }
    }

    /// Convert an owned job. A failed conversion invalidates the connection's decoder state.
    pub fn decode(&mut self, job: RawPrinterJob) -> Result<DecodedPrinterJob, PrinterDecodeError> {
        let encoding = self.encoding.take().ok_or(PrinterDecodeError::Closed)?;
        let end = job.end();
        let bytes = job.into_bytes();
        let (encoding, content) = match encoding {
            Encoding::Scs(mut decoder) => {
                let output = decoder
                    .decode_with_status(&bytes)
                    .map_err(PrinterDecodeError::Scs)?;
                if end == PrinterJobEnd::EndOfJob && output.truncated_tail {
                    return Err(PrinterDecodeError::IncompleteScs);
                }
                let content = PrinterContent::Scs {
                    bytes,
                    pages: output.pages,
                    truncated_tail: output.truncated_tail,
                };
                (Encoding::Scs(decoder), content)
            }
            Encoding::HostTransformed => (
                Encoding::HostTransformed,
                PrinterContent::HostTransformed { bytes },
            ),
        };
        self.encoding = Some(encoding);
        Ok(DecodedPrinterJob { end, content })
    }
}
