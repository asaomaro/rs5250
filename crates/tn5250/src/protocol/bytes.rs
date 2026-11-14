//! Original anchor: packages/tn5250/src/protocol/bytes.ts::ByteReader/ByteWriter.
//! Saved byte-reader/writer facts: contracts/tn5250-wire protocol cases.
//! A two-byte read preserves its first successful consumption on EOF; bulk reads stay atomic.
use crate::{Resource, WireError};
use std::fmt;
use ts5250_base::errors::{As400Error, ErrorCode};

/// Keep protocol error vocabulary owned by base instead of defining a parallel error type.
pub(super) fn protocol_error(message: impl Into<String>) -> WireError {
    As400Error::new(ErrorCode::ProtocolError, message).into()
}

/// A borrowed reader whose returned slices share the caller's input lifetime.
pub struct ByteReader<'a> {
    data: &'a [u8],
    offset: usize,
}
impl<'a> ByteReader<'a> {
    /// Start before the first byte without copying the caller's record.
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, offset: 0 }
    }
    /// Preserve consumed-byte position, including partial u16 failure.
    pub fn offset(&self) -> usize {
        self.offset
    }
    /// Report unread bytes; all successful advances preserve offset <= input length.
    pub fn remaining(&self) -> usize {
        self.data.len() - self.offset
    }
    /// Inspect the current byte without consuming it.
    pub fn peek(&self) -> Result<u8, WireError> {
        self.data
            .get(self.offset)
            .copied()
            .ok_or_else(|| protocol_error("unexpected end of record (peek)"))
    }
    /// Inspect a checked relative offset; overflow has the same EOF meaning as missing data.
    pub fn peek_at(&self, ahead: usize) -> Result<u8, WireError> {
        self.offset
            .checked_add(ahead)
            .and_then(|at| self.data.get(at))
            .copied()
            .ok_or_else(|| protocol_error("unexpected end of record (peekAt)"))
    }
    /// Borrow at most the remaining input, including for usize::MAX requests.
    pub fn peek_up_to(&self, n: usize) -> &'a [u8] {
        &self.data[self.offset..self.offset + n.min(self.remaining())]
    }
    /// Consume one byte only after a successful bounds check.
    pub fn u8(&mut self) -> Result<u8, WireError> {
        let value = self
            .data
            .get(self.offset)
            .copied()
            .ok_or_else(|| protocol_error("unexpected end of record (u8)"))?;
        self.offset += 1;
        Ok(value)
    }
    /// Consume sequentially: a missing low byte leaves the high byte consumed (saved contract).
    pub fn u16(&mut self) -> Result<u16, WireError> {
        let high = self.u8()?;
        let low = self.u8()?;
        Ok(u16::from_be_bytes([high, low]))
    }
    /// Borrow a complete range or leave the reader unchanged when insufficient.
    pub fn bytes(&mut self, n: usize) -> Result<&'a [u8], WireError> {
        if n > self.remaining() {
            return Err(protocol_error(format!(
                "unexpected end of record (need {n}, have {})",
                self.remaining()
            )));
        }
        let start = self.offset;
        self.offset += n;
        Ok(&self.data[start..self.offset])
    }
    /// Advance over a complete range with the same failure semantics as bytes().
    pub fn skip(&mut self, n: usize) -> Result<(), WireError> {
        self.bytes(n).map(|_| ())
    }
}
impl fmt::Debug for ByteReader<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ByteReader")
            .field("offset", &self.offset)
            .field("remaining", &self.remaining())
            .finish()
    }
}

/// A logical byte-budget writer; capacity overhead is distinct from accepted output length.
pub struct ByteWriter {
    data: Vec<u8>,
    limit: usize,
}
impl Default for ByteWriter {
    fn default() -> Self {
        Self::new()
    }
}
impl ByteWriter {
    /// Match a maximum GDS-sized output by default; callers can request a smaller budget.
    pub fn new() -> Self {
        Self::with_limit(65535)
    }
    /// Set an explicit logical budget without allocating that budget in advance.
    pub fn with_limit(limit: usize) -> Self {
        Self {
            data: Vec::new(),
            limit,
        }
    }
    /// Check before Vec growth so rejection cannot leave a partial write.
    fn ensure(&self, extra: usize) -> Result<(), WireError> {
        match self.data.len().checked_add(extra) {
            Some(next) if next <= self.limit => Ok(()),
            _ => Err(WireError::LimitExceeded {
                resource: Resource::RecordBytes,
                limit: self.limit,
            }),
        }
    }
    /// Append a typed byte after checking the entire increment.
    pub fn u8(&mut self, value: u8) -> Result<&mut Self, WireError> {
        self.ensure(1)?;
        self.data.push(value);
        Ok(self)
    }
    /// Append both big-endian bytes or neither when the budget would be exceeded.
    pub fn u16(&mut self, value: u16) -> Result<&mut Self, WireError> {
        self.ensure(2)?;
        self.data.extend_from_slice(&value.to_be_bytes());
        Ok(self)
    }
    /// Check the complete borrowed range before copying any of it.
    pub fn bytes(&mut self, value: &[u8]) -> Result<&mut Self, WireError> {
        self.ensure(value.len())?;
        self.data.extend_from_slice(value);
        Ok(self)
    }
    /// Return the accepted logical byte count.
    pub fn len(&self) -> usize {
        self.data.len()
    }
    /// Report whether any output has been accepted.
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }
    /// Borrow the output for explicit inspection without formatting its contents implicitly.
    pub fn as_slice(&self) -> &[u8] {
        &self.data
    }
    /// Transfer ownership without cloning the accumulated bytes.
    pub fn into_bytes(self) -> Vec<u8> {
        self.data
    }
}
impl fmt::Debug for ByteWriter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ByteWriter")
            .field("len", &self.len())
            .field("limit", &self.limit)
            .finish()
    }
}
