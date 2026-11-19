//! The fixture mutates only a temporary table confirmed on this one Database owner (F21).
use super::{DEFAULT_CCSID, database_failure, fixed_failure, operation_deadline, read_only};
use serde_json::{Value, json};
use std::{ops::RangeInclusive, time::Duration};
use ts5250_hostserver::{
    client::database::{
        BusinessCompletion, Database, DatabaseFailure, DatabaseFailureCause, Execution,
        ExecutionOutcome, TransactionOptions, UpdateCount,
    },
    database::{
        attributes::CommitmentControl,
        diagnostic::{DiagnosticRef, SqlcaRef},
        limits::{DatabaseLimits, RetainedLedger, WorkBudget},
        request::{SqlText, StatementKind, TextMode},
    },
};

const COUNT_SQL: &str = "SELECT CAST(COUNT(*) AS INTEGER) FROM QTEMP.TS5250VFY";

pub(super) struct Fixtures {
    declare: SqlText,
    insert_initial: SqlText,
    insert_manual: SqlText,
    insert_before_auto: SqlText,
    counts: [SqlText; 5],
    drop_table: SqlText,
    confirm_absent: SqlText,
}

impl Fixtures {
    pub(super) fn new() -> Result<Self, ()> {
        let limits = DatabaseLimits::default();
        let ledger = RetainedLedger::new(&limits);
        let mut budget = WorkBudget::new(limits);
        let mut counter = budget.execution();
        let mut work = counter.operation(&mut budget).map_err(|_| ())?;
        let mut encode = |sql| {
            SqlText::new(sql, DEFAULT_CCSID, TextMode::Short, &ledger, &mut work).map_err(|_| ())
        };
        Ok(Self {
            declare: encode(
                "DECLARE GLOBAL TEMPORARY TABLE TS5250VFY (ID INTEGER NOT NULL, V INTEGER NOT NULL) ON COMMIT PRESERVE ROWS",
            )?,
            insert_initial: encode("INSERT INTO QTEMP.TS5250VFY VALUES (1,10)")?,
            insert_manual: encode("INSERT INTO QTEMP.TS5250VFY VALUES (2,20)")?,
            insert_before_auto: encode("INSERT INTO QTEMP.TS5250VFY VALUES (3,30)")?,
            counts: [
                encode(COUNT_SQL)?,
                encode(COUNT_SQL)?,
                encode(COUNT_SQL)?,
                encode(COUNT_SQL)?,
                encode(COUNT_SQL)?,
            ],
            drop_table: encode("DROP TABLE QTEMP.TS5250VFY")?,
            confirm_absent: encode(COUNT_SQL)?,
        })
    }
}

#[derive(Default)]
pub(super) struct Evidence {
    declaration_unknown: bool,
    creation_confirmed: bool,
    commit_acknowledged: bool,
    rollback_acknowledged: bool,
    rows_after_rollback: Option<i32>,
    settings_confirmed: bool,
    drop_acknowledged: bool,
    absence_confirmed: bool,
}

impl Evidence {
    pub(super) fn document(&self) -> Value {
        json!({
            "creation_confirmed":self.creation_confirmed,
            "commit_acknowledged":self.commit_acknowledged,
            "rollback_acknowledged":self.rollback_acknowledged,
            "rows_after_rollback":self.rows_after_rollback,
            "settings_confirmed":self.settings_confirmed,
            "drop_acknowledged":self.drop_acknowledged,
            "absence_confirmed":self.absence_confirmed,
            "remote_unknown":self.declaration_unknown || (self.creation_confirmed && !self.absence_confirmed),
        })
    }
}

fn mismatch() -> Value {
    fixed_failure("fixture_mismatch", "database_exchange")
}

fn confirmed_change(execution: &Execution, expected_count: Option<u64>) -> bool {
    if execution.evidence().completion() != BusinessCompletion::Completed {
        return false;
    }
    match expected_count {
        Some(expected) => {
            execution.outcome() == ExecutionOutcome::Update(UpdateCount::Known(expected))
        }
        None => matches!(
            execution.outcome(),
            ExecutionOutcome::NoResult | ExecutionOutcome::Update(_)
        ),
    }
}

async fn declare(
    db: &mut Database,
    sql: SqlText,
    timeout: Duration,
    evidence: &mut Evidence,
) -> Result<(), Value> {
    let statement = db
        .prepare(sql, StatementKind::Change, operation_deadline(timeout)?)
        .await
        .map_err(|error| database_failure(&error))?;
    let deadline = operation_deadline(timeout)?;
    let pending = db
        .start_execute(&statement, &[])
        .map_err(|error| database_failure(&error))?;
    evidence.declaration_unknown = true;
    match pending.run(deadline).await {
        Ok(execution) if confirmed_change(&execution, None) => {
            evidence.creation_confirmed = true;
            evidence.declaration_unknown = false;
        }
        Ok(_) => return Err(mismatch()),
        Err(error) => {
            let failure = error.failure();
            evidence.declaration_unknown = !matches!(
                failure.completion(),
                BusinessCompletion::NotStarted | BusinessCompletion::Rejected
            );
            return Err(database_failure(failure));
        }
    }
    db.close_statement(&statement, operation_deadline(timeout)?)
        .await
        .map_err(|error| database_failure(error.failure()))?;
    Ok(())
}

