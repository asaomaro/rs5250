//! WSF packet layout and implicit partition operations (ACS DS3270, research F4).

use crate::screen::{ReplyMode, Screen, Size};

use super::MAX_STRUCTURED_FIELDS;
use super::inbound::{
    Application, Command, Effect, ReadKind, Reader, RecordError, RecordErrorKind, Request,
    apply_write,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum QueryRequest {
    All,
    List {
        selection: QuerySelection,
        codes: Box<[u8]>,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QuerySelection {
    Listed,
    EquivalentAndListed,
}

pub(super) fn apply(
    screen: &mut Screen,
    reader: &mut Reader<'_>,
    application: &mut Application<'_>,
) -> Result<(), RecordError> {
    for _ in 0..MAX_STRUCTURED_FIELDS {
        if reader.remaining().is_empty() {
            return Ok(());
        }
        let offset = reader.offset();
        let [high, low] = reader
            .take(2)?
            .try_into()
            .expect("requested two length bytes");
        let length = usize::from(u16::from_be_bytes([high, low]));
        let body_length = match length {
            0 => reader.remaining().len(),
            1 | 2 => {
                return Err(RecordError {
                    kind: RecordErrorKind::InvalidStructure,
                    offset,
                });
            }
            _ => length - 2,
        };
        let body = reader.take(body_length)?;
        let mut field = Reader::new(body, offset + 2);
        match field.byte()? {
            0x01 => read_partition(screen, &mut field, application)?,
            0x03 => erase_reset(screen, &mut field, application)?,
            0x09 => set_reply_mode(screen, &mut field)?,
            0x40 => {
                expect_partition(&mut field, 0)?;
                let command = Command::read(&mut field)?;
                apply_write(screen, command, &mut field, application, true)?;
            }
            // The complete declared length is already consumed. Unsupported
            // structured fields produce no response and cannot shift the next SF.
            _ => {}
        }
    }
    if reader.remaining().is_empty() {
        Ok(())
    } else {
        Err(reader.error(RecordErrorKind::WorkLimit))
    }
}

fn read_partition(
    screen: &mut Screen,
    field: &mut Reader<'_>,
    application: &mut Application<'_>,
) -> Result<(), RecordError> {
    let partition = field.byte()?;
    let invalid = field.error(RecordErrorKind::InvalidStructure);
    let request = match (partition, field.byte()?) {
        (0xff, 0x02) => Request::Query(QueryRequest::All),
        (0xff, 0x03) => Request::Query(query_list(field)?),
        (0, 0xf2) => Request::Read {
            kind: ReadKind::Buffer,
            from_partition: true,
        },
        (0, 0xf6) => Request::Read {
            kind: ReadKind::Modified,
            from_partition: true,
        },
        (0, 0x6e) => Request::Read {
            kind: ReadKind::ModifiedAll,
            from_partition: true,
        },
        _ => return Err(invalid),
    };
    field.end()?;
    screen.keyboard_locked = true;
    if matches!(request, Request::Query(_)) {
        screen.query_pending = true;
    }
    if let Request::Read {
        kind: ReadKind::Modified | ReadKind::ModifiedAll,
        ..
    } = request
    {
        // ACS stores the partition read AID for these reads. Read Buffer uses
        // the already-held value without changing it (F6).
        screen.aid = 0x61;
    }
    application.emit(screen, Effect::Request(request))
}

fn query_list(field: &mut Reader<'_>) -> Result<QueryRequest, RecordError> {
    let invalid = field.error(RecordErrorKind::InvalidStructure);
    let selection = match field.byte()? & 0xc0 {
        0x00 => QuerySelection::Listed,
        0x40 => QuerySelection::EquivalentAndListed,
        0x80 => {
            // ACS ignores the following QCODEs in the all-results mode.
            field.take(field.remaining().len())?;
            return Ok(QueryRequest::All);
        }
        _ => return Err(invalid),
    };
    let codes = field.take(field.remaining().len())?.into();
    Ok(QueryRequest::List { selection, codes })
}

fn erase_reset(
    screen: &mut Screen,
    field: &mut Reader<'_>,
    application: &mut Application<'_>,
) -> Result<(), RecordError> {
    let size = if field.byte()? == 0 {
        Size::Primary
    } else {
        Size::Alternate
    };
    field.end()?;
    application.charge(screen.dimensions().cells(), field)?;
    screen.erase(size);
    screen.reply_mode = ReplyMode::Field;
    Ok(())
}

fn set_reply_mode(screen: &mut Screen, field: &mut Reader<'_>) -> Result<(), RecordError> {
    expect_partition(field, 0)?;
    let invalid = field.error(RecordErrorKind::InvalidStructure);
    let mode = match field.byte()? {
        0x00 => ReplyMode::Field,
        0x01 => ReplyMode::ExtendedField,
        0x02 => {
            let codes = field.take(field.remaining().len())?;
            let attributes = [0x41, 0x42, 0x43, 0x45]
                .into_iter()
                .filter(|code| codes.contains(code))
                .collect();
            ReplyMode::Character { attributes }
        }
        _ => return Err(invalid),
    };
    field.end()?;
    screen.reply_mode = mode;
    Ok(())
}

fn expect_partition(field: &mut Reader<'_>, supported: u8) -> Result<(), RecordError> {
    let invalid = field.error(RecordErrorKind::InvalidStructure);
    if field.byte()? != supported {
        return Err(invalid);
    }
    Ok(())
}
