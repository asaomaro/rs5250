//! The same immutable stack walker preflights and emits screen input; raw data never becomes public diagnostics.
use super::{
    DisplayConfig,
    error::{DisplayError, DisplayResource as D, UnsupportedFeature},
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
use ts5250_ebcdic::{Codec, codec_for_ccsid};

/// CodePage::sb2uni/fakeDisplaySBChar display facts keep control/NBSP/replacement normalization in one owner.
fn display_char(decoded: u32) -> char {
    match decoded {
        31 => '\u{2588}',
        0..=30 | 128..=160 | 0xfffd => ' ',
        _ => char::from_u32(decoded).unwrap_or(' '),
    }
}
/// Decode only supported current physical shapes; mixed SO/SI must await the real DBCS producer.
fn project_cell(frame: &Frame, index: usize, codec: Codec) -> Result<CellSpec, DisplayError> {
    let cell = frame.cells[index];
    let content = if let Some(marker) = cell.marker {
        if marker.raw() != cell.host {
            return Err(DisplayError::InvalidFrame);
        }
        CellContent::Attribute
    } else if cell.host == 0 {
        CellContent::Null
    } else if codec.is_dbcs() && matches!(cell.host, 0x0e | 0x0f) {
        return Err(DisplayError::UnsupportedFeature(
            UnsupportedFeature::DbcsProjection,
        ));
    } else if is_control_data(cell.host) || matches!(cell.host, 0x1c | 0x1e) {
        CellContent::Control(cell.host)
    } else {
        CellContent::Glyph {
            // PS display normalization applies to decoded scalars, not only low raw bytes (D13).
            ch: display_char(codec.decode_byte(cell.host)),
            columns: Columns::One,
            raw: RawGlyph::new(&[cell.host])?,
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
    config: DisplayConfig,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
) -> Result<Screen, DisplayError> {
    ledger.screen.begin_projection();
    let codec = codec_for_ccsid(config.ccsid).map_err(|_| DisplayError::Encoding)?;
    if frame.cells.len() != frame.geometry.len() {
        return Err(DisplayError::InvalidFrame);
    }
    limits.screen.check(R::Cells, frame.cells.len())?;
    limits.screen.check(R::Fields, frame.fields.len())?;
    let mut raw = 0;
    let mut text = 0;
    for i in 0..frame.cells.len() {
        ledger.screen.charge(R::Work, 1)?;
        let cell = project_cell(frame, i, codec)?;
        let (r, t) = match cell.content {
            CellContent::Glyph { ch, raw, .. } => (raw.len(), ch.len_utf8()),
            _ => (1, 1),
        };
        raw = limits.screen.checked_add(R::RawBytes, raw, r)?;
        text = limits.screen.checked_add(R::TextBytes, text, t)?;
    }
    for field in &frame.fields {
        ledger.screen.charge(R::Work, 1)?;
        field.spec.validate_shape(&frame.geometry)?;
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
    for field in &frame.fields {
        ledger.screen.charge(R::Work, 1)?;
        if field.spec.attribute.non_display() {
            hidden = limits.screen.checked_add(R::Work, hidden, field.spec.len)?;
        }
    }
    let future = limits.screen.checked_add(
        R::Work,
        emission,
        limits.screen.checked_add(R::Work, constructor, hidden)?,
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
        .map(|i| project_cell(frame, i, codec))
        .collect::<Result<Vec<_>, _>>()?;
    let fields = frame.fields.iter().map(|f| f.spec).collect();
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
