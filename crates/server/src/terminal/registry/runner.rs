use super::{
    AssociationIssue, ExpectedVersion, NativeVersion, Phase, PrinterAssociation,
    RegisteredTerminal, Registry, native,
};
use crate::{
    authority::{Authority, OperationPermit, Principal},
    printer,
    terminal::{
        ConnectPlan, DisplayOptions, FailedConnection, Mutation, SavedAction, TransportConfig,
    },
};
use std::{
    sync::{Arc, Mutex, Weak},
    time::Duration,
};
use tokio::{
    sync::{mpsc, oneshot, watch},
    time::{Instant, sleep_until, timeout_at},
};
use ts5250_tn5250::{
    datastream::input::InputOutcome,
    session::{
        client::{CommandOutcome, DisplaySession, SessionState, SessionTiming},
        conversation::Presentation,
        interaction::{AidDelivery, AidReceipt, InteractionRefusal},
    },
};

const ASSOCIATED_DEVICE_WAIT: Duration = Duration::from_secs(10);

fn associated_failure() -> Phase {
    Phase::Failed(Some(FailedConnection::AssociatedPrinter))
}

pub(super) struct Job {
    pub(super) actor: Principal,
    pub(super) expected: ExpectedVersion,
    pub(super) action: SavedAction,
    pub(super) result: oneshot::Sender<Mutation>,
    pub(super) deadline: Instant,
}

pub(super) struct Runner {
    pub(super) registry: Weak<Registry>,
    pub(super) printers: Arc<printer::Registry>,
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
                let (transport, options, associated) = *plan;
                match associated {
                    Some(prepared) => {
                        self.run_associated(transport, options, startup, prepared)
                            .await
                    }
                    None => self.run_5250(transport, options, startup, None).await,
                }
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

    async fn run_associated(
        &mut self,
        transport: TransportConfig,
        mut options: DisplayOptions,
        startup: OperationPermit,
        prepared: printer::Prepared,
    ) -> Phase {
        let printer =
            match self
                .printers
                .attach(self.authority.clone(), self.entry.creator.clone(), prepared)
            {
                Ok(printer) => printer,
                // Authorization loss must never fall back to opening the display session.
                Err(printer::Error::Access(_)) => {
                    drop(startup);
                    return Phase::Closed;
                }
                Err(_) => {
                    self.record_association_issue(AssociationIssue::Failed);
                    return self.run_5250(transport, options, startup, None).await;
                }
            };
        // ACS AssociatedPrinterSession5250 waits up to its timer for the printer workstation name,
        // then falls back to starting the display session without IBMASSOCPRT on timeout/failure.
        enum DeviceWait {
            Cancelled,
            Ready(crate::settings::AssociatedDeviceName),
            Issue(AssociationIssue),
        }
        let deadline = Instant::now() + ASSOCIATED_DEVICE_WAIT;
        let outcome = tokio::select! {
            biased;
            _ = stopping(&mut self.stopping) => DeviceWait::Cancelled,
            _ = unclaimed(self.entry.claim_deadline, &mut self.acquiring) => {
                self.entry.signal_stop();
                DeviceWait::Cancelled
            },
            result = before_deadline(printer.device(), deadline) => match result {
                Some(Ok(name)) => DeviceWait::Ready(name),
                Some(Err(_)) => DeviceWait::Issue(AssociationIssue::Failed),
                None => DeviceWait::Issue(AssociationIssue::Timeout),
            },
        };
        match outcome {
            DeviceWait::Ready(name) => {
                options.associated_printer = Some(name.as_str().encode_utf16().collect());
                let phase = self
                    .run_5250(transport, options, startup, Some(&printer))
                    .await;
                printer.close().await;
                phase
            }
            DeviceWait::Issue(issue) => {
                printer.close().await;
                self.record_association_issue(issue);
                self.run_5250(transport, options, startup, None).await
            }
            DeviceWait::Cancelled => {
                drop(startup);
                printer.close().await;
                Phase::Closed
            }
        }
    }

    fn record_association_issue(&self, issue: AssociationIssue) {
        self.entry
            .state
            .lock()
            .expect("registered terminal")
            .association = PrinterAssociation::Unavailable(issue);
    }

