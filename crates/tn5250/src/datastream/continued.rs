//! The FFT declaration order identifies consecutive chains even when standalone fields intervene.
//! A cleared, unfinished declaration can leave an admission latch with no live owner (F1/F3).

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
