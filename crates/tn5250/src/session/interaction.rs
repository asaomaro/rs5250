//! Display tokens gate user actions; AID delivery follows the write that actually owns the effect.
use crate::datastream::{
    effects::PendingAidId,
    error::DisplayError,
    input::{InputAction, InputOutcome, draft::Draft},
};
use std::{
    fmt,
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
};
use tokio::{sync::oneshot, time::Instant};

/// A token is accepted only for the current writable publication on its original connection.
#[derive(Clone)]
pub struct DisplayVersion {
    pub(super) identity: Arc<()>,
    pub(super) generation: u64,
}
impl fmt::Debug for DisplayVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DisplayVersion { .. }")
    }
}
impl PartialEq for DisplayVersion {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.identity, &other.identity) && self.generation == other.generation
    }
}
impl Eq for DisplayVersion {}

/// Both input and message acknowledgement request a specific current publication.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Interaction {
    Input(InputAction),
    /// Own a complete draft until the actor validates its original publication and admission.
    CommitDraft(Arc<Draft>),
    AcknowledgeMessage,
}

/// A local refusal does not close a healthy connection and has no host-side effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InteractionRefusal {
    StaleDisplay,
    Display(DisplayError),
}

/// A successful flush only confirms local delivery to the transport.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AidDelivery {
    Flushed,
    NotSent,
    PossiblySent,
}

/// Observe the command's own AID independently of authorization or other reply writes.
#[derive(Clone, Default)]
pub struct CommandDelivery(Arc<AtomicU8>);

impl CommandDelivery {
    pub fn latest(&self) -> AidDelivery {
        match self.0.load(Ordering::Acquire) {
            2 => AidDelivery::Flushed,
            1 => AidDelivery::PossiblySent,
            _ => AidDelivery::NotSent,
        }
    }

    pub(super) fn record(&self, delivery: AidDelivery) {
        self.0.store(
            match delivery {
                AidDelivery::NotSent => 0,
                AidDelivery::PossiblySent => 1,
                AidDelivery::Flushed => 2,
            },
            Ordering::Release,
        );
    }
}

pub(super) type Admission = Arc<dyn Fn() -> bool + Send + Sync>;

#[derive(Clone)]
pub(super) struct InputGate {
    pub(super) admission: Option<Admission>,
    pub(super) delivery: CommandDelivery,
}

impl InputGate {
    pub(super) fn allowed(&self) -> bool {
        self.admission.as_ref().is_none_or(|admit| admit())
    }
}

/// Track the delivery of an AID accepted for transmission. A gesture awaiting an unlock or double-click expiry is still input state.
#[derive(Debug)]
pub enum AidReceipt {
    None,
    Flushed,
    Waiting(AidCompletion),
}

#[derive(Debug)]
pub struct AidCompletion(oneshot::Receiver<AidDelivery>);
impl AidCompletion {
    /// This handle is one-shot. Dropping it does not retract a previously admitted action.
    pub async fn wait(self) -> AidDelivery {
        self.0.await.unwrap_or(AidDelivery::PossiblySent)
    }

    pub(super) fn after_publication(self) -> (Self, AidPublication) {
        let (send, receive) = oneshot::channel();
        (
            Self(receive),
            AidPublication {
                upstream: self.0,
                result: Some(send),
            },
        )
    }
}

/// The actor releases its one pending completion after publishing the batch or terminal state.
pub(super) struct AidPublication {
    upstream: oneshot::Receiver<AidDelivery>,
    result: Option<oneshot::Sender<AidDelivery>>,
}
impl AidPublication {
    pub(super) fn release_ready(&mut self) -> bool {
        let delivery = match self.upstream.try_recv() {
            Ok(delivery) => delivery,
            Err(oneshot::error::TryRecvError::Empty) => return false,
            Err(oneshot::error::TryRecvError::Closed) => AidDelivery::PossiblySent,
        };
        if let Some(result) = self.result.take() {
            let _ = result.send(delivery);
        }
        true
    }
}

/// An accepted action returns its associated AID information separately from the screen.
#[derive(Debug)]
pub struct InteractionReceipt {
    pub outcome: Option<InputOutcome>,
    pub aid: AidReceipt,
    /// Continue a sequence using exactly the publication produced by this action.
    pub next_version: DisplayVersion,
}

pub(super) struct PendingAid {
    pub id: PendingAidId,
    pub deadline: Instant,
    result: Option<oneshot::Sender<AidDelivery>>,
    delivery: AidDelivery,
    pub(super) gate: Option<InputGate>,
}
impl PendingAid {
    pub fn new(
        id: PendingAidId,
        deadline: Instant,
        gate: Option<InputGate>,
    ) -> (Self, AidCompletion) {
        let (send, receive) = oneshot::channel();
        (
            Self {
                id,
                deadline,
                result: Some(send),
                delivery: AidDelivery::NotSent,
                gate,
            },
            AidCompletion(receive),
        )
    }

    pub fn begin_write(&mut self) {
        self.delivery = AidDelivery::PossiblySent;
    }

    pub fn finish(mut self, delivery: AidDelivery) {
        self.delivery = delivery;
    }
}
impl Drop for PendingAid {
    fn drop(&mut self) {
        if let Some(result) = self.result.take() {
            let _ = result.send(self.delivery);
        }
    }
}
