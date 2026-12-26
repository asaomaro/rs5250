//! The native owner is the last gate before an EOJ judgment becomes a wire effect.
use super::{Entry, Error, Phase, State};
use crate::authority::{Authority, OperationPermit, Principal};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::oneshot;
use ts5250_tn5250::printer::client::{
    PrinterDecision, PrinterDecisionOutcome, PrinterOutputToken, PrinterReplyDelivery,
    PrinterSession,
};

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Choice {
    Written,
    Cancel,
}

impl From<Choice> for PrinterDecision {
    fn from(value: Choice) -> Self {
        match value {
            Choice::Written => Self::Written,
            Choice::Cancel => Self::Cancel,
        }
    }
}

#[derive(Clone, Copy, Serialize)]
pub(crate) struct Receipt {
    job: u64,
    decision: Option<Choice>,
    accepted: bool,
    delivery: &'static str,
}

impl Receipt {
    pub(super) fn unsent(job: u64) -> Self {
        Self {
            job,
            decision: None,
            accepted: false,
            delivery: "not_sent",
        }
    }

    pub(crate) fn accepted(&self) -> bool {
        self.accepted
    }
}

pub(super) struct Request {
    job: u64,
    choice: Choice,
    token: PrinterOutputToken,
    actor: Principal,
    response: oneshot::Sender<Receipt>,
}

impl Request {
    pub(super) fn reject(self) {
        let _ = self.response.send(Receipt::unsent(self.job));
    }
}

impl Entry {
    pub(crate) fn enqueue(
        &self,
        authority: &Authority,
        actor: Principal,
        job: u64,
        choice: Choice,
    ) -> Result<oneshot::Receiver<Receipt>, Error> {
        let mut state = self.state.lock().map_err(|_| Error::Unavailable)?;
        if state.closing || state.hidden || !*self.claimed.borrow() {
            return Err(Error::Missing);
        }
        if state.busy.is_some() {
            return Err(Error::Busy);
        }
        let token = state
            .reports
            .iter()
            .find(|report| report.summary.id == job)
            .ok_or(Error::Missing)?
            .token
            .clone()
            .ok_or(Error::Stale)?;
        let _authorized = authority.admit(&actor, Some(self.creator()))?;
        let (response, receiver) = oneshot::channel();
        let grant = actor.grant();
        self.decisions
            .try_send(Request {
                job,
                choice,
                token,
                actor,
                response,
            })
            .map_err(|_| Error::Unavailable)?;
        state.busy = Some(grant);
        Ok(receiver)
    }

    fn admit_decision(
        &self,
        authority: &Authority,
        actor: &Principal,
        job: u64,
    ) -> Option<OperationPermit> {
        let mut state = self.state.lock().ok()?;
        if state.closing || state.busy != Some(actor.grant()) || state.held_job != Some(job) {
            return None;
        }
        let permit = authority.admit(actor, Some(self.creator())).ok()?;
        state.phase = Phase::ResolvingOutput;
        Some(permit)
    }

    pub(super) async fn decide(
        self: &Arc<Self>,
        authority: &Authority,
        session: &mut PrinterSession,
        request: Request,
    ) {
        let Request {
            job,
            choice,
            token,
            actor,
            response,
        } = request;
        let receipt = self
            .submit_decision(authority, session, job, choice, token, actor)
            .await;
        let _ = response.send(receipt);
    }

    pub(super) async fn auto_decide(
        self: &Arc<Self>,
        authority: &Authority,
        session: &mut PrinterSession,
        job: u64,
        token: PrinterOutputToken,
        choice: Choice,
    ) {
        let actor = self.creator.clone();
        let _ = self
            .submit_decision(authority, session, job, choice, token, actor)
            .await;
    }

    async fn submit_decision(
        self: &Arc<Self>,
        authority: &Authority,
        session: &mut PrinterSession,
        job: u64,
        choice: Choice,
        token: PrinterOutputToken,
        actor: Principal,
    ) -> Receipt {
        let entry = self.clone();
        let authority = authority.clone();
        let queued = session.submit_guarded(token, choice.into(), move || {
            entry.admit_decision(&authority, &actor, job)
        });
        let outcome = match queued {
            Ok(pending) => {
                let mut stopping = self.stop.subscribe();
                let delivered = pending.wait();
                tokio::pin!(delivered);
                tokio::select! {
                    biased;
                    _ = async { let _ = stopping.wait_for(|stop| *stop).await; } => {
                        // Closing settles any partial wire send before the owned receipt is returned.
                        session.close().await;
                        delivered.await
                    },
                    outcome = &mut delivered => outcome,
                }
            }
            Err(_) => PrinterDecisionOutcome::NotAccepted,
        };
        let receipt = match outcome {
            PrinterDecisionOutcome::NotAccepted => Receipt::unsent(job),
            PrinterDecisionOutcome::Accepted { delivery, .. } => Receipt {
                job,
                decision: Some(choice),
                accepted: true,
                delivery: match delivery {
                    PrinterReplyDelivery::NotSent => "not_sent",
                    PrinterReplyDelivery::PossiblySent => "unknown",
                    PrinterReplyDelivery::Flushed => "flushed",
                },
            },
        };
        if let Ok(mut state) = self.state.lock() {
            state.finish_decision(receipt);
        }
        receipt
    }
}

impl State {
    fn finish_decision(&mut self, receipt: Receipt) {
        self.busy = None;
        let Some(decision) = receipt.decision else {
            return;
        };
        self.held_job = None;
        self.last_decision = Some(receipt);
        if let Some(report) = self
            .reports
            .iter_mut()
            .find(|report| report.summary.id == receipt.job)
        {
            report.summary.judgment = match decision {
                Choice::Written => "written",
                Choice::Cancel => {
                    self.bytes -= report.bytes();
                    report.artifact = None;
                    report.pdf = None;
                    report.pages = None;
                    report.summary.available = false;
                    "cancelled"
                }
            };
            report.token = None;
        }
    }
}
