//! SQL plan cache listing and self-job plan capture built on `Database`
//! (`T11.sql-plan-api-linux`).

use super::{
    Database, DatabaseFailure, DatabaseFailureCause, Deadline, FetchBatch, FetchState, ResultCell,
};
use crate::database::{
    cell::CellRef,
    diagnostic::{DiagnosticRef, SqlcaRef},
    limits::{DatabaseLimits, WorkBudget},
    request::{SqlText, StatementKind},
    value::ValueRef,
};
use std::{collections::BTreeMap, num::NonZeroU32};

/// IBM i SQLCODE returned when `QSYS2.DUMP_PLAN_CACHE_TOPN` lacks authority.
pub const PLAN_CACHE_AUTH_SQLCODE: i32 = -443;
/// IBM i SQLSTATE returned when `QSYS2.DUMP_PLAN_CACHE_TOPN` lacks authority.
pub const PLAN_CACHE_AUTH_SQLSTATE: &str = "38501";

/// Returns `true` strictly for the observed IBM i plan-cache authorization failure pair.
pub fn is_plan_cache_auth_failure(sqlcode: i32, sqlstate: &str) -> bool {
    sqlcode == PLAN_CACHE_AUTH_SQLCODE && sqlstate == PLAN_CACHE_AUTH_SQLSTATE
}

/// One decoded row from a DB monitor / dumped plan cache table.
/// `Debug` is redacted so SQL text and table identifiers are never leaked.
#[derive(Clone, PartialEq, Eq)]
pub struct MonitorRecord {
    pub record_id: i32,
    pub statement_id: String,
    pub sql_text: String,
    pub table_name: String,
    pub table_library: String,
    pub estimated_rows: Option<i64>,
}

/// Structured operator node derived from one monitor record.
#[derive(Clone, PartialEq, Eq)]
pub struct PlanNode {
    pub record_id: i32,
    pub label: &'static str,
    pub table: Option<String>,
    pub estimated_rows: Option<i64>,
}

/// Summary of one statement found in the dumped plan cache.
#[derive(Clone, PartialEq, Eq)]
pub struct PlanSummary {
    pub statement_id: String,
    pub statement: String,
    pub tables: Vec<String>,
    pub record_count: usize,
}

/// Detailed operator breakdown for one statement ID.
#[derive(Clone, PartialEq, Eq)]
pub struct PlanDetail {
    pub statement_id: String,
    pub statement: String,
    pub tables: Vec<String>,
    pub nodes: Vec<PlanNode>,
    pub record_count: usize,
}

impl std::fmt::Debug for MonitorRecord {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MonitorRecord")
            .field("record_id", &self.record_id)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for PlanNode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlanNode")
            .field("record_id", &self.record_id)
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for PlanSummary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlanSummary")
            .field("tables", &self.tables.len())
            .field("record_count", &self.record_count)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for PlanDetail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlanDetail")
            .field("nodes", &self.nodes.len())
            .field("record_count", &self.record_count)
            .finish_non_exhaustive()
    }
}

fn record_id_label(record_id: i32) -> &'static str {
    match record_id {
        1000 => "SQL Statement",
        3000 => "Table Scan",
        3001 => "Index Scan",
        3002 => "Index Created",
        3003 => "Sort / Temporary Index",
        3004 => "Temporary Table",
        3006 => "Access Plan Rebuilt",
        3007 => "Optimizer Timed Out",
        3008 => "Subquery Processing",
        3010 => "Host Variables",
        3014 => "Generic Plan",
        3015 => "Statistics Information",
        3018 => "Monitor Header",
        3019 => "Rows Retrieved",
        3020 => "Index Advised",
        3021 => "Bitmap Created",
        3023 => "Temp Hash Table Created",
        3025 => "Distinct Processing",
        3026 => "Set Operation",
        3028 => "Grouping",
        _ => "Monitor Record",
    }
}

fn qualified_table(library: &str, name: &str) -> Option<String> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let lib = library.trim();
    if lib.is_empty() {
        Some(name.to_string())
    } else {
        Some(format!("{lib}.{name}"))
    }
}

