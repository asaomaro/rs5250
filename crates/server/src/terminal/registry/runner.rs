use super::{ExpectedVersion, NativeVersion, Phase, RegisteredTerminal, Registry, native};
use crate::{
    authority::{Authority, OperationPermit, Principal},
    terminal::{ConnectPlan, DisplayOptions, Mutation, SavedAction, TransportConfig},
};
use std::{
    sync::{Arc, Mutex, Weak},
    time::Duration,
};
use tokio::{
    sync::{mpsc, oneshot, watch},
    time::{Instant, timeout_at},
};
use ts5250_tn5250::{
    datastream::input::InputOutcome,
    session::{
        client::{CommandOutcome, DisplaySession, SessionState, SessionTiming},
        interaction::{AidDelivery, AidReceipt, InteractionRefusal},
    },
};

pub(super) struct Job {
    pub(super) actor: Principal,
    pub(super) expected: ExpectedVersion,
    pub(super) action: SavedAction,
    pub(super) result: oneshot::Sender<Mutation>,
    pub(super) deadline: Instant,
}

pub(super) struct Runner {
    pub(super) registry: Weak<Registry>,
    pub(super) entry: Arc<RegisteredTerminal>,
    pub(super) authority: Authority,
    pub(super) incoming: mpsc::Receiver<Job>,
    pub(super) stopping: watch::Receiver<bool>,
    pub(super) acquiring: watch::Receiver<bool>,
}

impl Runner {
    pub(super) async fn run(mut self, plan: ConnectPlan, startup: OperationPermit) {
        if self.authority.actor(&self.entry.creator).is_err() || *self.stopping.borrow() {
            drop(startup);
            Registry::settled(&self.registry, &self.entry, Phase::Closed);
            return;
        }
        let phase = match plan {
            ConnectPlan::Tn5250(plan) => {
                let (transport, options) = *plan;
                self.run_5250(transport, options, startup).await
            }
            ConnectPlan::Tn3270(transport, options) => {
                self.run_native(native::connect_3270(transport, options), startup)
                    .await
            }
            ConnectPlan::Vt(transport, options) => {
                self.run_native(native::connect_vt(transport, options), startup)
                    .await
            }
        };
        Registry::settled(&self.registry, &self.entry, phase);
    }

    async fn run_5250(
        &mut self,
        transport: TransportConfig,
        options: DisplayOptions,
        startup: OperationPermit,
    ) -> Phase {
        let result = tokio::select! {
            biased;
            _ = stopping(&mut self.stopping) => None,
            _ = unclaimed(self.entry.claim_deadline, &mut self.acquiring) => {
                self.entry.signal_stop();
                None
            },
            result = DisplaySession::connect(&transport, options, SessionTiming::default()) => Some(result),
        };
        let mut session = match result {
            Some(Ok(session)) => {
                self.entry.state.lock().expect("registered terminal").phase =
                    Phase::Live(session.subscribe());
                session
            }
            other => {
                let phase = if other.is_some() {
                    Phase::Failed(None)
                } else {
                    Phase::Closed
                };
                drop(startup);
                return phase;
            }
        };
        drop(startup);
        let mut latest = session.subscribe();
        loop {
            let job = tokio::select! {
                biased;
                _ = stopping(&mut self.stopping) => break,
                _ = unclaimed(self.entry.claim_deadline, &mut self.acquiring) => {
                    self.entry.signal_stop();
                    break;
                },
                input = self.incoming.recv() => input,
                next = latest.changed() => {
                    if matches!(next, Some(SessionState::Live { .. })) {
                        continue;
                    }
                    break;
                },
            };
            let Some(job) = job else { break };
            if !self.apply_5250(&mut session, job).await {
                break;
            }
        }
        settle(&mut session).await;
        Phase::Closed
    }

