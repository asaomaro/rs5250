//! FCW 0x89 changes the effective display style while the field owns focus.
//! The original attribute stays in the physical plane for movement, saves, and masking.

use std::ops::Range;

use super::{
    continued,
    error::{DisplayError, DisplayResource as D},
    frame::{Frame, PhysicalCell},
    input::edit::field_at,
    limits::Ledger,
};
use crate::screen::{
    attributes::DisplayAttribute,
    error::ScreenResource as R,
    field::{ContinuedSegment, FieldSpec, Shift},
};

#[derive(Clone, Copy)]
pub(super) struct Highlight {
    attribute: DisplayAttribute,
    hide_cursor: bool,
}

impl Highlight {
    pub(super) fn from_operand(operand: u8) -> Result<Self, DisplayError> {
        Ok(Self {
            attribute: DisplayAttribute::new(0x20 | (operand & 0x1f))?,
            hide_cursor: operand & 0x20 != 0,
        })
    }

    pub(super) fn hides_cursor(self) -> bool {
        self.hide_cursor
    }

    pub(super) fn operand(self) -> u8 {
        (self.attribute.raw() & 0x1f) | (u8::from(self.hide_cursor) << 5)
    }

    /// A continued tail uses its head's declaration. Only I/O fields accept a hidden caret (screen-controls F6/F9).
    pub(super) fn valid_for(self, spec: FieldSpec) -> bool {
        spec.start > 0
            && !spec.ffw.bypass()
            && matches!(
                spec.continued,
                ContinuedSegment::None | ContinuedSegment::First
            )
            && (!self.hide_cursor || spec.ffw.shift() == Shift::Io)
    }
}

/// Match the physical input owner before considering its enclosing continued chain.
pub(super) fn at(
    frame: &Frame,
    position: usize,
    ledger: &mut Ledger,
) -> Result<Option<(Range<usize>, Highlight)>, DisplayError> {
    ledger.screen.charge(R::Work, frame.fields.len())?;
    if !frame.fields.iter().any(|field| field.highlight.is_some()) {
        return Ok(None);
    }
    let direct = field_at(frame, position, ledger)?;
    let mut owner = direct;
    // An unowned cell may select an adjacent hidden I/O field. ACS gives the previous owner priority (F14).
    if owner.is_none() && position > 0 {
        owner = field_at(frame, position - 1, ledger)?;
    }
    if owner.is_none() && position + 1 < frame.cells.len() {
        owner = field_at(frame, position + 1, ledger)?;
    }
    let Some((field, _)) = owner else {
        return Ok(None);
    };
    let chain = continued::chain(&frame.fields, field, ledger)?;
    let head = frame.fields[chain.start];
    Ok(head
        .highlight
        .filter(|highlight| {
            highlight.valid_for(head.spec) && (direct.is_some() || highlight.hides_cursor())
        })
        .map(|highlight| (chain, highlight)))
}

/// The selected field and its entry position survive a WEC cursor move (screen-controls F13).
#[derive(Debug, Clone, Copy)]
pub(super) struct Focus {
    pub(super) field_start: usize,
    pub(super) anchor: usize,
    pub(super) hide_cursor: bool,
}

pub(super) fn focused_field(
    frame: &Frame,
    ledger: &mut Ledger,
) -> Result<Option<usize>, DisplayError> {
    let Some(focus) = frame.controls.highlight_focus else {
        return Ok(None);
    };
    for (index, field) in frame.fields.iter().enumerate() {
        ledger.screen.charge(R::Work, 1)?;
        if field.spec.start == focus.field_start
            && field
                .highlight
                .is_some_and(|highlight| highlight.valid_for(field.spec))
        {
            return Ok(Some(index));
        }
    }
    Ok(None)
}

/// Resolve a normal focus change after host or user motion (screen-controls F6/F9/F11).
pub(super) fn settle_cursor(frame: &mut Frame, ledger: &mut Ledger) -> Result<(), DisplayError> {
    let cursor = frame.controls.cursor;
    let target = at(frame, cursor, ledger)?;
    let Some((chain, highlight)) = target else {
        frame.controls.highlight_focus = None;
        return Ok(());
    };
    let field_start = frame.fields[chain.start].spec.start;
    if highlight.hide_cursor && field_start >= frame.cells.len() {
        frame.controls.highlight_focus = None;
        return Ok(());
    }
    let anchor = frame
        .controls
        .highlight_focus
        .filter(|focus| {
            focus.hide_cursor && focus.field_start == field_start && cursor == field_start
        })
        .map_or(cursor, |focus| focus.anchor);
    frame.controls.highlight_focus = Some(Focus {
        field_start,
        anchor,
        hide_cursor: highlight.hide_cursor,
    });
    if highlight.hide_cursor {
        frame.controls.cursor = field_start;
    }
    Ok(())
}

#[derive(Default)]
pub(super) struct Layout {
    style: Box<[Option<DisplayAttribute>]>,
}

impl Layout {
    /// Use the same authored attribute boundaries for display and screen READ (screen-controls F7/F9).
    pub(super) fn prepare(frame: &Frame, ledger: &mut Ledger) -> Result<Self, DisplayError> {
        let Some(index) = focused_field(frame, ledger)? else {
            return Ok(Self::default());
        };
        let highlight = frame.fields[index]
            .highlight
            .ok_or(DisplayError::InvalidFrame)?;
        let range = continued::chain(&frame.fields, index, ledger)?;
        let size = frame.cells.len();
        let limits = ledger.limits();
        ledger.reserve(limits.checked_product(
            D::WorkingBytes,
            size,
            size_of::<Option<DisplayAttribute>>(),
        )?)?;
        ledger.screen.charge(R::Work, size + range.len())?;
        let mut style = vec![None; size].into_boxed_slice();
        let continued = frame.fields[range.start].spec.continued == ContinuedSegment::First;
        for field in &frame.fields[range] {
            if continued && field.spec.continued == ContinuedSegment::None {
                continue;
            }
            let Some(at) = field.spec.start.checked_sub(1) else {
                continue;
            };
            let Some(cell) = frame.cells.get(at) else {
                continue;
            };
            if cell.marker.is_none() || !cell.field_attribute {
                continue;
            }
            style[at] = Some(highlight.attribute);
            for (style, cell) in style[at + 1..].iter_mut().zip(&frame.cells[at + 1..]) {
                ledger.screen.charge(R::Work, 1)?;
                if cell.marker.is_some() {
                    break;
                }
                *style = Some(highlight.attribute);
            }
        }
        Ok(Self { style })
    }

    pub(super) fn presented(&self, at: usize, original: DisplayAttribute) -> DisplayAttribute {
        // Highlight cannot remove a declared mask from a public presentation (screen-controls F9).
        if original.non_display() {
            return original;
        }
        self.style.get(at).copied().flatten().unwrap_or(original)
    }

    pub(super) fn host_byte(&self, at: usize, cell: &PhysicalCell) -> u8 {
        if cell.marker.is_some()
            && let Some(Some(attribute)) = self.style.get(at)
        {
            return attribute.raw();
        }
        cell.host
    }
}
