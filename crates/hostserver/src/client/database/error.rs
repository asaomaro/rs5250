//! SQL meaning, request delivery, conversation lifetime and cleanup are independent observations.
use crate::{
    client::{ClientError, ClientErrorKind, Delivery, Phase},
    database::{diagnostic::DiagnosticReply, error::DatabaseErrorKind},
};
use std::{error::Error, fmt};

/// A fixed classification never includes host text, SQL or a lower-level error cause.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DatabaseFailureCause {
    Local(DatabaseErrorKind),
    Transport(ClientErrorKind),
    SqlRejected,
    UnsupportedNegotiation,
    UnclassifiedSql,
}
/// Delivery describes the most recent request at this stage, independently of earlier successes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DatabaseStage {
    Initialize,
    SetAttributes,
    RetrieveAttributes,
    PrepareInput,
    CreateRpb,
    Prepare,
    CreateInputLob,
    LobLength,
    LobRead,
    LobWrite,
    LobWriteLength,
    LobFree,
    LobTextOpen,
    LobTextDecode,
    Commit,
    Rollback,
    CancelAuthority,
    CancelControl,
    CancelSetup,
    CancelRequest,
    ExecuteInput,
    Descriptor,
    Execute,
    FirstResult,
    FetchInput,
    Fetch,
    NextResult,
    CleanupInput,
    CloseCursor,
    CloseDescriptor,
    DeleteParameterBlock,
    DeleteStoredResults,
    LocalClose,
}
/// Local validation can preserve a ready SQL conversation; transport uncertainty closes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConversationState {
    Ready,
    Closed,
}
/// Business completion is separate from receipt of transport bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BusinessCompletion {
    NotStarted,
    Unknown,
    Rejected,
    Completed,
}
/// A local close does not establish that remote resources were deleted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteCleanup {
    NotAttempted,
    Unknown,
    Acknowledged,
}
/// Local socket closure and remote cleanup can both be reported without concealing uncertainty.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CleanupOutcome {
    local_closed: bool,
    remote: RemoteCleanup,
}
impl CleanupOutcome {
    /// Inspect whether this owner has locally closed its socket.
    pub const fn local_closed(self) -> bool {
        self.local_closed
    }
    /// Inspect independent knowledge about remote resource cleanup.
    pub const fn remote(self) -> RemoteCleanup {
        self.remote
    }
}
enum FailureEvidence {
    None,
    Diagnostics(DiagnosticReply),
    Uninterpreted(crate::database::wire::ReplyEnvelope),
}
/// An SQL operation failure owns optional charged diagnostics, exposed only by an explicit borrow.
pub struct DatabaseFailure {
    cause: DatabaseFailureCause,
    phase: Phase,
    stage: DatabaseStage,
    delivery: Delivery,
    completion: BusinessCompletion,
    completed_exchanges: u32,
    cleanup: CleanupOutcome,
    state: ConversationState,
    evidence: FailureEvidence,
}
impl DatabaseFailure {
    /// Inspect a fixed local classification separately from any host diagnostics.
    pub const fn cause(&self) -> DatabaseFailureCause {
        self.cause
    }
    /// Inspect the failing operation phase.
    pub const fn phase(&self) -> Phase {
        self.phase
    }
    /// Inspect which request failed, including a failure after an earlier successful exchange.
    pub const fn stage(&self) -> DatabaseStage {
        self.stage
    }
    /// Inspect conservative delivery of the most recent request only.
    pub const fn delivery(&self) -> Delivery {
        self.delivery
    }
    /// Inspect the independent business completion observation.
    pub const fn completion(&self) -> BusinessCompletion {
        self.completion
    }
    /// Inspect earlier exchanges whose replies were completely validated.
    pub const fn completed_exchanges(&self) -> u32 {
        self.completed_exchanges
    }
    /// Inspect conversation availability independently of local input or SQL business outcome.
    pub const fn connection_state(&self) -> ConversationState {
        self.state
    }
    /// Inspect local and remote cleanup independently.
    pub const fn cleanup(&self) -> CleanupOutcome {
        self.cleanup
    }
    /// Explicitly borrow the charged host diagnostics without implicit text formatting.
    pub fn diagnostics(&self) -> Option<&DiagnosticReply> {
        match &self.evidence {
            FailureEvidence::Diagnostics(value) => Some(value),
            _ => None,
        }
    }
    /// Borrow a structurally validated envelope whose diagnostic codec or typed meaning is unconfirmed.
    pub fn uninterpreted_reply(&self) -> Option<&crate::database::wire::ReplyEnvelope> {
        match &self.evidence {
            FailureEvidence::Uninterpreted(value) => Some(value),
            _ => None,
        }
    }
    /// Preserve charged raw evidence when server attributes cannot establish a diagnostic codec.
    pub(super) fn with_uninterpreted(
        mut self,
        reply: crate::database::wire::ReplyEnvelope,
    ) -> Self {
        self.evidence = FailureEvidence::Uninterpreted(reply);
        self
    }
    /// Return an already admitted reply owner after closed finalization without another retention lease.
    pub(super) fn with_diagnostics(mut self, diagnostics: Option<DiagnosticReply>) -> Self {
        self.evidence = diagnostics
            .map(FailureEvidence::Diagnostics)
            .unwrap_or(FailureEvidence::None);
        self
    }
    /// A later cursor-open request cannot erase established SQL completion.
    pub(super) fn with_completion(mut self, completion: BusinessCompletion) -> Self {
        self.completion = completion;
        self
    }
    /// The consuming caller closes its owned conversation before exposing this failure.
    pub(super) fn closed(
        cause: DatabaseFailureCause,
        phase: Phase,
        stage: DatabaseStage,
        delivery: Delivery,
        completion: BusinessCompletion,
        completed_exchanges: u32,
        diagnostics: Option<DiagnosticReply>,
    ) -> Self {
        Self {
            cause,
            phase,
            stage,
            delivery,
            completion,
            completed_exchanges,
            state: ConversationState::Closed,
            cleanup: CleanupOutcome {
                local_closed: true,
                remote: RemoteCleanup::Unknown,
            },
            evidence: diagnostics
                .map(FailureEvidence::Diagnostics)
                .unwrap_or(FailureEvidence::None),
        }
    }
    /// A proven local refusal leaves no reserved resource and performs no remote cleanup.
    pub(super) fn input(kind: DatabaseErrorKind) -> Self {
        Self::ready_input(
            DatabaseFailureCause::Local(kind),
            DatabaseStage::PrepareInput,
        )
    }
    pub(super) fn ready_input(cause: DatabaseFailureCause, stage: DatabaseStage) -> Self {
        let mut failure = Self::closed(
            cause,
            Phase::DatabaseExchange,
            stage,
            Delivery::NotSent,
            BusinessCompletion::NotStarted,
            0,
            None,
        );
        failure.state = ConversationState::Ready;
        failure.cleanup = CleanupOutcome {
            local_closed: false,
            remote: RemoteCleanup::NotAttempted,
        };
        failure
    }
    /// A validated raw read can complete even when producing a typed value fails locally.
    pub(super) fn ready_reply(
        cause: DatabaseFailureCause,
        stage: DatabaseStage,
        diagnostics: DiagnosticReply,
    ) -> Self {
        let mut failure = Self::ready_input(cause, stage);
        failure.delivery = Delivery::ReplyReceived;
        failure.completion = BusinessCompletion::Completed;
        failure.completed_exchanges = 1;
        failure.with_diagnostics(Some(diagnostics))
    }
    /// A local execution refusal has no reserved owner or wire attempt.
    pub(super) fn execute_input(kind: DatabaseErrorKind) -> Self {
        let mut failure = Self::input(kind);
        failure.stage = DatabaseStage::ExecuteInput;
        failure
    }
    /// Local cursor admission refuses input before any resource or transport transition.
    pub(super) fn cursor_input(kind: DatabaseErrorKind, stage: DatabaseStage) -> Self {
        let mut failure = Self::input(kind);
        failure.stage = stage;
        failure
    }
    /// Preserve the last request's transport observation without upgrading from earlier replies.
    pub(super) fn transport(
        error: ClientError,
        stage: DatabaseStage,
        completed_exchanges: u32,
    ) -> Self {
        let completion = if error.delivery() == Delivery::NotSent {
            BusinessCompletion::NotStarted
        } else {
            BusinessCompletion::Unknown
        };
        Self::closed(
            DatabaseFailureCause::Transport(error.kind()),
            error.phase(),
            stage,
            error.delivery(),
            completion,
            completed_exchanges,
            None,
        )
    }
}
impl fmt::Debug for DatabaseFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DatabaseFailure")
            .field("cause", &self.cause)
            .field("phase", &self.phase)
            .field("stage", &self.stage)
            .field("delivery", &self.delivery)
            .field("completion", &self.completion)
            .field("completed_exchanges", &self.completed_exchanges)
            .field("cleanup", &self.cleanup)
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}
impl fmt::Display for DatabaseFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}
impl Error for DatabaseFailure {}
