//! Standalone bars restore their format records without repainting cells outside the saved region (F7).

use super::{Cursor, Emit, Frame, FrameField, INVALID};
use crate::{
    datastream::{
        error::{DisplayError, DisplayResource as D},
        limits::{DisplayLimits, Ledger},
        scrollbar::{
            StandaloneBar, fits_fft, standalone_view, valid_saved_increment, valid_saved_thumb,
        },
        selection::SelectionSet,
    },
    screen::{error::ScreenResource as R, geometry::Geometry, scrollbar::ScrollbarAxis},
};

pub(super) const FLAG: u16 = 0x0400;
const RECORD_SIZE: usize = 20;

fn read_record(
    reader: &mut Cursor<'_>,
    geometry: Geometry,
    index: usize,
) -> Result<StandaloneBar, DisplayError> {
    let origin = usize::from(reader.word()?);
    let before = usize::from(reader.word()?);
    let flags = reader.byte()?;
    let span = reader.byte()?;
    let mdt = match reader.byte()? {
        0 => false,
        1 => true,
        _ => return Err(INVALID),
    };
    let offset = reader.byte()?;
    let total = reader.dword()?;
    let first = reader.dword()?;
    let increment = reader.dword()?;
    if flags & !0xc0 != 0 {
        return Err(INVALID);
    }
    let mut view =
        standalone_view(origin, flags, span, total, first, geometry).map_err(|_| INVALID)?;
    if !fits_fft(view, geometry)
        || !valid_saved_thumb(view, offset)
        || !valid_saved_increment(view, increment)
    {
        return Err(INVALID);
    }
    view.thumb_offset = offset;
    Ok(StandaloneBar {
        order: (before + index + 1) * 2,
        view,
        mdt,
        increment,
    })
}

#[derive(Default)]
pub(super) struct ScrollbarPlan<'a> {
    records: &'a [u8],
    retained: usize,
}

impl<'a> ScrollbarPlan<'a> {
    pub(super) fn parse(
        reader: &mut Cursor<'a>,
        geometry: Geometry,
        flags: u16,
        formats: usize,
        logical_fields: usize,
        ledger: &mut Ledger,
    ) -> Result<Self, DisplayError> {
        if flags & FLAG == 0 {
            return Ok(Self::default());
        }
        let count = usize::from(reader.word()?);
        if count == 0 {
            return Err(INVALID);
        }
        let limits = ledger.limits();
        limits
            .screen
            .checked_add(R::Fields, logical_fields, count)?;
        let retained =
            limits.checked_product(D::RetainedBytes, count, size_of::<StandaloneBar>())?;
        let size = limits.checked_product(D::SavedBytes, count, RECORD_SIZE)?;
        let records = reader.bytes(size)?;
        let mut entries = Cursor {
            bytes: records,
            at: 0,
        };
        let mut previous = 0;
        ledger.screen.charge(R::Work, size)?;
        for index in 0..count {
            let entry = read_record(&mut entries, geometry, index)?;
            let before = entry.order / 2 - (index + 1);
            if before < previous || before > formats {
                return Err(INVALID);
            }
            previous = before;
        }
        Ok(Self { records, retained })
    }

    pub(super) fn retained_bytes(&self) -> usize {
        self.retained
    }

    pub(super) fn decode(
        self,
        geometry: Geometry,
        fields: &mut [FrameField],
        selections: &mut SelectionSet,
        ledger: &mut Ledger,
    ) -> Result<(), DisplayError> {
        let count = self.records.len() / RECORD_SIZE;
        if count == 0 {
            return Ok(());
        }
        ledger.reserve(self.retained)?;
        ledger.screen.charge(
            R::Work,
            self.records.len() + 2 * count + fields.len() + selections.fields.len(),
        )?;
        let mut records = Cursor {
            bytes: self.records,
            at: 0,
        };
        let mut bars = Vec::with_capacity(count);
        for index in 0..count {
            bars.push(read_record(&mut records, geometry, index)?);
        }
        merge_orders(&bars, fields.iter_mut().map(|field| &mut field.order));
        merge_orders(
            &bars,
            selections.fields.iter_mut().map(|field| &mut field.order),
        );
        selections.scrollbars = bars.into_boxed_slice();
        Ok(())
    }
}

/// The selection decoder has already assigned consecutive even orders to the two older lists.
/// The original rank of a standalone bar is its final rank minus the preceding standalone bars.
fn merge_orders<'a>(bars: &[StandaloneBar], orders: impl Iterator<Item = &'a mut usize>) {
    let mut preceding = 0;
    for order in orders {
        let rank = *order / 2 - 1;
        while let Some(bar) = bars.get(preceding) {
            let before = bar.order / 2 - (preceding + 1);
            if before > rank {
                break;
            }
            preceding += 1;
        }
        *order += 2 * preceding;
    }
}

pub(super) fn size(frame: &Frame, limits: &DisplayLimits) -> Result<usize, DisplayError> {
    let count = frame.selections.scrollbars.len();
    if count == 0 {
        return Ok(0);
    }
    let bytes = limits.checked_product(D::SavedBytes, count, RECORD_SIZE)?;
    limits.checked_add(D::SavedBytes, 2, bytes)
}

pub(super) fn emit(frame: &Frame, writer: &mut Emit) -> Result<(), DisplayError> {
    let bars = &frame.selections.scrollbars;
    if bars.is_empty() {
        return Ok(());
    }
    writer.word(bars.len())?;
    let mut standard = frame.fields.iter().map(|field| field.order).peekable();
    let mut choices = frame
        .selections
        .fields
        .iter()
        .filter(|field| field.live)
        .map(|field| field.order)
        .peekable();
    let mut before = 0;
    for bar in bars {
        while standard.next_if(|&order| order < bar.order).is_some() {
            before += 1;
        }
        while choices.next_if(|&order| order < bar.order).is_some() {
            before += 1;
        }
        let axis = u8::from(bar.view.axis == ScrollbarAxis::Horizontal);
        let flags = axis << 7 | u8::from(bar.view.moves_cursor) << 6;
        writer.word(bar.view.origin)?;
        writer.word(before)?;
        writer.byte(flags)?;
        writer.byte(bar.view.span)?;
        writer.byte(u8::from(bar.mdt))?;
        writer.byte(bar.view.thumb_offset)?;
        writer.dword(bar.view.total)?;
        writer.dword(bar.view.first)?;
        writer.dword(bar.increment)?;
    }
    Ok(())
}
