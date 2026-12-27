//! Bounded CSV/TSV import, parameterized batch INSERT, and ordered SQL batch execution
//! built on top of `Database` (`T11.sql-workflow-api-linux`).

use super::{Database, DatabaseFailure, Deadline};
use crate::database::{
    binding::Binding,
    request::{SqlText, StatementKind},
    value::SqlValue,
};
use std::ops::RangeInclusive;

/// Bounds for delimited text import parsing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportLimits {
    pub max_rows: usize,
    pub max_columns: usize,
    pub max_cell_bytes: usize,
}

impl Default for ImportLimits {
    fn default() -> Self {
        Self {
            max_rows: 10_000,
            max_columns: 128,
            max_cell_bytes: 4_096,
        }
    }
}

/// Parsed delimited table (header row + data rows).
/// `Debug` is redacted so user cell data is never leaked into diagnostic logs.
#[derive(Clone, PartialEq, Eq)]
pub struct ImportTable {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

impl std::fmt::Debug for ImportTable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImportTable")
            .field("columns", &self.headers.len())
            .field("rows", &self.rows.len())
            .finish()
    }
}

/// Errors returned by `parse_delimited_import`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    EmptyInput,
    UnterminatedQuote,
    RaggedRow {
        row: usize,
        expected: usize,
        actual: usize,
    },
    LimitExceeded,
}

/// Parses bounded RFC 4180 CSV/TSV text into a header row and uniform data rows.
pub fn parse_delimited_import(
    input: &str,
    delimiter: char,
    limits: ImportLimits,
) -> Result<ImportTable, ImportError> {
    if limits.max_columns == 0 || limits.max_cell_bytes == 0 {
        return Err(ImportError::LimitExceeded);
    }
    let input = input.strip_prefix('\u{FEFF}').unwrap_or(input);
    if input.is_empty() {
        return Err(ImportError::EmptyInput);
    }

    let mut records: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut cell = String::new();
    let mut in_quotes = false;
    let mut after_quote = false;
    let mut field_start = true;
    let mut chars = input.chars().peekable();

    let push_cell = |row: &mut Vec<String>, cell: &mut String| -> Result<(), ImportError> {
        if row.len() >= limits.max_columns {
            return Err(ImportError::LimitExceeded);
        }
        row.push(std::mem::take(cell));
        Ok(())
    };

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    let _ = chars.next();
                    if cell.len() + 1 > limits.max_cell_bytes {
                        return Err(ImportError::LimitExceeded);
                    }
                    cell.push('"');
                } else {
                    in_quotes = false;
                    after_quote = true;
                }
            } else {
                if cell.len() + ch.len_utf8() > limits.max_cell_bytes {
                    return Err(ImportError::LimitExceeded);
                }
                cell.push(ch);
            }
        } else if ch == '"' && field_start {
            in_quotes = true;
            field_start = false;
        } else if ch == delimiter {
            push_cell(&mut row, &mut cell)?;
            field_start = true;
            after_quote = false;
        } else if ch == '\r' || ch == '\n' {
            if ch == '\r' && chars.peek() == Some(&'\n') {
                let _ = chars.next();
            }
            // Ignore trailing empty line after the final newline unless an empty quoted field was parsed.
            if field_start && row.is_empty() && cell.is_empty() && chars.peek().is_none() {
                break;
            }
            push_cell(&mut row, &mut cell)?;
            if !records.is_empty() && records.len() > limits.max_rows {
                return Err(ImportError::LimitExceeded);
            }
            records.push(std::mem::take(&mut row));
            field_start = true;
            after_quote = false;
        } else if after_quote {
            return Err(ImportError::UnterminatedQuote);
        } else {
            if cell.len() + ch.len_utf8() > limits.max_cell_bytes {
                return Err(ImportError::LimitExceeded);
            }
            cell.push(ch);
            field_start = false;
        }
    }

    if in_quotes {
        return Err(ImportError::UnterminatedQuote);
    }

    if !field_start || !row.is_empty() || !cell.is_empty() {
        push_cell(&mut row, &mut cell)?;
        records.push(row);
    }

    if records.is_empty() {
        return Err(ImportError::EmptyInput);
    }

    let headers = records.remove(0);
    if headers.is_empty() || headers.iter().all(String::is_empty) {
        return Err(ImportError::EmptyInput);
    }
    if records.len() > limits.max_rows {
        return Err(ImportError::LimitExceeded);
    }

    let expected = headers.len();
    for (idx, data_row) in records.iter().enumerate() {
        if data_row.len() != expected {
            return Err(ImportError::RaggedRow {
                row: idx + 1,
                expected,
                actual: data_row.len(),
            });
        }
    }

    Ok(ImportTable {
        headers,
        rows: records,
    })
}