    async fn apply_5250(&mut self, session: &mut DisplaySession, job: Job) -> bool {
        let Job {
            actor,
            expected,
            action,
            result,
            deadline,
        } = job;
        let (
            ExpectedVersion::Screen(NativeVersion::Tn5250(mut native)),
            SavedAction::Tn5250(actions),
        ) = (expected, action)
        else {
            self.finish_job(result, Mutation::new("rejected"));
            return true;
        };
        let mut mutation = Mutation {
            applied: 0,
            outcome: "accepted",
            aid: "none",
            next: None,
        };
        let mut running = true;
        for action in actions {
            if Instant::now() >= deadline {
                mutation.outcome = "interrupted";
                break;
            }
            let admission = StepAdmission {
                entry: self.entry.clone(),
                authority: self.authority.clone(),
                actor: actor.clone(),
                effect: Arc::new(Mutex::new(None)),
            };
            let gate = admission.clone();
            let Ok(command) = session.submit_guarded(native.clone(), action, move || gate.start())
            else {
                mutation.outcome = "interrupted";
                break;
            };
            let delivery = command.delivery();
            let outcome = until(deadline, &mut self.stopping, command.wait()).await;
            match outcome {
                Some(CommandOutcome::Applied(receipt)) => {
                    native = receipt.next_version;
                    match receipt.outcome {
                        None | Some(InputOutcome::Accepted) => mutation.applied += 1,
                        Some(InputOutcome::Ignored(_)) => mutation.outcome = "ignored",
                        Some(InputOutcome::Rejected(_)) => mutation.outcome = "rejected",
                    }
                    match receipt.aid {
                        AidReceipt::None => {}
                        AidReceipt::Flushed => mutation.aid = "flushed",
                        AidReceipt::Waiting(delivery) => {
                            // Keep both proofs pinned while the native worker owns a deferred write.
                            match until(deadline, &mut self.stopping, delivery.wait()).await {
                                Some(AidDelivery::Flushed) => mutation.aid = "flushed",
                                Some(AidDelivery::NotSent) => mutation.outcome = "interrupted",
                                Some(AidDelivery::PossiblySent) | None => {
                                    mutation.outcome = "interrupted";
                                    running = false;
                                }
                            }
                        }
                    }
                }
                Some(CommandOutcome::Refused(InteractionRefusal::StaleDisplay)) => {
                    mutation.outcome = "stale"
                }
                Some(CommandOutcome::Refused(InteractionRefusal::Display(_))) => {
                    mutation.outcome = "rejected"
                }
                Some(CommandOutcome::NotStarted) => mutation.outcome = "interrupted",
                Some(CommandOutcome::Interrupted | CommandOutcome::Failed(_)) | None => {
                    mutation.outcome = "interrupted";
                    running = false;
                }
            }
            if !running || matches!(session.state(), SessionState::Closed(_)) {
                // The operation permit is still owned here. Cancellation of the HTTP caller
                // cannot make the account updater mistake a stopped wait for a released socket.
                session.abort();
                session.wait_closed().await;
                mutation.aid = match delivery.latest() {
                    AidDelivery::NotSent => "none",
                    AidDelivery::PossiblySent => "unknown",
                    AidDelivery::Flushed => "flushed",
                };
                running = false;
            }
            drop(admission);
            if !running || mutation.outcome != "accepted" || mutation.aid != "none" {
                break;
            }
        }
        mutation.next = self
            .entry
            .current(Some(&NativeVersion::Tn5250(native)))
            .ok()
            .flatten()
            .and_then(|current| current.into_snapshot().ok());
        self.finish_job(result, mutation);
        running
    }

    pub(super) fn finish_job(&self, result: oneshot::Sender<Mutation>, mutation: Mutation) {
        self.entry.state.lock().expect("registered terminal").busy = None;
        let _ = result.send(mutation);
    }
}

#[derive(Clone)]
struct StepAdmission {
    entry: Arc<RegisteredTerminal>,
    authority: Authority,
    actor: Principal,
    effect: Arc<Mutex<Option<OperationPermit>>>,
}

impl StepAdmission {
    fn start(&self) -> bool {
        let Some(permit) = self.entry.admit_step(&self.authority, &self.actor) else {
            return false;
        };
        *self.effect.lock().expect("terminal effect") = Some(permit);
        true
    }
}

pub(super) async fn stopping(stop: &mut watch::Receiver<bool>) {
    let _ = stop.wait_for(|stop| *stop).await;
}

pub(super) async fn unclaimed(deadline: Instant, acquiring: &mut watch::Receiver<bool>) {
    if timeout_at(deadline, acquiring.wait_for(|claimed| *claimed))
        .await
        .is_ok()
        || *acquiring.borrow()
    {
        std::future::pending::<()>().await;
    }
}

async fn until<T>(
    deadline: Instant,
    stop: &mut watch::Receiver<bool>,
    operation: impl Future<Output = T>,
) -> Option<T> {
    tokio::select! {
        biased;
        _ = stopping(stop) => None,
        result = timeout_at(deadline, operation) => result.ok(),
    }
}

async fn settle(session: &mut DisplaySession) {
    if tokio::time::timeout(Duration::from_millis(100), session.close())
        .await
        .is_err()
    {
        session.abort();
        session.wait_closed().await;
    }
}