/// Groups monitor records by `statement_id` into deterministic `PlanSummary` entries.
pub fn summarize_monitor_records(records: &[MonitorRecord]) -> Vec<PlanSummary> {
    let mut grouped: BTreeMap<&str, Vec<&MonitorRecord>> = BTreeMap::new();
    for rec in records {
        grouped
            .entry(rec.statement_id.as_str())
            .or_default()
            .push(rec);
    }
    grouped
        .into_iter()
        .filter(|(stmt_id, group)| {
            if *stmt_id != "0" {
                return true;
            }
            group
                .iter()
                .any(|rec| !matches!(rec.record_id, 1000 | 3018))
        })
        .map(|(stmt_id, group)| {
            let statement = group
                .iter()
                .find_map(|r| {
                    let s = r.sql_text.trim();
                    (!s.is_empty()).then(|| s.to_string())
                })
                .unwrap_or_default();
            let mut tables: Vec<String> = Vec::new();
            for rec in &group {
                if let Some(tbl) = qualified_table(&rec.table_library, &rec.table_name)
                    && !tables.contains(&tbl)
                {
                    tables.push(tbl);
                }
            }
            PlanSummary {
                statement_id: stmt_id.to_string(),
                statement,
                tables,
                record_count: group.len(),
            }
        })
        .collect()
}

/// Builds a `PlanDetail` for one `statement_id` from fetched monitor records.
pub fn build_plan_detail(statement_id: &str, records: &[MonitorRecord]) -> Option<PlanDetail> {
    let group: Vec<&MonitorRecord> = records
        .iter()
        .filter(|r| r.statement_id == statement_id)
        .collect();
    if group.is_empty() {
        return None;
    }
    let statement = group
        .iter()
        .find_map(|r| {
            let s = r.sql_text.trim();
            (!s.is_empty()).then(|| s.to_string())
        })
        .unwrap_or_default();
    let mut tables: Vec<String> = Vec::new();
    let mut nodes: Vec<PlanNode> = Vec::with_capacity(group.len());
    for rec in &group {
        let table = qualified_table(&rec.table_library, &rec.table_name);
        if let Some(ref tbl) = table
            && !tables.contains(tbl)
        {
            tables.push(tbl.clone());
        }
        nodes.push(PlanNode {
            record_id: rec.record_id,
            label: record_id_label(rec.record_id),
            table,
            estimated_rows: rec.estimated_rows,
        });
    }
    Some(PlanDetail {
        statement_id: statement_id.to_string(),
        statement,
        tables,
        nodes,
        record_count: group.len(),
    })
}

/// Why plan cache inspection is unavailable on this connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanUnavailableReason {
    InsufficientAuthority,
}

/// Cleanup outcomes for result, statement, and `QTEMP` monitor table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PlanCleanup {
    pub result_closed: bool,
    pub statement_closed: bool,
    pub table_dropped: bool,
}

/// Result of `list_plan_cache`.
#[derive(Clone, PartialEq, Eq)]
pub enum PlanCacheOutcome {
    Available {
        items: Vec<PlanSummary>,
        details: Vec<PlanDetail>,
        record_count: usize,
        cleanup: PlanCleanup,
    },
    Unavailable {
        reason: PlanUnavailableReason,
        cleanup: PlanCleanup,
    },
}

impl std::fmt::Debug for PlanCacheOutcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Available {
                items,
                record_count,
                cleanup,
                ..
            } => f
                .debug_struct("PlanCacheOutcome::Available")
                .field("items", &items.len())
                .field("record_count", record_count)
                .field("cleanup", cleanup)
                .finish(),
            Self::Unavailable { reason, cleanup } => f
                .debug_struct("PlanCacheOutcome::Unavailable")
                .field("reason", reason)
                .field("cleanup", cleanup)
                .finish(),
        }
    }
}

/// Failure with partial record count and explicit cleanup evidence.
pub struct PlanFailure {
    pub dump_completed: bool,
    pub partial_records: usize,
    pub cleanup: PlanCleanup,
    pub failure: DatabaseFailure,
}

/// Result of `capture_self_plan`.
#[derive(Clone, PartialEq, Eq)]
pub struct CapturedPlan {
    pub detail: Option<PlanDetail>,
    pub record_count: usize,
    pub cleanup: PlanCleanup,
}

impl std::fmt::Debug for CapturedPlan {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CapturedPlan")
            .field("has_detail", &self.detail.is_some())
            .field("record_count", &self.record_count)
            .field("cleanup", &self.cleanup)
            .finish()
    }
}

