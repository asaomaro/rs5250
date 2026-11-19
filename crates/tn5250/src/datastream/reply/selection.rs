//! One FFT walk interleaves the DS-selected standard table and live GUI state (selection D5/F13).

use super::{Family, Sink, base_address, field, put};
use crate::{
    datastream::{
        error::DisplayError,
        frame::{Frame, FrameField},
        limits::Ledger,
        scrollbar::StandaloneBar,
        selection::SelectionField,
    },
    screen::{
        error::ScreenResource as R,
        selection::{SelectionKind, SelectionScrollbar},
    },
};

#[derive(Clone, Copy)]
enum ReplyField<'a> {
    Standard(usize, &'a FrameField),
    Choice(usize, &'a SelectionField),
    Attached(&'a SelectionField, SelectionScrollbar),
    Standalone(&'a StandaloneBar),
}

impl ReplyField<'_> {
    fn order(self) -> usize {
        match self {
            Self::Standard(_, field) => field.order,
            Self::Choice(_, field) => field.order,
            Self::Attached(field, _) => field.order + 1,
            Self::Standalone(bar) => bar.order,
        }
    }

    fn address(self) -> usize {
        match self {
            Self::Standard(_, field) => field.spec.start,
            Self::Choice(_, field) => field.origin + 1,
            Self::Attached(_, bar) => bar.origin + 1,
            Self::Standalone(bar) => bar.view.origin + 1,
        }
    }

    fn modified(self) -> bool {
        match self {
            Self::Standard(_, field) => field.spec.ffw.modified(),
            Self::Choice(_, field) => field.mdt,
            Self::Attached(owner, _) => owner.scrollbar_mdt,
            Self::Standalone(bar) => bar.mdt,
        }
    }

    fn emit(
        self,
        frame: &Frame,
        standard: &[FrameField],
        family: Family,
        ccsid: u32,
        sink: &mut impl Sink,
        ledger: &mut Ledger,
    ) -> Result<(), DisplayError> {
        match self {
            Self::Standard(id, _) => field(frame, standard, id, family, ccsid, sink, ledger),
            Self::Choice(index, entry) => {
                base_address(frame, self.address(), family, sink, ledger)?;
                ledger.screen.charge(R::Work, entry.choices.len())?;
                if entry.kind == SelectionKind::MultipleChoice {
                    for choice in &entry.choices {
                        put(
                            sink,
                            if choice.is_some_and(|choice| choice.selected) {
                                0xf1
                            } else {
                                0
                            },
                            ledger,
                        )?;
                    }
                } else {
                    let ordinal = entry
                        .choices
                        .iter()
                        .position(|choice| choice.is_some_and(|choice| choice.selected));
                    // The host indexes every slot, including the filler slots, then copies the short as one byte.
                    let ordinal = ordinal.map_or(0, |index| (index + 32) as u8);
                    put(sink, 0, ledger)?;
                    put(sink, ordinal, ledger)?;
                }
                if entry.scrollbar.is_some() {
                    for byte in entry.scroll_increment.to_be_bytes() {
                        put(sink, byte, ledger)?;
                    }
                }
                if entry.operands[0] & 0x0c != 0 {
                    sink.consumed_choices(index)?;
                }
                Ok(())
            }
            Self::Attached(owner, _) => {
                self.emit_scroll(frame, family, owner.scroll_increment, sink, ledger)
            }
            Self::Standalone(bar) => self.emit_scroll(frame, family, bar.increment, sink, ledger),
        }
    }

    fn emit_scroll(
        self,
        frame: &Frame,
        family: Family,
        increment: u32,
        sink: &mut impl Sink,
        ledger: &mut Ledger,
    ) -> Result<(), DisplayError> {
        base_address(frame, self.address(), family, sink, ledger)?;
        for byte in increment.to_be_bytes() {
            put(sink, byte, ledger)?;
        }
        Ok(())
    }
}

/// Source nextModifiedField/nextInputField select the first declaration above the last SBA.
fn next<'a>(
    frame: &'a Frame,
    ordinary: &'a [FrameField],
    family: Family,
    after: Option<usize>,
    ledger: &mut Ledger,
) -> Result<Option<ReplyField<'a>>, DisplayError> {
    let accepted = |entry: ReplyField<'_>| {
        after
            .is_none_or(|after| entry.address() > after && (!family.modified() || entry.modified()))
    };
    let mut next = None;
    for (id, entry) in ordinary.iter().enumerate() {
        ledger.screen.charge(R::Work, 1)?;
        if !crate::datastream::continued::read_owner(entry) {
            continue;
        }
        let entry = ReplyField::Standard(id, entry);
        if accepted(entry) {
            next = Some(entry);
            break;
        }
    }
    for (index, field) in frame.selections.fields.iter().enumerate() {
        ledger.screen.charge(R::Work, 1)?;
        if !field.live {
            continue;
        }
        let choice = ReplyField::Choice(index, field);
        let found = if accepted(choice) {
            Some(choice)
        } else {
            field
                .registered_scrollbar()
                .map(|bar| ReplyField::Attached(field, bar))
                .filter(|&bar| accepted(bar))
        };
        if let Some(found) = found {
            next = Some(earlier(next, found));
            break;
        }
    }
    for bar in &frame.selections.scrollbars {
        ledger.screen.charge(R::Work, 1)?;
        let entry = ReplyField::Standalone(bar);
        if accepted(entry) {
            next = Some(earlier(next, entry));
            break;
        }
    }
    Ok(next)
}

fn earlier<'a>(current: Option<ReplyField<'a>>, found: ReplyField<'a>) -> ReplyField<'a> {
    current
        .filter(|entry| entry.order() <= found.order())
        .unwrap_or(found)
}

pub(super) fn walk(
    frame: &Frame,
    fields: &[FrameField],
    family: Family,
    ccsid: u32,
    sink: &mut impl Sink,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    let mut current = next(frame, fields, family, None, ledger)?;
    while let Some(field) = current {
        if !family.modified() || field.modified() {
            field.emit(frame, fields, family, ccsid, sink, ledger)?;
        }
        current = next(frame, fields, family, Some(field.address()), ledger)?;
    }
    Ok(())
}
