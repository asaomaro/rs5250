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
    if input.is_empty() {
        return Err(ImportError::EmptyInput);
    }

    let mut records: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut cell = String::new();
    let mut in_quotes = false;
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
}
