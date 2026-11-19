//! One FFT walk interleaves the DS-selected standard table and live GUI state (selection D5/F13).

use super::{Family, Sink, base_address, field, put};
use crate::{
    datastream::{
        error::DisplayError,
        frame::{Frame, FrameField},
        limits::Ledger,
        selection::SelectionField,
    },
    screen::{
        error::ScreenResource as R,
        selection::{SelectionKind, SelectionScrollbar},
    },
};

#[derive(Clone, Copy)]
enum ReplyField<'a> {
    Standard(&'a FrameField),
    Choice(usize, &'a SelectionField),
    Scrollbar(&'a SelectionField, SelectionScrollbar),
}

impl ReplyField<'_> {
    fn order(self) -> usize {
        match self {
            Self::Standard(field) => field.order,
            Self::Choice(_, field) => field.order,
            Self::Scrollbar(field, _) => field.order + 1,
        }
    }

    fn address(self) -> usize {
        match self {
            Self::Standard(field) => field.spec.start,
            Self::Choice(_, field) => field.origin + 1,
            Self::Scrollbar(_, bar) => bar.origin + 1,
        }
    }

    fn modified(self) -> bool {
        match self {
            Self::Standard(field) => field.spec.ffw.modified(),
            Self::Choice(_, field) => field.mdt,
            Self::Scrollbar(_, _) => false, // An attached click marks its owning selection (F12).
        }
    }

    fn emit(
        self,
        frame: &Frame,
        family: Family,
        sink: &mut impl Sink,
        ledger: &mut Ledger,
    ) -> Result<(), DisplayError> {
        match self {
            Self::Standard(entry) => field(frame, &entry.spec, family, sink, ledger),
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
            Self::Scrollbar(owner, _) => {
                base_address(frame, self.address(), family, sink, ledger)?;
                for byte in owner.scroll_increment.to_be_bytes() {
                    put(sink, byte, ledger)?;
                }
                Ok(())
            }
        }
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
    let mut standard = None;
    for entry in ordinary {
        ledger.screen.charge(R::Work, 1)?;
        let entry = ReplyField::Standard(entry);
        if accepted(entry) {
            standard = Some(entry);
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
                .map(|bar| ReplyField::Scrollbar(field, bar))
                .filter(|&bar| accepted(bar))
        };
        if let Some(found) = found {
            return Ok(standard
                .filter(|field| field.order() <= found.order())
                .or(Some(found)));
        }
    }
    Ok(standard)
}

pub(super) fn walk(
    frame: &Frame,
    fields: &[FrameField],
    family: Family,
    sink: &mut impl Sink,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    let mut current = next(frame, fields, family, None, ledger)?;
    while let Some(field) = current {
        if !family.modified() || field.modified() {
            field.emit(frame, family, sink, ledger)?;
        }
        current = next(frame, fields, family, Some(field.address()), ledger)?;
    }
    Ok(())
}
