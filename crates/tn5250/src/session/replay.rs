//! In-memory synthetic peer. The script is private to the stream and the monitor keeps positions only.

use std::collections::VecDeque;
use std::fmt;
use std::future::Future;
use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::watch;
use tokio::time::{self, Instant, Sleep};

pub const MAX_REPLAY_STEPS: usize = 1_024;
pub const MAX_REPLAY_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_REPLAY_TIME: Duration = Duration::from_secs(86_400);

/// Synthetic input or an expectation for the next operation. Byte steps consume exact data.
pub enum ReplayStep {
    Receive(Box<[u8]>),
    ExpectWrite(Box<[u8]>),
    HoldWrite,
    HoldFlush,
    FailFlush,
    Eof,
    Shutdown,
}

impl ReplayStep {
    fn operation(&self) -> ReplayOperation {
        match self {
            Self::Receive(_) | Self::Eof => ReplayOperation::Read,
            Self::ExpectWrite(_) | Self::HoldWrite => ReplayOperation::Write,
            Self::HoldFlush | Self::FailFlush => ReplayOperation::Flush,
            Self::Shutdown => ReplayOperation::Shutdown,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayOperation {
    Read,
    Write,
    Flush,
    Shutdown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayScriptError {
    Timeout,
    StepLimit,
    ByteLimit,
    EmptyBytes,
    StepAfterEnd,
    FlushWithoutWrite,
    MissingEnd,
}

impl fmt::Display for ReplayScriptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TN5250 synthetic script: {self:?}")
    }
}
impl std::error::Error for ReplayScriptError {}

/// One bounded scenario, consumed by a synthetic connection.
pub struct ReplayScript {
    steps: VecDeque<ReplayStep>,
    timeout: Duration,
}

impl ReplayScript {
    /// Validate the steps in order and retain at most the documented step and byte budgets.
    pub fn new(
        steps: impl IntoIterator<Item = ReplayStep>,
        timeout: Duration,
    ) -> Result<Self, ReplayScriptError> {
        if timeout.is_zero() || timeout > MAX_REPLAY_TIME {
            return Err(ReplayScriptError::Timeout);
        }
        let mut validated = VecDeque::new();
        let mut bytes = 0usize;
        let mut ended = false;
        for step in steps {
            if ended {
                return Err(ReplayScriptError::StepAfterEnd);
            }
            if validated.len() == MAX_REPLAY_STEPS {
                return Err(ReplayScriptError::StepLimit);
            }
            match &step {
                ReplayStep::Receive(data) | ReplayStep::ExpectWrite(data) => {
                    if data.is_empty() {
                        return Err(ReplayScriptError::EmptyBytes);
                    }
                    bytes = bytes
                        .checked_add(data.len())
                        .filter(|bytes| *bytes <= MAX_REPLAY_BYTES)
                        .ok_or(ReplayScriptError::ByteLimit)?;
                }
                ReplayStep::HoldFlush | ReplayStep::FailFlush => {
                    if !matches!(validated.back(), Some(ReplayStep::ExpectWrite(_))) {
                        return Err(ReplayScriptError::FlushWithoutWrite);
                    }
                    ended = true;
                }
                ReplayStep::Eof | ReplayStep::Shutdown | ReplayStep::HoldWrite => ended = true,
            }
            validated.push_back(step);
        }
        if !ended {
            return Err(ReplayScriptError::MissingEnd);
        }
        Ok(Self {
            steps: validated,
            timeout,
        })
    }

    pub(super) fn start(self) -> (ReplayStream, ReplayReader) {
        let deadline = Instant::now() + self.timeout;
        let position = ReplayPosition {
            step: 1,
            offset: 0,
            next: self.steps[0].operation(),
            blocked: false,
        };
        let (state, observer) = watch::channel(ReplayState::Running(position));
        let control = Control { deadline, state };
        let stream = ReplayStream {
            steps: self.steps,
            position,
            control: control.clone(),
            timer: Box::pin(time::sleep_until(deadline)),
        };
        (stream, ReplayReader { observer, control })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplayPosition {
    /// One-based index in the script.
    pub step: usize,
    /// Number of bytes consumed at this step, or the failing offset for an unequal byte.
    pub offset: usize,
    pub next: ReplayOperation,
    /// The stream entered a hold requested by the script.
    pub blocked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayFailure {
    MismatchedByte,
    UnexpectedWrite,
    EarlyShutdown,
    InjectedFlush,
    Deadline,
    Dropped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayEnd {
    Eof,
    Shutdown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayOutcome {
    Matched(ReplayEnd),
    Failed {
        position: ReplayPosition,
        reason: ReplayFailure,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayState {
    Running(ReplayPosition),
    Finished(ReplayOutcome),
}

/// Progress and completion independent of the lifetime or contents of the synthetic stream.
#[derive(Clone)]
pub struct ReplayReader {
    observer: watch::Receiver<ReplayState>,
    control: Control,
}

impl ReplayReader {
    /// Copy the current position or final result.
    pub fn state(&self) -> ReplayState {
        *self.observer.borrow()
    }

    /// Wait for completion, even when the peer owner is between I/O calls.
    pub async fn wait(&mut self) -> ReplayOutcome {
        let timer = time::sleep_until(self.control.deadline);
        tokio::pin!(timer);
        loop {
            if Instant::now() >= self.control.deadline {
                self.control.expire();
            }
            if let ReplayState::Finished(outcome) = *self.observer.borrow_and_update() {
                return outcome;
            }
            tokio::select! {
                biased;
                _ = &mut timer => self.control.expire(),
                // The control retains the sender while this observer is waiting.
                _ = self.observer.changed() => {},
            }
        }
    }

    // Session workers can wait on commands or output capacity without polling the transport.
    pub(crate) async fn supervise(mut self, run: impl Future<Output = ()>) {
        tokio::select! {
            biased;
            _ = async {
                if !matches!(self.wait().await, ReplayOutcome::Failed { reason: ReplayFailure::Deadline, .. }) {
                    std::future::pending::<()>().await;
                }
            } => {},
            _ = run => {},
        }
    }
}

#[derive(Clone)]
struct Control {
    deadline: Instant,
    state: watch::Sender<ReplayState>,
}

impl Control {
    fn advance(&self, position: ReplayPosition) {
        self.state.send_if_modified(|state| {
            if matches!(state, ReplayState::Finished(_)) {
                return false;
            }
            *state = ReplayState::Running(position);
            true
        });
    }

    fn finish(&self, outcome: impl FnOnce(ReplayPosition) -> ReplayOutcome) {
        self.state.send_if_modified(|state| {
            let ReplayState::Running(position) = *state else {
                return false;
            };
            *state = ReplayState::Finished(if Instant::now() >= self.deadline {
                ReplayOutcome::Failed {
                    position,
                    reason: ReplayFailure::Deadline,
                }
            } else {
                outcome(position)
            });
            true
        });
    }

    fn expire(&self) {
        self.finish(|position| ReplayOutcome::Failed {
            position,
            reason: ReplayFailure::Deadline,
        });
    }
}

pub(super) struct ReplayStream {
    steps: VecDeque<ReplayStep>,
    position: ReplayPosition,
    control: Control,
    timer: Pin<Box<Sleep>>,
}

impl ReplayStream {
    fn check_active(&mut self, cx: &mut Context<'_>) -> io::Result<()> {
        if Instant::now() >= self.control.deadline || self.timer.as_mut().poll(cx).is_ready() {
            self.control.expire();
        }
        if matches!(*self.control.state.borrow(), ReplayState::Finished(_)) {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        Ok(())
    }

    fn consume(&mut self, count: usize, size: usize) {
        self.position.offset += count;
        if self.position.offset == size {
            self.steps.pop_front();
            self.position = ReplayPosition {
                step: self.position.step + 1,
                offset: 0,
                next: self.steps[0].operation(),
                blocked: false,
            };
        }
        self.control.advance(self.position);
    }

    fn hold(&mut self) {
        if !self.position.blocked {
            self.position.blocked = true;
            self.control.advance(self.position);
        }
    }

    fn fail(&self, reason: ReplayFailure, offset: usize) -> io::Error {
        self.control.finish(|position| ReplayOutcome::Failed {
            position: ReplayPosition { offset, ..position },
            reason,
        });
        io::ErrorKind::InvalidData.into()
    }
}

impl AsyncRead for ReplayStream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        self.check_active(cx)?;
        if buffer.remaining() == 0 {
            return Poll::Ready(Ok(()));
        }
        match &self.steps[0] {
            ReplayStep::Receive(data) => {
                let size = data.len();
                let start = self.position.offset;
                let count = (size - start).min(buffer.remaining());
                buffer.put_slice(&data[start..start + count]);
                self.consume(count, size);
                Poll::Ready(Ok(()))
            }
            ReplayStep::Eof => {
                self.control
                    .finish(|_| ReplayOutcome::Matched(ReplayEnd::Eof));
                Poll::Ready(Ok(()))
            }
            _ => Poll::Pending,
        }
    }
}

impl AsyncWrite for ReplayStream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.check_active(cx)?;
        if bytes.is_empty() {
            return Poll::Ready(Ok(0));
        }
        let offset = self.position.offset;
        match &self.steps[0] {
            ReplayStep::ExpectWrite(expected) => {
                let size = expected.len();
                let count = (size - offset).min(bytes.len());
                if let Some(index) = expected[offset..offset + count]
                    .iter()
                    .zip(&bytes[..count])
                    .position(|(expected, actual)| expected != actual)
                {
                    return Poll::Ready(Err(
                        self.fail(ReplayFailure::MismatchedByte, offset + index)
                    ));
                }
                self.consume(count, size);
                Poll::Ready(Ok(count))
            }
            ReplayStep::HoldWrite => {
                self.hold();
                Poll::Pending
            }
            _ => Poll::Ready(Err(self.fail(ReplayFailure::UnexpectedWrite, offset))),
        }
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.check_active(cx)?;
        match self.steps[0] {
            ReplayStep::HoldFlush => {
                self.hold();
                Poll::Pending
            }
            ReplayStep::FailFlush => Poll::Ready(Err(self.fail(ReplayFailure::InjectedFlush, 0))),
            _ => Poll::Ready(Ok(())),
        }
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.check_active(cx)?;
        if matches!(self.steps[0], ReplayStep::Shutdown) {
            self.control
                .finish(|_| ReplayOutcome::Matched(ReplayEnd::Shutdown));
            Poll::Ready(Ok(()))
        } else {
            Poll::Ready(Err(
                self.fail(ReplayFailure::EarlyShutdown, self.position.offset)
            ))
        }
    }
}

impl Drop for ReplayStream {
    fn drop(&mut self) {
        self.control.finish(|position| ReplayOutcome::Failed {
            position,
            reason: ReplayFailure::Dropped,
        });
    }
}

#[cfg(test)]
mod tests;
