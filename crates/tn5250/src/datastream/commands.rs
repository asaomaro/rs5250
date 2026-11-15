//! Checked command operands borrow the complete record; diagnostic offsets never include operand contents.
use super::{error::DisplayError, limits::Ledger};
use crate::{protocol::bytes::ByteReader, screen::error::ScreenResource as R};

/// Relative command parsing keeps the GDS payload's absolute source offset for fixed errors.
pub(super) struct Reader<'a> {
    inner: ByteReader<'a>,
    base: usize,
}
impl<'a> Reader<'a> {
    /// Start on an immutable GDS payload without copying it into a command buffer.
    pub(super) fn new(data: &'a [u8], base: usize) -> Self {
        Self {
            inner: ByteReader::new(data),
            base,
        }
    }
    /// A bounded child parser borrows a window while sharing the operation ledger.
    pub(super) fn window(&self, len: usize) -> Result<&'a [u8], DisplayError> {
        if len > self.inner.remaining() {
            return Err(DisplayError::Truncated {
                offset: self.offset(),
            });
        }
        Ok(self.inner.peek_up_to(len))
    }
    /// Commit a child parser's already-charged cursor advance without double charging its byte reads.
    pub(super) fn advance(&mut self, len: usize) -> Result<(), DisplayError> {
        if len > self.inner.remaining() {
            return Err(DisplayError::Truncated {
                offset: self.offset(),
            });
        }
        self.inner.skip(len).map_err(|_| DisplayError::Truncated {
            offset: self.offset(),
        })
    }
    /// Source offset is safe metadata, independent of the actual host operands.
    pub(super) fn offset(&self) -> usize {
        self.base + self.inner.offset()
    }
    /// Bound command loops by the bytes still owned by the caller.
    pub(super) fn remaining(&self) -> usize {
        self.inner.remaining()
    }
    /// Inspect a command boundary with explicit cumulative comparison work.
    pub(super) fn peek(&self, ledger: &mut Ledger) -> Result<u8, DisplayError> {
        ledger.screen.charge(R::Work, 1)?;
        if self.inner.remaining() == 0 {
            return Err(DisplayError::Truncated {
                offset: self.offset(),
            });
        }
        self.inner.peek().map_err(|_| DisplayError::Truncated {
            offset: self.offset(),
        })
    }
    /// Recognize a blocking WTD before consuming its command or charging it a second time on resume.
    pub(super) fn peek_at(&self, ahead: usize, ledger: &mut Ledger) -> Result<u8, DisplayError> {
        ledger.screen.charge(R::Work, 1)?;
        if ahead >= self.inner.remaining() {
            return Err(DisplayError::Truncated {
                offset: self.offset(),
            });
        }
        self.inner
            .peek_at(ahead)
            .map_err(|_| DisplayError::Truncated {
                offset: self.offset(),
            })
    }
    /// Refuse incomplete operands without advancing the underlying atomic reader.
    pub(super) fn byte(&mut self, ledger: &mut Ledger) -> Result<u8, DisplayError> {
        ledger.screen.charge(R::Work, 1)?;
        let at = self.offset();
        if self.inner.remaining() == 0 {
            return Err(DisplayError::Truncated { offset: at });
        }
        self.inner
            .u8()
            .map_err(|_| DisplayError::Truncated { offset: at })
    }
    /// Full-width reads use the existing BE owner and preserve refusal offset semantics.
    pub(super) fn word(&mut self, ledger: &mut Ledger) -> Result<u16, DisplayError> {
        ledger.screen.charge(R::Work, 2)?;
        let at = self.offset();
        if self.inner.remaining() < 2 {
            return Err(DisplayError::Truncated { offset: at });
        }
        self.inner
            .u16()
            .map_err(|_| DisplayError::Truncated { offset: at })
    }
    /// Borrow the rest of one literal run; orders delimit PS writeString calls and plane-end checks (F29).
    pub(super) fn literal_tail(&mut self, ledger: &mut Ledger) -> Result<&'a [u8], DisplayError> {
        let data = self.inner.peek_up_to(self.inner.remaining());
        let mut len = 0;
        for &byte in data {
            ledger.screen.charge(R::Work, 1)?;
            if matches!(byte,1..=4|0x10..=0x15|0x1d) {
                break;
            }
            len += 1;
        }
        self.bytes(len, ledger)
    }
    /// Borrow a complete declared payload before any interpretation or expansion.
    pub(super) fn bytes(
        &mut self,
        len: usize,
        ledger: &mut Ledger,
    ) -> Result<&'a [u8], DisplayError> {
        ledger.screen.charge(R::Work, len)?;
        let at = self.offset();
        if self.inner.remaining() < len {
            return Err(DisplayError::Truncated { offset: at });
        }
        self.inner
            .bytes(len)
            .map_err(|_| DisplayError::Truncated { offset: at })
    }
}