    async fn run_5250(
        &mut self,
        transport: TransportConfig,
        options: DisplayOptions,
        startup: OperationPermit,
        printer: Option<&printer::AssociatedUse>,
    ) -> Phase {
        let result = tokio::select! {
            biased;
            _ = stopping(&mut self.stopping) => None,
            _ = unclaimed(self.entry.claim_deadline, &mut self.acquiring) => {
                self.entry.signal_stop();
                None
            },
            _ = association_lost(printer) => return associated_failure(),
            result = DisplaySession::connect(&transport, options, SessionTiming::default()) => Some(result),
        };
        let mut session = match result {
            Some(Ok(session)) => session,
            Some(Err(err)) => {
                use ts5250_tn5250::session::{
                    conversation::ConversationError, transport::TransportPhase,
                };
                let reason = match err {
                    ConversationError::Transport(t) if t.phase == TransportPhase::Tls => {
                        FailedConnection::Tls
                    }
                    ConversationError::Transport(_) => FailedConnection::Connect,
                    ConversationError::DeviceInUse
                    | ConversationError::StartupRejected
                    | ConversationError::InvalidStartup
                    | ConversationError::Authentication(_) => FailedConnection::Negotiation,
                    ConversationError::Wire
                    | ConversationError::Display(_)
                    | ConversationError::IncompleteWire => FailedConnection::Protocol,
                    _ => FailedConnection::Communication,
                };
                drop(startup);
                return Phase::Failed(Some(reason));
            }
            None => {
                drop(startup);
                return Phase::Closed;
            }
        };
        if let Some(printer) = printer {
            if let Err(phase) = self.establish_associated(&session, printer).await {
                session.abort();
                session.wait_closed().await;
                return phase;
            }
        } else {
            self.publish_live(&session);
        }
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
                    match next {
                        Some(SessionState::Live { .. }) => {
                            self.entry.notify_update();
                            continue;
                        }
                        Some(SessionState::Closed(end)) => {
                            if let ts5250_tn5250::session::client::SessionEnd::Failure(err) = end {
                                eprintln!("[rs5250] 5250 session failed: {err:?}");
                            }
                            self.entry.notify_update();
                            break;
                        }
                        None => {
                            self.entry.notify_update();
                            break;
                        }
                    }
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

    fn publish_live(&self, session: &DisplaySession) {
        self.entry.state.lock().expect("registered terminal").phase =
            Phase::Live(session.subscribe());
        self.entry.notify_update();
    }

    async fn establish_associated(
        &mut self,
        session: &DisplaySession,
        printer: &printer::AssociatedUse,
    ) -> Result<(), Phase> {
        let mut updates = session.subscribe();
        let opened = async {
            loop {
                match updates.latest() {
                    SessionState::Live {
                        presentation: Presentation::Display,
                        ..
                    } => return true,
                    SessionState::Closed(_) => return false,
                    _ => {}
                }
                if updates.changed().await.is_none() {
                    return false;
                }
            }
        };
        tokio::select! {
            biased;
            _ = stopping(&mut self.stopping) => Err(Phase::Closed),
            _ = unclaimed(self.entry.claim_deadline, &mut self.acquiring) => {
                self.entry.signal_stop();
                Err(Phase::Closed)
            }
            _ = printer.lost() => Err(associated_failure()),
            established = opened => {
                if !established { return Err(Phase::Failed(None)); }
                // The HTTP handoff takes the same display-to-printer lock order.
                let mut state = self.entry.state.lock().expect("registered terminal");
                if state.closing { return Err(Phase::Closed); }
                if !printer.can_establish_display() { return Err(associated_failure()); }
                state.association = PrinterAssociation::Linked(printer.weak_entry());
                state.phase = Phase::Live(session.subscribe());
                self.entry.notify_update();
                Ok(())
            }
        }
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

async fn association_lost(printer: Option<&printer::AssociatedUse>) {
    match printer {
        Some(printer) => printer.lost().await,
        None => std::future::pending().await,
    }
}

async fn before_deadline<T>(ready: impl Future<Output = T>, deadline: Instant) -> Option<T> {
    tokio::select! {
        biased;
        _ = sleep_until(deadline) => None,
        value = ready => (Instant::now() < deadline).then_some(value),
    }
}

#[cfg(test)]
#[tokio::test(start_paused = true)]
async fn association_deadline_wins_against_a_simultaneously_ready_device() {
    let deadline = Instant::now() + Duration::from_secs(10);
    assert_eq!(
        before_deadline(std::future::ready("DEVICE"), deadline).await,
        Some("DEVICE")
    );
    tokio::time::advance(Duration::from_secs(10)).await;
    assert_eq!(
        before_deadline(std::future::ready("DEVICE"), deadline).await,
        None
    );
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