fn is_auth_failure(failure: &DatabaseFailure) -> bool {
    if failure.cause() != DatabaseFailureCause::SqlRejected {
        return false;
    }
    let Some(diagnostics) = failure.diagnostics() else {
        return false;
    };
    let mut budget = WorkBudget::new(DatabaseLimits::default());
    let mut counter = budget.execution();
    let Ok(mut work) = counter.operation(&mut budget) else {
        return false;
    };
    (0..diagnostics.record_count()).any(|index| {
        let Some(DiagnosticRef::Sqlca(sqlca)) = diagnostics.record(index) else {
            return false;
        };
        sqlca_matches_auth(sqlca, &mut work)
    })
}

fn sqlca_matches_auth(
    sqlca: SqlcaRef<'_>,
    work: &mut crate::database::limits::OperationWork<'_>,
) -> bool {
    let Some(code) = sqlca.sql_code() else {
        return false;
    };
    let Some(state) = sqlca.sql_state() else {
        return false;
    };
    let mut decoded = [0u8; 15];
    state
        .decode_into(&mut decoded, work)
        .ok()
        .and_then(|len| std::str::from_utf8(&decoded[..len]).ok())
        .is_some_and(|st| is_plan_cache_auth_failure(code, st))
}

fn decimal_to_i64(decimal: &crate::numeric::Decimal) -> Option<i64> {
    let digits = decimal.expose_digits();
    let scale = usize::from(decimal.scale());
    let int_digits = &digits[..digits.len().checked_sub(scale)?];
    let mut acc: i128 = 0;
    for &digit in int_digits {
        acc = acc.checked_mul(10)?.checked_add(i128::from(digit))?;
    }
    if decimal.is_negative() {
        acc = -acc;
    }
    i64::try_from(acc).ok()
}