/// Summary of a parameterized batch INSERT run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchInsertReport {
    /// Number of rows confirmed committed before completion or failure.
    pub committed_rows: usize,
    /// 1-based range of rows whose outcome is uncertain due to mid-batch failure.
    pub uncertain_range: Option<RangeInclusive<usize>>,
    /// Whether the prepared INSERT statement was explicitly closed.
    pub statement_closed: bool,
}

/// Partial-completion failure returned by `execute_batch_insert`.
pub struct BatchInsertFailure {
    pub report: BatchInsertReport,
    pub failure: DatabaseFailure,
}

/// Executes a parameterized INSERT statement across `rows` on one `Database` owner.
///
/// Always attempts explicit `close_statement` under `cleanup_deadline`, and on
/// mid-batch failure separates confirmed `committed_rows` from `uncertain_range`.
pub async fn execute_batch_insert(
    db: &mut Database,
    insert_sql: SqlText,
    rows: &[Vec<SqlValue>],
    deadline: Deadline,
    cleanup_deadline: Deadline,
) -> Result<BatchInsertReport, BatchInsertFailure> {
    if rows.is_empty() {
        return Ok(BatchInsertReport {
            committed_rows: 0,
            uncertain_range: None,
            statement_closed: true,
        });
    }

    let statement = match db
        .prepare(insert_sql, StatementKind::Change, deadline)
        .await
    {
        Ok(stmt) => stmt,
        Err(failure) => {
            return Err(BatchInsertFailure {
                report: BatchInsertReport {
                    committed_rows: 0,
                    uncertain_range: None,
                    statement_closed: true,
                },
                failure,
            });
        }
    };

    let mut committed_rows = 0usize;
    let mut failed: Option<(usize, DatabaseFailure)> = None;

    for (index, row) in rows.iter().enumerate() {
        let row_num = index + 1;
        let bindings: Vec<Binding<'_>> = row.iter().map(Binding::Value).collect();
        let pending = match db.start_execute(&statement, &bindings) {
            Ok(op) => op,
            Err(failure) => {
                failed = Some((row_num, failure));
                break;
            }
        };
        match pending.run(deadline).await {
            Ok(execution) => {
                if let Some(result) = execution.current_result()
                    && let Err(err) = db.close_result(result, cleanup_deadline).await
                {
                    failed = Some((row_num, err.into_parts().0));
                    break;
                }
                committed_rows += 1;
            }
            Err(err) => {
                failed = Some((row_num, err.into_failure()));
                break;
            }
        }
    }

    let close_res = db.close_statement(&statement, cleanup_deadline).await;
    let statement_closed = close_res.is_ok();

    if let Some((row_num, failure)) = failed {
        return Err(BatchInsertFailure {
            report: BatchInsertReport {
                committed_rows,
                uncertain_range: Some(row_num..=row_num),
                statement_closed,
            },
            failure,
        });
    }

    if let Err(close_err) = close_res {
        return Err(BatchInsertFailure {
            report: BatchInsertReport {
                committed_rows,
                uncertain_range: None,
                statement_closed: false,
            },
            failure: close_err.into_parts().0,
        });
    }

    Ok(BatchInsertReport {
        committed_rows,
        uncertain_range: None,
        statement_closed: true,
    })
}

/// Summary of an ordered multi-statement SQL batch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SqlBatchReport {
    pub completed_statements: usize,
    /// 1-based range of the statement whose execution failed or was interrupted.
    pub uncertain_range: Option<RangeInclusive<usize>>,
    pub statement_closed: bool,
}

/// Partial-completion failure returned by `execute_sql_batch`.
pub struct SqlBatchFailure {
    pub report: SqlBatchReport,
    pub failure: DatabaseFailure,
}

