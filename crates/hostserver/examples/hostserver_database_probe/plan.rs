//! Closed native SQL plan cache / capture verification fixture (`T11.sql-plan-api-linux`).

use super::{DEFAULT_CCSID, database_failure, operation_deadline};
use serde_json::{Value, json};
use std::time::Duration;
use ts5250_hostserver::{
    client::database::{Database, PlanCacheOutcome, list_plan_cache},
    database::{
        limits::{DatabaseLimits, RetainedLedger, WorkBudget},
        request::{SqlText, TextMode},
    },
};

const MAX_PLAN_ROWS: usize = 64;

pub(super) struct Fixtures {
    dump_call_sql: SqlText,
    select_sql: SqlText,
    drop_sql: SqlText,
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
            dump_call_sql: encode(
                "CALL QSYS2.DUMP_PLAN_CACHE_TOPN('QTEMP', 'TS5250PLN', 5, 'RUNTIME')",
            )?,
            select_sql: encode(
                "SELECT QQRID, QQUCNT, QQ1000, QQTFN, QQTLN FROM QTEMP.TS5250PLN FETCH FIRST 64 ROWS ONLY",
            )?,
            drop_sql: encode("DROP TABLE QTEMP.TS5250PLN")?,
        })
    }
}

pub(super) struct Evidence {
    pub(super) availability: &'static str,
    summary_count: usize,
    detail_node_count: usize,
    record_count: usize,
    statement_closed: bool,
    table_dropped: bool,
}

impl Default for Evidence {
    fn default() -> Self {
        Self {
            availability: "failed",
            summary_count: 0,
            detail_node_count: 0,
            record_count: 0,
            statement_closed: false,
            table_dropped: false,
        }
    }
}

impl Evidence {
    pub(super) fn maximum() -> Value {
        json!({
            "availability": "unavailable",
            "summary_count": 64,
            "detail_node_count": 256,
            "record_count": 256,
            "statement_closed": false,
            "table_dropped": false,
        })
    }

    pub(super) fn document(&self) -> Value {
        json!({
            "availability": self.availability,
            "summary_count": self.summary_count,
            "detail_node_count": self.detail_node_count,
            "record_count": self.record_count,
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
    let deadline = operation_deadline(timeout)?;
    let cleanup_deadline = operation_deadline(timeout)?;

    match list_plan_cache(
        db,
        fixtures.dump_call_sql,
        fixtures.select_sql,
        fixtures.drop_sql,
        MAX_PLAN_ROWS,
        deadline,
        cleanup_deadline,
    )
    .await
    {
        Ok(PlanCacheOutcome::Available {
            items,
            details,
            record_count,
            cleanup,
        }) => {
            evidence.availability = "available";
            evidence.summary_count = items.len();
            evidence.detail_node_count = details.iter().map(|d| d.nodes.len()).sum();
            evidence.record_count = record_count;
            evidence.statement_closed = cleanup.statement_closed;
            evidence.table_dropped = cleanup.table_dropped;
            *completed = 3;
            Ok(())
        }
        Ok(PlanCacheOutcome::Unavailable { cleanup, .. }) => {
            evidence.availability = "unavailable";
            evidence.summary_count = 0;
            evidence.detail_node_count = 0;
            evidence.record_count = 0;
            evidence.statement_closed = cleanup.statement_closed;
            evidence.table_dropped = cleanup.table_dropped;
            *completed = 1;
            Ok(())
        }
        Err(err) => {
            evidence.availability = "failed";
            evidence.record_count = err.partial_records;
            evidence.statement_closed = err.cleanup.statement_closed;
            evidence.table_dropped = err.cleanup.table_dropped;
            *completed = u8::from(err.dump_completed) + u8::from(err.cleanup.table_dropped);
            Err(database_failure(&err.failure))
        }
    }
}