fn cell_i64(batch: &FetchBatch, row: usize, col: usize) -> Option<i64> {
    match batch.cell(row, col) {
        Some(ResultCell::Scalar(cell)) => match cell.expose() {
            CellRef::Value { value, .. } => match value.expose() {
                ValueRef::I16 { unscaled, scale: 0 } => Some(i64::from(*unscaled)),
                ValueRef::I32 { unscaled, scale: 0 } => Some(i64::from(*unscaled)),
                ValueRef::I64 { unscaled, scale: 0 } => Some(*unscaled),
                ValueRef::Decimal(decimal) => decimal_to_i64(decimal),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}

fn cell_text(batch: &FetchBatch, row: usize, col: usize) -> String {
    match batch.cell(row, col) {
        Some(ResultCell::Scalar(cell)) => match cell.expose() {
            CellRef::Value { value, .. } => match value.expose() {
                ValueRef::Text(s) | ValueRef::Clob(s) | ValueRef::Dbclob(s) => s.to_string(),
                ValueRef::I16 { unscaled, scale: 0 } => unscaled.to_string(),
                ValueRef::I32 { unscaled, scale: 0 } => unscaled.to_string(),
                ValueRef::I64 { unscaled, scale: 0 } => unscaled.to_string(),
                ValueRef::Decimal(decimal) => decimal_to_i64(decimal)
                    .map(|n| n.to_string())
                    .unwrap_or_default(),
                _ => String::new(),
            },
            _ => String::new(),
        },
        _ => String::new(),
    }
}

fn decode_monitor_row(batch: &FetchBatch, row: usize) -> Option<MonitorRecord> {
    let record_id = cell_i64(batch, row, 0)?.try_into().ok()?;
    let statement_id = cell_text(batch, row, 1).trim().to_string();
    let sql_text = cell_text(batch, row, 2);
    let table_name = cell_text(batch, row, 3);
    let table_library = cell_text(batch, row, 4);
    let estimated_rows = cell_i64(batch, row, 5);
    Some(MonitorRecord {
        record_id,
        statement_id,
        sql_text,
        table_name,
        table_library,
        estimated_rows,
    })
}

async fn drop_monitor_table(
    db: &mut Database,
    drop_sql: SqlText,
    cleanup_deadline: Deadline,
) -> Result<(), DatabaseFailure> {
    let stmt = db
        .prepare(drop_sql, StatementKind::Change, cleanup_deadline)
        .await?;
    let exec_err = match db.start_execute(&stmt, &[]) {
        Ok(pending) => pending
            .run(cleanup_deadline)
            .await
            .err()
            .map(|e| e.into_failure()),
        Err(err) => Some(err),
    };
    let close_err = db
        .close_statement(&stmt, cleanup_deadline)
        .await
        .err()
        .map(|e| e.into_parts().0);
    if let Some(err) = exec_err {
        return Err(err);
    }
    if let Some(err) = close_err {
        return Err(err);
    }
    Ok(())
}

async fn fetch_monitor_records(
    db: &mut Database,
    select_sql: SqlText,
    drop_sql: SqlText,
    max_rows: usize,
    dump_completed: bool,
    deadline: Deadline,
    cleanup_deadline: Deadline,
) -> Result<(Vec<MonitorRecord>, PlanCleanup), PlanFailure> {
    let statement = match db.prepare(select_sql, StatementKind::Query, deadline).await {
        Ok(stmt) => stmt,
        Err(failure) => {
            let dropped = drop_monitor_table(db, drop_sql, cleanup_deadline)
                .await
                .is_ok();
            return Err(PlanFailure {
                dump_completed,
                partial_records: 0,
                cleanup: PlanCleanup {
                    result_closed: true,
                    statement_closed: true,
                    table_dropped: dropped,
                },
                failure,
            });
        }
    };

    let exec_res = match db.start_execute(&statement, &[]) {
        Ok(op) => op.run(deadline).await.map_err(|e| e.into_failure()),
        Err(failure) => Err(failure),
    };
    let execution = match exec_res {
        Ok(exec) => exec,
        Err(failure) => {
            let stmt_closed = db
                .close_statement(&statement, cleanup_deadline)
                .await
                .is_ok();
            let dropped = drop_monitor_table(db, drop_sql, cleanup_deadline)
                .await
                .is_ok();
            return Err(PlanFailure {
                dump_completed,
                partial_records: 0,
                cleanup: PlanCleanup {
                    result_closed: true,
                    statement_closed: stmt_closed,
                    table_dropped: dropped,
                },
                failure,
            });
        }
    };

    let mut records: Vec<MonitorRecord> = Vec::new();
    let mut fetched_rows = 0usize;
    let mut fetch_failure: Option<DatabaseFailure> = None;
    let mut result_closed = true;

    if let Some(result) = execution.current_result() {
        while fetched_rows < max_rows {
            let remaining = (max_rows - fetched_rows).min(64) as u32;
            let Some(batch_size) = NonZeroU32::new(remaining) else {
                break;
            };
            let fetch_res = match db.start_fetch(result, batch_size) {
                Ok(pending_fetch) => pending_fetch
                    .run(deadline)
                    .await
                    .map_err(|e| e.into_failure()),
                Err(failure) => Err(failure),
            };
            match fetch_res {
                Ok(batch) => {
                    for row in 0..batch.row_count() {
                        if fetched_rows >= max_rows {
                            break;
                        }
                        fetched_rows += 1;
                        if let Some(rec) = decode_monitor_row(&batch, row) {
                            records.push(rec);
                        }
                    }
                    if batch.state() != FetchState::More {
                        break;
                    }
                }
                Err(failure) => {
                    fetch_failure = Some(failure);
                    break;
                }
            }
        }
        if let Err(err) = db.close_result(result, cleanup_deadline).await {
            result_closed = false;
            if fetch_failure.is_none() {
                fetch_failure = Some(err.into_parts().0);
            }
        }
    }

    let stmt_res = db.close_statement(&statement, cleanup_deadline).await;
    let statement_closed = stmt_res.is_ok();
    if fetch_failure.is_none()
        && let Err(err) = stmt_res
    {
        fetch_failure = Some(err.into_parts().0);
    }

    let drop_res = drop_monitor_table(db, drop_sql, cleanup_deadline).await;
    let table_dropped = drop_res.is_ok();
    if fetch_failure.is_none()
        && let Err(err) = drop_res
    {
        fetch_failure = Some(err);
    }

    let cleanup = PlanCleanup {
        result_closed,
        statement_closed,
        table_dropped,
    };

    if let Some(failure) = fetch_failure {
        return Err(PlanFailure {
            dump_completed,
            partial_records: records.len(),
            cleanup,
            failure,
        });
    }

    Ok((records, cleanup))
}

/// Dumps and reads the SQL plan cache via `QTEMP`, separating `-443/38501` authority
/// refusal from transport/SQL errors and enforcing fail-closed cleanup.
pub async fn list_plan_cache(
    db: &mut Database,
    dump_call_sql: SqlText,
    select_sql: SqlText,
    drop_sql: SqlText,
    max_rows: usize,
    deadline: Deadline,
    cleanup_deadline: Deadline,
) -> Result<PlanCacheOutcome, PlanFailure> {
    let dump_stmt = match db
        .prepare(dump_call_sql, StatementKind::Call, deadline)
        .await
    {
        Ok(stmt) => stmt,
        Err(failure) => {
            if is_auth_failure(&failure) {
                return Ok(PlanCacheOutcome::Unavailable {
                    reason: PlanUnavailableReason::InsufficientAuthority,
                    cleanup: PlanCleanup {
                        result_closed: true,
                        statement_closed: true,
                        table_dropped: false,
                    },
                });
            }
            return Err(PlanFailure {
                dump_completed: false,
                partial_records: 0,
                cleanup: PlanCleanup {
                    result_closed: true,
                    statement_closed: true,
                    table_dropped: false,
                },
                failure,
            });
        }
    };

    let exec_res = match db.start_execute(&dump_stmt, &[]) {
        Ok(op) => op.run(deadline).await.map_err(|e| e.into_failure()),
        Err(failure) => Err(failure),
    };
    let mut dump_result_closed = true;
    let mut dump_result_err = None;
    if let Ok(ref execution) = exec_res
        && let Some(result) = execution.current_result()
        && let Err(err) = db.close_result(result, cleanup_deadline).await
    {
        dump_result_closed = false;
        dump_result_err = Some(err.into_parts().0);
    }
    let close_res = db.close_statement(&dump_stmt, cleanup_deadline).await;
    let statement_closed = close_res.is_ok();

    match exec_res {
        Ok(_) => {
            if let Some(res_err) = dump_result_err {
                let dropped = drop_monitor_table(db, drop_sql, cleanup_deadline)
                    .await
                    .is_ok();
                return Err(PlanFailure {
                    dump_completed: true,
                    partial_records: 0,
                    cleanup: PlanCleanup {
                        result_closed: dump_result_closed,
                        statement_closed,
                        table_dropped: dropped,
                    },
                    failure: res_err,
                });
            }
            if let Err(close_err) = close_res {
                let dropped = drop_monitor_table(db, drop_sql, cleanup_deadline)
                    .await
                    .is_ok();
                return Err(PlanFailure {
                    dump_completed: true,
                    partial_records: 0,
                    cleanup: PlanCleanup {
                        result_closed: true,
                        statement_closed: false,
                        table_dropped: dropped,
                    },
                    failure: close_err.into_parts().0,
                });
            }
        }
        Err(failure) => {
            if is_auth_failure(&failure) {
                if !failure.cleanup().local_closed()
                    && let Err(close_err) = close_res
                {
                    return Err(PlanFailure {
                        dump_completed: false,
                        partial_records: 0,
                        cleanup: PlanCleanup {
                            result_closed: true,
                            statement_closed: false,
                            table_dropped: false,
                        },
                        failure: close_err.into_parts().0,
                    });
                }
                return Ok(PlanCacheOutcome::Unavailable {
                    reason: PlanUnavailableReason::InsufficientAuthority,
                    cleanup: PlanCleanup {
                        result_closed: true,
                        statement_closed,
                        table_dropped: false,
                    },
                });
            }
            return Err(PlanFailure {
                dump_completed: false,
                partial_records: 0,
                cleanup: PlanCleanup {
                    result_closed: true,
                    statement_closed,
                    table_dropped: false,
                },
                failure,
            });
        }
    }

    let (records, cleanup) = fetch_monitor_records(
        db,
        select_sql,
        drop_sql,
        max_rows,
        true,
        deadline,
        cleanup_deadline,
    )
    .await?;
    let items = summarize_monitor_records(&records);
    let details = items
        .iter()
        .filter_map(|item| build_plan_detail(&item.statement_id, &records))
        .collect();
    Ok(PlanCacheOutcome::Available {
        items,
        details,
        record_count: records.len(),
        cleanup,
    })
}

/// Reads self-job monitor records for `statement_id`, builds a `PlanDetail`,
/// and enforces fail-closed result/statement/`QTEMP` table cleanup.
pub async fn capture_self_plan(
    db: &mut Database,
    select_sql: SqlText,
    drop_sql: SqlText,
    statement_id: &str,
    max_rows: usize,
    deadline: Deadline,
    cleanup_deadline: Deadline,
) -> Result<CapturedPlan, PlanFailure> {
    let (records, cleanup) = fetch_monitor_records(
        db,
        select_sql,
        drop_sql,
        max_rows,
        false,
        deadline,
        cleanup_deadline,
    )
    .await?;
    let detail = build_plan_detail(statement_id, &records);
    Ok(CapturedPlan {
        detail,
        record_count: records.len(),
        cleanup,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_cache_auth_failure_matches_only_minus_443_and_38501() {
        assert!(is_plan_cache_auth_failure(-443, "38501"));
        assert!(!is_plan_cache_auth_failure(-443, "42501"));
        assert!(!is_plan_cache_auth_failure(-204, "38501"));
        assert!(!is_plan_cache_auth_failure(0, "00000"));
    }

    #[test]
    fn summarize_and_build_detail_group_records_and_deduplicate_tables() {
        let records = vec![
            MonitorRecord {
                record_id: 1000,
                statement_id: "1".into(),
                sql_text: "SELECT * FROM QIWS.QCUSTCDT".into(),
                table_name: "".into(),
                table_library: "".into(),
                estimated_rows: None,
            },
            MonitorRecord {
                record_id: 3000,
                statement_id: "1".into(),
                sql_text: "".into(),
                table_name: "QCUSTCDT".into(),
                table_library: "QIWS".into(),
                estimated_rows: Some(12),
            },
            MonitorRecord {
                record_id: 3001,
                statement_id: "1".into(),
                sql_text: "".into(),
                table_name: "QCUSTCDT".into(),
                table_library: "QIWS".into(),
                estimated_rows: Some(12),
            },
            MonitorRecord {
                record_id: 3000,
                statement_id: "2".into(),
                sql_text: "SELECT 1 FROM SYSIBM.SYSDUMMY1".into(),
                table_name: "SYSDUMMY1".into(),
                table_library: "SYSIBM".into(),
                estimated_rows: Some(1),
            },
        ];

        let summaries = summarize_monitor_records(&records);
        assert_eq!(summaries.len(), 2);
        assert_eq!(summaries[0].statement_id, "1");
        assert_eq!(summaries[0].statement, "SELECT * FROM QIWS.QCUSTCDT");
        assert_eq!(summaries[0].tables, vec!["QIWS.QCUSTCDT"]);
        assert_eq!(summaries[0].record_count, 3);

        let detail = build_plan_detail("1", &records).unwrap();
        assert_eq!(detail.nodes.len(), 3);
        assert_eq!(detail.nodes[0].label, "SQL Statement");
        assert_eq!(detail.nodes[1].label, "Table Scan");
        assert_eq!(detail.nodes[1].estimated_rows, Some(12));
        assert_eq!(detail.nodes[2].label, "Index Scan");
        assert!(build_plan_detail("missing", &records).is_none());
    }

    #[test]
    fn record_id_labels_decimal_decode_and_zero_bucket_filtering() {
        assert_eq!(record_id_label(3002), "Index Created");
        assert_eq!(record_id_label(3005), "Monitor Record");
        assert_eq!(record_id_label(3006), "Access Plan Rebuilt");
        assert_eq!(record_id_label(3007), "Optimizer Timed Out");
        assert_eq!(record_id_label(3008), "Subquery Processing");
        assert_eq!(record_id_label(3015), "Statistics Information");
        assert_eq!(record_id_label(3018), "Monitor Header");
        assert_eq!(record_id_label(3019), "Rows Retrieved");
        assert_eq!(record_id_label(3020), "Index Advised");
        assert_eq!(record_id_label(3021), "Bitmap Created");
        assert_eq!(record_id_label(3023), "Temp Hash Table Created");
        assert_eq!(record_id_label(3025), "Distinct Processing");
        assert_eq!(record_id_label(3026), "Set Operation");
        assert_eq!(record_id_label(3028), "Grouping");

        let d0 = crate::numeric::Decimal::parse("12345".into()).unwrap();
        assert_eq!(decimal_to_i64(&d0), Some(12345));
        let d_frac = crate::numeric::Decimal::parse("-42.99".into()).unwrap();
        assert_eq!(decimal_to_i64(&d_frac), Some(-42));
        let d_zero = crate::numeric::Decimal::parse("0.75".into()).unwrap();
        assert_eq!(decimal_to_i64(&d_zero), Some(0));

        // QQUCNT == 0 with only 3018/1000 headers is filtered out
        let header_only = vec![
            MonitorRecord {
                record_id: 3018,
                statement_id: "0".into(),
                sql_text: "".into(),
                table_name: "".into(),
                table_library: "".into(),
                estimated_rows: None,
            },
            MonitorRecord {
                record_id: 1000,
                statement_id: "0".into(),
                sql_text: "HEADER".into(),
                table_name: "".into(),
                table_library: "".into(),
                estimated_rows: None,
            },
            MonitorRecord {
                record_id: 3000,
                statement_id: "7".into(),
                sql_text: "SELECT 1".into(),
                table_name: "T".into(),
                table_library: "L".into(),
                estimated_rows: Some(1),
            },
        ];
        let summaries = summarize_monitor_records(&header_only);
        assert_eq!(summaries.len(), 1);
        assert_eq!(summaries[0].statement_id, "7");
    }

    fn make_sql(text: &str) -> SqlText {
        let limits = DatabaseLimits::default();
        let ledger = crate::database::limits::RetainedLedger::new(&limits);
        let mut budget = WorkBudget::new(limits);
        let mut exec = budget.execution();
        let mut work = exec.operation(&mut budget).unwrap();
        SqlText::new(
            text,
            1208,
            crate::database::request::TextMode::Short,
            &ledger,
            &mut work,
        )
        .unwrap()
    }

    fn monitor_columns_desc() -> Vec<u8> {
        let specs: [(u16, i32, u16); 5] = [
            (497, 4, 0),
            (449, 18, 1208),
            (449, 18, 1208),
            (449, 18, 1208),
            (449, 18, 1208),
        ];
        let total: i32 = specs.iter().map(|s| s.1).sum();
        let mut raw = vec![0u8; 16 + 64 * specs.len()];
        raw[4..8].copy_from_slice(&(specs.len() as i32).to_be_bytes());
        raw[12..16].copy_from_slice(&total.to_be_bytes());
        for (idx, (ty, width, ccsid)) in specs.into_iter().enumerate() {
            let off = 16 + idx * 64;
            raw[off + 2..off + 4].copy_from_slice(&ty.to_be_bytes());
            raw[off + 4..off + 8].copy_from_slice(&width.to_be_bytes());
            raw[off + 12..off + 14].copy_from_slice(&ccsid.to_be_bytes());
            raw[off + 14] = 0xF0;
        }
        raw
    }

    fn monitor_row_frame(rec_id: i32, stmt_id: &str, sql: &str, tbl: &str, lib: &str) -> Vec<u8> {
        let vc = |s: &str| -> Vec<u8> {
            let raw = s.as_bytes();
            let mut buf = Vec::with_capacity(18);
            buf.extend_from_slice(&(raw.len() as u16).to_be_bytes());
            buf.extend_from_slice(raw);
            buf.resize(18, 0);
            buf
        };
        let mut row = Vec::with_capacity(76);
        row.extend_from_slice(&rec_id.to_be_bytes());
        row.extend_from_slice(&vc(stmt_id));
        row.extend_from_slice(&vc(sql));
        row.extend_from_slice(&vc(tbl));
        row.extend_from_slice(&vc(lib));
        let mut payload = Vec::new();
        payload.extend_from_slice(&1i32.to_be_bytes());
        payload.extend_from_slice(&1i32.to_be_bytes());
        payload.extend_from_slice(&5u16.to_be_bytes());
        payload.extend_from_slice(&2u16.to_be_bytes());
        payload.extend_from_slice(&[0; 4]);
        payload.extend_from_slice(&(row.len() as i32).to_be_bytes());
        for _ in 0..5 {
            payload.extend_from_slice(&0i16.to_be_bytes());
        }
        payload.extend_from_slice(&row);
        payload
    }

    #[tokio::test]
    async fn capture_self_plan_fetches_detail_and_reports_partial_failure_without_dump() {
        use super::super::{
            open_tests::{closed, deadline, options, request},
            statement_tests::{full_sqlca, opened_database, response},
        };
        use tokio::io::AsyncWriteExt;

        // 1. Success: 2 monitor rows + DROP TABLE QTEMP.TS5250SELF
        let (mut db, mut peer) = opened_database(options(), 0x0007_0500).await;
        let cols = monitor_columns_desc();
        let r1 = monitor_row_frame(1000, "1", "SELECT 1", "", "");
        let r2 = monitor_row_frame(3000, "1", "", "QCUSTCDT", "QIWS");
        let host = tokio::spawn(async move {
            request(&mut peer, 3, 0x1d00).await;
            peer.write_all(&response(3, 0, 0, &[])).await.unwrap();
            request(&mut peer, 4, 0x1803).await;
            peer.write_all(&response(4, 0, 0, &[(0x380d, &[]), (0x380c, &cols)]))
                .await
                .unwrap();
            request(&mut peer, 5, 0x1804).await;
            peer.write_all(&response(
                5,
                0,
                0,
                &[(0x3807, &full_sqlca(0)), (0x380c, &cols)],
            ))
            .await
            .unwrap();
            request(&mut peer, 6, 0x180b).await;
            peer.write_all(&response(6, 0, 0, &[(0x380e, &r1)]))
                .await
                .unwrap();
            request(&mut peer, 7, 0x180b).await;
            peer.write_all(&response(7, 2, 701, &[(0x380e, &r2)]))
                .await
                .unwrap();
            request(&mut peer, 8, 0x180a).await;
            peer.write_all(&response(8, 0, 0, &[])).await.unwrap();
            request(&mut peer, 9, 0x1d02).await;
            peer.write_all(&response(9, 0, 0, &[])).await.unwrap();
            request(&mut peer, 10, 0x1f01).await;
            peer.write_all(&response(10, 0, 0, &[])).await.unwrap();
            request(&mut peer, 11, 0x1d00).await;
            peer.write_all(&response(11, 0, 0, &[])).await.unwrap();
            request(&mut peer, 12, 0x1803).await;
            peer.write_all(&response(12, 0, 0, &[(0x380d, &[])]))
                .await
                .unwrap();
            request(&mut peer, 13, 0x1805).await;
            peer.write_all(&response(13, 0, 0, &[(0x3807, &full_sqlca(0))]))
                .await
                .unwrap();
            request(&mut peer, 14, 0x1d02).await;
            peer.write_all(&response(14, 0, 0, &[])).await.unwrap();
            request(&mut peer, 15, 0x1f01).await;
            peer.write_all(&response(15, 0, 0, &[])).await.unwrap();
        });
        let captured = capture_self_plan(
            &mut db,
            make_sql("SELECT QQRID, QQUCNT, QQ1000, QQTFN, QQTLN FROM QTEMP.TS5250SELF"),
            make_sql("DROP TABLE QTEMP.TS5250SELF"),
            "1",
            64,
            deadline(),
            deadline(),
        )
        .await
        .ok()
        .expect("capture_self_plan must succeed");
        assert_eq!(captured.record_count, 2);
        assert!(captured.cleanup.table_dropped);
        assert!(captured.cleanup.statement_closed);
        assert_eq!(captured.detail.as_ref().unwrap().nodes.len(), 2);
        assert!(!format!("{captured:?}").contains("QCUSTCDT"));
        host.await.unwrap();

        // 2. Partial fetch failure -> dump_completed == false, partial_records == 1
        let (mut db, mut peer) = opened_database(options(), 0x0007_0500).await;
        let cols = monitor_columns_desc();
        let r1 = monitor_row_frame(1000, "1", "SELECT 1", "", "");
        let host = tokio::spawn(async move {
            request(&mut peer, 3, 0x1d00).await;
            peer.write_all(&response(3, 0, 0, &[])).await.unwrap();
            request(&mut peer, 4, 0x1803).await;
            peer.write_all(&response(4, 0, 0, &[(0x380d, &[]), (0x380c, &cols)]))
                .await
                .unwrap();
            request(&mut peer, 5, 0x1804).await;
            peer.write_all(&response(
                5,
                0,
                0,
                &[(0x3807, &full_sqlca(0)), (0x380c, &cols)],
            ))
            .await
            .unwrap();
            request(&mut peer, 6, 0x180b).await;
            peer.write_all(&response(6, 0, 0, &[(0x380e, &r1)]))
                .await
                .unwrap();
            request(&mut peer, 7, 0x180b).await;
            peer.write_all(&response(7, 7, -901, &[(0x3807, &full_sqlca(-901))]))
                .await
                .unwrap();
            closed(&mut peer).await;
        });
        let err = capture_self_plan(
            &mut db,
            make_sql("SELECT QQRID, QQUCNT, QQ1000, QQTFN, QQTLN FROM QTEMP.TS5250SELF"),
            make_sql("DROP TABLE QTEMP.TS5250SELF"),
            "1",
            64,
            deadline(),
            deadline(),
        )
        .await
        .err()
        .expect("partial fetch must fail");
        assert!(!err.dump_completed);
        assert_eq!(err.partial_records, 1);
        host.await.unwrap();
    }
}
