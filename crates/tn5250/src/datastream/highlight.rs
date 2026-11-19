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
    let Some((field, _)) = field_at(frame, position, ledger)? else {
        return Ok(None);
    };
    let chain = continued::chain(&frame.fields, field, ledger)?;
    let head = frame.fields[chain.start];
    Ok(head
        .highlight
        .filter(|highlight| highlight.valid_for(head.spec))
        .map(|highlight| (chain, highlight)))
}

#[derive(Default)]
pub(super) struct Layout {
    style: Box<[Option<DisplayAttribute>]>,
}

impl Layout {
    /// Use the same authored attribute boundaries for display and screen READ (screen-controls F7/F9).
    pub(super) fn prepare(frame: &Frame, ledger: &mut Ledger) -> Result<Self, DisplayError> {
        let Some((range, highlight)) = at(frame, frame.controls.cursor, ledger)? else {
            return Ok(Self::default());
        };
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
