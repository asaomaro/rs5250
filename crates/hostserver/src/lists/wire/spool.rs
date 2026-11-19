//! QGYOLSPL OSPF0100 and OSPL0300 from ACS SpooledFileOpenList and repeated host observations (spool F2).
use super::{
    INFO_LEN, Request, description, error_parameter, fixed, input, name, nonnegative, number,
    request,
};
use crate::{
    lists::JobNumber,
    program::{
        Parameter,
        error::{ErrorKind as E, Result},
        values::text_error,
    },
    spool::{
        SpoolCreatedAt, SpoolEntry, SpoolForm, SpoolId, SpoolQuery, SpoolQueue, SpoolStatus,
        SpoolText, SpoolUsers,
    },
};
use ts5250_ebcdic::strict::StrictCodec;
use zeroize::Zeroizing;

pub(crate) const SPOOL_LEN: usize = 136;
const FILTER_LEN: usize = 92;

fn exact(text: &SpoolText) -> Result<&str> {
    let text = text.expose();
    if text.trim_start().starts_with('*') {
        return Err(E::InvalidValue.into());
    }
    Ok(text)
}

pub(crate) fn open(codec: StrictCodec, query: &SpoolQuery) -> Result<Request> {
    let user = match &query.users {
        SpoolUsers::Current => "*CURRENT",
        SpoolUsers::Named(name) => name.expose(),
        SpoolUsers::All => "*ALL",
    };
    let (queue, library) = query.queue.as_ref().map_or(("*ALL", ""), |queue| {
        (queue.name.expose(), queue.library.expose())
    });
    let form = match &query.form {
        SpoolForm::All => "*ALL",
        SpoolForm::Standard => "*STD",
        SpoolForm::Exact(value) => exact(value)?,
    };
    let user_data = query
        .user_data
        .as_ref()
        .map(exact)
        .transpose()?
        .unwrap_or("*ALL");
    let status = query
        .status
        .map(SpoolStatus::filter)
        .transpose()?
        .unwrap_or("*ALL");

    let mut filter = [0; FILTER_LEN];
    for offset in [0, 16, 60, 76] {
        filter[offset..offset + 4].copy_from_slice(&1_i32.to_be_bytes());
    }
    for (offset, text) in [
        (4, user),
        (20, queue),
        (30, library),
        (40, form),
        (50, user_data),
        (64, status),
        (80, "*ALL"),
    ] {
        filter[offset..offset + 10].copy_from_slice(&fixed::<10>(codec, text)?);
    }
    request(
        "QGYOLSPL",
        vec![
            input([]),
            number(0),
            Parameter::output(INFO_LEN)?,
            number(-1),
            number(0),
            input(filter),
            input(fixed::<26>(codec, "")?),
            input(fixed::<8>(codec, "OSPL0300")?),
            error_parameter()?,
        ],
        Some(2),
        8,
    )
}

fn digit_text<const N: usize>(codec: StrictCodec, bytes: &[u8]) -> Result<Zeroizing<[u8; N]>> {
    let mut output = Zeroizing::new([0; N]);
    if codec.decode_into(bytes, &mut *output).map_err(text_error)? != N {
        return Err(E::InvalidRecord.into());
    }
    Ok(output)
}
fn ascii(bytes: &[u8]) -> Result<&str> {
    std::str::from_utf8(bytes).map_err(|_| E::InvalidText.into())
}
fn int(row: &[u8], offset: usize) -> i32 {
    i32::from_be_bytes(
        row[offset..offset + 4]
            .try_into()
            .expect("fixed record layout"),
    )
}
fn text(codec: StrictCodec, bytes: &[u8]) -> Result<SpoolText> {
    SpoolText::from_decoded(description(codec, bytes)?)
}

/// Parse only a full OSPL0300 row, after the shared list admits metadata, range and progress.
pub(crate) fn entry(codec: StrictCodec, row: &[u8]) -> Result<SpoolEntry> {
    if row.len() != SPOOL_LEN {
        return Err(E::InvalidRecord.into());
    }
    let number = digit_text::<6>(codec, &row[20..26])?;
    let date = digit_text::<7>(codec, &row[44..51])?;
    let time = digit_text::<6>(codec, &row[51..57])?;
    let id = SpoolId::new(
        name(codec, &row[26..36])?,
        int(row, 36),
        name(codec, &row[..10])?,
        name(codec, &row[10..20])?,
        JobNumber::new(ascii(&*number)?)?,
        name(codec, &row[58..68])?,
        SpoolCreatedAt::new(ascii(&*date)?, ascii(&*time)?)?,
    )?;
    let size = nonnegative(row, 112)? as u64;
    let multiplier = nonnegative(row, 116)? as u64;
    let priority = match row[128] {
        0x40 => None,
        digit @ 0xf0..=0xf9 => Some(digit - 0xf0),
        _ => return Err(E::InvalidRecord.into()),
    };
    Ok(SpoolEntry {
        id,
        queue: SpoolQueue {
            name: name(codec, &row[88..98])?,
            library: name(codec, &row[98..108])?,
        },
        status: SpoolStatus::from_code(int(row, 40)),
        user_data: text(codec, &row[68..78])?,
        form: text(codec, &row[78..88])?,
        size_bytes: size.checked_mul(multiplier).ok_or(E::Overflow)?,
        total_pages: int(row, 120),
        copies_left: int(row, 124),
        priority,
    })
}
