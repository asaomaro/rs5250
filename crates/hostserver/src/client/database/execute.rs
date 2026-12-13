//! Execution owns its reserved counter from synchronous admission through the final reply.
//! AS400JDBCStatement.commonExecute, PreparedStatementImpl.commonExecuteBefore and JDCursor.openDescribe
//! supply wire facts (20261117-native-hostserver-database research F65). The native Pending owner
//! implements child 03-statement-client D26/D29: any wire attempt fences abandoned resources and
//! closes the actual socket, while an unrun reservation uses only prepaid local rollback.
use super::{
    BusinessCompletion, Database, DatabaseFailure, DatabaseFailureCause, DatabaseOptions,
    DatabaseStage, Deadline, ExecutionToken, ResultToken, StatementToken,
    exchange::{self, StatementReplyPolicy},
    local_failure,
    registry::{RegistryOperation, ReservationDisposition, ReservedExecutionGuard, Resources},
};
use crate::{
    client::{
        Delivery, Phase,
        connection::{Exchange, FramedConnection},
    },
    database::{
        binding::{Binding, BindingInput, BindingPlan, ParameterShape},
        cell::{RawBackingKind, RawRegion, RawRegionBuilder},
        diagnostic::{DiagnosticRef, DiagnosticReply, SqlcaShape},
        error::{DatabaseErrorKind as Kind, Result},
        format::{
            DescriptorRole, MarkerDirection, MetadataContext, MetadataRecordRef, MetadataReply,
            TemporalPolicy,
        },
        limits::{OperationWork, RetainedLedger, RetentionLease, WorkBudget},
        request::{OpenAttributes, StatementKind, StatementRequest, StatementTarget},
        row::{RowBatch, RowCellRef},
        wire::OwnedRequest,
    },
};
use std::{fmt, mem::size_of};

/// An exact update count is distinguished from absent or negative host evidence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateCount {
    Known(u64),
    Unknown,
}
/// The host's current result and advertised total are independent of the caller's SQL kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExecutionOutcome {
    Results { advertised: Option<u64> },
    Update(UpdateCount),
    NoResult,
}
/// Known cursor attributes preserve absence separately from false; the complete CP stays in diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CursorAttributes {
    pub holdable: bool,
    pub scrollable: bool,
    pub updatable: bool,
    pub sensitive: bool,
    pub isolation: u8,
}
/// Outputs use their original zero-based marker ordinals and directions, including gaps for inputs.
pub struct OutputParameters {
    directions: RawRegion,
    rows: RowBatch,
}
impl OutputParameters {
    /// Inspect the original direction; input echoes never become output parameters.
    pub fn direction(&self, ordinal: usize) -> Option<MarkerDirection> {
        match *self.directions.expose().get(ordinal)? & 3 {
            1 => Some(MarkerDirection::Output),
            2 => Some(MarkerDirection::InputOutput),
            _ => None,
        }
    }
    /// Borrow a scalar, NULL, mapping-error or unsupported cell at its actual marker ordinal.
    pub fn cell(&self, ordinal: usize) -> Option<&crate::database::cell::SqlCell> {
        self.direction(ordinal)?;
        match self.rows.row(0)?.cell(ordinal)? {
            RowCellRef::Scalar(cell) => Some(cell),
            _ => None,
        }
    }
    /// Borrow the complete, paid output envelope explicitly.
    pub fn envelope(&self) -> &crate::database::wire::ReplyEnvelope {
        self.rows.envelope()
    }
}
/// Evidence acquired before completion, retained even if a later exchange closes the conversation.
pub struct PartialExecution {
    descriptor: Option<DiagnosticReply>,
    execution: Option<DiagnosticReply>,
    first_result: Option<DiagnosticReply>,
    outputs: Option<OutputParameters>,
    metadata: Option<MetadataReply>,
    outcome: Option<ExecutionOutcome>,
    cursor: Option<CursorAttributes>,
    completion: BusinessCompletion,
    _lease: RetentionLease,
}
impl PartialExecution {
    /// Inspect the independently completed descriptor acknowledgement.
    pub fn descriptor_diagnostics(&self) -> Option<&DiagnosticReply> {
        self.descriptor.as_ref()
    }
    /// Inspect the execution reply, preserving its actual class, return code and ordered SQLCAs.
    pub fn diagnostics(&self) -> Option<&DiagnosticReply> {
        self.execution.as_ref()
    }
    /// Inspect the distinct CALL first-result-open reply.
    pub fn first_result_diagnostics(&self) -> Option<&DiagnosticReply> {
        self.first_result.as_ref()
    }
    /// Borrow safely decoded output parameters even after a later failure.
    pub fn outputs(&self) -> Option<&OutputParameters> {
        self.outputs.as_ref()
    }
    /// Inspect SQL completion independently of a later cursor-open failure.
    pub const fn completion(&self) -> BusinessCompletion {
        self.completion
    }
    /// Inspect host evidence without inferring a result from the declared SQL kind.
    pub const fn outcome(&self) -> Option<ExecutionOutcome> {
        self.outcome
    }
    /// Inspect known cursor attributes; an empty cursor CP retains no guessed flags.
    pub const fn cursor_attributes(&self) -> Option<CursorAttributes> {
        self.cursor
    }
    /// Borrow metadata retained by a failed operation before it could be installed.
    pub fn metadata(&self) -> Option<&MetadataReply> {
        self.metadata.as_ref()
    }
}
/// A successful execution owns only live resource capabilities; result-less success is locally settled.
pub struct Execution {
    token: Option<ExecutionToken>,
    current: Option<ResultToken>,
    evidence: PartialExecution,
    _lease: RetentionLease,
}
impl Execution {
    /// A token exists while a cursor or pending advertised results remain.
    pub fn token(&self) -> Option<&ExecutionToken> {
        self.token.as_ref()
    }
    /// Borrow the current cursor capability without exposing its wire identifier.
    pub fn current_result(&self) -> Option<&ResultToken> {
        self.current.as_ref()
    }
    /// Borrow all acquired execution evidence.
    pub fn evidence(&self) -> &PartialExecution {
        &self.evidence
    }
    /// Inspect the validated business outcome.
    pub fn outcome(&self) -> ExecutionOutcome {
        self.evidence
            .outcome
            .expect("successful execution establishes an outcome")
    }
}
/// A fixed failure classification and independently retained partial execution evidence.
pub struct ExecutionFailure {
    failure: DatabaseFailure,
    partial: PartialExecution,
    _lease: RetentionLease,
}
impl ExecutionFailure {
    /// Inspect the fixed failure and last request delivery.
    pub fn failure(&self) -> &DatabaseFailure {
        &self.failure
    }
    /// Borrow completed exchanges and safe output evidence explicitly.
    pub fn partial(&self) -> &PartialExecution {
        &self.partial
    }
    pub(super) fn into_failure(self) -> DatabaseFailure {
        self.failure
    }
}
macro_rules! redacted { ($($ty:ty),*) => { $(impl fmt::Debug for $ty { fn fmt(&self, f:&mut fmt::Formatter<'_>)->fmt::Result { f.write_str(concat!(stringify!($ty), " { redacted }")) } })* }; }
redacted!(
    OutputParameters,
    PartialExecution,
    Execution,
    ExecutionFailure,
    PendingOperation<'_>
);
impl fmt::Display for ExecutionFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.failure, f)
    }
}
impl std::error::Error for ExecutionFailure {}

struct PreparedExecution {
    descriptor: Option<OwnedRequest>,
    execute: OwnedRequest,
    first_result: Option<OwnedRequest>,
    directions: RawRegionBuilder,
    prepared_columns: Option<usize>,
    kind: StatementKind,
    evidence: PartialExecution,
    _lease: RetentionLease,
}

/// Input marker values for a statement that uses a checked locator capability.
#[derive(Clone, Copy)]
pub enum StatementBinding<'a> {
    Scalar(Binding<'a>),
    InputLob(&'a super::InputLobToken),
}

#[derive(Clone, Copy)]
enum Bindings<'a> {
    Scalar(&'a [Binding<'a>]),
    WithLobs(&'a [StatementBinding<'a>]),
}

