use super::ApiError;
use std::sync::{Arc, Condvar, Mutex};

/// Runtime abort can drop HTTP futures while a blocking filesystem call still owns the disk.
/// Closing the gate excludes new commits and waiting includes the final RAM publication.
#[derive(Default)]
struct GateState {
    closed: bool,
    active: usize,
}

#[derive(Default)]
pub(crate) struct Writes {
    state: Mutex<GateState>,
    idle: Condvar,
}

pub(super) struct Lease(Arc<Writes>);

impl Writes {
    #[cfg(test)]
    pub(super) fn active(&self) -> usize {
        self.state.lock().expect("write gate").active
    }

    pub(super) fn admit(self: &Arc<Self>) -> Result<Lease, ApiError> {
        let mut state = self.state.lock().expect("write gate");
        if state.closed {
            return Err(ApiError::Unavailable);
        }
        state.active += 1;
        Ok(Lease(self.clone()))
    }

    pub(crate) fn close(&self) {
        self.state.lock().expect("write gate").closed = true;
    }

    pub(crate) fn wait(&self) {
        let state = self.state.lock().expect("write gate");
        drop(
            self.idle
                .wait_while(state, |state| state.active != 0)
                .expect("write gate"),
        );
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        let mut state = self.0.state.lock().expect("write gate");
        state.active -= 1;
        if state.active == 0 {
            self.0.idle.notify_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc, time::Duration};

    #[test]
    fn closing_rejects_future_commits_and_waits_for_accepted_work() {
        let writes = Arc::new(Writes::default());
        let held = writes.admit().unwrap();
        let (waking, waking_rx) = mpsc::channel();
        let (drained, drained_rx) = mpsc::channel();
        let owner = writes.clone();
        let worker = std::thread::spawn(move || {
            owner.close();
            waking.send(()).unwrap();
            owner.wait();
            drained.send(()).unwrap();
        });
        waking_rx.recv().unwrap();
        assert!(matches!(writes.admit(), Err(ApiError::Unavailable)));
        assert!(matches!(
            drained_rx.recv_timeout(Duration::from_millis(25)),
            Err(mpsc::RecvTimeoutError::Timeout)
        ));
        drop(held);
        drained_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        worker.join().unwrap();
    }
}
