//! Closed native SQL workflow verification fixture (CSV import, parameterized batch INSERT,
//! ordered SQL batch, partial completion, deadline, and QTEMP cleanup).

use super::{DEFAULT_CCSID, database_failure, operation_deadline};
use serde_json::{Value, json};
use std::time::Duration;
use ts5250_hostserver::{
    client::database::{
        Database, ImportLimits, execute_batch_insert, execute_sql_batch, parse_delimited_import,
    },
    database::{
        limits::{DatabaseLimits, RetainedLedger, WorkBudget},
        request::{SqlText, TextMode},
        value::SqlValue,
    },
};

const FIXED_CSV: &str = "id,val\n1,10\n2,20\n";

pub(super) struct Fixtures {
    parsed_rows: usize,
    declare_sql: SqlText,
    insert_sql: SqlText,
    drop_sql: SqlText,
    rows: Vec<Vec<SqlValue>>,
}

impl Fixtures {
    pub(super) fn new() -> Result<Self, ()> {
        let table =
            parse_delimited_import(FIXED_CSV, ',', ImportLimits::default()).map_err(|_| ())?;
        if table.headers.len() != 2 || table.rows.len() != 2 {
            return Err(());
        }

        let limits = DatabaseLimits::default();
        let ledger = RetainedLedger::new(&limits);
        let mut budget = WorkBudget::new(limits);
        let mut counter = budget.execution();
        let mut work = counter.operation(&mut budget).map_err(|_| ())?;
        let mut encode = |sql| {
            SqlText::new(sql, DEFAULT_CCSID, TextMode::Short, &ledger, &mut work).map_err(|_| ())
        };

        let declare_sql = encode(
            "DECLARE GLOBAL TEMPORARY TABLE TS5250WF (ID INTEGER NOT NULL, V INTEGER NOT NULL) ON COMMIT PRESERVE ROWS",
        )?;
        let insert_sql = encode("INSERT INTO QTEMP.TS5250WF (ID, V) VALUES (?, ?)")?;
        let drop_sql = encode("DROP TABLE QTEMP.TS5250WF")?;

        let mut rows = Vec::with_capacity(table.rows.len());
        for raw_row in &table.rows {
            let id: i32 = raw_row[0].parse().map_err(|_| ())?;
            let val: i32 = raw_row[1].parse().map_err(|_| ())?;
            let id_val = SqlValue::signed32(id, 0, &ledger, &mut work).map_err(|_| ())?;
            let v_val = SqlValue::signed32(val, 0, &ledger, &mut work).map_err(|_| ())?;
            rows.push(vec![id_val, v_val]);
        }

        Ok(Self {
            parsed_rows: table.rows.len(),
            declare_sql,
            insert_sql,
            drop_sql,
            rows,
        })
    }
}

#[derive(Default)]
pub(super) struct Evidence {
    parsed_rows: usize,
    committed_rows: usize,
    uncertain_from: Option<usize>,
    uncertain_to: Option<usize>,
    batch_completed: usize,
    statement_closed: bool,
    table_dropped: bool,
}

impl Evidence {
    pub(super) fn maximum() -> Value {
        json!({
            "parsed_rows": 2,
            "committed_rows": 2,
            "uncertain_from": null,
            "uncertain_to": null,
            "batch_completed": 2,
            "statement_closed": false,
            "table_dropped": false,
        })
    }

    pub(super) fn document(&self) -> Value {
        json!({
            "parsed_rows": self.parsed_rows,
            "committed_rows": self.committed_rows,
            "uncertain_from": self.uncertain_from,
            "uncertain_to": self.uncertain_to,
            "batch_completed": self.batch_completed,
            "statement_closed": self.statement_closed,
            "table_dropped": self.table_dropped,
        })
    }
}

pub(super) async fn run(
    db: &mut Database,
    fixtures: Fixtures,
    timeout: Duration,
    completed: &mut u8,
    evidence: &mut Evidence,
) -> Result<(), Value> {
    evidence.parsed_rows = fixtures.parsed_rows;

    // 1. DECLARE QTEMP.TS5250WF via execute_sql_batch (1 SQL op)
    match execute_sql_batch(
        db,
        vec![fixtures.declare_sql],
        operation_deadline(timeout)?,
        operation_deadline(timeout)?,
    )
    .await
    {
        Ok(report) => {
            evidence.batch_completed += report.completed_statements;
            evidence.statement_closed = report.statement_closed;
            *completed += 1;
        }
        Err(err) => {
            evidence.statement_closed = err.report.statement_closed;
            return Err(database_failure(&err.failure));
        }
    }

    // 2. Parameterized batch INSERT (2 rows = 2 SQL ops)
    let insert_result = execute_batch_insert(
        db,
        fixtures.insert_sql,
        &fixtures.rows,
        operation_deadline(timeout)?,
        operation_deadline(timeout)?,
    )
    .await;

    let insert_error = match insert_result {
        Ok(report) => {
            evidence.committed_rows = report.committed_rows;
            evidence.statement_closed = report.statement_closed;
            *completed += report.committed_rows as u8;
            None
        }
        Err(err) => {
            evidence.committed_rows = err.report.committed_rows;
            evidence.statement_closed = err.report.statement_closed;
            if let Some(range) = err.report.uncertain_range {
                evidence.uncertain_from = Some(*range.start());
                evidence.uncertain_to = Some(*range.end());
            }
            *completed += err.report.committed_rows as u8;
            Some(database_failure(&err.failure))
        }
    };

    // 3. Always attempt DROP TABLE QTEMP.TS5250WF cleanup after DECLARE succeeded (1 SQL op)
    let drop_res = execute_sql_batch(
        db,
        vec![fixtures.drop_sql],
        operation_deadline(timeout)?,
        operation_deadline(timeout)?,
    )
    .await;

    match drop_res {
        Ok(report) => {
            evidence.batch_completed += report.completed_statements;
            evidence.table_dropped = true;
            *completed += 1;
        }
        Err(err) => {
            evidence.table_dropped = false;
            if insert_error.is_none() {
                return Err(database_failure(&err.failure));
            }
        }
    }

    if let Some(failure) = insert_error {
        return Err(failure);
    }
    Ok(())
}
