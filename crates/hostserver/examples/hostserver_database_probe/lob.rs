//! Fixed LOB scenarios verify byte units, decoded SBCS text and acknowledged locator lifetimes.
use super::{DEFAULT_CCSID, database_failure, fixed_failure, operation_deadline, read_only};
use serde_json::Value;
use std::{num::NonZeroU32, time::Duration};
use ts5250_hostserver::{
    client::database::{
        Database, DatabaseFailureCause, FetchState, LobTokenRef, ResultCell, StatementBinding,
        StatementToken,
    },
    database::{
        error::DatabaseErrorKind,
        format::{DescriptorRole, FieldClass, LocatorKind, MetadataRecordRef},
        limits::{DatabaseLimits, RetainedLedger, WorkBudget},
        lob::{LobLength, LobOffset, LobRange, LobUnit},
        request::{SqlText, StatementKind, TextMode},
        row::RowCellRef,
    },
};

const OUTPUT_BYTES: [u8; 3] = [1, 2, 0xff];
const OUTPUT_TEXT: &str = "ABC";
pub(super) const LOCATOR_THRESHOLD: u32 = 1;

pub(super) struct Fixtures {
    output: SqlText,
    input_blob: SqlText,
    input_clob: SqlText,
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
            output: encode(
                "VALUES (CAST(X'0102FF' AS BLOB(32)), CAST('ABC' AS CLOB(32) CCSID 37))",
            )?,
            input_blob: encode("VALUES CAST(LENGTH(CAST(? AS BLOB(32))) AS INTEGER)")?,
            input_clob: encode("VALUES CAST(LENGTH(CAST(? AS CLOB(32) CCSID 37)) AS INTEGER)")?,
        })
    }
}

fn mismatch() -> Value {
    fixed_failure("fixture_mismatch", "database_exchange")
}

fn chunk_units(bytes: u64) -> Result<LobLength, Value> {
    LobLength::new(LobUnit::Bytes, bytes).map_err(|_| mismatch())
}

fn byte_position(bytes: u64) -> Result<LobOffset, Value> {
    LobOffset::new(LobUnit::Bytes, bytes).map_err(|_| mismatch())
}

async fn verify_bytes(
    db: &mut Database,
    token: LobTokenRef<'_>,
    expected: &[u8],
    timeout: Duration,
) -> Result<(), Value> {
    let report = db
        .lob_length(token, operation_deadline(timeout)?)
        .await
        .map_err(|error| database_failure(&error))?;
    let length = chunk_units(u64::try_from(expected.len()).map_err(|_| mismatch())?)?;
    if report.length() != length {
        return Err(mismatch());
    }
    let mut offset = 0;
    for _ in 0..expected.len() {
        let range =
            LobRange::new(byte_position(offset)?, chunk_units(2)?).map_err(|_| mismatch())?;
        let result = db
            .read_lob_chunk(token, range, operation_deadline(timeout)?)
            .await
            .map_err(|error| database_failure(&error))?;
        let next = result.next_position().units();
        let from = usize::try_from(offset).map_err(|_| mismatch())?;
        let to = usize::try_from(next).map_err(|_| mismatch())?;
        if result.position() != range.offset()
            || result.current_length() != length
            || next <= offset
            || expected.get(from..to) != Some(result.bytes())
        {
            return Err(mismatch());
        }
        if result.end() {
            return if next == length.units() {
                Ok(())
            } else {
                Err(mismatch())
            };
        }
        offset = next;
    }
    Err(mismatch())
}

async fn verify_text(
    db: &mut Database,
    token: LobTokenRef<'_>,
    timeout: Duration,
) -> Result<(), Value> {
    let mut reader = db
        .text_reader(token, operation_deadline(timeout)?)
        .map_err(|error| database_failure(&error))?;
    let length = chunk_units(u64::try_from(OUTPUT_TEXT.len()).map_err(|_| mismatch())?)?;
    let mut expected = OUTPUT_TEXT;
    for _ in 0..OUTPUT_TEXT.len() {
        let chunk = reader
            .read_next(db, chunk_units(2)?, operation_deadline(timeout)?)
            .await
            .map_err(|error| database_failure(&error))?
            .ok_or_else(mismatch)?;
        if chunk.current_length() != length || chunk.source_length().units() == 0 {
            return Err(mismatch());
        }
        expected = expected.strip_prefix(chunk.text()).ok_or_else(mismatch)?;
        if chunk.end() {
            return if expected.is_empty() && chunk.next_position().units() == length.units() {
                Ok(())
            } else {
                Err(mismatch())
            };
        }
    }
    Err(mismatch())
}

async fn free_and_verify(
    db: &mut Database,
    token: LobTokenRef<'_>,
    timeout: Duration,
) -> Result<(), Value> {
    db.free_lob(token, operation_deadline(timeout)?)
        .await
        .map_err(|error| database_failure(error.failure()))?;
    match db.lob_length(token, operation_deadline(timeout)?).await {
        Err(error)
            if error.cause() == DatabaseFailureCause::Local(DatabaseErrorKind::StaleResource) =>
        {
            Ok(())
        }
        Err(error) => Err(database_failure(&error)),
        Ok(_) => Err(mismatch()),
    }
}