/// Executes an ordered list of SQL statements sequentially, stopping on first failure
/// and always attempting explicit statement cleanup under `cleanup_deadline`.
pub async fn execute_sql_batch(
    db: &mut Database,
    statements: Vec<SqlText>,
    deadline: Deadline,
    cleanup_deadline: Deadline,
) -> Result<SqlBatchReport, SqlBatchFailure> {
    let mut completed_statements = 0usize;

    for (index, sql) in statements.into_iter().enumerate() {
        let stmt_num = index + 1;
        let statement = match db.prepare(sql, StatementKind::Change, deadline).await {
            Ok(stmt) => stmt,
            Err(failure) => {
                return Err(SqlBatchFailure {
                    report: SqlBatchReport {
                        completed_statements,
                        uncertain_range: Some(stmt_num..=stmt_num),
                        statement_closed: true,
                    },
                    failure,
                });
            }
        };

        let exec_res = match db.start_execute(&statement, &[]) {
            Ok(op) => op.run(deadline).await.map_err(|e| e.into_failure()),
            Err(failure) => Err(failure),
        };
        let mut exec_failure = match exec_res {
            Ok(execution) => {
                if let Some(result) = execution.current_result() {
                    db.close_result(result, cleanup_deadline)
                        .await
                        .err()
                        .map(|e| e.into_parts().0)
                } else {
                    None
                }
            }
            Err(failure) => Some(failure),
        };

        let close_res = db.close_statement(&statement, cleanup_deadline).await;
        let statement_closed = close_res.is_ok();

        if let Some(failure) = exec_failure.take() {
            return Err(SqlBatchFailure {
                report: SqlBatchReport {
                    completed_statements,
                    uncertain_range: Some(stmt_num..=stmt_num),
                    statement_closed,
                },
                failure,
            });
        }
        if let Err(close_err) = close_res {
            return Err(SqlBatchFailure {
                report: SqlBatchReport {
                    completed_statements: completed_statements + 1,
                    uncertain_range: None,
                    statement_closed: false,
                },
                failure: close_err.into_parts().0,
            });
        }
        completed_statements += 1;
    }

    Ok(SqlBatchReport {
        completed_statements,
        uncertain_range: None,
        statement_closed: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_delimited_import_handles_csv_quotes_crlf_and_tsv() {
        let csv = "id,name,note\r\n1,\"Alice\",\"say \"\"hi\"\"\"\r\n2,Bob,plain\r\n";
        let table = parse_delimited_import(csv, ',', ImportLimits::default()).unwrap();
        assert_eq!(table.headers, vec!["id", "name", "note"]);
        assert_eq!(table.rows.len(), 2);
        assert_eq!(table.rows[0], vec!["1", "Alice", "say \"hi\""]);
        assert_eq!(table.rows[1], vec!["2", "Bob", "plain"]);

        let tsv = "a\tb\n10\t20\n";
        let t = parse_delimited_import(tsv, '\t', ImportLimits::default()).unwrap();
        assert_eq!(t.headers, vec!["a", "b"]);
        assert_eq!(t.rows, vec![vec!["10", "20"]]);

        // Single-column trailing empty quoted row must be preserved.
        let single = parse_delimited_import("a\n\"\"\n", ',', ImportLimits::default()).unwrap();
        assert_eq!(single.rows, vec![vec![""]]);
        let single_eof = parse_delimited_import("a\n\"\"", ',', ImportLimits::default()).unwrap();
        assert_eq!(single_eof.rows, vec![vec![""]]);
        assert!(!format!("{table:?}").contains("Alice"));
    }

    #[test]
    fn parse_delimited_import_strips_leading_utf8_bom() {
        let csv = "\u{FEFF}id,name\r\n1,Alice\r\n";
        let table = parse_delimited_import(csv, ',', ImportLimits::default()).unwrap();
        assert_eq!(table.headers, vec!["id", "name"]);
        assert_eq!(table.rows, vec![vec!["1", "Alice"]]);

        let quoted = "\u{FEFF}\"id\",\"name\"\n2,\"Bob\"\n";
        let table = parse_delimited_import(quoted, ',', ImportLimits::default()).unwrap();
        assert_eq!(table.headers, vec!["id", "name"]);
        assert_eq!(table.rows, vec![vec!["2", "Bob"]]);

        assert_eq!(
            parse_delimited_import("\u{FEFF}", ',', ImportLimits::default()),
            Err(ImportError::EmptyInput)
        );
    }

    #[test]
    fn parse_delimited_import_rejects_empty_ragged_unterminated_and_limits() {
        assert_eq!(
            parse_delimited_import("", ',', ImportLimits::default()),
            Err(ImportError::EmptyInput)
        );
        assert_eq!(
            parse_delimited_import("a,b\n1,\"unclosed", ',', ImportLimits::default()),
            Err(ImportError::UnterminatedQuote)
        );
        assert_eq!(
            parse_delimited_import("a,b\n1,\"ok\"junk\n", ',', ImportLimits::default()),
            Err(ImportError::UnterminatedQuote)
        );
        assert_eq!(
            parse_delimited_import("a,b\n1,2\n3\n", ',', ImportLimits::default()),
            Err(ImportError::RaggedRow {
                row: 2,
                expected: 2,
                actual: 1,
            })
        );
        assert_eq!(
            parse_delimited_import(
                "a,b\n1,2\n3,4\n",
                ',',
                ImportLimits {
                    max_rows: 1,
                    max_columns: 2,
                    max_cell_bytes: 16,
                }
            ),
            Err(ImportError::LimitExceeded)
        );
        assert_eq!(
            parse_delimited_import(
                "a,b\n12345,2\n",
                ',',
                ImportLimits {
                    max_rows: 10,
                    max_columns: 2,
                    max_cell_bytes: 4,
                }
            ),
            Err(ImportError::LimitExceeded)
        );
    }

    fn make_sql(text: &str) -> SqlText {
        let limits = crate::database::limits::DatabaseLimits::default();
        let ledger = crate::database::limits::RetainedLedger::new(&limits);
        let mut budget = crate::database::limits::WorkBudget::new(limits);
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

    fn make_int(value: i32) -> SqlValue {
        let limits = crate::database::limits::DatabaseLimits::default();
        let ledger = crate::database::limits::RetainedLedger::new(&limits);
        let mut budget = crate::database::limits::WorkBudget::new(limits);
        let mut exec = budget.execution();
        let mut work = exec.operation(&mut budget).unwrap();
        SqlValue::signed32(value, 0, &ledger, &mut work).unwrap()
    }

    fn int_marker_desc() -> Vec<u8> {
        let mut raw = vec![0u8; 16 + 64];
        raw[4..8].copy_from_slice(&1i32.to_be_bytes());
        raw[12..16].copy_from_slice(&4i32.to_be_bytes());
        let off = 16;
        raw[off + 2..off + 4].copy_from_slice(&497u16.to_be_bytes());
        raw[off + 4..off + 8].copy_from_slice(&4i32.to_be_bytes());
        raw[off + 14] = 0xF0;
        raw
    }

    #[tokio::test]
    async fn execute_sql_batch_runs_multiple_statements_and_reports_second_failure() {
        use super::super::{
            open_tests::{deadline, options, request},
            statement_tests::{full_sqlca, opened_database, response},
        };
        use tokio::io::AsyncWriteExt;

        // 1. Two-statement success
        let (mut db, mut peer) = opened_database(options(), 0x0007_0500).await;
        let host = tokio::spawn(async move {
            let mut corr = 3u32;
            for _ in 0..2 {
                request(&mut peer, corr, 0x1d00).await;
                peer.write_all(&response(corr, 0, 0, &[])).await.unwrap();
                corr += 1;
                request(&mut peer, corr, 0x1803).await;
                peer.write_all(&response(corr, 0, 0, &[(0x380d, &[])]))
                    .await
                    .unwrap();
                corr += 1;
                request(&mut peer, corr, 0x1805).await;
                peer.write_all(&response(corr, 0, 0, &[(0x3807, &full_sqlca(0))]))
                    .await
                    .unwrap();
                corr += 1;
                request(&mut peer, corr, 0x1d02).await;
                peer.write_all(&response(corr, 0, 0, &[])).await.unwrap();
                corr += 1;
                request(&mut peer, corr, 0x1f01).await;
                peer.write_all(&response(corr, 0, 0, &[])).await.unwrap();
                corr += 1;
            }
        });
        let report = execute_sql_batch(
            &mut db,
            vec![
                make_sql("DELETE FROM QTEMP.T1"),
                make_sql("DELETE FROM QTEMP.T2"),
            ],
            deadline(),
            deadline(),
        )
        .await
        .ok()
        .expect("two-statement batch should succeed");
        assert_eq!(report.completed_statements, 2);
        assert_eq!(report.uncertain_range, None);
        assert!(report.statement_closed);
        host.await.unwrap();

        // 2. Second statement fails -> completed_statements == 1, uncertain_range == 2..=2
        let (mut db, mut peer) = opened_database(options(), 0x0007_0500).await;
        let host = tokio::spawn(async move {
            let mut corr = 3u32;
            // First succeeds
            request(&mut peer, corr, 0x1d00).await;
            peer.write_all(&response(corr, 0, 0, &[])).await.unwrap();
            corr += 1;
            request(&mut peer, corr, 0x1803).await;
            peer.write_all(&response(corr, 0, 0, &[(0x380d, &[])]))
                .await
                .unwrap();
            corr += 1;
            request(&mut peer, corr, 0x1805).await;
            peer.write_all(&response(corr, 0, 0, &[(0x3807, &full_sqlca(0))]))
                .await
                .unwrap();
            corr += 1;
            request(&mut peer, corr, 0x1d02).await;
            peer.write_all(&response(corr, 0, 0, &[])).await.unwrap();
            corr += 1;
            request(&mut peer, corr, 0x1f01).await;
            peer.write_all(&response(corr, 0, 0, &[])).await.unwrap();
            corr += 1;
            // Second rejected on execute
            request(&mut peer, corr, 0x1d00).await;
            peer.write_all(&response(corr, 0, 0, &[])).await.unwrap();
            corr += 1;
            request(&mut peer, corr, 0x1803).await;
            peer.write_all(&response(corr, 0, 0, &[(0x380d, &[])]))
                .await
                .unwrap();
            corr += 1;
            request(&mut peer, corr, 0x1805).await;
            peer.write_all(&response(corr, 7, -803, &[(0x3807, &full_sqlca(-803))]))
                .await
                .unwrap();
        });
        let err = execute_sql_batch(
            &mut db,
            vec![
                make_sql("DELETE FROM QTEMP.T1"),
                make_sql("DELETE FROM QTEMP.T2"),
            ],
            deadline(),
            deadline(),
        )
        .await
        .err()
        .expect("second statement must fail");
        assert_eq!(err.report.completed_statements, 1);
        assert_eq!(err.report.uncertain_range, Some(2..=2));
        host.await.unwrap();
    }

    #[tokio::test]
    async fn execute_batch_insert_reports_partial_completion_and_handles_drop_cancellation() {
        use super::super::{
            open_tests::{closed, deadline, options, request},
            statement_tests::{full_sqlca, opened_database, response},
        };
        use tokio::io::AsyncWriteExt;

        // 1. 2-row insert where row 2 is rejected -> committed_rows == 1, uncertain_range == 2..=2
        let (mut db, mut peer) = opened_database(options(), 0x0007_0500).await;
        let desc = int_marker_desc();
        let host = tokio::spawn(async move {
            request(&mut peer, 3, 0x1d00).await;
            peer.write_all(&response(3, 0, 0, &[])).await.unwrap();
            request(&mut peer, 4, 0x1803).await;
            peer.write_all(&response(4, 0, 0, &[(0x380d, &desc)]))
                .await
                .unwrap();
            // Row 1: ChangeDescriptor + Execute
            request(&mut peer, 5, 0x1e00).await;
            peer.write_all(&response(5, 0, 0, &[])).await.unwrap();
            request(&mut peer, 6, 0x1805).await;
            peer.write_all(&response(6, 0, 0, &[(0x3807, &full_sqlca(0))]))
                .await
                .unwrap();
            // Row 2: ChangeDescriptor + Execute rejected
            request(&mut peer, 7, 0x1e00).await;
            peer.write_all(&response(7, 0, 0, &[])).await.unwrap();
            request(&mut peer, 8, 0x1805).await;
            peer.write_all(&response(8, 7, -803, &[(0x3807, &full_sqlca(-803))]))
                .await
                .unwrap();
            closed(&mut peer).await;
        });
        let err = execute_batch_insert(
            &mut db,
            make_sql("INSERT INTO QTEMP.T1 VALUES (?)"),
            &[vec![make_int(1)], vec![make_int(2)]],
            deadline(),
            deadline(),
        )
        .await
        .err()
        .expect("second row must fail");
        assert_eq!(err.report.committed_rows, 1);
        assert_eq!(err.report.uncertain_range, Some(2..=2));
        host.await.unwrap();

        // 2. Future drop cancellation mid-execute closes the conversation cleanly
        let (mut db, mut peer) = opened_database(options(), 0x0007_0500).await;
        let desc = int_marker_desc();
        let host = tokio::spawn(async move {
            request(&mut peer, 3, 0x1d00).await;
            peer.write_all(&response(3, 0, 0, &[])).await.unwrap();
            request(&mut peer, 4, 0x1803).await;
            peer.write_all(&response(4, 0, 0, &[(0x380d, &desc)]))
                .await
                .unwrap();
            request(&mut peer, 5, 0x1e00).await;
            peer.write_all(&response(5, 0, 0, &[])).await.unwrap();
            request(&mut peer, 6, 0x1805).await;
            // Hold without replying; caller will cancel by dropping the future
            closed(&mut peer).await;
        });
        let rows = [vec![make_int(1)]];
        let sql = make_sql("INSERT INTO QTEMP.T1 VALUES (?)");
        let cancelled = tokio::time::timeout(
            std::time::Duration::from_millis(80),
            execute_batch_insert(&mut db, sql, &rows, deadline(), deadline()),
        )
        .await;
        assert!(
            cancelled.is_err(),
            "future must be cancelled by timeout/drop"
        );
        drop(db);
        host.await.unwrap();
    }
}