impl Bindings<'_> {
    fn len(self) -> usize {
        match self {
            Self::Scalar(bindings) => bindings.len(),
            Self::WithLobs(bindings) => bindings.len(),
        }
    }
}
/// A synchronous, fully encoded operation. Drop before run rolls back only its local reservation.
/// A started future owns the socket lease across every suspension and closes on abandonment.
pub struct PendingOperation<'db> {
    epoch: Option<super::gate::OperationEpochGuard>,
    framed: &'db mut FramedConnection,
    guard: Option<ReservedExecutionGuard<'db>>,
    session: &'db mut WorkBudget,
    ledger: &'db RetainedLedger,
    options: &'db DatabaseOptions,
    manual_transaction_active: &'db mut bool,
    server_ccsid: u16,
    prepared: Option<PreparedExecution>,
    active: bool,
}
impl Drop for PendingOperation<'_> {
    fn drop(&mut self) {
        drop(self.epoch.take());
        let close_required = self
            .guard
            .take()
            .is_some_and(|guard| guard.abandon() == ReservationDisposition::ClosedRequired);
        if self.active || close_required {
            self.framed.abort();
        }
    }
}
impl Database {
    /// Validate the exact marker count, typed values, resource owner and every outgoing frame before I/O.
    pub fn start_execute<'db>(
        &'db mut self,
        statement: &StatementToken,
        bindings: &[Binding<'_>],
    ) -> std::result::Result<PendingOperation<'db>, DatabaseFailure> {
        self.start_execute_bindings(statement, Bindings::Scalar(bindings))
    }

    /// Prepare typed scalar and locator inputs under the same operation budget and statement.
    pub fn start_execute_with_lobs<'db>(
        &'db mut self,
        statement: &StatementToken,
        bindings: &[StatementBinding<'_>],
    ) -> std::result::Result<PendingOperation<'db>, DatabaseFailure> {
        self.start_execute_bindings(statement, Bindings::WithLobs(bindings))
    }

    fn start_execute_bindings<'db>(
        &'db mut self,
        statement: &StatementToken,
        bindings: Bindings<'_>,
    ) -> std::result::Result<PendingOperation<'db>, DatabaseFailure> {
        self.ensure_available(DatabaseStage::ExecuteInput)?;
        let Self {
            cancel_target,
            framed,
            registry,
            session,
            attributes,
            ledger,
            options,
            manual_transaction_active,
            ..
        } = self;
        let attributes = attributes
            .record(0)
            .expect("open establishes final attributes");
        let server_ccsid = attributes.server_ccsid();
        let version = attributes.vrm();
        let cursor_attributes =
            (version.version, version.release, version.modification) >= (6, 1, 0);
        let admission =
            registry.reserve_pending_execution(session, statement, |resources, operation| {
                let prepared = preflight(
                    resources,
                    operation,
                    statement,
                    bindings,
                    cursor_attributes,
                    ledger,
                    options,
                )?;
                let epoch = cancel_target
                    .as_ref()
                    .map(|target| target.reserve(ledger, operation.work()))
                    .transpose()?;
                Ok((prepared, epoch))
            });
        let (guard, (prepared, epoch)) = match admission {
            Ok(value) => value,
            Err(error) => {
                if matches!(error.kind(), Kind::Closed | Kind::Internal | Kind::Overflow) {
                    framed.abort();
                    return Err(local_failure(
                        error.kind(),
                        DatabaseStage::ExecuteInput,
                        Delivery::NotSent,
                        0,
                    ));
                }
                return Err(DatabaseFailure::execute_input(error.kind()));
            }
        };
        Ok(PendingOperation {
            epoch,
            framed,
            guard: Some(guard),
            session,
            ledger,
            options,
            manual_transaction_active,
            server_ccsid,
            prepared: Some(prepared),
            active: false,
        })
    }
    /// Borrow the current cursor's actual format, or its explicitly selected prepared Query format.
    pub fn result_columns(
        &self,
        result: &ResultToken,
    ) -> Result<Option<&crate::database::format::DescriptorSet>> {
        self.registry.resources.columns(result)
    }
}
fn preflight(
    resources: &Resources,
    operation: &mut RegistryOperation<'_, '_>,
    statement: &StatementToken,
    bindings: Bindings<'_>,
    cursor_attributes: bool,
    ledger: &RetainedLedger,
    options: &DatabaseOptions,
) -> Result<PreparedExecution> {
    let (handle, descriptor_handle, kind) = resources.statement(statement)?;
    let metadata = resources
        .prepared_metadata(statement)?
        .ok_or(Kind::UnsupportedCapability)?;
    let work = operation.work();
    metadata.check_current_limits(work)?;
    work.charge(u64::try_from(metadata.record_count()).map_err(|_| Kind::Overflow)?)?;
    let mut prepared_columns = None;
    let mut markers_seen = false;
    for index in 0..metadata.record_count() {
        let role = match metadata.record(index) {
            Some(MetadataRecordRef::Descriptors(set)) => Some(set.role()),
            Some(MetadataRecordRef::NoData { role, .. }) => Some(role),
            _ => None,
        };
        match role {
            Some(DescriptorRole::Columns) => prepared_columns = Some(index),
            Some(DescriptorRole::Markers) => markers_seen = true,
            _ => {}
        }
    }
    if !markers_seen {
        return Err(Kind::UnsupportedCapability.into());
    }
    let markers = resources.markers(statement)?;
    let count = markers.map_or(0, |set| set.len());
    if bindings.len() != count {
        return Err(Kind::InvalidInput.into());
    }
    let mut directions = RawRegionBuilder::new(RawBackingKind::Frame, count, ledger, work)?;
    if let Some(markers) = markers {
        work.charge(u64::try_from(count).map_err(|_| Kind::Overflow)?)?;
        for (index, byte) in directions.as_mut_slice().iter_mut().enumerate() {
            let field = markers.field(index).ok_or(Kind::Internal)?;
            *byte = match markers.marker_direction(index) {
                Some(MarkerDirection::Input) => 0,
                Some(MarkerDirection::Output) => 1,
                Some(MarkerDirection::InputOutput) => 2,
                _ => return Err(Kind::UnsupportedCapability.into()),
            };
            if matches!(field.native().sql_type() & 0xfffe, 960 | 964 | 968)
                && (*byte != 0 || matches!(bindings, Bindings::Scalar(_)))
            {
                return Err(Kind::UnsupportedCapability.into());
            }
        }
    }
    let target = StatementTarget {
        instance: 0,
        handle,
    };
    let execute = if kind == StatementKind::Query {
        StatementRequest::open(
            target,
            kind,
            OpenAttributes::ReadOnly,
            false,
            cursor_attributes,
            None,
        )
    } else {
        StatementRequest::execute(target, kind, cursor_attributes)
    };
    let (descriptor, execute) = if count == 0 {
        (None, execute.encode_owned(ledger, work)?)
    } else {
        let markers = markers.ok_or(Kind::Internal)?;
        let plan = match bindings {
            Bindings::Scalar(bindings) => {
                BindingPlan::new(markers, ParameterShape::Extended, bindings, ledger, work)?
            }
            Bindings::WithLobs(bindings) => BindingPlan::with_resolver(
                markers,
                ParameterShape::Extended,
                count,
                |index, work| match bindings[index] {
                    StatementBinding::Scalar(value) => Ok(BindingInput::Public(value)),
                    StatementBinding::InputLob(token) => resources
                        .binding_locator(token, statement, index, work)
                        .map(BindingInput::Locator),
                },
                ledger,
                work,
            )?,
        };
        let encoded = plan.encode_owned(work)?;
        let descriptor = StatementRequest::descriptor_change(
            target,
            descriptor_handle,
            encoded.descriptor_overlay(work)?,
        )
        .encode_owned(ledger, work)?;
        let execute = execute
            .with_marker(descriptor_handle, encoded.marker_row(work)?)?
            .encode_owned(ledger, work)?;
        (
            Some(exchange::physical_request(
                descriptor,
                options.compression(),
                work,
            )?),
            execute,
        )
    };
    let execute = exchange::physical_request(execute, options.compression(), work)?;
    let first_result = if kind == StatementKind::Call {
        Some(exchange::physical_request(
            StatementRequest::open_describe(target).encode_owned(ledger, work)?,
            options.compression(),
            work,
        )?)
    } else {
        None
    };
    work.charge(
        u64::try_from(size_of::<PendingOperation<'_>>() + size_of::<PartialExecution>())
            .map_err(|_| Kind::Overflow)?,
    )?;
    let lease = ledger.lease(size_of::<PendingOperation<'_>>(), 1)?;
    let evidence = PartialExecution {
        descriptor: None,
        execution: None,
        first_result: None,
        outputs: None,
        metadata: None,
        outcome: None,
        cursor: None,
        completion: BusinessCompletion::NotStarted,
        _lease: ledger.lease(size_of::<PartialExecution>(), 1)?,
    };
    Ok(PreparedExecution {
        descriptor,
        execute,
        first_result,
        directions,
        prepared_columns,
        kind,
        evidence,
        _lease: lease,
    })
}

impl PendingOperation<'_> {
    /// Issue the authenticated cancellation authority once for this operation.
    pub fn cancel_ticket(&mut self) -> Result<super::CancelTicket> {
        self.epoch
            .as_mut()
            .ok_or(Kind::UnsupportedCapability)?
            .issue()
    }

    /// Consume exactly the preadmitted operation and one absolute deadline across every exchange.
    #[allow(
        clippy::result_large_err,
        reason = "return acquired diagnostics without allocating on failure"
    )]
    pub async fn run(
        mut self,
        deadline: Deadline,
    ) -> std::result::Result<Execution, ExecutionFailure> {
        let epoch = self.epoch.take();
        let gate = epoch
            .as_ref()
            .map(super::gate::OperationEpochGuard::dispatch_gate);
        let (outcome, poisoned) =
            super::gate::run(epoch, self.run_inner(deadline, gate.as_deref())).await;
        if poisoned {
            self.framed.abort();
        }
        outcome
    }

    #[allow(
        clippy::result_large_err,
        reason = "return diagnostics owned by the operation"
    )]
    async fn run_inner(
        &mut self,
        deadline: Deadline,
        gate: Option<&super::gate::OperationGate>,
    ) -> std::result::Result<Execution, ExecutionFailure> {
        let admit = || super::gate::OperationGate::admit_target_write(gate);
        let mut prepared = self
            .prepared
            .take()
            .expect("Pending owns its preencoded requests");
        let mut current = None;
        let mut completed = 0;
        let mut last_stage = DatabaseStage::ExecuteInput;
        let mut policy = StatementReplyPolicy {
            deadline: deadline.absolute(),
            compression: self.options.compression(),
            server_ccsid: self.server_ccsid,
            stage: last_stage,
            completed,
            prepare: false,
        };
        let guard = self.guard.as_mut().expect("Pending owns its reservation");
        let attempt = guard.mark_wire_attempt();
        if attempt.is_ok() {
            self.active = true;
        }
        let result = async {
            attempt.map_err(|error| {
                local_failure(error.kind(), last_stage, Delivery::NotSent, completed)
            })?;
            if let Some(descriptor) = prepared.descriptor.take() {
                last_stage = DatabaseStage::Descriptor;
                policy.stage = last_stage;
                guard.descriptor_attempted(self.session).map_err(|error| {
                    local_failure(error.kind(), last_stage, Delivery::NotSent, completed)
                })?;
                let descriptor_exchange = {
                    let mut operation = guard.operation(self.session).map_err(|error| {
                        local_failure(error.kind(), last_stage, Delivery::NotSent, completed)
                    })?;
                    let exchange = self
                        .framed
                        .begin_database_with_write_admission(
                            descriptor,
                            operation.work(),
                            deadline.absolute(),
                            Phase::DatabaseExchange,
                            admit,
                        )
                        .await
                        .map_err(|error| {
                            exchange::failure(error, last_stage, Delivery::NotSent, completed)
                        })?;
                    let reply = exchange::execution_reply(
                        exchange,
                        policy,
                        true,
                        self.ledger,
                        operation.work(),
                    )
                    .await?;
                    prepared.evidence.descriptor = Some(reply.diagnostics);
                    validate_semantics(
                        prepared
                            .evidence
                            .descriptor
                            .as_ref()
                            .expect("stored diagnostic owner"),
                        false,
                        operation.work(),
                    )
                    .map_err(|cause| business_failure(cause, last_stage, completed))?;
                    reply.exchange
                };
                guard.descriptor_created(self.session).map_err(|error| {
                    local_failure(error.kind(), last_stage, Delivery::ReplyReceived, completed)
                })?;
                finish(descriptor_exchange, policy)?;
                completed += 1;
            }
            last_stage = DatabaseStage::Execute;
            policy.stage = last_stage;
            policy.completed = completed;
            guard.sql_attempted(self.session).map_err(|error| {
                local_failure(error.kind(), last_stage, Delivery::NotSent, completed)
            })?;
            let (execution_exchange, column_index, advertised, has_data, metadata) = {
                let mut operation = guard.operation(self.session).map_err(|error| {
                    local_failure(error.kind(), last_stage, Delivery::NotSent, completed)
                })?;
                let exchange = self
                    .framed
                    .begin_database_with_write_admission(
                        prepared.execute,
                        operation.work(),
                        deadline.absolute(),
                        Phase::DatabaseExchange,
                        admit,
                    )
                    .await
                    .map_err(|error| {
                        exchange::failure(error, last_stage, Delivery::NotSent, completed)
                    })?;
                let reply = exchange::execution_reply(
                    exchange,
                    policy,
                    false,
                    self.ledger,
                    operation.work(),
                )
                .await?;
                prepared.evidence.execution = Some(reply.diagnostics);
                let diagnostics = prepared
                    .evidence
                    .execution
                    .as_ref()
                    .expect("stored execution reply");
                let shared =
                    diagnostics
                        .envelope()
                        .try_share(operation.work())
                        .map_err(|error| {
                            local_failure(
                                error.kind(),
                                last_stage,
                                Delivery::ReplyReceived,
                                completed,
                            )
                        })?;
                let metadata = MetadataReply::parse(
                    shared,
                    MetadataContext {
                        server_ccsid: self.server_ccsid,
                        temporal: TemporalPolicy::Iso,
                    },
                    operation.work(),
                )
                .map_err(|error| {
                    local_failure(error.kind(), last_stage, Delivery::ReplyReceived, completed)
                })?;
                let column_index = column_index(&metadata, operation.work()).map_err(|error| {
                    local_failure(error.kind(), last_stage, Delivery::ReplyReceived, completed)
                })?;
                let (errd2, errd3) =
                    first_errd(diagnostics, operation.work()).map_err(|error| {
                        local_failure(error.kind(), last_stage, Delivery::ReplyReceived, completed)
                    })?;
                let advertised = if prepared.kind == StatementKind::Call {
                    errd2.and_then(|value| u64::try_from(value).ok())
                } else {
                    None
                };
                let cursor_present =
                    inspect_cursor(diagnostics, operation.work()).map_err(|error| {
                        local_failure(error.kind(), last_stage, Delivery::ReplyReceived, completed)
                    })?;
                prepared.evidence.cursor = cursor_present.flatten();
                let has_data = scan_reply_parameters(diagnostics, operation.work(), |cp| {
                    matches!(cp, 0x3806 | 0x380e)
                })
                .map_err(|error| {
                    local_failure(error.kind(), last_stage, Delivery::ReplyReceived, completed)
                })?;
                let outcome = match prepared.kind {
                    StatementKind::Query => ExecutionOutcome::Results { advertised: None },
                    StatementKind::Call if advertised.is_some_and(|count| count > 0) => {
                        ExecutionOutcome::Results { advertised }
                    }
                    _ => ExecutionOutcome::Update(
                        errd3
                            .and_then(|value| u64::try_from(value).ok())
                            .map(UpdateCount::Known)
                            .unwrap_or(UpdateCount::Unknown),
                    ),
                };
                prepared.evidence.outcome = Some(outcome);
                (reply.exchange, column_index, advertised, has_data, metadata)
            };
            let diagnostics = prepared
                .evidence
                .execution
                .as_ref()
                .expect("stored execution reply");
            prepared.evidence.metadata = Some(metadata);
            let late_locator = guard
                .inspect_markers(
                    self.session,
                    prepared
                        .evidence
                        .metadata
                        .as_ref()
                        .expect("stored metadata"),
                    prepared.directions.as_mut_slice(),
                )
                .map_err(|error| {
                    local_failure(error.kind(), last_stage, Delivery::ReplyReceived, completed)
                })?;
            let directions = prepared.directions.finish();
            let has_outputs = {
                let local =
                    |kind| local_failure(kind, last_stage, Delivery::ReplyReceived, completed);
                let mut operation = guard
                    .operation(self.session)
                    .map_err(|error| local(error.kind()))?;
                operation
                    .work()
                    .charge(
                        u64::try_from(directions.expose().len())
                            .map_err(|_| local(Kind::Overflow))?,
                    )
                    .map_err(|error| local(error.kind()))?;
                directions
                    .expose()
                    .iter()
                    .any(|direction| direction & 3 != 0)
            };
            if has_data {
                let shared = {
                    let mut operation = guard.operation(self.session).map_err(|error| {
                        local_failure(error.kind(), last_stage, Delivery::ReplyReceived, completed)
                    })?;

                    diagnostics
                        .envelope()
                        .try_share(operation.work())
                        .map_err(|error| {
                            local_failure(
                                error.kind(),
                                last_stage,
                                Delivery::ReplyReceived,
                                completed,
                            )
                        })?
                };
                let rows = guard
                    .outputs(self.session, shared, directions.expose())
                    .map_err(|error| {
                        local_failure(error.kind(), last_stage, Delivery::ReplyReceived, completed)
                    })?;
                if rows.row_count() != 1 {
                    return Err(local_failure(
                        Kind::UnexpectedReply,
                        last_stage,
                        Delivery::ReplyReceived,
                        completed,
                    ));
                }
                if has_outputs {
                    prepared.evidence.outputs = Some(OutputParameters { directions, rows });
                }
            }
            {
                let mut operation = guard.operation(self.session).map_err(|error| {
                    local_failure(error.kind(), last_stage, Delivery::ReplyReceived, completed)
                })?;
                validate_semantics(diagnostics, true, operation.work())
                    .map_err(|cause| business_failure(cause, last_stage, completed))?;
            }
            prepared.evidence.completion = BusinessCompletion::Completed;
            if has_outputs && !has_data {
                return Err(local_failure(
                    Kind::UnexpectedReply,
                    last_stage,
                    Delivery::ReplyReceived,
                    completed,
                ));
            }
            if late_locator {
                return Err(local_failure(
                    Kind::UnsupportedCapability,
                    last_stage,
                    Delivery::ReplyReceived,
                    completed,
                ));
            }
            if prepared.kind == StatementKind::Call && advertised.is_none() {
                return Err(local_failure(
                    Kind::UnexpectedReply,
                    last_stage,
                    Delivery::ReplyReceived,
                    completed,
                ));
            }
            let query_cursor = prepared.kind == StatementKind::Query;
            if query_cursor && column_index.is_none() && prepared.prepared_columns.is_none() {
                return Err(local_failure(
                    Kind::UnsupportedCapability,
                    last_stage,
                    Delivery::ReplyReceived,
                    completed,
                ));
            }
            let count = if prepared.kind == StatementKind::Query {
                None
            } else {
                Some(advertised.unwrap_or(0))
            };
            current = guard
                .sql_created(
                    self.session,
                    count,
                    query_cursor,
                    if query_cursor {
                        prepared.prepared_columns
                    } else {
                        None
                    },
                )
                .map_err(|error| {
                    local_failure(error.kind(), last_stage, Delivery::ReplyReceived, completed)
                })?;
            if let (Some(result), Some(index)) = (current.as_ref(), column_index) {
                guard
                    .check_columns(
                        self.session,
                        result,
                        prepared
                            .evidence
                            .metadata
                            .as_ref()
                            .expect("validated metadata owner"),
                        index,
                    )
                    .map_err(|error| {
                        local_failure(error.kind(), last_stage, Delivery::ReplyReceived, completed)
                    })?;
            }
            if prepared.kind != StatementKind::Call || advertised == Some(0) {
                guard
                    .check_settle(self.session, current.is_some())
                    .map_err(|error| {
                        local_failure(error.kind(), last_stage, Delivery::ReplyReceived, completed)
                    })?;
            }
            finish(execution_exchange, policy)?;
            completed += 1;
            if let (Some(result), Some(index)) = (current.as_ref(), column_index) {
                guard.install_columns(
                    result,
                    prepared
                        .evidence
                        .metadata
                        .take()
                        .expect("admitted metadata owner"),
                    index,
                );
            }
            if prepared.kind == StatementKind::Call && advertised.is_some_and(|count| count > 0) {
                last_stage = DatabaseStage::FirstResult;
                policy.stage = last_stage;
                policy.completed = completed;
                let (first_exchange, index, metadata) = {
                    let mut operation = guard.operation(self.session).map_err(|error| {
                        local_failure(error.kind(), last_stage, Delivery::NotSent, completed)
                    })?;
                    let request = prepared
                        .first_result
                        .take()
                        .expect("CALL first-open is preencoded");
                    let exchange = self
                        .framed
                        .begin_database_with_write_admission(
                            request,
                            operation.work(),
                            deadline.absolute(),
                            Phase::DatabaseExchange,
                            admit,
                        )
                        .await
                        .map_err(|error| {
                            exchange::failure(error, last_stage, Delivery::NotSent, completed)
                        })?;
                    let reply = exchange::execution_reply(
                        exchange,
                        policy,
                        false,
                        self.ledger,
                        operation.work(),
                    )
                    .await?;
                    prepared.evidence.first_result = Some(reply.diagnostics);
                    let diagnostics = prepared
                        .evidence
                        .first_result
                        .as_ref()
                        .expect("stored first-result reply");
                    let metadata = MetadataReply::parse(
                        diagnostics
                            .envelope()
                            .try_share(operation.work())
                            .map_err(|error| {
                                local_failure(
                                    error.kind(),
                                    last_stage,
                                    Delivery::ReplyReceived,
                                    completed,
                                )
                            })?,
                        MetadataContext {
                            server_ccsid: self.server_ccsid,
                            temporal: TemporalPolicy::Iso,
                        },
                        operation.work(),
                    )
                    .map_err(|error| {
                        local_failure(error.kind(), last_stage, Delivery::ReplyReceived, completed)
                    })?;
                    validate_semantics(diagnostics, true, operation.work())
                        .map_err(|cause| business_failure(cause, last_stage, completed))?;
                    let index =
                        column_index_required(&metadata, operation.work()).map_err(|error| {
                            local_failure(
                                error.kind(),
                                last_stage,
                                Delivery::ReplyReceived,
                                completed,
                            )
                        })?;
                    // This role does not consume parameter DATA or marker formats.
                    if scan_reply_parameters(diagnostics, operation.work(), |cp| {
                        matches!(cp, 0x3806 | 0x380e | 0x3808 | 0x380d | 0x3813)
                    })
                    .map_err(|error| {
                        local_failure(error.kind(), last_stage, Delivery::ReplyReceived, completed)
                    })? {
                        return Err(local_failure(
                            Kind::UnsupportedCapability,
                            last_stage,
                            Delivery::ReplyReceived,
                            completed,
                        ));
                    }
                    if let Some(cursor) =
                        inspect_cursor(diagnostics, operation.work()).map_err(|error| {
                            local_failure(
                                error.kind(),
                                last_stage,
                                Delivery::ReplyReceived,
                                completed,
                            )
                        })?
                    {
                        prepared.evidence.cursor = cursor;
                    }
                    (reply.exchange, index, metadata)
                };
                prepared.evidence.metadata = Some(metadata);
                current = Some(guard.first_result(self.session).map_err(|error| {
                    local_failure(error.kind(), last_stage, Delivery::ReplyReceived, completed)
                })?);
                guard
                    .check_columns(
                        self.session,
                        current.as_ref().expect("created first result"),
                        prepared
                            .evidence
                            .metadata
                            .as_ref()
                            .expect("validated first-result metadata"),
                        index,
                    )
                    .map_err(|error| {
                        local_failure(error.kind(), last_stage, Delivery::ReplyReceived, completed)
                    })?;
                guard.check_settle(self.session, true).map_err(|error| {
                    local_failure(error.kind(), last_stage, Delivery::ReplyReceived, completed)
                })?;
                finish(first_exchange, policy)?;
                completed += 1;
                guard.install_columns(
                    current.as_ref().expect("created first result"),
                    prepared
                        .evidence
                        .metadata
                        .take()
                        .expect("admitted first-result metadata"),
                    index,
                );
            }
            Ok(())
        }
        .await;
        match result {
            Ok(()) => {
                let guard = self.guard.take().expect("active reservation");
                match guard.settle(current.is_some()) {
                    Ok(token) => {
                        self.active = false;
                        // JDTransactionManager.statementExecuted marks successful manual work active.
                        *self.manual_transaction_active = !self.options.auto_commit();
                        Ok(Execution {
                            token,
                            current,
                            evidence: prepared.evidence,
                            _lease: prepared._lease,
                        })
                    }
                    Err(error) => {
                        self.framed.abort();
                        let failure = local_failure(
                            error.kind(),
                            last_stage,
                            Delivery::ReplyReceived,
                            completed.saturating_sub(1),
                        );
                        Err(failed(
                            failure,
                            prepared.evidence,
                            last_stage,
                            prepared._lease,
                        ))
                    }
                }
            }
            Err(failure) => {
                self.framed.abort();
                Err(failed(
                    failure,
                    prepared.evidence,
                    last_stage,
                    prepared._lease,
                ))
            }
        }
    }
}
fn failed(
    mut failure: DatabaseFailure,
    mut partial: PartialExecution,
    stage: DatabaseStage,
    lease: RetentionLease,
) -> ExecutionFailure {
    if partial.completion == BusinessCompletion::Completed {
        failure = failure.with_completion(BusinessCompletion::Completed);
    } else if stage == DatabaseStage::Descriptor || stage == DatabaseStage::ExecuteInput {
        failure = failure.with_completion(BusinessCompletion::NotStarted);
    }
    if partial.completion != BusinessCompletion::Completed {
        partial.completion = failure.completion();
    }
    if failure.diagnostics().is_none() && failure.uninterpreted_reply().is_none() {
        let diagnostics = match stage {
            DatabaseStage::Descriptor => partial.descriptor.take(),
            DatabaseStage::FirstResult => partial.first_result.take(),
            _ => partial.execution.take(),
        };
        failure = failure.with_diagnostics(diagnostics);
    }
    ExecutionFailure {
        failure,
        partial,
        _lease: lease,
    }
}
fn finish(
    exchange: Exchange<'_>,
    policy: StatementReplyPolicy,
) -> std::result::Result<(), DatabaseFailure> {
    policy
        .deadline
        .check(Phase::DatabaseExchange, Delivery::ReplyReceived)
        .map_err(|error| DatabaseFailure::transport(error, policy.stage, policy.completed))?;
    exchange
        .finish()
        .map_err(|error| DatabaseFailure::transport(error, policy.stage, policy.completed))
}
pub(super) fn business_failure(
    cause: DatabaseFailureCause,
    stage: DatabaseStage,
    completed: u32,
) -> DatabaseFailure {
    DatabaseFailure::closed(
        cause,
        Phase::DatabaseExchange,
        stage,
        Delivery::ReplyReceived,
        if cause == DatabaseFailureCause::SqlRejected {
            BusinessCompletion::Rejected
        } else {
            BusinessCompletion::Unknown
        },
        completed,
        None,
    )
}
pub(super) fn validate_semantics(
    diagnostics: &DiagnosticReply,
    warnings: bool,
    work: &mut OperationWork<'_>,
) -> std::result::Result<(), DatabaseFailureCause> {
    let mut full = false;
    let mut warning_state = false;
    let mut negative = false;
    let mut short = false;
    work.charge(
        u64::try_from(diagnostics.record_count())
            .map_err(|_| DatabaseFailureCause::Local(Kind::Overflow))?,
    )
    .map_err(|error| DatabaseFailureCause::Local(error.kind()))?;
    for index in 0..diagnostics.record_count() {
        if let Some(DiagnosticRef::Sqlca(sqlca)) = diagnostics.record(index) {
            short |= sqlca.shape() == SqlcaShape::UnsupportedShort;
            full |= sqlca.shape() == SqlcaShape::Full;
            negative |= sqlca.sql_code().is_some_and(|code| code < 0);
            if let Some(state) = sqlca.sql_state() {
                let mut bytes = [0; 15];
                let length = state
                    .decode_into(&mut bytes, work)
                    .map_err(|error| DatabaseFailureCause::Local(error.kind()))?;
                warning_state |= length == 5 && &bytes[..2] == b"01";
            }
        }
    }
    if short {
        return Err(DatabaseFailureCause::Local(Kind::UnsupportedCapability));
    }
    let sql_class = matches!(diagnostics.error_class(), 1 | 7);
    let normal = diagnostics.error_class() == 0 && diagnostics.return_code() == 0;
    let warning = warnings
        && sql_class
        && diagnostics.return_code() > 0
        && full
        && warning_state;
    if negative || !(normal || warning) {
        return Err(
            if sql_class && diagnostics.return_code() < 0 {
                DatabaseFailureCause::SqlRejected
            } else {
                DatabaseFailureCause::UnclassifiedSql
            },
        );
    }
    Ok(())
}
fn first_errd(
    diagnostics: &DiagnosticReply,
    work: &mut OperationWork<'_>,
) -> Result<(Option<i32>, Option<i32>)> {
    work.charge(u64::try_from(diagnostics.record_count()).map_err(|_| Kind::Overflow)?)?;
    for index in 0..diagnostics.record_count() {
        if let Some(DiagnosticRef::Sqlca(sqlca)) = diagnostics.record(index) {
            return Ok((sqlca.errd(1), sqlca.errd(2)));
        }
    }
    Ok((None, None))
}
/// Admit the complete bounded scan before testing for a role-specific code point.
fn scan_reply_parameters(
    diagnostics: &DiagnosticReply,
    work: &mut OperationWork<'_>,
    mut predicate: impl FnMut(u16) -> bool,
) -> Result<bool> {
    let envelope = diagnostics.envelope();
    work.charge(u64::try_from(envelope.parameter_count()).map_err(|_| Kind::Overflow)?)?;
    Ok(envelope.parameters().any(|cp| predicate(cp.code_point())))
}
pub(super) fn inspect_cursor(
    diagnostics: &DiagnosticReply,
    work: &mut OperationWork<'_>,
) -> Result<Option<Option<CursorAttributes>>> {
    work.charge(
        u64::try_from(diagnostics.envelope().parameter_count()).map_err(|_| Kind::Overflow)?,
    )?;
    let mut found = None;
    for cp in diagnostics.envelope().parameters() {
        if cp.code_point() != 0x3814 {
            continue;
        }
        if found.is_some() {
            return Err(Kind::UnexpectedReply.into());
        }
        let bytes = cp.expose();
        found = Some(if bytes.is_empty() {
            None
        } else {
            if bytes.len() < 8 {
                return Err(Kind::InvalidLength.into());
            }
            Some(CursorAttributes {
                holdable: bytes[0] & 1 != 0,
                scrollable: bytes[1] & 1 != 0,
                updatable: bytes[2] & 1 != 0,
                sensitive: bytes[3] & 1 == 0,
                isolation: bytes[4] & 15,
            })
        });
    }
    Ok(found)
}
pub(super) fn column_index(
    metadata: &MetadataReply,
    work: &mut OperationWork<'_>,
) -> Result<Option<usize>> {
    work.charge(u64::try_from(metadata.record_count()).map_err(|_| Kind::Overflow)?)?;
    let mut columns = None;
    for index in 0..metadata.record_count() {
        let role = match metadata.record(index) {
            Some(MetadataRecordRef::Descriptors(set)) => Some(set.role()),
            Some(MetadataRecordRef::NoData { role, .. }) => Some(role),
            Some(MetadataRecordRef::UnsupportedPackage { .. }) => {
                return Err(Kind::UnsupportedCapability.into());
            }
            _ => None,
        };
        if role == Some(DescriptorRole::Columns) && columns.replace(index).is_some() {
            return Err(Kind::UnexpectedReply.into());
        }
    }
    Ok(columns)
}
fn column_index_required(metadata: &MetadataReply, work: &mut OperationWork<'_>) -> Result<usize> {
    column_index(metadata, work)?.ok_or_else(|| Kind::UnsupportedCapability.into())
}
