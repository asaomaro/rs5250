//! Explicit in-memory capture of the VT/Telnet stream. Data is borrowed for
//! display or I/O only, and the recorder never writes to the filesystem.

use std::fmt;

use zeroize::Zeroizing;

use crate::{
    session::{Fault, Notice, Session, State},
    telnet::WireBytes,
};

pub const MAX_TRACE_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_TRACE_FRAMES: usize = 4096;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Direction {
    Received,
    Sent,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum End {
    Detached,
    PeerEof,
    LocalClose,
    Transport,
    Timeout,
    Cancelled,
    Protocol,
    Truncated,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TraceError {
    Limit,
    Session(Fault),
}

impl fmt::Display for TraceError {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(output, "VT trace failed: {self:?}")
    }
}

impl std::error::Error for TraceError {}

pub struct Frame {
    direction: Direction,
    bytes: Zeroizing<Vec<u8>>,
}

impl Frame {
    pub const fn direction(&self) -> Direction {
        self.direction
    }

    /// Inspect the captured wire bytes through the explicit capture owner.
    pub fn expose(&self) -> &[u8] {
        &self.bytes
    }
}

impl fmt::Debug for Frame {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        output
            .debug_struct("Frame")
            .field("direction", &self.direction)
            .field("bytes", &self.bytes.len())
            .finish()
    }
}

pub struct Trace {
    frames: Vec<Frame>,
    bytes: usize,
    byte_limit: usize,
    frame_limit: usize,
    end: Option<End>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Summary {
    pub frames: usize,
    pub bytes: usize,
    pub frame_limit: usize,
    pub byte_limit: usize,
    pub end: Option<End>,
}

impl Trace {
    pub fn new(byte_limit: usize, frame_limit: usize) -> Result<Self, TraceError> {
        if !(1..=MAX_TRACE_BYTES).contains(&byte_limit)
            || !(1..=MAX_TRACE_FRAMES).contains(&frame_limit)
        {
            return Err(TraceError::Limit);
        }
        Ok(Self {
            frames: Vec::new(),
            bytes: 0,
            byte_limit,
            frame_limit,
            end: None,
        })
    }

    pub fn summary(&self) -> Summary {
        Summary {
            frames: self.frames.len(),
            bytes: self.bytes,
            frame_limit: self.frame_limit,
            byte_limit: self.byte_limit,
            end: self.end,
        }
    }

    /// Entries are ordered by the local I/O operations that produced them.
    pub fn frames(&self) -> &[Frame] {
        &self.frames
    }

    #[cfg(any(feature = "client", test))]
    pub(crate) fn record(&mut self, direction: Direction, bytes: &[u8]) {
        if self.end.is_some() || bytes.is_empty() {
            return;
        }
        if self.frames.len() == self.frame_limit {
            self.end = Some(End::Truncated);
            return;
        }
        let count = bytes.len().min(self.byte_limit - self.bytes);
        if count != 0 {
            self.frames.push(Frame {
                direction,
                bytes: Zeroizing::new(bytes[..count].to_vec()),
            });
            self.bytes += count;
        }
        if count < bytes.len() {
            self.end = Some(End::Truncated);
        }
    }

    #[cfg(any(feature = "client", test))]
    pub(crate) fn finish(&mut self, end: End) {
        self.end.get_or_insert(end);
    }
}

impl fmt::Debug for Trace {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.summary().fmt(output)
    }
}

#[derive(Debug)]
pub enum Replayed {
    Notice(Notice),
    Reply(WireBytes),
}

/// Process synthetic incoming blocks using the normal session, yielding each
/// effect in wire order. Returning from the callback assumes a successful
/// write and flush. Raw trace entries establish local byte counts only. To
/// reproduce a failed real exchange, drive `Session::receive` directly with
/// separately known reply outcomes. Set `peer_eof` only for a real or
/// synthetic peer EOF, so an arbitrary input cutoff keeps pending text.
pub fn replay<'a>(
    session: &mut Session,
    received: impl IntoIterator<Item = &'a [u8]>,
    peer_eof: bool,
    mut emit: impl FnMut(Replayed),
) -> Result<(), TraceError> {
    let mut total = 0;
    for (index, bytes) in received.into_iter().enumerate() {
        if index == MAX_TRACE_FRAMES || bytes.len() > MAX_TRACE_BYTES - total {
            return Err(TraceError::Limit);
        }
        total += bytes.len();
        let mut block = session.receive(bytes).map_err(TraceError::Session)?;
        loop {
            let progress = block.advance();
            for notice in progress.notices {
                emit(Replayed::Notice(notice));
            }
            match progress.state {
                State::Reply(reply) => emit(Replayed::Reply(reply)),
                State::Complete => break,
                State::Failed(fault) => return Err(TraceError::Session(fault)),
            }
        }
    }
    if peer_eof {
        let progress = session.finish();
        for notice in progress.notices {
            emit(Replayed::Notice(notice));
        }
        if let State::Failed(fault) = progress.state {
            return Err(TraceError::Session(fault));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
