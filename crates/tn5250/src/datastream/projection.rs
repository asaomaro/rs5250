//! The same immutable stack walker preflights and emits screen input; raw data never becomes public diagnostics.
use super::{
    error::{DisplayError, DisplayResource as D},
    frame::Frame,
    limits::{DisplayLimits, Ledger},
};
use crate::{
    protocol::constants::is_control_data,
    screen::{
        error::ScreenResource as R,
        field::FieldSpec,
        model::{CellContent, CellSpec, Columns, RawGlyph, Screen},
    },
};

/// Only complete role/text correspondence forms a span; partial overwritten cells retain their independent values (D25).
fn pair(frame: &Frame, index: usize) -> bool {
    use super::frame::{DbcsRole as D, UnicodeRole as U};
    let Some(next) = frame.cells.get(index + 1) else {
        return false;
    };
    let cell = frame.cells[index];
    cell.dbcs == D::Lead
        && next.dbcs == D::Trail
        && cell.translated == next.translated
        && matches!(
            (cell.unicode, next.unicode),
            (Some(U::Lead), Some(U::Trail))
                | (None | Some(U::EncodedByte), None | Some(U::EncodedByte))
        )
}
/// A supplementary wire pair combines two complete unit pairs; a codec supplementary scalar remains a two-column glyph.
fn four(frame: &Frame, index: usize) -> bool {
    use super::frame::{Translated as T, UnicodeRole as U};
    if !pair(frame, index)
        || !frame
            .cells
            .get(index + 2)
            .is_some_and(|_| pair(frame, index + 2))
    {
        return false;
    }
    matches!((frame.cells[index].translated,frame.cells[index+2].translated,frame.cells[index].unicode,frame.cells[index+2].unicode),(T::WireUnit(high),T::WireUnit(low),Some(U::Lead),Some(U::Lead)) if(0xd800..=0xdbff).contains(&high)&&(0xdc00..=0xdfff).contains(&low))
}
/// Current translated values are private; lone wire units are replaced only at the public scalar boundary.
fn scalar(value: super::frame::Translated) -> char {
    match value {
        super::frame::Translated::Scalar('\0') => ' ',
        super::frame::Translated::Scalar(ch) => ch,
        super::frame::Translated::WireUnit(0) => ' ',
        super::frame::Translated::WireUnit(unit) => {
            char::from_u32(u32::from(unit)).unwrap_or(char::REPLACEMENT_CHARACTER)
        }
    }
}
/// The same immutable stack projection is used for count and emit, including orphan-span information preservation.
fn project_cell(frame: &Frame, index: usize) -> Result<CellSpec, DisplayError> {
    use super::frame::{DbcsRole as D, Translated as T, UnicodeRole as U};
    let cell = frame.cells[index];
    let content = if let Some(marker) = cell.marker {
        if marker.raw() != cell.host {
            return Err(DisplayError::InvalidFrame);
        }
        CellContent::Attribute
    } else if (index > 0 && pair(frame, index - 1)) || (index >= 2 && four(frame, index - 2)) {
        CellContent::Trail
    } else if cell.dbcs == D::ShiftOut {
        CellContent::ShiftOut
    } else if cell.dbcs == D::ShiftIn {
        CellContent::ShiftIn
    } else if cell.host == 0 && cell.translated == T::WireUnit(0) && cell.dbcs == D::None {
        CellContent::Null
    } else {
        let span = if four(frame, index) {
            4
        } else if pair(frame, index) {
            2
        } else {
            1
        };
        let columns = match span {
            4 => Columns::Four,
            2 => Columns::Two,
            _ => Columns::One,
        };
        let ch = if span == 4 {
            let T::WireUnit(high) = cell.translated else {
                return Err(DisplayError::InvalidFrame);
            };
            let T::WireUnit(low) = frame.cells[index + 2].translated else {
                return Err(DisplayError::InvalidFrame);
            };
            char::from_u32(0x10000 + ((u32::from(high) - 0xd800) << 10) + (u32::from(low) - 0xdc00))
                .ok_or(DisplayError::InvalidFrame)?
        } else {
            scalar(cell.translated)
        };
        let mut bytes = [0; 4];
        for (i, byte) in bytes[..span].iter_mut().enumerate() {
            *byte = frame.cells[index + i].host;
        }
        if span == 1
            && matches!(cell.unicode, None | Some(U::EncodedByte))
            && (is_control_data(cell.host) || matches!(cell.host, 0x1c | 0x1e))
            && ch
                == match cell.host {
                    7 => '\u{7f}',
                    0x1c => '*',
                    0x1e => ';',
                    _ => ' ',
                }
        {
            CellContent::Control(cell.host)
        } else {
            CellContent::Glyph {
                ch,
                columns,
                raw: RawGlyph::new(&bytes[..span])?,
            }
        }
    };
    Ok(CellSpec {
        content,
        attribute: cell.attribute,
    })
}
/// Count borrowed input costs, reserve output and emission before materializing any screen arrays.
pub(super) fn project(
    frame: &Frame,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
) -> Result<Screen, DisplayError> {
    ledger.screen.begin_projection();
    if frame.cells.len() != frame.geometry.len() {
        return Err(DisplayError::InvalidFrame);
    }
    limits.screen.check(R::Cells, frame.cells.len())?;
    limits.screen.check(R::Fields, frame.fields.len())?;
    let mut raw = 0;
    let mut text = 0;
    let mut wide_work = 0;
    for i in 0..frame.cells.len() {
        ledger.screen.charge(R::Work, 1)?;
        let cell = project_cell(frame, i)?;
        if let CellContent::Glyph { columns, .. } = cell.content
            && columns != Columns::One
        {
            wide_work = limits
                .screen
                .checked_add(R::Work, wide_work, columns.count() * 2)?;
        }
        let (r, t) = match cell.content {
            CellContent::Glyph { ch, raw, .. } => (raw.len(), ch.len_utf8()),
            CellContent::Trail => (0, 0),
            _ => (1, 1),
        };
        raw = limits.screen.checked_add(R::RawBytes, raw, r)?;
        text = limits.screen.checked_add(R::TextBytes, text, t)?;
    }
    for field in &frame.fields {
        ledger.screen.charge(R::Work, 1)?;
        super::field::projected_field(frame, &field.spec, ledger)?
            .validate_shape(&frame.geometry)?;
    }
    // Constructor has n validation + n cache + n closure visits and two field visits; reserve them now too.
    let emission = limits
        .screen
        .checked_add(R::Work, frame.cells.len(), frame.fields.len())?;
    let constructor = limits.screen.checked_add(
        R::Work,
        limits
            .screen
            .checked_product(R::Work, frame.cells.len(), 3)?,
        limits
            .screen
            .checked_product(R::Work, frame.fields.len(), 2)?,
    )?;
    let mut hidden = 0;
    let mut extent_work = 0;
    for field in &frame.fields {
        ledger.screen.charge(R::Work, 1)?;
        if field.spec.unicode.is_some() {
            extent_work = limits.screen.checked_add(
                R::Work,
                extent_work,
                limits
                    .screen
                    .checked_product(R::Work, field.spec.len / 2, 9)?,
            )?;
        }
        if field.spec.attribute.non_display() {
            hidden = limits.screen.checked_add(R::Work, hidden, field.spec.len)?;
        }
    }
    let future = limits.screen.checked_add(
        R::Work,
        emission,
        limits.screen.checked_add(
            R::Work,
            constructor,
            limits.screen.checked_add(
                R::Work,
                hidden,
                limits.screen.checked_add(R::Work, extent_work, wide_work)?,
            )?,
        )?,
    )?;
    ledger.screen.ensure(R::Work, future)?;
    let physical =
        limits.checked_product(D::WorkingBytes, frame.cells.len(), size_of::<CellSpec>())?;
    let fields =
        limits.checked_product(D::WorkingBytes, frame.fields.len(), size_of::<FieldSpec>())?;
    let mask = limits.checked_product(D::WorkingBytes, frame.cells.len(), size_of::<bool>())?;
    let arrays = limits.checked_add(
        D::WorkingBytes,
        physical,
        limits.checked_add(D::WorkingBytes, fields, mask)?,
    )?;
    let output = limits.checked_add(D::WorkingBytes, size_of::<Screen>(), arrays)?;
    ledger.reserve(output)?;
    ledger.screen.charge(R::Work, emission)?;
    let cells = (0..frame.cells.len())
        .map(|i| project_cell(frame, i))
        .collect::<Result<Vec<_>, _>>()?;
    let fields = frame
        .fields
        .iter()
        .map(|f| super::field::projected_field(frame, &f.spec, ledger))
        .collect::<Result<Vec<_>, _>>()?;
    Screen::with_budget(
        frame.geometry,
        cells,
        fields,
        frame.navigation,
        &limits.screen,
        &mut ledger.screen,
    )
    .map_err(DisplayError::from)
}