async fn output(
    db: &mut Database,
    statement: &StatementToken,
    timeout: Duration,
) -> Result<(), Value> {
    let pending = db
        .start_execute(statement, &[])
        .map_err(|error| database_failure(&error))?;
    let execution = pending
        .run(operation_deadline(timeout)?)
        .await
        .map_err(|error| database_failure(error.failure()))?;
    let result = execution.current_result().ok_or_else(mismatch)?;
    let pending = db
        .start_fetch(result, NonZeroU32::MIN)
        .map_err(|error| database_failure(&error))?;
    let batch = pending
        .run(operation_deadline(timeout)?)
        .await
        .map_err(|error| database_failure(error.failure()))?;
    let (Some(ResultCell::Lob(blob)), Some(ResultCell::Lob(clob))) =
        (batch.cell(0, 0), batch.cell(0, 1))
    else {
        return Err(mismatch());
    };
    let row = batch
        .rows()
        .and_then(|rows| rows.row(0))
        .ok_or_else(mismatch)?;
    if batch.row_count() != 1
        || row.len() != 2
        || !matches!(
            row.cell(0),
            Some(RowCellRef::Locator {
                kind: LocatorKind::Blob,
                ..
            })
        )
        || !matches!(
            row.cell(1),
            Some(RowCellRef::Locator {
                kind: LocatorKind::Clob,
                ..
            })
        )
    {
        return Err(mismatch());
    }
    let blob = LobTokenRef::Output(blob);
    let clob = LobTokenRef::Output(clob);
    verify_bytes(db, blob, &OUTPUT_BYTES, timeout).await?;
    verify_text(db, clob, timeout).await?;
    free_and_verify(db, blob, timeout).await?;
    free_and_verify(db, clob, timeout).await?;
    if batch.state() == FetchState::More {
        let end = db
            .start_fetch(result, NonZeroU32::MIN)
            .map_err(|error| database_failure(&error))?
            .run(operation_deadline(timeout)?)
            .await
            .map_err(|error| database_failure(error.failure()))?;
        if end.row_count() != 0 || end.state() == FetchState::More {
            return Err(mismatch());
        }
    }
    db.close_result(result, operation_deadline(timeout)?)
        .await
        .map_err(|error| database_failure(error.failure()))?;
    Ok(())
}

async fn input(
    db: &mut Database,
    statement: &StatementToken,
    expected_kind: LocatorKind,
    bytes: [u8; 3],
    replacement: u8,
    timeout: Duration,
) -> Result<(), Value> {
    let metadata = db
        .statement_metadata(statement)
        .map_err(|error| fixed_failure(error.kind().code(), "database_exchange"))?
        .ok_or_else(mismatch)?;
    let matching_type = (0..metadata.record_count()).any(|index| {
        let Some(MetadataRecordRef::Descriptors(sets)) = metadata.record(index) else {
            return false;
        };
        sets.role() == DescriptorRole::Markers
            && sets.len() == 1
            && sets
                .field(0)
                .is_some_and(|field| field.class() == FieldClass::Locator(expected_kind))
    });
    if !matching_type {
        return Err(mismatch());
    }
    let token = db
        .create_input_lob(statement, 0, operation_deadline(timeout)?)
        .map_err(|error| database_failure(&error))?;
    let written = db
        .write_lob_chunk(
            &token,
            byte_position(0)?,
            &bytes,
            operation_deadline(timeout)?,
        )
        .await
        .map_err(|error| database_failure(error.failure()))?;
    if written.length() != chunk_units(3)? {
        return Err(mismatch());
    }
    let written = db
        .write_lob_chunk(
            &token,
            byte_position(1)?,
            &[replacement],
            operation_deadline(timeout)?,
        )
        .await
        .map_err(|error| database_failure(error.failure()))?;
    if written.length() != chunk_units(3)? {
        return Err(mismatch());
    }
    let truncated = db
        .truncate_lob(&token, chunk_units(2)?, operation_deadline(timeout)?)
        .await
        .map_err(|error| database_failure(error.failure()))?;
    if truncated.length() != chunk_units(2)? {
        return Err(mismatch());
    }
    let token_ref = LobTokenRef::Input(&token);
    verify_bytes(db, token_ref, &[bytes[0], replacement], timeout).await?;
    let pending = db
        .start_execute_with_lobs(statement, &[StatementBinding::InputLob(&token)])
        .map_err(|error| database_failure(&error))?;
    let execution = pending
        .run(operation_deadline(timeout)?)
        .await
        .map_err(|error| database_failure(error.failure()))?;
    read_only::verify_single_row(db, &execution, timeout, 1, |batch| {
        read_only::integer(batch) == Some(2)
    })
    .await?;
    free_and_verify(db, token_ref, timeout).await
}

pub(super) async fn run(
    db: &mut Database,
    fixtures: Fixtures,
    timeout: Duration,
    completed: &mut u8,
) -> Result<(), Value> {
    let statement = db
        .prepare(
            fixtures.output,
            StatementKind::Query,
            operation_deadline(timeout)?,
        )
        .await
        .map_err(|error| database_failure(&error))?;
    output(db, &statement, timeout).await?;
    db.close_statement(&statement, operation_deadline(timeout)?)
        .await
        .map_err(|error| database_failure(error.failure()))?;
    *completed += 1;

    // F25 observed both binary locators and SBCS CLOB write/read; the second input contains CCSID 37 ABC.
    for (sql, kind, bytes, replacement) in [
        (fixtures.input_blob, LocatorKind::Blob, [1, 2, 0xff], 0x7f),
        (
            fixtures.input_clob,
            LocatorKind::Clob,
            [0xc1, 0xc2, 0xc3],
            0xe7,
        ),
    ] {
        let statement = db
            .prepare(sql, StatementKind::Query, operation_deadline(timeout)?)
            .await
            .map_err(|error| database_failure(&error))?;
        input(db, &statement, kind, bytes, replacement, timeout).await?;
        db.close_statement(&statement, operation_deadline(timeout)?)
            .await
            .map_err(|error| database_failure(error.failure()))?;
        *completed += 1;
    }
    Ok(())
}
