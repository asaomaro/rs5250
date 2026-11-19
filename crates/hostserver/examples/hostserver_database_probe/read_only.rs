//! Fixed read-only SQL fixtures verify typed cell values in memory and return only checked counts.
use super::{DEFAULT_CCSID, database_failure, fixed_failure, operation_deadline};
use serde_json::Value;
use std::{num::NonZeroU32, time::Duration};
use ts5250_hostserver::{
    client::database::{Database, Execution, FetchBatch, FetchState, ResultCell, StatementToken},
    database::{
        binding::Binding,
        cell::CellRef,
        limits::{DatabaseLimits, RetainedLedger, WorkBudget},
        request::{SqlText, StatementKind, TextMode},
        value::{SqlValue, ValueRef},
    },
};

const MARKERS: [i32; 2] = [i32::MIN, 42];

pub(super) struct Fixtures {
    marker_query: SqlText,
    scalar_query: SqlText,
    markers: [SqlValue; MARKERS.len()],
}

impl Fixtures {
    /// Encode all fixed SQL and inputs under a local budget before the verifier can open a socket.
    pub(super) fn new() -> Result<Self, ()> {
        let limits = DatabaseLimits::default();
        let ledger = RetainedLedger::new(&limits);
        let mut session = WorkBudget::new(limits);
        let mut execution = session.execution();
        let mut work = execution.operation(&mut session).map_err(|_| ())?;
        let marker_query = SqlText::new(
            "VALUES CAST(? AS INTEGER)",
            DEFAULT_CCSID,
            TextMode::Short,
            &ledger,
            &mut work,
        )
        .map_err(|_| ())?;
        let scalar_query = SqlText::new(
            "VALUES (CAST(NULL AS INTEGER), CAST(-1.25 AS DECIMAL(5,2)), CAST('Q' AS VARCHAR(8)))",
            DEFAULT_CCSID,
            TextMode::Short,
            &ledger,
            &mut work,
        )
        .map_err(|_| ())?;
        let [first, next] = MARKERS;
        let first = SqlValue::signed32(first, 0, &ledger, &mut work).map_err(|_| ())?;
        let next = SqlValue::signed32(next, 0, &ledger, &mut work).map_err(|_| ())?;
        Ok(Self {
            marker_query,
            scalar_query,
            markers: [first, next],
        })
    }
}

/// Return only after verifying a single row, explicit result retirement and reusable statement state.
async fn one_row(
    db: &mut Database,
    statement: &StatementToken,
    bindings: &[Binding<'_>],
    timeout: Duration,
    columns: usize,
    check: impl Fn(&FetchBatch) -> bool,
) -> Result<(), Value> {
    let pending = db
        .start_execute(statement, bindings)
        .map_err(|error| database_failure(&error))?;
    let execution = pending
        .run(operation_deadline(timeout)?)
        .await
        .map_err(|error| database_failure(error.failure()))?;
    verify_single_row(db, &execution, timeout, columns, check).await
}

pub(super) async fn verify_single_row(
    db: &mut Database,
    execution: &Execution,
    timeout: Duration,
    columns: usize,
    mut check: impl FnMut(&FetchBatch) -> bool,
) -> Result<(), Value> {
    let mismatch = || fixed_failure("fixture_mismatch", "database_exchange");
    let result = execution.current_result().ok_or_else(mismatch)?;
    let mut seen = false;
    let mut ended = false;
    // A terminal fetch can carry the final row (parent research F19).
    // Charge at most one data reply and one distinct terminal reply for this singleton fixture.
    for _ in 0..2 {
        let fetch = db
            .start_fetch(result, NonZeroU32::MIN)
            .map_err(|error| database_failure(&error))?;
        let batch = fetch
            .run(operation_deadline(timeout)?)
            .await
            .map_err(|error| database_failure(error.failure()))?;
        if batch.row_count() != 0 {
            let count = batch
                .rows()
                .and_then(|rows| rows.row(0))
                .map(|row| row.len());
            if seen || batch.row_count() != 1 || count != Some(columns) || !check(&batch) {
                return Err(mismatch());
            }
            seen = true;
        }
        if batch.state() != FetchState::More {
            ended = true;
            break;
        }
    }
    if !(seen && ended) {
        return Err(mismatch());
    }
    db.close_result(result, operation_deadline(timeout)?)
        .await
        .map_err(|error| database_failure(error.failure()))?;
    Ok(())
}

fn scalar_cell(batch: &FetchBatch, column: usize) -> Option<CellRef<'_>> {
    match batch.cell(0, column) {
        Some(ResultCell::Scalar(cell)) => Some(cell.expose()),
        _ => None,
    }
}

fn value(batch: &FetchBatch, column: usize) -> Option<ValueRef<'_>> {
    match scalar_cell(batch, column)? {
        CellRef::Value { value, .. } => Some(value.expose()),
        _ => None,
    }
}

pub(super) fn integer(batch: &FetchBatch) -> Option<i32> {
    match value(batch, 0)? {
        ValueRef::I32 { unscaled, scale: 0 } => Some(*unscaled),
        _ => None,
    }
}

fn typed_row(batch: &FetchBatch) -> bool {
    let Some(ValueRef::Decimal(decimal)) = value(batch, 1) else {
        return false;
    };
    matches!(scalar_cell(batch, 0), Some(CellRef::Null { .. }))
        && decimal.is_negative()
        && decimal.scale() == 2
        && decimal
            .expose_digits()
            .iter()
            .copied()
            .skip_while(|digit| *digit == 0)
            .eq([1, 2, 5])
        && matches!(value(batch, 2), Some(ValueRef::Text("Q")))
}

pub(super) async fn run(
    db: &mut Database,
    fixtures: Fixtures,
    timeout: Duration,
    completed: &mut u8,
) -> Result<(), Value> {
    let statement = db
        .prepare(
            fixtures.marker_query,
            StatementKind::Query,
            operation_deadline(timeout)?,
        )
        .await
        .map_err(|error| database_failure(&error))?;
    for (marker, expected) in fixtures.markers.iter().zip(MARKERS) {
        one_row(
            db,
            &statement,
            &[Binding::Value(marker)],
            timeout,
            1,
            |batch| integer(batch) == Some(expected),
        )
        .await?;
        *completed += 1;
    }
    db.close_statement(&statement, operation_deadline(timeout)?)
        .await
        .map_err(|error| database_failure(error.failure()))?;

    let statement = db
        .prepare(
            fixtures.scalar_query,
            StatementKind::Query,
            operation_deadline(timeout)?,
        )
        .await
        .map_err(|error| database_failure(&error))?;
    one_row(db, &statement, &[], timeout, 3, typed_row).await?;
    *completed += 1;
    db.close_statement(&statement, operation_deadline(timeout)?)
        .await
        .map_err(|error| database_failure(error.failure()))?;
    Ok(())
}