async fn change(
    db: &mut Database,
    sql: SqlText,
    timeout: Duration,
    expected_count: Option<u64>,
    acknowledged: Option<&mut bool>,
) -> Result<(), Value> {
    let statement = db
        .prepare(sql, StatementKind::Change, operation_deadline(timeout)?)
        .await
        .map_err(|error| database_failure(&error))?;
    let pending = db
        .start_execute(&statement, &[])
        .map_err(|error| database_failure(&error))?;
    let result = pending
        .run(operation_deadline(timeout)?)
        .await
        .map_err(|error| database_failure(error.failure()))?;
    if !confirmed_change(&result, expected_count) {
        return Err(mismatch());
    }
    if let Some(acknowledged) = acknowledged {
        *acknowledged = true;
    }
    db.close_statement(&statement, operation_deadline(timeout)?)
        .await
        .map_err(|error| database_failure(error.failure()))?;
    Ok(())
}

async fn count(
    db: &mut Database,
    sql: SqlText,
    expected: RangeInclusive<i32>,
    timeout: Duration,
) -> Result<i32, Value> {
    let statement = db
        .prepare(sql, StatementKind::Query, operation_deadline(timeout)?)
        .await
        .map_err(|error| database_failure(&error))?;
    let pending = db
        .start_execute(&statement, &[])
        .map_err(|error| database_failure(&error))?;
    let result = pending
        .run(operation_deadline(timeout)?)
        .await
        .map_err(|error| database_failure(error.failure()))?;
    let mut observed = None;
    read_only::verify_single_row(db, &result, timeout, 1, |batch| {
        observed = read_only::integer(batch).filter(|count| expected.contains(count));
        observed.is_some()
    })
    .await?;
    db.close_statement(&statement, operation_deadline(timeout)?)
        .await
        .map_err(|error| database_failure(error.failure()))?;
    observed.ok_or_else(mismatch)
}

/// Source distinguishes explicit DROP and a later SQLSTATE 42704/code -204 (F21).
fn absence(failure: &DatabaseFailure) -> bool {
    if failure.cause() != DatabaseFailureCause::SqlRejected {
        return false;
    }
    let Some(diagnostics) = failure.diagnostics() else {
        return false;
    };
    if diagnostics.error_class() != 7 || diagnostics.return_code() != -204 {
        return false;
    }
    let mut budget = WorkBudget::new(DatabaseLimits::default());
    let mut counter = budget.execution();
    let Ok(mut work) = counter.operation(&mut budget) else {
        return false;
    };
    let mut sqlcas =
        (0..diagnostics.record_count()).filter_map(|index| match diagnostics.record(index) {
            Some(DiagnosticRef::Sqlca(sqlca)) => Some(sqlca),
            _ => None,
        });
    let mut matches_absence = |sqlca: SqlcaRef<'_>| {
        let Some(state) = sqlca.sql_state() else {
            return false;
        };
        let mut decoded = [0u8; 15];
        sqlca.sql_code() == Some(-204)
            && state
                .decode_into(&mut decoded, &mut work)
                .is_ok_and(|length| &decoded[..length] == b"42704")
    };
    sqlcas.next().is_some_and(&mut matches_absence)
        && sqlcas
            .all(|sqlca| sqlca.sql_code().is_some_and(|code| code >= 0) || matches_absence(sqlca))
}

pub(super) async fn run(
    db: &mut Database,
    fixtures: Fixtures,
    timeout: Duration,
    completed: &mut u8,
    evidence: &mut Evidence,
) -> Result<(), Value> {
    let [
        empty,
        committed,
        before_rollback,
        after_rollback,
        after_auto,
    ] = fixtures.counts;
    declare(db, fixtures.declare, timeout, evidence).await?;
    *completed += 1;
    count(db, empty, 0..=0, timeout).await?;
    *completed += 1;
    change(db, fixtures.insert_initial, timeout, Some(1), None).await?;
    *completed += 1;
    db.commit(operation_deadline(timeout)?)
        .await
        .map_err(|error| database_failure(error.failure()))?;
    evidence.commit_acknowledged = true;
    *completed += 1;
    count(db, committed, 1..=1, timeout).await?;
    *completed += 1;
    change(db, fixtures.insert_manual, timeout, Some(1), None).await?;
    *completed += 1;
    count(db, before_rollback, 2..=2, timeout).await?;
    *completed += 1;
    db.rollback(operation_deadline(timeout)?)
        .await
        .map_err(|error| database_failure(error.failure()))?;
    evidence.rollback_acknowledged = true;
    *completed += 1;
    // F21 retained both rows in mode 1. Mode 2 may preserve or roll back the second row (D28).
    let remaining = count(db, after_rollback, 1..=2, timeout).await?;
    evidence.rows_after_rollback = Some(remaining);
    *completed += 1;
    change(db, fixtures.insert_before_auto, timeout, Some(1), None).await?;
    *completed += 1;
    let auto = TransactionOptions::new(true, CommitmentControl::ReadCommitted);
    db.set_transaction(auto, operation_deadline(timeout)?)
        .await
        .map_err(|error| database_failure(error.failure()))?;
    if db.transaction_options() != auto {
        return Err(mismatch());
    }
    evidence.settings_confirmed = true;
    *completed += 1;
    let expected = remaining + 1;
    count(db, after_auto, expected..=expected, timeout).await?;
    *completed += 1;
    change(
        db,
        fixtures.drop_table,
        timeout,
        None,
        Some(&mut evidence.drop_acknowledged),
    )
    .await?;
    *completed += 1;
    match db
        .prepare(
            fixtures.confirm_absent,
            StatementKind::Query,
            operation_deadline(timeout)?,
        )
        .await
    {
        Err(failure) if absence(&failure) => {
            evidence.absence_confirmed = true;
            *completed += 1;
            Ok(())
        }
        Ok(_) => Err(mismatch()),
        Err(failure) => Err(database_failure(&failure)),
    }
}
