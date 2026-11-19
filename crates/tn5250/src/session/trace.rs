//! Bounded connection diagnostics. Wire bytes and peer identifiers never enter this module.

use std::collections::VecDeque;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use tokio::time::Instant;

use super::transport::TransportError;

pub const MAX_TRACE_EVENTS: usize = 1_024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TraceCapacityError;

impl fmt::Display for TraceCapacityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TN5250 diagnostic capacity must be 1–{MAX_TRACE_EVENTS}")
    }
}
impl std::error::Error for TraceCapacityError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TraceWriteOutcome {
    /// The local stream flushed before the deadline.
    Flushed,
    /// The transport error specifies whether bytes might have left the client.
    Failed(TransportError),
    /// The write was dropped after it took ownership of the stream.
    CancelledPossiblySent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TraceEnd {
    Closed,
    Failed(TransportError),
    Dropped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TraceKind {
    Opened,
    Read {
        bytes: usize,
    },
    Write {
        bytes: usize,
        outcome: TraceWriteOutcome,
    },
    Ended(TraceEnd),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TraceEvent {
    pub sequence: u64,
    pub elapsed: Duration,
    pub kind: TraceKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceSnapshot {
    pub events: Vec<TraceEvent>,
    pub evicted: u64,
    /// An event could no longer be numbered and all later events were omitted.
    pub sequence_exhausted: bool,
}

/// Single-use recording permission. Reusable connection settings do not own this value.
pub struct TraceCapture(Arc<Mutex<Log>>);

/// Snapshot access without access to connection settings, the socket, or the recording permission.
#[derive(Clone)]
pub struct TraceReader(Arc<Mutex<Log>>);

impl TraceCapture {
    /// Reserve capacity for one connection. No I/O or recording begins here.
    pub fn new(capacity: usize) -> Result<(Self, TraceReader), TraceCapacityError> {
        if !(1..=MAX_TRACE_EVENTS).contains(&capacity) {
            return Err(TraceCapacityError);
        }
        let log = Arc::new(Mutex::new(Log {
            capacity,
            events: VecDeque::with_capacity(capacity),
            last: 0,
            evicted: 0,
            sequence_exhausted: false,
        }));
        Ok((Self(Arc::clone(&log)), TraceReader(log)))
    }

    pub(super) fn start(self) -> Recorder {
        Recorder {
            log: self.0,
            started: Instant::now(),
            ended: false,
        }
    }
}

impl TraceReader {
    /// Return the most recent events in recording order, together with information about gaps.
    pub fn snapshot(&self) -> TraceSnapshot {
        let log = lock(&self.0);
        TraceSnapshot {
            events: log.events.iter().copied().collect(),
            evicted: log.evicted,
            sequence_exhausted: log.sequence_exhausted,
        }
    }
}

struct Log {
    capacity: usize,
    events: VecDeque<TraceEvent>,
    last: u64,
    evicted: u64,
    sequence_exhausted: bool,
}

pub(super) struct Recorder {
    log: Arc<Mutex<Log>>,
    started: Instant,
    ended: bool,
}

impl Recorder {
    pub(super) fn record(&self, kind: TraceKind) {
        if self.ended {
            return;
        }
        let mut log = lock(&self.log);
        let Some(sequence) = log.last.checked_add(1) else {
            log.sequence_exhausted = true;
            return;
        };
        if log.events.len() == log.capacity {
            log.events.pop_front();
            log.evicted += 1;
        }
        log.events.push_back(TraceEvent {
            sequence,
            elapsed: Instant::now().saturating_duration_since(self.started),
            kind,
        });
        log.last = sequence;
    }

    pub(super) fn end(&mut self, reason: TraceEnd) {
        self.record(TraceKind::Ended(reason));
        self.ended = true;
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.end(TraceEnd::Dropped);
    }
}

fn lock(log: &Mutex<Log>) -> MutexGuard<'_, Log> {
    log.lock().unwrap_or_else(|error| error.into_inner())
}

#[cfg(test)]
mod tests;
