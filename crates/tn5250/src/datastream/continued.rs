//! The FFT declaration order identifies consecutive chains even when standalone fields intervene.
//! A cleared, unfinished declaration can leave an admission latch with no live owner (F1/F3).

pub(super) mod write;

use super::{error::DisplayError, frame::FrameField, limits::Ledger};
use crate::screen::{error::ScreenResource as R, field::ContinuedSegment};

/// An unfinished chain uses the closest preceding head unless a last segment has closed it.
pub(super) fn open_head(
    fields: &[FrameField],
    ledger: &mut Ledger,
) -> Result<Option<FrameField>, DisplayError> {
    for field in fields.iter().rev() {
        ledger.screen.charge(R::Work, 1)?;
        match field.spec.continued {
            ContinuedSegment::First => return Ok(Some(*field)),
            ContinuedSegment::Last => return Ok(None),
            ContinuedSegment::None | ContinuedSegment::Middle => {}
        }
    }
    Ok(None)
}

/// A physical segment is a separate FFT row but only the head owns host READ output.
pub(super) fn read_owner(field: &FrameField) -> bool {
    matches!(
        field.spec.continued,
        ContinuedSegment::None | ContinuedSegment::First
    )
}

/// Span of declarations containing one chain. Ordinary declarations inside the span remain independent.
pub(super) fn chain(
    fields: &[FrameField],
    id: usize,
    ledger: &mut Ledger,
) -> Result<std::ops::Range<usize>, DisplayError> {
    let role = fields
        .get(id)
        .ok_or(DisplayError::InvalidFrame)?
        .spec
        .continued;
    if role == ContinuedSegment::None {
        return Ok(id..id + 1);
    }

    let mut head = id;
    if role != ContinuedSegment::First {
        loop {
            head = head.checked_sub(1).ok_or(DisplayError::InvalidFrame)?;
            ledger.screen.charge(R::Work, 1)?;
            match fields[head].spec.continued {
                ContinuedSegment::First => break,
                ContinuedSegment::Last => return Err(DisplayError::InvalidFrame),
                ContinuedSegment::None | ContinuedSegment::Middle => {}
            }
        }
    }
    if role == ContinuedSegment::Last {
        return Ok(head..id + 1);
    }
    for (index, field) in fields.iter().enumerate().skip(id + 1) {
        ledger.screen.charge(R::Work, 1)?;
        match field.spec.continued {
            ContinuedSegment::Last => return Ok(head..index + 1),
            ContinuedSegment::First => return Err(DisplayError::InvalidFrame),
            ContinuedSegment::None | ContinuedSegment::Middle => {}
        }
    }
    Ok(head..fields.len())
}

/// Keyboard completion and guard handling share one definition of the next member.
pub(super) fn next_member(
    fields: &[FrameField],
    id: usize,
    ledger: &mut Ledger,
) -> Result<Option<usize>, DisplayError> {
    if fields
        .get(id)
        .ok_or(DisplayError::InvalidFrame)?
        .spec
        .continued
        == ContinuedSegment::None
    {
        return Ok(None);
    }
    let range = chain(fields, id, ledger)?;
    for (index, field) in fields.iter().enumerate().take(range.end).skip(id + 1) {
        ledger.screen.charge(R::Work, 1)?;
        if field.spec.continued != ContinuedSegment::None {
            return Ok(Some(index));
        }
    }
    Ok(None)
}
