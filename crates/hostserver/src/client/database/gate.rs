//! Serialize operation retirement and cancellation admission without holding a lock across I/O.
//! A ticket retains only the gate and the original authenticated target, never the SQL socket.
use super::cancel::CancelTarget;
use crate::database::{
    error::{DatabaseErrorKind as Kind, Result},
    limits::RetentionLease,
};
use std::{
    fmt,
    future::Future,
    pin::pin,
    sync::{Arc, Mutex},
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Pending,
    Active,
    Settled,
}

pub(super) struct OperationGate {
    state: Mutex<State>,
    _lease: RetentionLease,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CancelState {
    Available,
    Leased,
    Done,
}

struct State {
    epoch: u64,
    phase: Phase,
    cancel: CancelState,
    write_attempted: bool,
}

impl State {
    fn unavailable(&self) -> Option<Kind> {
        if self.write_attempted {
            Some(Kind::Closed)
        } else if self.cancel == CancelState::Leased || self.phase != Phase::Settled {
            Some(Kind::Busy)
        } else {
            None
        }
    }
}

impl OperationGate {
    /// Preserve the in-flight reply, while refusing a new phase of a multi-request target operation.
    pub(super) fn admit_target_write(gate: Option<&Self>) -> Result<()> {
        if let Some(gate) = gate {
            let state = gate.state.lock().map_err(|_| Kind::Internal)?;
            if state.write_attempted {
                return Err(Kind::Closed.into());
            }
        }
        Ok(())
    }

    pub(super) fn new(lease: RetentionLease) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(State {
                epoch: 0,
                phase: Phase::Settled,
                cancel: CancelState::Available,
                write_attempted: false,
            }),
            _lease: lease,
        })
    }

    pub(super) fn unavailable(&self) -> Option<Kind> {
        self.state
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .unavailable()
    }

    pub(super) fn reserve(
        self: &Arc<Self>,
        target: Arc<CancelTarget>,
        ticket_lease: RetentionLease,
    ) -> Result<OperationEpochGuard> {
        let mut state = self.state.lock().map_err(|_| Kind::Internal)?;
        if let Some(reason) = state.unavailable() {
            return Err(reason.into());
        }
        let epoch = state.epoch.checked_add(1).ok_or(Kind::Overflow)?;
        *state = State {
            epoch,
            phase: Phase::Pending,
            cancel: CancelState::Available,
            write_attempted: false,
        };
        Ok(OperationEpochGuard {
            gate: self.clone(),
            target,
            epoch,
            ticket_lease: Some(ticket_lease),
        })
    }
}

/// A one-use authority for the currently active prevalidated SQL operation.
#[must_use]
pub struct CancelTicket {
    gate: Arc<OperationGate>,
    target: Arc<CancelTarget>,
    epoch: u64,
    _lease: RetentionLease,
}

impl CancelTicket {
    /// Acquire the control lease only while the corresponding operation is active.
    pub(super) fn acquire(self) -> Result<CancelLease> {
        {
            let mut state = self.gate.state.lock().map_err(|_| Kind::Internal)?;
            if self.epoch != state.epoch || state.phase == Phase::Settled {
                return Err(Kind::StaleResource.into());
            }
            if state.phase == Phase::Pending {
                return Err(Kind::CancelNotActive.into());
            }
            if state.cancel != CancelState::Available {
                return Err(Kind::CancelAlreadyRequested.into());
            }
            state.cancel = CancelState::Leased;
        }
        Ok(CancelLease(self))
    }
}

impl fmt::Debug for CancelTicket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CancelTicket { redacted }")
    }
}

pub(super) struct CancelLease(CancelTicket);

impl CancelLease {
    pub(super) fn target(&self) -> &CancelTarget {
        &self.0.target
    }

    /// This transition is permanent even if the actual write or control reply is interrupted.
    pub(super) fn start_write(&self) -> Result<()> {
        let mut state = self.0.gate.state.lock().map_err(|_| Kind::Internal)?;
        if self.0.epoch != state.epoch || state.phase != Phase::Active {
            return Err(Kind::StaleResource.into());
        }
        if state.cancel != CancelState::Leased || state.write_attempted {
            return Err(Kind::CancelAlreadyRequested.into());
        }
        state.write_attempted = true;
        Ok(())
    }
}

impl Drop for CancelLease {
    fn drop(&mut self) {
        let mut state = self
            .0
            .gate
            .state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if self.0.epoch == state.epoch {
            state.cancel = CancelState::Done;
        }
    }
}

pub(super) struct OperationEpochGuard {
    gate: Arc<OperationGate>,
    target: Arc<CancelTarget>,
    epoch: u64,
    ticket_lease: Option<RetentionLease>,
}

impl OperationEpochGuard {
    pub(super) fn dispatch_gate(&self) -> Arc<OperationGate> {
        self.gate.clone()
    }

    pub(super) fn issue(&mut self) -> Result<CancelTicket> {
        let state = self.gate.state.lock().map_err(|_| Kind::Internal)?;
        if state.epoch != self.epoch || state.phase != Phase::Pending {
            return Err(Kind::StaleResource.into());
        }
        let lease = self
            .ticket_lease
            .take()
            .ok_or(Kind::CancelAlreadyRequested)?;
        Ok(CancelTicket {
            gate: self.gate.clone(),
            target: self.target.clone(),
            epoch: self.epoch,
            _lease: lease,
        })
    }

    fn activate(&self) {
        let mut state = self
            .gate
            .state
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        debug_assert!(state.epoch == self.epoch && state.phase == Phase::Pending);
        state.phase = Phase::Active;
    }

    fn settle(&self) -> bool {
        let mut state = self
            .gate
            .state
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        if state.epoch == self.epoch {
            state.phase = Phase::Settled;
            state.write_attempted
        } else {
            false
        }
    }
}

impl Drop for OperationEpochGuard {
    fn drop(&mut self) {
        self.settle();
    }
}

/// On cancellation, the stack-scoped guard settles before the inner future drops its socket.
pub(super) async fn run<F: Future>(
    epoch: Option<OperationEpochGuard>,
    future: F,
) -> (F::Output, bool) {
    let mut inner = pin!(future);
    let epoch = epoch;
    if let Some(epoch) = &epoch {
        epoch.activate();
    }
    let outcome = std::future::poll_fn(|cx| inner.as_mut().poll(cx)).await;
    let poisoned = epoch.as_ref().is_some_and(OperationEpochGuard::settle);
    (outcome, poisoned)
}
