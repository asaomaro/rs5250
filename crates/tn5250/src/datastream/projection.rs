//! The same immutable stack walker preflights and emits screen input; raw data never becomes public diagnostics.
use super::{
    error::{DisplayError, DisplayResource as D},
    frame::Frame,
    highlight::Layout as HighlightLayout,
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

use super::input::edit::{four, pair};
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
fn project_cell(
    frame: &Frame,
    highlight: &HighlightLayout,
    index: usize,
) -> Result<CellSpec, DisplayError> {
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
                raw: RawGlyph::new(&bytes[..span])?.with_scrollbar(cell.scrollbar),
            }
        }
    };
    Ok(CellSpec {
        content,
        attribute: highlight.presented(index, cell.attribute),
    })
}
/// Count borrowed input costs, reserve output and emission before materializing any screen arrays.
pub(super) fn project(
    frame: &Frame,
    aux: &super::transaction::Aux,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
) -> Result<Screen, DisplayError> {
    ledger.screen.begin_projection();
    if frame.cells.len() != frame.geometry.len() {
        return Err(DisplayError::InvalidFrame);
    }
    let grid = frame.visible_grid();
    if !grid.is_empty() && grid.len() != frame.cells.len() {
        return Err(DisplayError::InvalidFrame);
    }
    let button_edges = super::selection::paint::preflight_edges(frame, ledger)?;
    let mouse_marker = frame.mouse.preflight_marker(frame.cells.len(), ledger)?;
    let grid_count = if button_edges || mouse_marker {
        frame.cells.len()
    } else {
        grid.len()
    };
    ledger.screen.charge(R::Work, grid_count)?;
    let windows = &frame.windows;
    ledger.screen.charge(
        R::Work,
        limits
            .screen
            .checked_product(R::Work, windows.items.len(), 4)?,
    )?;
    windows.validate(frame.geometry)?;
    let selection_size = frame
        .selections
        .preflight_projection(frame.geometry, ledger)?;
    limits.screen.check(R::Cells, frame.cells.len())?;
    let mut active_fields = 0;
    for field in &frame.fields {
        ledger.screen.charge(R::Work, 1)?;
        field.spec.validate_physical_shape(frame.physical_len())?;
        if field
            .spec
            .start
            .checked_add(field.spec.len)
            .is_some_and(|end| end <= frame.cells.len())
        {
            active_fields += 1;
            super::field::projected_field(frame, &field.spec, ledger)?
                .validate_shape(&frame.geometry)?;
        }
    }
    limits
        .screen
        .checked_add(R::Fields, active_fields, selection_size.fields)?;
    let highlight = HighlightLayout::prepare(frame, ledger)?;
    let mut raw = 0;
    let mut text = 0;
    let mut wide_work = 0;
    for i in 0..frame.cells.len() {
        ledger.screen.charge(R::Work, 1)?;
        let cell = project_cell(frame, &highlight, i)?;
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
    // Constructor has n validation + n cache + n closure visits and two field visits; reserve them now too.
    let emission = limits
        .screen
        .checked_add(R::Work, frame.cells.len(), frame.fields.len())?;
    let constructor = limits.screen.checked_add(
        R::Work,
        limits
            .screen
            .checked_product(R::Work, frame.cells.len(), 3)?,
        limits.screen.checked_product(R::Work, active_fields, 2)?,
    )?;
    let mut hidden = 0;
    let mut extent_work = 0;
    for field in &frame.fields {
        ledger.screen.charge(R::Work, 1)?;
        if field.spec.start + field.spec.len <= frame.cells.len() && field.spec.unicode.is_some() {
            extent_work = limits.screen.checked_add(
                R::Work,
                extent_work,
                limits
                    .screen
                    .checked_product(R::Work, field.spec.len / 2, 9)?,
            )?;
        }
        if field.spec.start + field.spec.len <= frame.cells.len()
            && field.spec.attribute.non_display()
        {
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
    let mut mask_future = 0;
    for range in aux.hidden_ranges(frame, active_fields != frame.fields.len()) {
        ledger.screen.charge(R::Work, 1)?;
        mask_future = limits.screen.checked_add(
            R::Work,
            mask_future,
            range
                .len()
                .checked_add(2)
                .ok_or(DisplayError::InvalidFrame)?,
        )?;
    }
    ledger.screen.ensure(
        R::Work,
        limits.screen.checked_add(R::Work, future, mask_future)?,
    )?;
    let physical =
        limits.checked_product(D::WorkingBytes, frame.cells.len(), size_of::<CellSpec>())?;
    let fields = limits.checked_product(D::WorkingBytes, active_fields, size_of::<FieldSpec>())?;
    let mask = limits.checked_product(D::WorkingBytes, frame.cells.len(), size_of::<bool>())?;
    let arrays = limits.checked_add(
        D::WorkingBytes,
        physical,
        limits.checked_add(D::WorkingBytes, fields, mask)?,
    )?;
    let grid_bytes = limits.checked_product(
        D::WorkingBytes,
        grid_count,
        size_of::<crate::screen::grid::GridCell>(),
    )?;
    let arrays = limits.checked_add(D::WorkingBytes, arrays, grid_bytes)?;
    let arrays = limits.checked_add(D::WorkingBytes, arrays, frame.window_bytes())?;
    let arrays = limits.checked_add(D::WorkingBytes, arrays, selection_size.bytes)?;
    let output = limits.checked_add(D::WorkingBytes, size_of::<Screen>(), arrays)?;
    ledger.reserve(output)?;
    ledger.screen.charge(R::Work, emission)?;
    let cells = (0..frame.cells.len())
        .map(|i| project_cell(frame, &highlight, i))
        .collect::<Result<Vec<_>, _>>()?;
    let fields = frame
        .fields
        .iter()
        .filter(|f| f.spec.start + f.spec.len <= frame.cells.len())
        .map(|f| super::field::projected_field(frame, &f.spec, ledger))
        .collect::<Result<Vec<_>, _>>()?;
    let mut output_grid = if (button_edges || mouse_marker) && grid.is_empty() {
        vec![crate::screen::grid::GridCell::default(); grid_count].into_boxed_slice()
    } else {
        grid.into()
    };
    if button_edges {
        super::selection::paint::visit_edges(frame, |at, side| {
            output_grid[at].add_button_edge(side);
        })?;
    }
    frame
        .mouse
        .visit_marker_edges(frame.cells.len(), frame.geometry.cols(), |at, side| {
            output_grid[at].add_button_edge(side);
        })?;
    Screen::with_budget_masks(
        frame.geometry,
        cells,
        fields,
        frame.navigation,
        &limits.screen,
        &mut ledger.screen,
        aux.hidden_ranges(frame, active_fields != frame.fields.len()),
    )
    .map(|screen| {
        screen
            .with_grid(output_grid)
            .with_windows(windows)
            .with_selections(frame.selections.project(selection_size))
            .with_display_meta(
                u8::try_from(frame.controls.message_row).unwrap_or(24),
                frame
                    .controls
                    .error_mode
                    .then_some(frame.controls.error_cols)
                    .flatten(),
                frame.mouse.definitions.iter().any(Option::is_some),
                frame.controls.cleared,
                frame.controls.restored,
            )
    })
    .map_err(DisplayError::from)
}
