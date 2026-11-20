use super::{Phase, RegisteredTerminal, Registry};
use crate::{
    authority::{Authority, OperationPermit, Principal},
    terminal::{DisplayOptions, Mutation, TransportConfig},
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
        interaction::{AidDelivery, AidReceipt, DisplayVersion, Interaction, InteractionRefusal},
    },
};

pub(super) struct Job {
    pub(super) actor: Principal,
    pub(super) native: DisplayVersion,
    pub(super) actions: Vec<Interaction>,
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
    pub(super) async fn run(
        mut self,
        transport: TransportConfig,
        options: DisplayOptions,
        startup: OperationPermit,
    ) {
        if self.authority.actor(&self.entry.creator).is_err() || *self.stopping.borrow() {
            drop(startup);
            Registry::settled(&self.registry, &self.entry, Phase::Closed);
            return;
        }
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
                    Phase::Failed
                } else {
                    Phase::Closed
                };
                drop(startup);
                Registry::settled(&self.registry, &self.entry, phase);
                return;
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
            if !self.apply(&mut session, job).await {
                break;
            }
        }
        settle(&mut session).await;
        Registry::settled(&self.registry, &self.entry, Phase::Closed);
    }

    async fn apply(&mut self, session: &mut DisplaySession, job: Job) -> bool {
        let Job {
            actor,
            mut native,
            actions,
            result,
            deadline,
        } = job;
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
            .publication(Some(&native))
            .ok()
            .flatten()
            .and_then(|current| current.into_snapshot().ok());
        self.entry.state.lock().expect("registered terminal").busy = None;
        let _ = result.send(mutation);
        running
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
        let state = self.entry.state.lock().expect("registered terminal");
        if state.closing || state.busy != Some(self.actor.grant()) {
            return false;
        }
        let Ok(permit) = self
            .authority
            .admit(&self.actor, Some(self.entry.creator()))
        else {
            return false;
        };
        *self.effect.lock().expect("terminal effect") = Some(permit);
        true
    }
}

async fn stopping(stop: &mut watch::Receiver<bool>) {
    let _ = stop.wait_for(|stop| *stop).await;
}

async fn unclaimed(deadline: Instant, acquiring: &mut watch::Receiver<bool>) {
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
