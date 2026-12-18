//! Frame ownership keeps host text and unselectable filler slots out of publication (selection D2).

pub(super) mod paint;
pub(super) mod wire;

use crate::screen::{
    error::{ScreenError, ScreenResource as R},
    geometry::Geometry,
    selection::{
        ScreenChoice, ScreenSelection, SelectionFocus, SelectionKind, SelectionScrollbar,
        SelectionView,
    },
};

use super::{
    error::{DisplayError, DisplayResource as D},
    frame::Frame,
    limits::Ledger,
    scrollbar::StandaloneBar,
};

#[derive(Clone)]
pub(super) struct SelectionField {
    pub(super) order: usize,
    pub(super) origin: usize,
    left: usize,
    last: usize,
    pub(super) kind: SelectionKind,
    pub(super) live: bool,
    retain_button_edges: bool,
    pub(super) mdt: bool,
    pub(super) scroll_increment: u32,
    pub(super) choices: Box<[Option<ScreenChoice>]>,
    pub(super) scrollbar: Option<SelectionScrollbar>,
    pub(super) scrollbar_registered: bool,
    pub(super) scrollbar_mdt: bool,
    pub(super) operands: Box<[u8]>,
}

impl SelectionField {
    fn allocated_bytes(&self) -> usize {
        size_of::<Self>() + size_of_val(&*self.choices) + self.operands.len()
    }

    fn field_count(&self) -> usize {
        usize::from(self.live) * (1 + usize::from(self.scrollbar_registered))
    }

    /// D9/5B can remove the attached FFT entry while the original parent still sends its amount.
    pub(super) fn registered_scrollbar(&self) -> Option<SelectionScrollbar> {
        self.scrollbar.filter(|_| self.scrollbar_registered)
    }

    pub(super) fn unregister_scrollbar(&mut self) {
        self.scrollbar_registered = false;
        self.scrollbar_mdt = false;
    }

    pub(super) fn bounds(&self) -> (usize, usize) {
        (self.left, self.last)
    }
}

#[derive(Default)]
pub(super) struct ChoiceKeys {
    pub(super) aid: u8,
    pub(super) arrows: u8,
}

/// Host mnemonic offsets refer to private operands, with the same source decoder as labels.
pub(super) fn command_keys(
    field: &SelectionField,
    choice_index: Option<usize>,
    mnemonic: Option<char>,
    geometry: Geometry,
    ccsid: u32,
    ledger: &mut Ledger,
) -> Result<Option<(usize, ChoiceKeys)>, DisplayError> {
    ledger
        .screen
        .charge(R::Work, field.operands.len() + field.choices.len())?;
    let definition = wire::Definition::parse(&field.operands, field.origin, geometry)
        .map_err(|_| DisplayError::InvalidFrame)?
        .ok_or(DisplayError::InvalidFrame)?;
    let mut slots = field
        .choices
        .iter()
        .enumerate()
        .filter_map(|(index, choice)| choice.as_ref().map(|_| index));
    for part in definition.parts() {
        let part = part.map_err(|_| DisplayError::InvalidFrame)?;
        let Some(choice) = definition
            .choice(part)
            .map_err(|_| DisplayError::InvalidFrame)?
        else {
            continue;
        };
        let slot = slots.next().ok_or(DisplayError::InvalidFrame)?;
        let matches = if let Some(ch) = mnemonic {
            choice
                .mnemonic
                .map(|byte| super::text::byte_text(ccsid, byte))
                .transpose()?
                .is_some_and(|expected| expected.to_uppercase().eq(ch.to_uppercase()))
        } else {
            choice_index == Some(slot)
        };
        if matches {
            return Ok(Some((
                slot,
                ChoiceKeys {
                    aid: choice.aid,
                    arrows: choice.arrows,
                },
            )));
        }
    }
    Ok(None)
}

pub(super) fn redraw(
    frame: &mut Frame,
    index: usize,
    ccsid: u32,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    let fields = std::mem::take(&mut frame.selections.fields);
    let result = fields
        .get(index)
        .ok_or(DisplayError::InvalidFrame)
        .and_then(|field| paint::draw(frame, field, ccsid, ledger));
    frame.selections.fields = fields;
    result
}

#[derive(Clone, Default)]
pub(super) struct SelectionSet {
    pub(super) fields: Box<[SelectionField]>,
    pub(super) scrollbars: Box<[StandaloneBar]>,
    pub(super) focus: Option<SelectionFocus>,
}

pub(super) struct ProjectionSize {
    pub(super) bytes: usize,
    pub(super) fields: usize,
    visible_fields: usize,
}

impl SelectionSet {
    pub(super) fn owned_bytes(&self) -> usize {
        self.choice_bytes() + size_of_val(&*self.scrollbars)
    }

    pub(super) fn choice_fields(&self) -> usize {
        self.fields.iter().map(SelectionField::field_count).sum()
    }

    pub(super) fn choice_bytes(&self) -> usize {
        self.fields
            .iter()
            .map(SelectionField::allocated_bytes)
            .sum()
    }

    /// A clone touches the complete owned catalog, including retired decorations and private bytes.
    pub(super) fn copy_work(&self) -> usize {
        self.scrollbars.len()
            + self.fields.len()
            + self
                .fields
                .iter()
                .map(|field| field.choices.len() + field.operands.len())
                .sum::<usize>()
    }

    /// Validate every reference and reserve work before creating a second catalog.
    pub(super) fn preflight_projection(
        &self,
        geometry: Geometry,
        ledger: &mut Ledger,
    ) -> Result<ProjectionSize, ScreenError> {
        let limits = ledger.limits();
        let mut fields = 0;
        let mut logical_fields = 0;
        let mut choices = 0;
        for field in &self.fields {
            ledger.screen.charge(R::Work, 2)?;
            if !field.live {
                continue;
            }
            geometry.row_col(field.origin)?;
            fields += 1;
            logical_fields += 1;
            ledger.screen.charge(
                R::Work,
                limits
                    .screen
                    .checked_product(R::Work, field.choices.len(), 3)?,
            )?;
            if let Some(bar) = field.registered_scrollbar() {
                let rows = usize::from(bar.rows);
                let span = rows.checked_sub(1).ok_or(ScreenError::InvalidModel)? * geometry.cols();
                let last = bar
                    .origin
                    .checked_add(span)
                    .ok_or(ScreenError::InvalidPosition)?;
                geometry.row_col(last)?;
                if bar.rows_above > bar.total_rows {
                    return Err(ScreenError::InvalidModel);
                }
                logical_fields += 1;
            }
            for choice in field.choices.iter().flatten() {
                geometry.row_col(choice.origin)?;
                geometry.row_col(choice.text_start)?;
                if usize::from(choice.text_length) > geometry.len() - choice.text_start {
                    return Err(ScreenError::InvalidPosition);
                }
                if choice.selected && !choice.available {
                    return Err(ScreenError::InvalidModel);
                }
                choices += 1;
            }
        }
        if let Some(focus) = self.focus {
            self.fields
                .get(focus.field)
                .filter(|field| field.live)
                .and_then(|field| field.choices.get(focus.choice))
                .and_then(Option::as_ref)
                .filter(|choice| choice.cursorable)
                .ok_or(ScreenError::InvalidModel)?;
        }
        ledger.screen.charge(R::Work, self.scrollbars.len())?;
        for entry in &self.scrollbars {
            geometry.row_col(entry.view.last_cell(geometry.cols()))?;
        }
        Ok(ProjectionSize {
            bytes: fields * size_of::<ScreenSelection>()
                + choices * size_of::<ScreenChoice>()
                + self.scrollbars.len() * size_of::<crate::screen::scrollbar::ScreenScrollbar>(),
            fields: logical_fields + self.scrollbars.len(),
            visible_fields: fields,
        })
    }

    /// The private ordinal includes inactive fields and filler; public indexes skip both.
    pub(super) fn project(&self, size: ProjectionSize) -> SelectionView {
        let mut focus = None;
        let mut output = Vec::with_capacity(size.visible_fields);
        for (field_index, field) in self
            .fields
            .iter()
            .enumerate()
            .filter(|(_, field)| field.live)
        {
            let mut choices = Vec::with_capacity(field.choices.iter().flatten().count());
            for (choice_index, choice) in field.choices.iter().enumerate() {
                let Some(choice) = choice else { continue };
                if self.focus
                    == Some(SelectionFocus {
                        field: field_index,
                        choice: choice_index,
                    })
                {
                    focus = Some(SelectionFocus {
                        field: output.len(),
                        choice: choices.len(),
                    });
                }
                choices.push(*choice);
            }
            output.push(ScreenSelection {
                origin: field.origin,
                kind: field.kind,
                choices: choices.into_boxed_slice(),
                scrollbar: field.registered_scrollbar(),
            });
        }
        SelectionView {
            fields: output.into_boxed_slice(),
            focus,
            scrollbars: self.scrollbars.iter().map(|entry| entry.view).collect(),
        }
    }
}

/// Charge the prospective catalog before moving its nested owners into a new boxed slice.
fn splice(
    frame: &mut Frame,
    to_add: Option<(&wire::Prepared<'_>, u32)>,
    keep: impl Fn(usize, &SelectionField) -> bool,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    let limits = ledger.limits();
    let old = &frame.selections.fields;
    ledger.screen.charge(
        R::Work,
        limits.screen.checked_product(R::Work, old.len(), 2)?,
    )?;
    let mut bytes = limits.checked_add(
        D::RetainedBytes,
        size_of_val(&*frame.selections.scrollbars),
        to_add.map_or(0, |(prepared, _)| prepared.retained_bytes()),
    )?;
    let mut fields = frame.selections.scrollbars.len()
        + to_add.map_or(0, |(prepared, _)| prepared.field_count());
    let mut count = usize::from(to_add.is_some());
    for (index, field) in old.iter().enumerate() {
        if keep(index, field) {
            count += 1;
            bytes = limits.checked_add(D::RetainedBytes, bytes, field.allocated_bytes())?;
            fields += field.field_count();
        }
    }
    limits
        .screen
        .checked_add(R::Fields, frame.fields.len(), fields)?;
    limits.screen.check(R::Fields, count)?;
    ledger.check_retained_with_visuals(
        frame.physical_len(),
        frame.fields.len(),
        frame.grid_bytes(),
        frame.window_bytes(),
        bytes,
    )?;
    if to_add.is_none() && count == old.len() {
        return Ok(());
    }
    ledger.reserve(limits.checked_product(
        D::WorkingBytes,
        count,
        size_of::<SelectionField>(),
    )?)?;
    let added = to_add
        .map(|(definition, ccsid)| {
            let field = definition.build(frame.next_format_order()?, ccsid, ledger)?;
            paint::draw(frame, &field, ccsid, ledger)?;
            Ok::<_, DisplayError>(field)
        })
        .transpose()?;
    let mut next = Vec::with_capacity(count);
    let mut focus = None;
    let old = std::mem::take(&mut frame.selections.fields);
    for (index, field) in old.into_vec().into_iter().enumerate() {
        if keep(index, &field) {
            if let Some(active) = frame
                .selections
                .focus
                .filter(|active| active.field == index)
            {
                focus = Some(SelectionFocus {
                    field: next.len(),
                    ..active
                });
            }
            next.push(field);
        }
    }
    next.extend(added);
    frame.selections.fields = next.into_boxed_slice();
    frame.selections.focus = focus;
    ledger.set_selections(bytes);
    Ok(())
}

pub(super) fn define(
    frame: &mut Frame,
    body: &[u8],
    ledger: &mut Ledger,
    ccsid: u32,
) -> Result<Option<u32>, DisplayError> {
    let definition =
        match wire::Definition::parse(body, frame.controls.write_address, frame.geometry) {
            Ok(Some(definition)) => definition,
            Ok(None) => return Ok(None),
            Err(sense) => return Ok(Some(sense)),
        };
    // A closed minor tape is inspected for counts and physical positions before any live owner changes.
    let work = ledger
        .limits()
        .screen
        .checked_product(R::Work, body.len(), 5)?;
    ledger.screen.charge(R::Work, work)?;
    let prepared = match definition.prepare(ledger)? {
        Ok(prepared) => prepared,
        Err(sense) => return Ok(Some(sense)),
    };
    let pitch = frame.geometry.cols();
    super::scrollbar::retain(
        frame,
        |bar| !(prepared.covers(bar.view.origin) && prepared.covers(bar.view.last_cell(pitch))),
        ledger,
    )?;
    splice(
        frame,
        Some((&prepared, ccsid)),
        |_, old| !prepared.replaces(old),
        ledger,
    )?;
    frame.controls.master_mdt |= frame
        .selections
        .fields
        .last()
        .is_some_and(|field| field.mdt);
    frame.controls.cursor_move_input |= prepared.cursor_to_input();
    Ok(None)
}

pub(super) fn remove(
    frame: &mut Frame,
    body: &[u8],
    ledger: &mut Ledger,
) -> Result<Option<u32>, DisplayError> {
    if body.len() != 2 {
        return Ok(Some(super::window::LENGTH_SENSE));
    }
    ledger
        .screen
        .charge(R::Work, frame.selections.fields.len())?;
    let origin = frame.controls.write_address;
    let first = frame
        .selections
        .fields
        .iter()
        .position(|field| field.origin == origin);
    if let Some(index) = first {
        splice(frame, None, |at, _| at != index, ledger)?;
        frame.selections.focus = None;
    }
    Ok(None)
}

pub(super) fn remove_contained(
    frame: &mut Frame,
    contains: impl Fn(usize) -> bool,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    splice(
        frame,
        None,
        |_, field| !(contains(field.left) && contains(field.last)),
        ledger,
    )?;
    let pitch = frame.geometry.cols();
    ledger
        .screen
        .charge(R::Work, frame.selections.fields.len())?;
    for field in &mut frame.selections.fields {
        if let Some(bar) = field.registered_scrollbar()
            && contains(bar.origin)
            && contains(bar.origin + (usize::from(bar.rows) - 1) * pitch + 2)
        {
            field.unregister_scrollbar();
        }
    }
    super::scrollbar::retain(
        frame,
        |bar| !(contains(bar.view.origin) && contains(bar.view.last_cell(pitch))),
        ledger,
    )
}

pub(super) fn retire(frame: &mut Frame, ledger: &mut Ledger) -> Result<(), DisplayError> {
    super::scrollbar::retain(frame, |_| false, ledger)?;
    splice(
        frame,
        None,
        |_, field| field.kind == SelectionKind::PushButtons,
        ledger,
    )?;
    ledger
        .screen
        .charge(R::Work, frame.selections.fields.len())?;
    for field in &mut frame.selections.fields {
        field.live = false;
        field.mdt = false;
        field.scroll_increment = 0;
        field.unregister_scrollbar();
    }
    frame.selections.focus = None;
    Ok(())
}

pub(super) fn clear(frame: &mut Frame, ledger: &mut Ledger) {
    frame.selections = SelectionSet::default();
    ledger.set_selections(0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        datastream::{
            DisplayConfig, DisplayState,
            error::{DisplayError, DisplayResource as D},
            limits::DisplayLimits,
        },
        protocol::gds::{RecordOptions, build_record},
        screen::{limits::ScreenLimits, model::PublicContent},
        terminal_type::ScreenSize,
    };

    const CHOICE: ScreenChoice = ScreenChoice {
        origin: 329,
        text_start: 330,
        text_length: 2,
        available: true,
        cursorable: true,
        selected: true,
    };

    fn state() -> DisplayState {
        let mut state = DisplayState::new(
            DisplayConfig {
                ccsid: 37,
                alternate: ScreenSize::Size24x80,
            },
            DisplayLimits::default(),
        )
        .unwrap();
        let body = [
            4, 0x11, 0, 8, 0x11, 5, 10, 0x27, 0xc1, 0xc2, 0x11, 10, 1, 0x1d, 0x40, 0, 0x20, 0, 2,
        ];
        let record = build_record(2, &body, RecordOptions::default()).unwrap();
        state.apply_record(&record).unwrap();
        state
    }

    fn catalog() -> SelectionSet {
        let field = SelectionField {
            order: 0,
            origin: CHOICE.origin,
            left: CHOICE.origin,
            last: CHOICE.origin + 12,
            kind: SelectionKind::SingleChoice,
            live: true,
            retain_button_edges: true,
            mdt: false,
            scroll_increment: 0,
            choices: Box::new([None, Some(CHOICE)]),
            scrollbar: Some(SelectionScrollbar {
                origin: 344,
                rows: 2,
                total_rows: 300,
                rows_above: 16,
                thumb_offset: 1,
                thumb_length: 1,
            }),
            operands: Box::new(*b"PRIVATE"),
            scrollbar_registered: true,
            scrollbar_mdt: false,
        };
        let retired = SelectionField {
            kind: SelectionKind::PushButtons,
            live: false,
            retain_button_edges: false,
            ..field.clone()
        };
        SelectionSet {
            scrollbars: Box::new([]),
            fields: Box::new([retired, field]),
            focus: Some(SelectionFocus {
                field: 1,
                choice: 1,
            }),
        }
    }

    #[test]
    fn projection_filters_filler_remaps_focus_and_reads_only_masked_cells() {
        let mut state = state();
        let limits = ScreenLimits::default();
        assert!(state.screen(&limits).unwrap().selections().is_empty());
        let baseline = state.owned_bytes().unwrap();
        state.frame.selections = catalog();
        let occupied = state.owned_bytes().unwrap();
        assert_eq!(occupied - baseline, state.frame.selections.owned_bytes());
        let view = state.screen(&limits).unwrap();
        let snapshot = view.snapshot(&limits).unwrap();
        state.frame.selections = SelectionSet::default();
        assert_eq!(view.selections().len(), 1);
        assert_eq!(view.selections(), snapshot.selections());
        assert_eq!(&*snapshot.selections()[0].choices, &[CHOICE]);
        assert_eq!(
            view.selection_focus(),
            Some(SelectionFocus {
                field: 0,
                choice: 0
            })
        );
        assert_eq!(snapshot.selection_focus(), view.selection_focus());
        assert_eq!(
            snapshot.cells()[CHOICE.text_start].content,
            PublicContent::Blank
        );
        assert_eq!(
            snapshot.cells()[CHOICE.text_start + 1].content,
            PublicContent::Blank
        );
        assert!(!format!("{:?}", snapshot.selections()).contains("PRIVATE"));
    }

    #[test]
    fn combined_fields_and_geometry_are_checked_at_both_public_boundaries() {
        let mut state = state();
        state.frame.selections = catalog();
        let limits = ScreenLimits {
            max_fields: 2,
            ..ScreenLimits::default()
        };
        let fields = ScreenError::Limit {
            resource: R::Fields,
            limit: 2,
        };
        assert!(
            matches!(state.screen(&limits), Err(DisplayError::Screen(error)) if error == fields)
        );
        let view = state.screen(&ScreenLimits::default()).unwrap();
        assert!(matches!(view.snapshot(&limits), Err(error) if error == fields));
        state.frame.selections.focus = Some(SelectionFocus {
            field: 1,
            choice: 0,
        });
        assert!(matches!(
            state.screen(&state.limits.screen),
            Err(DisplayError::Screen(ScreenError::InvalidModel))
        ));
        state.frame.selections = catalog();
        state.frame.selections.fields[1].choices[1] = Some(ScreenChoice {
            text_start: state.frame.geometry.len() - 1,
            ..CHOICE
        });
        assert!(matches!(
            state.screen(&state.limits.screen),
            Err(DisplayError::Screen(ScreenError::InvalidPosition))
        ));
    }

    #[test]
    fn candidate_and_sysreq_clone_separately_account_for_private_storage() {
        let mut state = state();
        state.frame.selections = catalog();
        let occupied = state.owned_bytes().unwrap();
        state.limits.max_retained_bytes = occupied - 1;
        assert!(matches!(
            state.owned_bytes(),
            Err(DisplayError::Limit {
                resource: D::RetainedBytes,
                ..
            })
        ));
        state.limits.max_retained_bytes = occupied;
        let scope = state.frame.arrays_bytes(&state.limits).unwrap();
        let sysreq_scope = state.frame.sysreq_arrays_bytes(&state.limits).unwrap();
        assert_eq!(scope - sysreq_scope, state.frame.selection_bytes());
        let tight = DisplayLimits {
            max_working_bytes: scope - 1,
            ..state.limits
        };
        let mut ledger = Ledger::new(tight, 0).unwrap();
        assert!(matches!(
            state.frame.scratch_contents(&tight, &mut ledger),
            Err(DisplayError::Limit {
                resource: D::WorkingBytes,
                ..
            })
        ));
        let mut ledger = Ledger::new(tight, 0).unwrap();
        let saved = state.frame.copy_for_sysreq(&tight, &mut ledger).unwrap();
        assert!(saved.selections.fields.is_empty());
        assert_eq!(state.frame.selections.fields.len(), 2);
    }

    const W1: &[u8] = &[
        0, 0, 0, 0x11, 0, 0, 0, 0, 0, 5, 3, 3, 0, 0, 0, 0, 8, 0x10, 0, 0, 0x80, 0xc1, 0xc1, 0xc1,
        8, 0x10, 0, 0, 0x40, 0xc2, 0xc2, 0xc2, 8, 0x10, 0x40, 0, 0x80, 0xc3, 0xc3, 0xc3,
    ];
    const W2: &[u8] = &[
        0, 0x80, 0, 0x21, 0, 0, 0, 0, 0, 5, 2, 2, 0, 0, 0, 0, 0, 0, 1, 0x2c, 0, 0, 0, 0x10, 8,
        0x10, 0, 0, 0x80, 0xc4, 0xc4, 0xc4, 8, 0x10, 0, 0, 0x80, 0xc5, 0xc5, 0xc5,
    ];

    fn apply(
        state: &mut DisplayState,
        bytes: &[u8],
    ) -> Result<crate::datastream::apply::Applied, DisplayError> {
        let record = build_record(2, bytes, RecordOptions::default()).unwrap();
        state.apply_record(&record)
    }

    fn order(
        state: &mut DisplayState,
        row: u8,
        col: u8,
        id: u8,
        body: &[u8],
    ) -> Result<crate::datastream::apply::Applied, DisplayError> {
        let header = [4, 0x11, 0, 0, 0x11, row, col, 0x15];
        let len = u16::try_from(4 + body.len()).unwrap().to_be_bytes();
        apply(
            state,
            &[&header, len.as_slice(), &[0xd9, id], body].concat(),
        )
    }

    #[test]
    fn d9_selection_honors_compaction_filler_types_and_attachment() {
        for ccsid in [37, 939] {
            let mut state = state();
            state.config.ccsid = ccsid;
            let display = order(&mut state, 5, 10, 0x50, W1).unwrap();
            let field = &display.screen.selections()[0];
            assert_eq!(state.frame.controls.write_address, 329);
            assert_eq!(state.frame.selections.fields[0].choices.len(), 3);
            assert_eq!(state.frame.selections.fields[0].choices[2], None);
            assert_eq!(field.kind, SelectionKind::SingleChoice);
            assert_eq!(
                field
                    .choices
                    .iter()
                    .map(|choice| choice.origin)
                    .collect::<Vec<_>>(),
                [329, 338]
            );
            assert!(field.choices[1].selected);
            order(&mut state, 5, 10, 0x58, &[0, 0]).unwrap();

            let display = order(&mut state, 5, 10, 0x50, W2).unwrap();
            assert_eq!(
                display.screen.selections()[0].scrollbar,
                Some(SelectionScrollbar {
                    origin: 344,
                    rows: 2,
                    total_rows: 300,
                    rows_above: 16,
                    thumb_offset: 1,
                    thumb_length: 1
                })
            );
            let removed = order(&mut state, 5, 10, 0x58, &[0xff, 0x3f]).unwrap();
            assert!(removed.screen.selections().is_empty());

            for (opcode, expected, style, width) in [
                (0x01, SelectionKind::MenuBar, 0xf0, 3),
                (0x12, SelectionKind::MultipleChoice, 0xf0, 3),
                (0x41, SelectionKind::PushButtons, 0x20, 5),
                (0x51, SelectionKind::PushButtons, 0x20, 5),
            ] {
                let body = [
                    0, 0, 0, opcode, style, 0, 0, 0, 0, 5, 1, 1, 0, 0, 0, 0, 8, 0x10, 0, 0, 0x80,
                    0xc1, 0xc2, 0xc3,
                ];
                let display = order(&mut state, 8, 14, 0x50, &body).unwrap();
                let field = &display.screen.selections()[0];
                assert_eq!(field.kind, expected);
                assert_eq!(field.choices[0].text_start, 574);
                assert_eq!(field.choices[0].text_length, width);
                order(&mut state, 8, 14, 0x58, &[0, 0]).unwrap();
            }
        }
    }

    fn assert_sense(applied: &crate::datastream::apply::Applied, code: u32) {
        let expected = crate::protocol::gds::build_negative_response(code).unwrap();
        assert!(applied.effects.iter().any(|effect| matches!(
            effect,
            crate::datastream::effects::Effect::SendRecord(data) if data.as_slice() == expected
        )));
    }

    #[test]
    fn selection_shape_senses_preserve_prior_wtd_bytes_and_stop_the_suffix() {
        let mut state = state();
        let mut bad = W2.to_vec();
        bad[3] = 0x11;
        let result = order(&mut state, 5, 10, 0x50, &bad).unwrap();
        assert_sense(&result, wire::BOUNDS);
        let result = order(&mut state, 5, 10, 0x50, &W2[..20]).unwrap();
        assert_sense(&result, wire::SHAPE);
        let result = order(&mut state, 5, 10, 0x58, &[0, 0, 0]).unwrap();
        assert_sense(&result, 0x1005_0110);
        let before = state.owned_bytes().unwrap();
        let prefix = [
            4, 0x11, 0, 0, 0x11, 1, 4, 0xc1, 0x11, 5, 10, 0x15, 0, 23, 0xd9, 0x50,
        ];
        let suffix = [0x11, 1, 5, 0xc2];
        let body = [&prefix[..], &W1[..16], &[3, 0x10, 0x40], &suffix].concat();
        let result = apply(&mut state, &body).unwrap();
        assert_sense(&result, wire::SHAPE);
        assert_eq!(state.frame.cells[3].host, 0xc1);
        assert_ne!(state.frame.cells[4].host, 0xc2);
        assert_eq!(state.owned_bytes().unwrap(), before);
    }

    #[test]
    fn selection_lifetime_follows_window_removal_and_format_clear() {
        let mut state = state();
        order(&mut state, 3, 6, 0x51, &[0x80, 0, 0, 6, 30]).unwrap();
        order(&mut state, 5, 10, 0x50, W2).unwrap();
        let mismatch = order(&mut state, 3, 6, 0x59, &[0x40, 0, 0]).unwrap();
        assert_eq!(mismatch.screen.selections().len(), 1);
        let removed = order(&mut state, 3, 6, 0x59, &[0, 0, 0]).unwrap();
        assert!(removed.screen.selections().is_empty());
        assert!(removed.screen.windows().is_empty());
        assert!(state.frame.selections.fields.is_empty());

        let mut button = W1.to_vec();
        button[3] = 0x41;
        button[4] = 0x20;
        order(&mut state, 5, 10, 0x50, &button).unwrap();
        let overwrite = order(&mut state, 5, 10, 0x50, &button).unwrap();
        assert_eq!(overwrite.screen.selections().len(), 1);
        apply(&mut state, &[4, 0x11, 0, 0, 1, 1, 0]).unwrap();
        assert_eq!(state.frame.selections.fields.len(), 1);
        assert!(!state.frame.selections.fields[0].live);
        order(&mut state, 5, 10, 0x58, &[0, 0]).unwrap();
        assert!(state.frame.selections.fields.is_empty());
        for clear in [
            &[4, 0x50][..],
            &[4, 0x40],
            &[4, 0x20, 0],
            &[4, 0x11, 0, 0, 0x15, 0, 7, 0xd9, 0x5f, 0, 0, 0],
        ] {
            order(&mut state, 5, 10, 0x50, W2).unwrap();
            assert!(
                apply(&mut state, clear)
                    .unwrap()
                    .screen
                    .selections()
                    .is_empty()
            );
            assert!(state.frame.selections.fields.is_empty());
        }
    }

    #[test]
    fn rejected_catalog_growth_keeps_the_committed_standard_field() {
        let mut state = state();
        state.limits.screen.max_fields = 2;
        let limits = DisplayLimits {
            max_working_bytes: 0,
            ..state.limits
        };
        let mut ledger = Ledger::new(limits, 0).unwrap();
        state.frame.controls.write_address = 329;
        assert!(matches!(
            define(&mut state.frame, W2, &mut ledger, 37),
            Err(DisplayError::Screen(ScreenError::Limit {
                resource: R::Fields,
                limit: 2
            }))
        ));
        let before = state.owned_bytes().unwrap();
        assert!(matches!(
            order(&mut state, 5, 10, 0x50, W2),
            Err(DisplayError::Screen(ScreenError::Limit {
                resource: R::Fields,
                limit: 2
            }))
        ));
        assert_eq!(state.owned_bytes().unwrap(), before);
        assert!(state.frame.selections.fields.is_empty());
        assert_eq!(state.frame.fields.len(), 1);
    }

    #[test]
    fn choice_text_crosses_a_row_but_the_last_column_needs_an_indicator() {
        for (ccsid, row) in [(37, 5), (939, 8)] {
            let mut state = state();
            state.config.ccsid = ccsid;
            let mut body = [
                0, 0, 0, 0x11, 0xf0, 0, 0, 0, 0, 5, 1, 1, 0, 0, 0, 0, 8, 0x10, 0, 0, 0x80, 0xc1,
                0xc2, 0xc3,
            ];
            for (column, style, accepted) in [
                (78, 0xf0, true),
                (79, 0xf0, true),
                (80, 0xf0, false),
                (80, 0, true),
            ] {
                body[4] = style;
                let result = order(&mut state, row, column, 0x50, &body).unwrap();
                if accepted {
                    let choice = result.screen.selections()[0].choices[0];
                    assert_eq!(
                        choice.text_start,
                        (usize::from(row) - 1) * 80 + usize::from(column)
                    );
                    assert_eq!(choice.text_length, 3);
                    order(&mut state, row, column, 0x58, &[0, 0]).unwrap();
                } else {
                    assert_sense(&result, wire::BOUNDS);
                    assert!(result.screen.selections().is_empty());
                }
            }
            state.config.alternate = ScreenSize::Size27x132;
            apply(&mut state, &[4, 0x20, 0]).unwrap();
            assert_eq!(state.frame.geometry.cols(), 132);
            for style in [0xf0, 0] {
                body[4] = style;
                let fit = order(&mut state, row, 128, 0x50, &body).unwrap();
                assert_eq!(fit.screen.selections().len(), 1);
                order(&mut state, row, 128, 0x58, &[0, 0]).unwrap();
                let clipped = order(&mut state, row, 129, 0x50, &body).unwrap();
                assert_sense(&clipped, wire::BOUNDS);
                assert!(clipped.screen.selections().is_empty());
            }
        }
    }

    #[test]
    fn choice_labels_and_attached_scrollbar_write_physical_cells() {
        for ccsid in [37, 939] {
            let mut state = state();
            state.config.ccsid = ccsid;
            let result = order(&mut state, 5, 10, 0x50, W1).unwrap();
            let host = |index: usize| state.frame.cells[index].host;
            for (index, expected) in [
                (327, 0x20),
                (328, 0x4b),
                (330, 0xc1),
                (332, 0xc1),
                (333, 0x40),
                (337, 0x61),
                (339, 0xc3),
                (341, 0xc3),
            ] {
                assert_eq!(
                    host(index),
                    expected,
                    "CCSID {ccsid}, physical cell {index}"
                );
            }
            let screen = result.screen.snapshot(&state.limits.screen).unwrap();
            assert!(matches!(
                screen.cells()[330].content,
                PublicContent::Glyph { ch: 'A', .. }
            ));
            assert!(matches!(
                screen.cells()[339].content,
                PublicContent::Glyph { ch: 'C', .. }
            ));
            order(&mut state, 5, 10, 0x58, &[0, 0]).unwrap();
            assert_eq!(state.frame.cells[339].host, 0xc3);

            let result = order(&mut state, 7, 14, 0x50, W2).unwrap();
            let bar = result.screen.selections()[0].scrollbar.unwrap();
            assert_eq!(bar.origin, 508);
            assert_eq!(state.frame.cells[bar.origin].host, 0x22);
            assert_eq!(state.frame.cells[bar.origin + 1].host, 0xc1);
            assert_eq!(state.frame.cells[bar.origin + 2].host, 0x20);
            assert_eq!(state.frame.cells[bar.origin + 81].host, 0xe5);
        }
    }

    #[test]
    fn choice_non_display_attributes_mask_the_text_without_copying_it() {
        for ccsid in [37, 939] {
            let mut state = state();
            state.config.ccsid = ccsid;
            let mut body = W1[..16].to_vec();
            body[10] = 1;
            body[11] = 1;
            body.extend([
                17, 1, 0x80, 0, 0x27, 0, 0x27, 0, 0x27, 0, 0x27, 0, 0x27, 0, 0x27, 0, 0x20,
            ]);
            body.extend([8, 0x10, 0, 0, 0x80, 0xc4, 0xc5, 0xc6]);
            let result = order(&mut state, 5, 10, 0x50, &body).unwrap();
            let screen = result.screen.snapshot(&state.limits.screen).unwrap();
            let choice = screen.selections()[0].choices[0];
            assert_eq!(choice.text_start, 330);
            assert_eq!(choice.text_length, 3);
            assert_eq!(state.frame.cells[330].host, 0xc4);
            assert!(
                screen.cells()[330..333]
                    .iter()
                    .all(|cell| cell.content == PublicContent::Blank)
            );
        }
    }

    #[test]
    fn button_edges_preserve_dds_edges_and_retire_by_ccsid() {
        use crate::screen::grid::{GridCell, GridDirection as Edge, GridPlane, GridStroke};

        const BUTTON: &[u8] = &[
            0, 0, 0, 0x41, 0x20, 0, 0, 0, 0, 5, 1, 1, 0, 0, 0, 0, 8, 0x10, 0, 0, 0x80, 0xc1, 0xc2,
            0xc3,
        ];
        let stroke = GridStroke {
            color: 3,
            line_style: 2,
        };
        for ccsid in [37, 939] {
            let mut state = state();
            state.config.ccsid = ccsid;
            state.frame.grid = GridPlane::new(state.frame.geometry.len());
            state.frame.grid.replace_cell(
                330,
                GridCell::default().with_stroke(Edge::Top, false, Some(stroke)),
            );
            let made = order(&mut state, 5, 10, 0x50, BUTTON).unwrap();
            let grid = made.screen.grid();
            assert_eq!(grid[330].stroke(Edge::Top), Some(stroke));
            assert!(grid[330].button_edge(Edge::Top));
            assert!(grid[330].button_edge(Edge::Left));
            assert!(grid[335].button_edge(Edge::Right));
            assert_eq!(
                state.frame.cells[330..335]
                    .iter()
                    .map(|cell| cell.host)
                    .collect::<Vec<_>>(),
                [0x40, 0xc1, 0xc2, 0xc3, 0x40]
            );
            let format = apply(&mut state, &[4, 0x11, 0, 0, 1, 1, 0]).unwrap();
            assert_eq!(
                format.screen.grid()[330].button_edge(Edge::Top),
                ccsid == 37
            );
            assert!(format.screen.selections().is_empty());
            let removed = order(&mut state, 5, 10, 0x58, &[0, 0]).unwrap();
            assert_eq!(removed.screen.grid()[330].stroke(Edge::Top), Some(stroke));
            assert!(!removed.screen.grid()[330].button_edge(Edge::Top));
            assert_eq!(state.frame.cells[331].host, 0xc1);
            let mut no_outline = BUTTON.to_vec();
            no_outline[19] = 4;
            let made = order(&mut state, 5, 10, 0x50, &no_outline).unwrap();
            assert!(!made.screen.grid()[330].button_edge(Edge::Top));
        }
    }

    #[test]
    fn menu_separator_and_button_removal_follow_the_physical_plane() {
        use crate::screen::grid::GridDirection as Edge;
        let menu = [
            0, 0, 0, 1, 0xf0, 0, 0, 0, 0, 5, 1, 1, 0, 0, 0, 0, 8, 0x10, 0, 0, 0x80, 0xc1, 0xc2,
            0xc3, 7, 9, 0, 5, 7, 0, 0x29,
        ];
        for (ccsid, row, column) in [(37, 5, 10), (939, 8, 14)] {
            let mut state = state();
            state.config.ccsid = ccsid;
            order(&mut state, row, column, 0x50, &menu).unwrap();
            assert_eq!(state.frame.cells[84].host, 0x29);
            assert_eq!(state.frame.cells[85].host, 0x4b);
            assert_eq!(state.frame.cells[86].host, 0x20);
            let mut button = menu[..24].to_vec();
            button[3] = 0x41;
            button[4] = 0x20;
            let body_cell = usize::from(row - 1) * 80 + usize::from(column);
            for command in [
                &[4, 0x50][..],
                &[4, 0x11, 0, 0, 0x15, 0, 7, 0xd9, 0x5f, 0, 0, 0],
                &[4, 0x11, 0, 0, 0x15, 0, 7, 0xd9, 0x5f, 0x80, 0, 0],
            ] {
                order(&mut state, row, column, 0x50, &button).unwrap();
                let view = apply(&mut state, command).unwrap().screen;
                assert_eq!(
                    view.grid()
                        .get(body_cell)
                        .is_some_and(|cell| cell.button_edge(Edge::Top)),
                    ccsid == 37 && command == [4, 0x50]
                );
                assert_eq!(state.frame.cells[body_cell + 1].host, 0xc1);
            }
        }
    }

    #[test]
    fn menu_separator_checks_declaration_depth_without_moving_its_physical_line() {
        const MENU: &[u8] = &[
            0, 0, 0, 1, 0xf0, 0, 0, 0, 0, 5, 1, 1, 0, 0, 0, 0, 8, 0x10, 0, 0, 0x80, 0xc1, 0xc2,
            0xc3,
        ];
        const NEXT_ROW: &[u8] = &[8, 0x10, 0x20, 0, 0x80, 0xc4, 0xc5, 0xc6];
        const SEPARATOR: &[u8] = &[7, 9, 0, 5, 7, 0, 0x29];
        for (ccsid, rows, cols, left) in [(37, 24, 80, 10), (939, 27, 132, 14)] {
            let mut state = state();
            state.config.ccsid = ccsid;
            let clear = if rows == 27 {
                state.config.alternate = ScreenSize::Size27x132;
                &[4, 0x20, 0][..]
            } else {
                &[4, 0x40][..]
            };
            for (row, col, second, separator, valid) in [
                (rows - 2, left, true, true, true),
                (rows - 1, left, true, false, true),
                (rows - 1, left, true, true, false),
                (rows, left, false, false, true),
                (rows, left, false, true, false),
                (rows - 1, cols - 2, false, true, true),
                (rows - 1, cols - 1, false, true, false),
                (rows - 1, cols - 1, false, false, true),
                (rows, cols - 1, false, false, false),
            ] {
                apply(&mut state, clear).unwrap();
                let mut menu = MENU.to_vec();
                if second {
                    menu.extend_from_slice(NEXT_ROW);
                }
                if separator {
                    menu.extend_from_slice(SEPARATOR);
                }
                let result = order(&mut state, row, col, 0x50, &menu).unwrap();
                if valid {
                    assert_eq!(result.screen.selections().len(), 1, "{rows} {row}/{col}");
                    if separator {
                        let line = (usize::from(second) + 1) * usize::from(cols) + 4;
                        assert_eq!(state.frame.cells[line].host, 0x29);
                    }
                } else {
                    assert_sense(&result, 0x1005_0112);
                    assert!(result.screen.selections().is_empty());
                }
            }
        }
    }

    #[test]
    fn selection_arrows_follow_the_measured_two_row_layout() {
        use crate::datastream::input::{InputAction as Action, InputKey as Key, InputOutcome};
        const MOVES: [(usize, Key, isize, isize); 16] = [
            (1, Key::Up, -79, 90),
            (1, Key::Down, 81, 81),
            (1, Key::Left, -3, 90),
            (1, Key::Right, 10, 10),
            (10, Key::Up, -70, 81),
            (10, Key::Down, 90, 90),
            (10, Key::Left, 1, 1),
            (10, Key::Right, 16, 81),
            (81, Key::Up, 1, 1),
            (81, Key::Down, 161, 10),
            (81, Key::Left, 77, 10),
            (81, Key::Right, 90, 90),
            (90, Key::Up, 10, 10),
            (90, Key::Down, 170, 1),
            (90, Key::Left, 81, 81),
            (90, Key::Right, 96, 1),
        ];
        for (ccsid, row, col) in [(37, 5, 10), (939, 8, 14)] {
            for flags in [0, 4] {
                let mut state = state();
                state.config.ccsid = ccsid;
                let mut body = W1[..16].to_vec();
                body[1] = flags;
                body[10..12].copy_from_slice(&[2, 2]);
                for glyph in 0xc1..=0xc4 {
                    body.extend([8, 0x10, 0, 0, 0x80, glyph, glyph, glyph]);
                }
                order(&mut state, row, col, 0x50, &body).unwrap();
                apply(&mut state, &[4, 0x11, 0, 8]).unwrap();
                let origin = (usize::from(row) - 1) * 80 + usize::from(col) - 1;
                for (from, key, plain, wrapped) in MOVES {
                    let start = origin + from;
                    state
                        .input(Action::MoveTo {
                            row: start / 80,
                            column: start % 80,
                        })
                        .unwrap();
                    let moved = state.input(Action::Key(key)).unwrap();
                    assert_eq!(moved.outcome, InputOutcome::Accepted);
                    assert_eq!(
                        state.input_status().cursor,
                        origin
                            .checked_add_signed(if flags == 0 { plain } else { wrapped })
                            .unwrap(),
                        "CCSID {ccsid}, flags {flags}, from {from}, {key:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn keyboard_and_indexed_actions_share_selection_state_and_aid_gates() {
        use crate::datastream::input::{
            ChoiceAction, InputAction as Action, InputBlock, InputKey as Key, InputOutcome,
        };
        for ccsid in [37, 939] {
            let mut state = state();
            state.config.ccsid = ccsid;
            let mut body = W1.to_vec();
            body[32 + 2] = 0;
            order(&mut state, 5, 10, 0x50, &body).unwrap();
            apply(&mut state, &[4, 0x11, 0, 8]).unwrap();
            state.input(Action::MoveTo { row: 4, column: 11 }).unwrap();
            let first = state.input(Action::Character('/')).unwrap();
            assert!(first.applied.screen.selections()[0].choices[0].selected);
            state.input(Action::Key(Key::Right)).unwrap();
            assert_eq!(state.input_status().cursor, 339);
            let second = state.input(Action::Character('/')).unwrap();
            assert!(!second.applied.screen.selections()[0].choices[0].selected);
            assert!(second.applied.screen.selections()[0].choices[1].selected);
            let toggled = state.input(Action::Character(' ')).unwrap();
            assert!(!toggled.applied.screen.selections()[0].choices[1].selected);
            let selected = state
                .input(Action::Choose {
                    field: 0,
                    choice: 0,
                    action: ChoiceAction::Select,
                })
                .unwrap();
            assert_eq!(
                selected.applied.screen.selection_focus(),
                Some(SelectionFocus {
                    field: 0,
                    choice: 0
                })
            );
            assert!(state.frame.selections.fields[0].mdt);
            assert!(matches!(
                state.input(Action::Choose {
                    field: 0,
                    choice: 2,
                    action: ChoiceAction::Select
                }),
                Err(DisplayError::InvalidAddress { .. })
            ));
            let ordinary = state.input(Action::Key(Key::Tab)).unwrap();
            assert!(ordinary.applied.screen.selection_focus().is_none());
            assert_eq!(
                state.input_status().cursor,
                state.frame.fields[0].spec.start
            );
            let returned = state.input(Action::Key(Key::BackTab)).unwrap();
            assert_eq!(
                returned.applied.screen.selection_focus(),
                Some(SelectionFocus {
                    field: 0,
                    choice: 1
                })
            );

            let mut custom = W1[..16].to_vec();
            custom[10..12].copy_from_slice(&[1, 1]);
            custom.extend([9, 0x10, 4, 0, 0x80, 0xd9, 0xc1, 0xc2, 0xc3]);
            order(&mut state, 5, 10, 0x58, &[0, 0]).unwrap();
            order(&mut state, 5, 10, 0x50, &custom).unwrap();
            let activated = state
                .input(Action::Choose {
                    field: 0,
                    choice: 0,
                    action: ChoiceAction::Activate,
                })
                .unwrap();
            assert!(activated.queued_aid.is_some());
            assert_eq!(state.frame.controls.pending_aid, 0xd9);
            let locked = state
                .input(Action::Choose {
                    field: 0,
                    choice: 0,
                    action: ChoiceAction::Deselect,
                })
                .unwrap();
            assert_eq!(locked.outcome, InputOutcome::Ignored(InputBlock::Locked));
            assert!(locked.applied.screen.selections()[0].choices[0].selected);
            let read = apply(&mut state, &[4, 0x52, 0, 8]).unwrap();
            let sent = read
                .effects
                .iter()
                .find_map(|effect| match effect {
                    crate::datastream::effects::Effect::SendRecord(bytes) => {
                        Some(crate::protocol::gds::parse_record(bytes.as_slice()).unwrap())
                    }
                    _ => None,
                })
                .unwrap();
            assert_eq!(sent.data[2], 0xd9);
            assert_eq!(state.frame.controls.pending_aid, 0);
        }
    }

    #[test]
    fn attached_scroll_keeps_the_cursor_and_classifies_arrows_and_page_rows() {
        use crate::datastream::input::InputAction as Action;
        for (above, row, aid, amount) in [
            (0, 0, 0, 0),
            (16, 0, 0xf4, 1),
            (16, 1, 0xf4, 8),
            (16, 3, 0xf5, 8),
            (292, 7, 0, 0),
        ] {
            let mut state = state();
            let mut body = W2.to_vec();
            body[10] = 8;
            body[20..24].copy_from_slice(&u32::to_be_bytes(above));
            order(&mut state, 5, 10, 0x50, &body).unwrap();
            apply(&mut state, &[4, 0x11, 0, 8]).unwrap();
            let cursor = state.input_status().cursor;
            let effect = state
                .input(Action::SelectionScroll { field: 0, row })
                .unwrap();
            assert_eq!(state.input_status().cursor, cursor);
            assert_eq!(state.frame.controls.pending_aid, aid);
            assert_eq!(state.frame.selections.fields[0].scroll_increment, amount);
            assert_eq!(state.frame.selections.fields[0].mdt, aid != 0);
            assert_eq!(effect.queued_aid.is_some(), aid != 0);
        }
    }

    #[test]
    fn host_default_cursor_uses_choices_when_there_is_no_standard_input() {
        use crate::datastream::input::{InputAction, InputKey, InputOutcome};
        for (ccsid, row, column) in [(37, 5, 10), (939, 8, 14)] {
            let mut state = state();
            state.config.ccsid = ccsid;
            let standard = state.frame.fields[0].spec.start;
            let view = order(&mut state, row, column, 0x50, W1).unwrap().screen;
            assert_eq!(state.input_status().cursor, standard);
            assert_eq!(view.selection_focus(), None);
            apply(&mut state, &[4, 0x40]).unwrap();
            let view = order(&mut state, row, column, 0x50, W1).unwrap().screen;
            let first = view.selections()[0].choices[0].text_start;
            assert_eq!(state.input_status().cursor, first);
            assert_eq!(
                view.selection_focus(),
                Some(SelectionFocus {
                    field: 0,
                    choice: 0
                })
            );
            apply(&mut state, &[4, 0x11, 0, 8]).unwrap();
            let tab = state.input(InputAction::Key(InputKey::Tab)).unwrap();
            assert_eq!(tab.outcome, InputOutcome::Accepted);
            assert_eq!(state.input_status().cursor, first);
        }
    }

    #[track_caller]
    fn logical_reply(applied: &crate::datastream::apply::Applied) -> Vec<u8> {
        applied
            .effects
            .iter()
            .find_map(|effect| match effect {
                crate::datastream::effects::Effect::SendRecord(bytes) => Some(
                    crate::protocol::gds::parse_record(bytes.as_slice())
                        .unwrap()
                        .data
                        .to_vec(),
                ),
                _ => None,
            })
            .unwrap()
    }

    #[test]
    fn read_interleaves_standard_fields_and_selection_values_in_host_order() {
        for (ccsid, row, col) in [(37, 5, 10), (939, 8, 14)] {
            let mut state = state();
            state.config.ccsid = ccsid;
            apply(&mut state, &[4, 0x40]).unwrap();
            let low = [
                4, 0x11, 0, 0, 0x11, 1, 10, 0x1d, 0x48, 0, 0x20, 0, 2, 0xc4, 0xc5,
            ];
            let high = [
                4, 0x11, 0, 0, 0x11, 16, 10, 0x1d, 0x48, 0, 0x20, 0, 2, 0xc6, 0xc7,
            ];
            apply(&mut state, &low).unwrap();
            let mut active = W1.to_vec();
            active[0] = 1;
            order(&mut state, row, col, 0x50, &active).unwrap();
            apply(&mut state, &high).unwrap();
            let modified = apply(&mut state, &[4, 0x83]).unwrap();
            assert_eq!(
                logical_reply(&modified),
                [
                    1,
                    11,
                    0,
                    0x11,
                    1,
                    11,
                    0xc4,
                    0xc5,
                    0x11,
                    row,
                    col + 1,
                    0,
                    0x21,
                    0x11,
                    16,
                    11,
                    0xc6,
                    0xc7
                ]
            );
            let all = apply(&mut state, &[4, 0x72]).unwrap();
            assert_eq!(
                logical_reply(&all),
                [1, 11, 0, 0xc4, 0xc5, 0, 0x21, 0xc6, 0xc7]
            );
        }
    }

    #[test]
    fn read_encodes_dummies_and_attached_scrollbar_ownership() {
        use crate::datastream::input::InputAction;
        for (ccsid, row, col) in [(37, 5, 10), (939, 8, 14)] {
            let mut state = state();
            state.config.ccsid = ccsid;
            apply(&mut state, &[4, 0x40]).unwrap();
            let mut multi = W1.to_vec();
            multi[0] = 1;
            multi[3] = 0x12;
            multi[18] = 0x40;
            order(&mut state, row, col, 0x50, &multi).unwrap();
            let modified = apply(&mut state, &[4, 0x83]).unwrap();
            assert_eq!(
                logical_reply(&modified),
                [row, col + 1, 0, 0x11, row, col + 1, 0xf1, 0xf1, 0]
            );
            apply(&mut state, &[4, 0x40]).unwrap();
            let mut attached = W2.to_vec();
            attached[0] = 1;
            order(&mut state, row, col, 0x50, &attached).unwrap();
            let modified = apply(&mut state, &[4, 0x83]).unwrap();
            assert_eq!(
                logical_reply(&modified),
                [row, col + 1, 0, 0x11, row, col + 1, 0, 0, 0, 0, 0, 0]
            );
            let all = apply(&mut state, &[4, 0x72]).unwrap();
            assert_eq!(
                logical_reply(&all),
                [row, col + 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
            );
            let mut state = self::state();
            state.config.ccsid = ccsid;
            apply(&mut state, &[4, 0x40]).unwrap();
            order(&mut state, row, col, 0x50, &attached).unwrap();
            apply(&mut state, &[4, 0x11, 0, 8, 4, 0x52, 0, 8]).unwrap();
            let clicked = state
                .input(InputAction::SelectionScroll { field: 0, row: 0 })
                .unwrap();
            assert_eq!(
                logical_reply(&clicked.applied),
                [row, col + 1, 0xf4, 0x11, row, col + 1, 0, 0, 0, 0, 0, 1]
            );
            let retained = apply(&mut state, &[4, 0x83]).unwrap();
            assert_eq!(
                logical_reply(&retained),
                [row, col + 1, 0, 0x11, row, col + 1, 0, 0, 0, 0, 0, 1]
            );
        }
    }

    #[test]
    fn wcc_reset_clears_selection_mdt_without_clearing_the_choice() {
        for (ccsid, row, col) in [(37, 5, 10), (939, 8, 14)] {
            for (wcc, modified) in [
                (0x40, false),
                (0x60, false),
                (0x80, true),
                (0xa0, false),
                (0xc0, false),
            ] {
                let mut state = state();
                state.config.ccsid = ccsid;
                apply(&mut state, &[4, 0x40]).unwrap();
                let mut operands = W1.to_vec();
                operands[0] = 1;
                operands[18] = 0x40;
                operands[34] = 0;
                order(&mut state, row, col, 0x50, &operands).unwrap();
                apply(&mut state, &[4, 0x11, wcc, 0]).unwrap();
                let result = apply(&mut state, &[4, 0x83]).unwrap();
                assert!(result.screen.selections()[0].choices[0].selected);
                assert_eq!(state.frame.selections.fields[0].mdt, modified);
                let tail = if modified {
                    vec![0x11, row, col + 1, 0, 0x20]
                } else {
                    Vec::new()
                };
                assert_eq!(
                    logical_reply(&result),
                    [&[row, col + 1, 0][..], &tail].concat()
                );
            }
        }
    }

    #[test]
    fn read_auto_enter_clears_only_emitted_selections_after_success() {
        let mut state = state();
        apply(&mut state, &[4, 0x40]).unwrap();
        let mut auto = W1.to_vec();
        auto[0] = 5;
        auto[18] = 0x40;
        auto[34] = 0;
        order(&mut state, 5, 10, 0x50, &auto).unwrap();
        let initial = state.owned_bytes().unwrap();
        let limits = state.limits;
        state.limits.max_reply_bytes = 17;
        assert!(matches!(
            apply(&mut state, &[4, 0x83]),
            Err(DisplayError::Limit {
                resource: D::ReplyBytes,
                ..
            })
        ));
        assert!(
            state.frame.selections.fields[0].choices[0]
                .unwrap()
                .selected
        );
        assert_eq!(state.owned_bytes().unwrap(), initial);
        state.limits = limits;
        state.limits.max_effects = 0;
        assert!(matches!(
            apply(&mut state, &[4, 0x83]),
            Err(DisplayError::Limit {
                resource: D::Effects,
                ..
            })
        ));
        assert!(
            state.frame.selections.fields[0].choices[0]
                .unwrap()
                .selected
        );
        state.limits = limits;
        let original = state.frame.cells[328].host;
        let first = apply(&mut state, &[4, 0x83]).unwrap();
        assert_eq!(logical_reply(&first), [5, 11, 0, 0x11, 5, 11, 0, 0x20]);
        assert!(!first.screen.selections()[0].choices[0].selected);
        assert!(state.frame.selections.fields[0].mdt);
        assert_eq!(state.frame.cells[328].host, original);
        let next = apply(&mut state, &[4, 0x83]).unwrap();
        assert_eq!(logical_reply(&next), [5, 11, 0, 0x11, 5, 11, 0, 0]);
        apply(&mut state, &[4, 0x11, 0x40, 0]).unwrap();
        assert!(!state.frame.selections.fields[0].mdt);
        let clear = apply(&mut state, &[4, 0x83]).unwrap();
        assert_eq!(logical_reply(&clear), [5, 11, 0]);
    }
    fn saved_tail(state: &mut DisplayState, command: &[u8]) -> Vec<u8> {
        let saved = apply(state, command).unwrap();
        logical_reply(&saved)
    }

    #[test]
    fn native_save_restores_complete_selection_and_preserves_mixed_read_order() {
        for (ccsid, row, col) in [(37, 5, 10), (939, 8, 14)] {
            for partial in [false, true] {
                let mut state = state();
                state.config.ccsid = ccsid;
                apply(&mut state, &[4, 0x40]).unwrap();
                for (standard_row, text) in [(1, [0xc4, 0xc5]), (16, [0xc6, 0xc7])] {
                    let field = [
                        4,
                        0x11,
                        0,
                        0,
                        0x11,
                        standard_row,
                        10,
                        0x1d,
                        0x48,
                        0,
                        0x20,
                        0,
                        2,
                        text[0],
                        text[1],
                    ];
                    apply(&mut state, &field).unwrap();
                    if standard_row == 1 {
                        let mut active = W1.to_vec();
                        active[0] = 1;
                        order(&mut state, row, col, 0x50, &active).unwrap();
                    }
                }
                let first = state.frame.selections.fields[0].choices[0].unwrap();
                state.frame.selections.focus = Some(SelectionFocus {
                    field: 0,
                    choice: 0,
                });
                let command = if partial {
                    &[4, 3, 20, 5, 0, 1, 10][..]
                } else {
                    &[4, 2][..]
                };
                let saved = saved_tail(&mut state, command);
                apply(&mut state, &[4, 0x40]).unwrap();
                assert!(state.frame.selections.fields.is_empty());
                apply(&mut state, &saved).unwrap();
                let field = &state.frame.selections.fields[0];
                assert_eq!(
                    state.frame.selections.focus,
                    Some(SelectionFocus {
                        field: 0,
                        choice: 0
                    })
                );
                assert_eq!(field.choices[0], Some(first));
                assert_eq!(field.choices[2], None);
                assert_eq!(state.frame.cells[first.text_start].host, 0xc1);
                let [low, high] = &*state.frame.fields else {
                    panic!("ordinary fields missing");
                };
                assert!(low.order < field.order && field.order < high.order);
                let reply = logical_reply(&apply(&mut state, &[4, 0x83]).unwrap());
                let addresses: Vec<_> = reply[3..]
                    .windows(3)
                    .filter(|window| window[0] == 0x11)
                    .map(|window| [window[1], window[2]])
                    .collect();
                assert_eq!(addresses, [[1, 11], [row, col + 1], [16, 11]]);
            }
        }
    }

    #[test]
    fn native_save_rejects_invalid_selection_tail_without_replacing_screen() {
        let mut state = state();
        apply(&mut state, &[4, 0x40]).unwrap();
        order(&mut state, 5, 10, 0x50, W2).unwrap();
        state.frame.selections.focus = None;
        let saved = saved_tail(&mut state, &[4, 2]);
        let choices = &state.frame.selections.fields[0].choices;
        let tail = saved.len() - (6 + 14 + W2.len() + choices.len());
        let record = tail + 6;
        let slots = record + 14 + W2.len();
        assert_eq!(saved.len(), slots + choices.len());
        let before = state
            .screen(&ScreenLimits::default())
            .unwrap()
            .snapshot(&ScreenLimits::default())
            .unwrap();
        for (at, invalid) in [
            (tail + 1, 0),      // zero count with flag
            (tail + 3, 0),      // half-present active reference
            (record, 0xff),     // invalid origin
            (record + 3, 255),  // operand extent
            (record + 5, 3),    // slot count
            (record + 7, 1),    // ordinal exceeds ordinary count
            (record + 8, 128),  // unknown record flag
            (record + 8, 6),    // unregistered bar with MDT
            (record + 9, 255),  // impossible thumb
            (record + 10, 127), // unavailable increment
            (slots, 2),         // impossible selection state
        ] {
            let mut bad = saved.clone();
            bad[at] = invalid;
            assert!(
                matches!(
                    apply(&mut state, &bad),
                    Err(DisplayError::InvalidSavedPayload)
                ),
                "byte {at}"
            );
            assert!(
                state
                    .screen(&ScreenLimits::default())
                    .unwrap()
                    .snapshot(&ScreenLimits::default())
                    .unwrap()
                    .cells()
                    == before.cells()
            );
        }
        for cut in tail..saved.len() {
            assert!(
                matches!(
                    apply(&mut state, &saved[..cut]),
                    Err(DisplayError::InvalidSavedPayload)
                ),
                "cut {cut}"
            );
        }
        let mut limited = DisplayLimits {
            max_retained_bytes: state.owned_bytes().unwrap() - 1,
            ..state.limits
        };
        let mut target = DisplayState::new(state.config, limited).unwrap();
        let prior = target
            .screen(&ScreenLimits::default())
            .unwrap()
            .snapshot(&ScreenLimits::default())
            .unwrap();
        assert!(matches!(
            apply(&mut target, &saved),
            Err(DisplayError::Limit {
                resource: D::RetainedBytes,
                ..
            })
        ));
        assert!(
            target
                .screen(&ScreenLimits::default())
                .unwrap()
                .snapshot(&ScreenLimits::default())
                .unwrap()
                .cells()
                == prior.cells()
        );
        limited.max_retained_bytes += 1;
        let mut target = DisplayState::new(state.config, limited).unwrap();
        apply(&mut target, &saved).unwrap();
        assert_eq!(target.frame.selections.fields.len(), 1);
    }

    #[test]
    fn native_save_retains_private_pending_aid_without_requiring_a_current_choice() {
        let mut state = state();
        state.frame.controls.set_pending_aid(0xd9, None);
        let saved = saved_tail(&mut state, &[4, 2]);
        assert_eq!(saved[2 + 30] & 3, 2);
        assert_eq!(saved[2 + 40], 0xd9);
        let mut target = DisplayState::new(state.config, state.limits).unwrap();
        apply(&mut target, &saved).unwrap();
        assert_eq!(target.frame.controls.pending_aid, 0xd9);
        assert!(target.frame.selections.fields.is_empty());
        let mut raw = saved.clone();
        raw[2 + 30] &= !2;
        assert!(matches!(
            apply(&mut target, &raw),
            Err(DisplayError::InvalidSavedPayload)
        ));
        for aid in [0, crate::aid_keys::AidKey::Enter.code().unwrap()] {
            let mut wrong = saved.clone();
            wrong[2 + 40] = aid;
            assert!(matches!(
                apply(&mut target, &wrong),
                Err(DisplayError::InvalidSavedPayload)
            ));
        }
    }

    #[test]
    fn native_save_excludes_retired_button_layout() {
        let mut state = state();
        state.config.ccsid = 37;
        order(
            &mut state,
            5,
            10,
            0x50,
            &[
                0, 0, 0, 0x41, 0x20, 0, 0, 0, 0, 5, 1, 1, 0, 0, 0, 0, 8, 0x10, 0, 0, 0x80, 0xc1,
                0xc2, 0xc3,
            ],
        )
        .unwrap();
        assert!(state.frame.selections.fields[0].live);
        apply(&mut state, &[4, 0x11, 0, 0, 1, 1, 0]).unwrap();
        assert!(!state.frame.selections.fields[0].live);
        let saved = saved_tail(&mut state, &[4, 3, 20, 5, 0, 1, 10]);
        apply(&mut state, &[4, 0x40]).unwrap();
        apply(&mut state, &saved).unwrap();
        assert!(state.frame.selections.fields.is_empty());
        assert_eq!(state.frame.cells[4 * 80 + 10].host, 0);
    }

    #[test]
    fn sysreq_release_does_not_rewind_restored_selection_or_redraw_old_planes() {
        use crate::{
            aid_keys::AidKey,
            datastream::input::{InputAction, InputKey},
        };
        for (ccsid, row, col) in [(37, 5, 10), (939, 8, 14)] {
            for offset in [0, 2] {
                let mut state = state();
                state.config.ccsid = ccsid;
                apply(&mut state, &[4, 0x40]).unwrap();
                let mut next = W1.to_vec();
                next[0] = 1;
                next[21..24].fill(0xc4);
                order(&mut state, row + offset, col, 0x50, &next).unwrap();
                state.frame.controls.keyboard_locked = false;
                let next_saved = saved_tail(&mut state, &[4, 2]);
                apply(&mut state, &[4, 0x40]).unwrap();
                let mut old = W1.to_vec();
                old[0] = 1;
                old[18] = 0x40;
                old[26] = 0;
                order(&mut state, row, col, 0x50, &old).unwrap();
                let old_text = state.frame.selections.fields[0].choices[0]
                    .unwrap()
                    .text_start;
                state.frame.controls.keyboard_locked = false;
                state.input(InputAction::Aid(AidKey::SysReq)).unwrap();
                apply(&mut state, &next_saved).unwrap();
                let fresh = &state.frame.selections.fields[0];
                let fresh_text = fresh.choices[0].unwrap().text_start;
                assert_eq!(state.frame.cells[fresh_text].host, 0xc4);
                assert!(fresh.mdt, "restored selection MDT");
                assert!(fresh.choices[1].is_some_and(|choice| choice.selected));
                let reply = logical_reply(&apply(&mut state, &[4, 0x83]).unwrap());
                assert_eq!(&reply[3..], &[0x11, row + offset, col + 1, 0, 0x21]);
                state.input(InputAction::Key(InputKey::Reset)).unwrap();
                assert_eq!(state.frame.cells[old_text].host, 0xc1);
                assert_eq!(
                    state.frame.selections.fields[0].choices[0]
                        .unwrap()
                        .text_start,
                    fresh_text
                );
                let reply = logical_reply(&apply(&mut state, &[4, 0x83]).unwrap());
                assert_eq!(&reply[3..], &[0x11, row + offset, col + 1, 0, 0x21]);
            }
        }
    }

    #[test]
    fn wec_masks_physical_selection_labels_without_retiring_the_field() {
        for (ccsid, row, col) in [(37, 5, 10), (939, 8, 14)] {
            for network in [false, true] {
                let mut state = state();
                state.config.ccsid = ccsid;
                apply(&mut state, &[4, 0x11, 0, 0, 1, 4, 0, 0, 0, row]).unwrap();
                let mut active = W1.to_vec();
                active[0] = 1;
                active[18] = 0x40;
                active[26] = 0;
                order(&mut state, row, col, 0x50, &active).unwrap();
                let saved = saved_tail(&mut state, &[4, 2]);
                let text = state.frame.selections.fields[0].choices[0]
                    .unwrap()
                    .text_start;
                apply(&mut state, &[4, 0x22, col, col + 3, 0x20, 0xe7, 0xe8, 0xe9]).unwrap();
                assert_eq!(state.frame.cells[text].host, 0xe7);
                let reply = logical_reply(&apply(&mut state, &[4, 0x83]).unwrap());
                assert_eq!(&reply[3..], &[0x11, row, col + 1, 0, 0x20]);
                if network {
                    apply(&mut state, &saved).unwrap();
                    assert_eq!(state.frame.cells[text].host, 0xc1);
                }
                state.acknowledge_message().unwrap();
                assert_eq!(state.frame.cells[text].host, 0xc1);
                let reply = logical_reply(&apply(&mut state, &[4, 0x83]).unwrap());
                assert_eq!(&reply[3..], &[0x11, row, col + 1, 0, 0x20]);
            }
        }
    }
    #[test]
    fn erase_input_clears_live_choices_and_keeps_mdt_and_host_auto_enter() {
        use crate::datastream::input::{InputAction, InputKey};
        for (ccsid, row, col) in [(37, 5, 10), (939, 8, 14)] {
            for flags in [0, 1, 4, 5, 8, 9] {
                let mut state = state();
                state.config.ccsid = ccsid;
                apply(&mut state, &[4, 0x40]).unwrap();
                let mut choice = W1.to_vec();
                choice[0] = flags;
                choice[18] = 0x40;
                choice[26] = 0;
                if flags & 8 != 0 {
                    choice[16] = 9;
                    choice[18] |= 4;
                    choice.insert(21, 0xd9);
                }
                order(&mut state, row, col, 0x50, &choice).unwrap();
                let lock_and_read = [4, 0x11, 0, 8, 4, 0x52, 0, 8];
                apply(&mut state, &lock_and_read).unwrap();
                let key_at = InputAction::MoveTo {
                    row: usize::from(row - 1),
                    column: usize::from(col + 1),
                };
                state.input(key_at).unwrap();
                let home = state.frame.controls.home;
                assert!(
                    state.frame.selections.fields[0].choices[0]
                        .unwrap()
                        .selected
                );
                let result = state.input(InputAction::Key(InputKey::EraseInput)).unwrap();
                let field = &state.frame.selections.fields[0];
                assert!(
                    field
                        .choices
                        .iter()
                        .flatten()
                        .all(|choice| !choice.selected)
                );
                assert_eq!(field.mdt, flags & 1 != 0);
                assert_eq!(state.frame.controls.cursor, home);
                let data = [0x11, row, col + 1, 0, 0];
                let expected = if flags & 1 != 0 { data.as_slice() } else { &[] };
                if flags & 8 != 0 {
                    let reply = logical_reply(&result.applied);
                    assert_eq!(&reply[..3], &[row, col + 2, 0xd9]);
                    assert_eq!(&reply[3..], expected);
                } else {
                    assert!(result.applied.effects.is_empty());
                }
                let reply = logical_reply(&apply(&mut state, &[4, 0x83]).unwrap());
                assert_eq!(&reply[3..], expected);
            }
        }
    }
    #[test]
    fn erase_input_respects_the_sysreq_ps_table_before_and_after_network_restore() {
        use crate::{
            aid_keys::AidKey,
            datastream::input::{InputAction, InputKey},
        };
        for (ccsid, row, col) in [(37, 5, 10), (939, 8, 14)] {
            for restore in [false, true] {
                let mut state = state();
                state.config.ccsid = ccsid;
                apply(&mut state, &[4, 0x40]).unwrap();
                let mut choice = W1.to_vec();
                choice[0] = 1;
                choice[18] = 0x40;
                choice[26] = 0;
                order(&mut state, row, col, 0x50, &choice).unwrap();
                state.frame.controls.keyboard_locked = false;
                let saved = saved_tail(&mut state, &[4, 2]);
                state.input(InputAction::Aid(AidKey::SysReq)).unwrap();
                if restore {
                    apply(&mut state, &saved).unwrap();
                }
                state.input(InputAction::Key(InputKey::EraseInput)).unwrap();
                state.input(InputAction::Key(InputKey::Reset)).unwrap();
                let field = &state.frame.selections.fields[0];
                assert_eq!(field.choices[0].unwrap().selected, !restore);
                let reply = logical_reply(&apply(&mut state, &[4, 0x83]).unwrap());
                assert_eq!(
                    &reply[3..],
                    &[0x11, row, col + 1, 0, if restore { 0 } else { 0x20 }]
                );
            }
        }
    }
    #[test]
    fn standalone_scrollbars_publish_the_measured_axes_and_physical_cells() {
        use crate::screen::scrollbar::ScrollbarAxis;
        const VERTICAL: [u8; 11] = [0, 0, 0, 0, 1, 0x2c, 0, 0, 0, 16, 8];
        for (ccsid, row, col) in [(37, 5, 10), (939, 8, 14)] {
            let mut display = state();
            display.config.ccsid = ccsid;
            apply(&mut display, &[4, 0x40]).unwrap();
            order(&mut display, row, col, 0x53, &VERTICAL).unwrap();
            let mut horizontal = VERTICAL;
            horizontal[0] = 0xc1;
            let result = order(&mut display, row + 1, col + 10, 0x53, &horizontal).unwrap();
            assert!(result.effects.is_empty());
            let public = result.screen.snapshot(&ScreenLimits::default()).unwrap();
            let [first, second] = public.scrollbars() else {
                panic!("both standalone bars should be present");
            };
            assert_eq!(first.axis, ScrollbarAxis::Vertical);
            assert_eq!(second.axis, ScrollbarAxis::Horizontal);
            assert_eq!((first.span, first.first, first.total), (8, 16, 300));
            assert_eq!((first.thumb_offset, first.thumb_length), (2, 1));
            assert_eq!((second.thumb_offset, second.thumb_length), (3, 1));
            assert!(!first.moves_cursor);
            assert!(second.moves_cursor);
            assert_eq!(
                std::array::from_fn::<_, 8, _>(
                    |r| display.frame.cells[first.origin + 1 + r * 80].host
                ),
                [0xc1, 0x7a, 0x5c, 0x7a, 0x7a, 0x7a, 0x7a, 0xe5],
            );
            assert_eq!(
                std::array::from_fn::<_, 8, _>(|c| display.frame.cells[second.origin + c].host),
                [0x22, 0x4c, 0x60, 0x5c, 0x60, 0x60, 0x6e, 0x20],
            );
            let tight = ScreenLimits {
                max_fields: 1,
                ..ScreenLimits::default()
            };
            assert!(matches!(
                result.screen.snapshot(&tight),
                Err(ScreenError::Limit {
                    resource: R::Fields,
                    limit: 1
                })
            ));
            display.limits.screen.max_fields = 2;
            let before = display.frame.selection_bytes();
            assert!(matches!(
                order(&mut display, row + 2, col + 20, 0x53, &horizontal),
                Err(DisplayError::Screen(ScreenError::Limit {
                    resource: R::Fields,
                    limit: 2
                })),
            ));
            assert_eq!(display.frame.selection_bytes(), before);
            assert_eq!(display.frame.selections.scrollbars.len(), 2);
        }
    }

    #[test]
    fn standalone_scrollbar_checks_closed_shape_and_the_two_terminal_edges() {
        for (ccsid, rows, cols) in [(37, 24, 80), (939, 27, 132)] {
            let mut display = state();
            display.config.ccsid = ccsid;
            let clear = if rows == 27 {
                display.config.alternate = ScreenSize::Size27x132;
                &[4, 0x20, 0][..]
            } else {
                &[4, 0x40][..]
            };
            let vertical = [0, 0, 0, 0, 1, 0x2c, 0, 0, 0, 16, 2];
            let horizontal = [0x80, 0, 0, 0, 1, 0x2c, 0, 0, 0, 16, 8];
            for (row, col, body, sense, active) in [
                (rows - 2, cols, &horizontal[..], None, true),
                (rows - 2, cols - 1, &vertical[..], None, true),
                (rows - 1, cols, &vertical[..], Some(0x1005_0112), false),
                (rows, 10, &vertical[..], Some(0x1005_0112), false),
                (rows, cols - 7, &horizontal[..], None, false),
                (rows, cols - 6, &horizontal[..], Some(0x1005_0112), false),
                (5, 10, &horizontal[..10], Some(0x1005_0113), false),
            ] {
                apply(&mut display, clear).unwrap();
                let result = order(&mut display, row, col, 0x53, body).unwrap();
                assert_eq!(
                    result.screen.scrollbars().len(),
                    usize::from(active),
                    "{rows} {row}/{col}"
                );
                if let Some(sense) = sense {
                    assert_sense(&result, sense);
                } else {
                    assert!(result.effects.is_empty());
                }
            }
            let mut bounded = horizontal.to_vec();
            bounded.extend([2, 0x7f]);
            assert_eq!(
                order(&mut display, 5, 10, 0x53, &bounded)
                    .unwrap()
                    .screen
                    .scrollbars()
                    .len(),
                1
            );
            let before = display.frame.selection_bytes();
            bounded.push(2);
            assert_sense(
                &order(&mut display, 7, 14, 0x53, &bounded).unwrap(),
                0x1005_0113,
            );
            assert_eq!(display.frame.selection_bytes(), before);
        }
    }
    #[test]
    fn standalone_scrollbars_remove_only_the_exact_origin_without_erasing_cells() {
        const BAR: &[u8] = &[0, 0, 0, 0, 1, 0x2c, 0, 0, 0, 16, 8];
        for (ccsid, row, col) in [(37, 5, 10), (939, 8, 14)] {
            for commands in [
                &[4, 0x50][..],
                &[4, 0x11, 0, 0, 1, 1, 0][..],
                &[4, 0x11, 0, 0, 0x15, 0, 7, 0xd9, 0x5f, 0, 0, 0][..],
            ] {
                let mut state = state();
                state.config.ccsid = ccsid;
                apply(&mut state, &[4, 0x40]).unwrap();
                order(&mut state, row, col, 0x53, BAR).unwrap();
                let second = order(&mut state, row + 2, col + 10, 0x53, BAR).unwrap();
                let first = second.screen.scrollbars()[0];
                let second = second.screen.scrollbars()[1];
                let misses = order(&mut state, row, col + 1, 0x5b, &[0, 0]).unwrap();
                assert_eq!(misses.screen.scrollbars(), &[first, second]);
                assert_sense(
                    &order(&mut state, row, col, 0x5b, &[0]).unwrap(),
                    0x1005_0110,
                );
                let removed = order(&mut state, row, col, 0x5b, &[0xff, 7]).unwrap();
                assert_eq!(removed.screen.scrollbars(), &[second]);
                assert_eq!(state.frame.cells[first.origin + 1].host, 0xc1);
                let gone = apply(&mut state, commands).unwrap();
                assert!(gone.screen.scrollbars().is_empty());
                assert_eq!(state.frame.cells[second.origin + 1].host, 0xc1);
            }
        }
    }

    #[test]
    fn standalone_bar_and_window_only_reap_fully_contained_constructs() {
        const BAR: &[u8] = &[0, 0, 0, 0, 1, 0x2c, 0, 0, 0, 100, 4];
        const WINDOW: &[u8] = &[0x80, 0, 0, 11, 20, 8, 0x10, 0x80, 0, 0, 0, 0xe6, 0xc9];
        const NARROW: &[u8] = &[
            0, 0, 0, 0x11, 0xf0, 0, 0, 0, 0, 1, 1, 1, 0, 0, 0, 0, 6, 0x10, 0, 0, 0x80, 0xc1,
        ];
        const WIDE: &[u8] = &[
            0, 0, 0, 0x11, 0xf0, 0, 0, 0, 0, 5, 1, 1, 0, 0, 0, 0, 8, 0x10, 0, 0, 0x80, 0xc1, 0xc2,
            0xc3,
        ];
        for (ccsid, row, col) in [(37, 5, 10), (939, 8, 14)] {
            for (width, size) in [(NARROW, 0), (WIDE, 1)] {
                let mut state = state();
                state.config.ccsid = ccsid;
                apply(&mut state, &[4, 0x40]).unwrap();
                order(&mut state, row, col, 0x50, width).unwrap();
                let overlapped = order(&mut state, row, col, 0x53, BAR).unwrap();
                assert_eq!(overlapped.screen.selections().len(), size);
                assert_eq!(overlapped.screen.scrollbars().len(), 1);
            }
            for offset in [0, 1] {
                let mut state = state();
                state.config.ccsid = ccsid;
                apply(&mut state, &[4, 0x40]).unwrap();
                let mut horizontal = BAR.to_vec();
                horizontal[0] = 0x80;
                order(&mut state, row, col, 0x53, &horizontal).unwrap();
                let overlapped = order(&mut state, row, col + offset, 0x50, WIDE).unwrap();
                assert_eq!(
                    overlapped.screen.scrollbars().len(),
                    usize::from(offset != 0)
                );
            }
            let mut edge = state();
            edge.config.ccsid = ccsid;
            apply(&mut edge, &[4, 0x40]).unwrap();
            let mut window = WINDOW.to_vec();
            window[4] = 8;
            order(&mut edge, row - 2, col - 4, 0x51, &window).unwrap();
            let right = usize::from(row - 1) * 80 + usize::from(col + 6);
            assert_eq!(edge.frame.cells[right].host, 0x3a);
            order(&mut edge, row, col + 5, 0x53, BAR).unwrap();
            assert_eq!(edge.frame.cells[right].host, 0x3a);
            for offset in [0, 10] {
                let mut state = state();
                state.config.ccsid = ccsid;
                apply(&mut state, &[4, 0x40]).unwrap();
                order(&mut state, row - 2, col - 2, 0x51, WINDOW).unwrap();
                order(&mut state, row + offset, col, 0x53, BAR).unwrap();
                let removed = order(&mut state, row - 2, col - 2, 0x59, &[0, 0, 0]).unwrap();
                assert!(removed.screen.windows().is_empty());
                assert_eq!(removed.screen.scrollbars().len(), usize::from(offset != 0));
            }
        }
    }

    #[test]
    fn unregistering_an_attached_bar_leaves_only_the_parent_read_suffix() {
        use crate::datastream::input::InputAction;
        for (ccsid, row, col) in [(37, 5, 10), (939, 8, 14)] {
            let mut state = state();
            state.config.ccsid = ccsid;
            apply(&mut state, &[4, 0x40]).unwrap();
            let mut attached = W2.to_vec();
            attached[0] = 1;
            let parent = order(&mut state, row, col, 0x50, &attached).unwrap();
            let origin = parent.screen.selections()[0].scrollbar.unwrap().origin;
            let removed = order(
                &mut state,
                (origin / 80 + 1) as u8,
                (origin % 80 + 1) as u8,
                0x5b,
                &[0, 0],
            )
            .unwrap();
            assert!(removed.screen.selections()[0].scrollbar.is_none());
            assert!(state.frame.selections.fields[0].scrollbar.is_some());
            assert!(matches!(
                state.input(InputAction::SelectionScroll { field: 0, row: 0 }),
                Err(DisplayError::InvalidAddress { .. })
            ));
            let mdt = logical_reply(&apply(&mut state, &[4, 0x83]).unwrap());
            assert_eq!(&mdt[3..], &[0x11, row, col + 1, 0, 0, 0, 0, 0, 0]);
            let all = logical_reply(&apply(&mut state, &[4, 0x72]).unwrap());
            assert_eq!(&all[3..], &[0, 0, 0, 0, 0, 0]);
        }
    }
    #[test]
    fn mixed_read_interleaves_standalone_bars_and_attached_fft_entries() {
        const BAR: &[u8] = &[0, 0, 0, 0, 1, 0x2c, 0, 0, 0, 100, 8];
        for (ccsid, row, col) in [(37, 5, 10), (939, 6, 14)] {
            let mut state = state();
            state.config.ccsid = ccsid;
            apply(&mut state, &[4, 0x40]).unwrap();
            apply(
                &mut state,
                &[
                    4, 0x11, 0, 0, 0x11, 1, 10, 0x1d, 0x48, 0, 0x20, 0, 2, 0xc4, 0xc5,
                ],
            )
            .unwrap();
            order(&mut state, row, col, 0x53, BAR).unwrap();
            let mut attached = W2.to_vec();
            attached[0] = 1;
            let field = order(&mut state, 9, col + 8, 0x50, &attached).unwrap();
            let bar = field.screen.selections()[0].scrollbar.unwrap();
            let attached_address = [(bar.origin / 80 + 1) as u8, (bar.origin % 80 + 2) as u8];
            apply(
                &mut state,
                &[
                    4, 0x11, 0, 0, 0x11, 17, 10, 0x1d, 0x48, 0, 0x20, 0, 2, 0xc6, 0xc7,
                ],
            )
            .unwrap();
            state.frame.selections.scrollbars[0].increment = 0xffff_ff6a;
            state.frame.selections.scrollbars[0].mdt = true;
            state.frame.selections.fields[0].scroll_increment = 0xc0;
            state.frame.selections.fields[0].scrollbar_mdt = true;
            let expected = [
                0x11,
                1,
                11,
                0xc4,
                0xc5,
                0x11,
                row,
                col + 1,
                0xff,
                0xff,
                0xff,
                0x6a,
                0x11,
                9,
                col + 9,
                0,
                0,
                0,
                0,
                0,
                0xc0,
                0x11,
                attached_address[0],
                attached_address[1],
                0,
                0,
                0,
                0xc0,
                0x11,
                17,
                11,
                0xc6,
                0xc7,
            ];
            let reply = logical_reply(&apply(&mut state, &[4, 0x83]).unwrap());
            assert_eq!(&reply[3..], &expected);
            let all = logical_reply(&apply(&mut state, &[4, 0x72]).unwrap());
            assert_eq!(
                &all[3..],
                &[
                    0xc4, 0xc5, 0xff, 0xff, 0xff, 0x6a, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0xc0, 0xc6,
                    0xc7,
                ]
            );
        }
    }

    #[test]
    fn wcc_treats_dedicated_scrollbar_mdt_separately_from_the_choice_mdt() {
        const BAR: &[u8] = &[0, 0, 0, 0, 1, 0x2c, 0, 0, 0, 100, 8];
        for (ccsid, row, col) in [(37, 5, 10), (939, 8, 14)] {
            for command in [0x40, 0x60, 0x80, 0xa0, 0xc0] {
                let mut state = state();
                state.config.ccsid = ccsid;
                apply(&mut state, &[4, 0x40]).unwrap();
                order(&mut state, row - 1, col, 0x53, BAR).unwrap();
                let mut attached = W2.to_vec();
                attached[0] = 1;
                order(&mut state, row + 2, col + 9, 0x50, &attached).unwrap();
                state.frame.selections.scrollbars[0].increment = 1;
                state.frame.selections.scrollbars[0].mdt = true;
                state.frame.selections.fields[0].scroll_increment = 0xc0;
                state.frame.selections.fields[0].scrollbar_mdt = true;
                let control = [4, 0x11, command, 0];
                apply(&mut state, &control).unwrap();
                let standalone = &state.frame.selections.scrollbars[0];
                let attached = &state.frame.selections.fields[0];
                let retained = command != 0x60;
                assert_eq!(standalone.mdt, retained);
                assert_eq!(attached.scrollbar_mdt, retained);
                assert_eq!(attached.mdt, command == 0x80);
                assert_eq!(standalone.increment, 1);
                assert_eq!(attached.scroll_increment, 0xc0);
                assert_eq!(state.frame.controls.master_mdt, retained);
                let body = logical_reply(&apply(&mut state, &[4, 0x83]).unwrap());
                assert_eq!(
                    body.len(),
                    match command {
                        0x60 => 3,
                        0x80 => 26,
                        _ => 17,
                    }
                );
            }
        }
    }
    #[test]
    fn click_scrollbar_uses_measured_aid_amount_and_cursor_rules() {
        use crate::datastream::input::InputAction;
        const VERTICAL: &[(usize, u8, u8)] = &[
            (0, 0xf4, 1),
            (1, 0xf4, 8),
            (3, 0, 0),
            (4, 0xf5, 8),
            (7, 0xf5, 1),
        ];
        const HORIZONTAL: &[(usize, u8, u8)] = &[
            (0, 0, 0),
            (1, 0xd9, 1),
            (2, 0, 0),
            (4, 0xda, 8),
            (6, 0xda, 1),
        ];
        for (ccsid, row, col) in [(37, 5, 10), (939, 8, 14)] {
            for (direction, clicks) in [(0, VERTICAL), (0x80, HORIZONTAL)] {
                for cursor_flag in [0, 0x40] {
                    for &(offset, aid, amount) in clicks {
                        let mut state = state();
                        state.config.ccsid = ccsid;
                        apply(&mut state, &[4, 0x40]).unwrap();
                        order(
                            &mut state,
                            row,
                            col,
                            0x53,
                            &[direction | cursor_flag, 0, 0, 0, 1, 0x2c, 0, 0, 0, 100, 8],
                        )
                        .unwrap();
                        apply(&mut state, &[4, 0x11, 0, 8, 4, 0x52, 0, 8]).unwrap();
                        state.frame.controls.cursor = 2;
                        let result = state
                            .input(InputAction::ScrollbarClick { bar: 0, offset })
                            .unwrap();
                        let expected_cursor = if cursor_flag == 0 || (direction != 0 && offset == 0)
                        {
                            [1, 3]
                        } else if direction == 0 {
                            [row + offset as u8, col + 1]
                        } else {
                            [row, col + offset as u8]
                        };
                        let bar = &state.frame.selections.scrollbars[0];
                        assert_eq!(bar.mdt, aid != 0);
                        assert_eq!(bar.increment, u32::from(amount));
                        let cursor = state.frame.controls.cursor;
                        assert_eq!(
                            [cursor / 80 + 1, cursor % 80 + 1],
                            expected_cursor.map(usize::from)
                        );
                        if aid == 0 {
                            assert!(result.applied.effects.is_empty());
                        } else {
                            assert_eq!(
                                logical_reply(&result.applied),
                                [
                                    expected_cursor[0],
                                    expected_cursor[1],
                                    aid,
                                    0x11,
                                    row,
                                    col + 1,
                                    0,
                                    0,
                                    0,
                                    amount,
                                ]
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn standalone_click_checks_locked_and_end_cells_without_marking_mdt() {
        use crate::datastream::input::{InputAction, InputBlock, InputOutcome, InputRejection};
        let mut state = state();
        apply(&mut state, &[4, 0x40]).unwrap();
        order(
            &mut state,
            5,
            10,
            0x53,
            &[0, 0, 0, 0, 1, 0x2c, 0, 0, 0, 0, 8],
        )
        .unwrap();
        let action = |offset| InputAction::ScrollbarClick { bar: 0, offset };
        assert!(matches!(
            state.input(action(8)),
            Err(DisplayError::InvalidAddress { .. })
        ));
        assert_eq!(
            state.input(action(7)).unwrap().outcome,
            InputOutcome::Ignored(InputBlock::Locked)
        );
        apply(&mut state, &[4, 0x11, 0, 8, 4, 0x52, 0, 8]).unwrap();
        let up = state.input(action(0)).unwrap();
        assert!(up.applied.effects.is_empty());
        assert!(!state.frame.selections.scrollbars[0].mdt);

        apply(
            &mut state,
            &[
                4, 0x11, 0, 8, 0x11, 1, 2, 0x1d, 0x48, 0x07, 0x20, 0, 3, 0xc1,
            ],
        )
        .unwrap();
        let required = state.frame.fields[0].spec.start;
        state.frame.controls.cursor = required;
        let result = state.input(action(7)).unwrap();
        assert_eq!(
            result.outcome,
            InputOutcome::Rejected(InputRejection::Operator(20))
        );
        assert_eq!(state.frame.controls.cursor, required);
        assert!(!state.frame.selections.scrollbars[0].mdt);
    }
    #[test]
    fn standalone_scrollbar_drag_keeps_signed_amounts_and_the_last_host_position() {
        use crate::datastream::input::{InputAction, ScrollbarTarget};
        const READ: &[u8] = &[4, 0x11, 0, 8, 4, 0x52, 0, 8];
        for (ccsid, row, col) in [(37, 5, 10), (939, 8, 14)] {
            for (orientation, requested, at, aid, signed) in [
                (0, [6, 5], [6, 5], [0xf5, 0xf4], [192i32, -150]),
                (0x80, [7, 4], [5, 4], [0xda, 0xd9], [192i32, -125]),
            ] {
                for flags in [0, 0x40] {
                    let mut state = state();
                    state.config.ccsid = ccsid;
                    apply(&mut state, &[4, 0x40]).unwrap();
                    order(
                        &mut state,
                        row,
                        col,
                        0x53,
                        &[orientation | flags, 0, 0, 0, 1, 0x2c, 0, 0, 0, 100, 8],
                    )
                    .unwrap();
                    for hop in 0..2 {
                        apply(&mut state, READ).unwrap();
                        state.frame.controls.cursor = 2;
                        let before = state.frame.selections.scrollbars[0].view;
                        let start = usize::from(before.thumb_offset);
                        let drag = |from, to| InputAction::ScrollbarDrag {
                            target: ScrollbarTarget::Standalone(0),
                            from,
                            to,
                        };
                        assert!(matches!(
                            state.input(drag(0, requested[hop])),
                            Err(DisplayError::InvalidAddress { .. })
                        ));
                        assert!(matches!(
                            state.input(drag(start, 8)),
                            Err(DisplayError::InvalidAddress { .. })
                        ));
                        let no_change = state.input(drag(start, start)).unwrap();
                        assert!(no_change.applied.effects.is_empty());
                        assert_eq!(state.frame.selections.scrollbars[0].view, before);
                        state.frame.controls.cursor = 2;
                        let moved = state.input(drag(start, requested[hop])).unwrap();
                        let after = state.frame.selections.scrollbars[0];
                        assert_eq!(after.view.first, 100);
                        assert_eq!(after.view.thumb_offset, at[hop]);
                        assert_eq!(after.view.thumb_length, 1);
                        assert!(after.mdt);
                        let receipt = signed[hop].to_be_bytes();
                        let cursor = if flags == 0 {
                            [1, 3]
                        } else if orientation == 0 {
                            [row + at[hop], col + 1]
                        } else {
                            [row, col + at[hop]]
                        };
                        let reply = logical_reply(&moved.applied);
                        assert_eq!(
                            &reply[..6],
                            &[cursor[0], cursor[1], aid[hop], 0x11, row, col + 1]
                        );
                        assert_eq!(&reply[6..], &receipt);
                        let thumb = super::super::scrollbar::coordinate(
                            after.view,
                            usize::from(at[hop]),
                            80,
                        );
                        assert_eq!(state.frame.cells[thumb].host, 0x5c);
                        let follow = logical_reply(&apply(&mut state, &[4, 0x83]).unwrap());
                        assert_eq!(&follow[6..], &receipt);
                    }
                }
            }
        }
    }

    #[test]
    fn attached_drag_marks_the_leaf_and_keeps_neighboring_choice_cells() {
        use crate::datastream::input::{InputAction, ScrollbarTarget};
        for (ccsid, row, col) in [(37, 5, 10), (939, 8, 14)] {
            for parent in [false, true] {
                let mut state = state();
                state.config.ccsid = ccsid;
                apply(&mut state, &[4, 0x40]).unwrap();
                let mut operands = W2.to_vec();
                operands[0] = u8::from(parent);
                operands[10] = 8;
                operands[23] = 100;
                let created = order(&mut state, row, col, 0x50, &operands).unwrap();
                let bar = created.screen.selections()[0].scrollbar.unwrap();
                assert_eq!(bar.thumb_offset, 3);
                let touched = created.screen.selections()[0].choices[0].text_start;
                apply(
                    &mut state,
                    &[4, 0x11, 0, 8, 0x11, row, col + 1, 0xc8, 4, 0x52, 0, 8],
                )
                .unwrap();
                state.frame.controls.cursor = 2;
                state.frame.selections.focus = None;
                let result = state
                    .input(InputAction::ScrollbarDrag {
                        target: ScrollbarTarget::Attached(0),
                        from: 3,
                        to: 6,
                    })
                    .unwrap();
                let leaf = result.applied.screen.selections()[0].scrollbar.unwrap();
                assert_eq!(leaf.thumb_offset, 6);
                assert_eq!(leaf.rows_above, 100);
                assert_eq!(state.frame.cells[touched].host, 0xc8);
                assert_eq!(state.frame.cells[leaf.origin + 1 + 6 * 80].host, 0x5c);
                assert_eq!(state.frame.selections.fields[0].mdt, parent);
                assert!(state.frame.selections.fields[0].scrollbar_mdt);
                let wire = logical_reply(&result.applied);
                assert_eq!(&wire[..3], &[1, 3, 0xf5]);
                let mut next = Vec::new();
                if parent {
                    next.extend([0x11, row, col + 1, 0, 0, 0, 0, 0, 0xc0]);
                }
                next.extend([
                    0x11,
                    (leaf.origin / 80 + 1) as u8,
                    (leaf.origin % 80 + 2) as u8,
                    0,
                    0,
                    0,
                    0xc0,
                ]);
                assert_eq!(&wire[3..], next.as_slice());
            }
        }
    }
    #[test]
    fn scrollbar_saves_restore_three_format_lists_and_only_their_own_physical_regions() {
        const BAR: [u8; 11] = [0, 0, 0, 0, 1, 0x2c, 0, 0, 0, 100, 8];
        for (ccsid, row, col) in [(37, 5, 10), (939, 8, 14)] {
            for partial in [true, false] {
                let mut state = state();
                state.config.ccsid = ccsid;
                apply(&mut state, &[4, 0x40]).unwrap();
                apply(
                    &mut state,
                    &[
                        4, 0x11, 0, 0, 0x11, 1, 10, 0x1d, 0x48, 0, 0x20, 0, 2, 0xc4, 0xc5,
                    ],
                )
                .unwrap();
                order(&mut state, row, col, 0x53, &BAR).unwrap();
                let mut parent = W2.to_vec();
                parent[0] = 1;
                order(&mut state, 12, col + 10, 0x50, &parent).unwrap();
                let mut horizontal = BAR;
                horizontal[0] = 0xc0;
                order(&mut state, 16, 20, 0x53, &horizontal).unwrap();
                apply(
                    &mut state,
                    &[
                        4, 0x11, 0, 0, 0x11, 18, 10, 0x1d, 0x48, 0, 0x20, 0, 2, 0xc6, 0xc7,
                    ],
                )
                .unwrap();
                for (index, offset, increment) in [(0, 5, 0xffff_ff6a), (1, 4, 0xffff_ff83)] {
                    let bar = &mut state.frame.selections.scrollbars[index];
                    bar.view.thumb_offset = offset;
                    bar.increment = increment;
                    bar.mdt = true;
                    let view = bar.view;
                    let mut ledger =
                        Ledger::new(state.limits, state.owned_bytes().unwrap()).unwrap();
                    super::super::scrollbar::draw(&mut state.frame, view, ccsid, &mut ledger)
                        .unwrap();
                }
                let expected: Vec<_> = state
                    .frame
                    .selections
                    .scrollbars
                    .iter()
                    .map(|bar| (bar.order, bar.view, bar.mdt, bar.increment))
                    .collect();
                let attached = state.frame.selections.fields[0]
                    .registered_scrollbar()
                    .unwrap();
                let command = if partial {
                    &[4, 3, 20, 5, 0, 1, 10][..]
                } else {
                    &[4, 2][..]
                };
                let saved = saved_tail(&mut state, command);
                apply(&mut state, &[4, 0x40]).unwrap();
                apply(&mut state, &saved).unwrap();
                let fields = &state.frame.fields;
                let selections = &state.frame.selections;
                let restored: Vec<_> = selections
                    .scrollbars
                    .iter()
                    .map(|bar| (bar.order, bar.view, bar.mdt, bar.increment))
                    .collect();
                assert_eq!(restored, expected);
                assert_eq!(
                    [
                        fields[0].order,
                        selections.scrollbars[0].order,
                        selections.fields[0].order,
                        selections.scrollbars[1].order,
                        fields[1].order
                    ],
                    [2, 4, 6, 8, 10]
                );
                assert_eq!(state.frame.cells[attached.origin + 1].host, 0xc1);
                for bar in &selections.scrollbars {
                    let thumb = super::super::scrollbar::coordinate(
                        bar.view,
                        usize::from(bar.view.thumb_offset),
                        80,
                    );
                    assert_eq!(
                        state.frame.cells[thumb].host,
                        if partial { 0 } else { 0x5c }
                    );
                }
                let reply = logical_reply(&apply(&mut state, &[4, 0x83]).unwrap());
                assert!(
                    reply
                        .windows(7)
                        .any(|body| body == [0x11, row, col + 1, 0xff, 0xff, 0xff, 0x6a])
                );
                assert!(
                    reply
                        .windows(7)
                        .any(|body| body == [0x11, 16, 21, 0xff, 0xff, 0xff, 0x83])
                );
            }
        }
    }

    #[test]
    fn scrollbar_saved_attachment_retains_registration_thumb_and_signed_reply() {
        for (ccsid, row, col) in [(37, 5, 10), (939, 8, 14)] {
            for removed in [false, true] {
                let mut state = state();
                state.config.ccsid = ccsid;
                apply(&mut state, &[4, 0x40]).unwrap();
                let mut operands = W2.to_vec();
                operands[0] = 1;
                operands[10] = 8;
                operands[23] = 100;
                order(&mut state, row, col, 0x50, &operands).unwrap();
                let parent = &mut state.frame.selections.fields[0];
                parent.scrollbar.as_mut().unwrap().thumb_offset = 5;
                parent.scrollbar_mdt = true;
                parent.scroll_increment = 0xffff_ff6a;
                let origin = parent.scrollbar.unwrap().origin;
                if removed {
                    order(
                        &mut state,
                        (origin / 80 + 1) as u8,
                        (origin % 80 + 1) as u8,
                        0x5b,
                        &[0, 0],
                    )
                    .unwrap();
                }
                let before = state.frame.selections.fields[0].scrollbar;
                let saved = saved_tail(&mut state, &[4, 3, 20, 5, 0, 1, 10]);
                apply(&mut state, &[4, 0x40]).unwrap();
                let restored = apply(&mut state, &saved).unwrap();
                let parent = &state.frame.selections.fields[0];
                assert_eq!(parent.scrollbar, before);
                assert_eq!(parent.scroll_increment, 0xffff_ff6a);
                assert_eq!(parent.scrollbar_registered, !removed);
                assert_eq!(parent.scrollbar_mdt, !removed);
                let choice = &restored.screen.selections()[0];
                assert_eq!(choice.scrollbar.is_some(), !removed);
                assert_eq!(state.frame.cells[choice.choices[0].text_start].host, 0xc4);
                assert_eq!(
                    state.frame.cells[origin + 1 + 5 * 80].host,
                    if removed { 0 } else { 0x5c }
                );
                let reply = logical_reply(&apply(&mut state, &[4, 0x83]).unwrap());
                assert_eq!(
                    &reply[3..12],
                    &[0x11, row, col + 1, 0, 0, 0xff, 0xff, 0xff, 0x6a]
                );
                if !removed {
                    assert_eq!(
                        &reply[12..],
                        &[0x11, row, (origin % 80 + 2) as u8, 0xff, 0xff, 0xff, 0x6a]
                    );
                } else {
                    assert_eq!(reply.len(), 12);
                }
            }
        }
    }

    #[test]
    fn scrollbar_save_rejects_invalid_tail_and_checks_retained_before_decode() {
        let mut state = state();
        apply(&mut state, &[4, 0x40]).unwrap();
        order(
            &mut state,
            5,
            10,
            0x53,
            &[0, 0, 0, 0, 1, 0x2c, 0, 0, 0, 100, 8],
        )
        .unwrap();
        let saved = saved_tail(&mut state, &[4, 2]);
        let tail = saved.len() - 22;
        let record = tail + 2;
        assert_eq!(saved.len(), record + 20);
        let before = state.frame.selections.scrollbars[0].view;
        for (at, value) in [
            (tail + 1, 0),
            (record, 255),
            (record + 3, 1),
            (record + 4, 1),
            (record + 5, 1),
            (record + 6, 2),
            (record + 7, 255),
            (record + 8, 255),
            (record + 12, 127),
            (record + 16, 127),
        ] {
            let mut bad = saved.clone();
            bad[at] = value;
            assert!(
                matches!(
                    apply(&mut state, &bad),
                    Err(DisplayError::InvalidSavedPayload)
                ),
                "byte {at}"
            );
            assert_eq!(state.frame.selections.scrollbars[0].view, before);
        }
        for cut in tail..saved.len() {
            assert!(
                matches!(
                    apply(&mut state, &saved[..cut]),
                    Err(DisplayError::InvalidSavedPayload)
                ),
                "cut {cut}"
            );
        }
        let mut limits = DisplayLimits {
            max_retained_bytes: state.owned_bytes().unwrap() - 1,
            ..state.limits
        };
        let mut fresh = DisplayState::new(state.config, limits).unwrap();
        assert!(matches!(
            apply(&mut fresh, &saved),
            Err(DisplayError::Limit {
                resource: D::RetainedBytes,
                ..
            })
        ));
        assert!(fresh.frame.selections.scrollbars.is_empty());
        limits.max_retained_bytes += 1;
        let mut fresh = DisplayState::new(state.config, limits).unwrap();
        apply(&mut fresh, &saved).unwrap();
        assert_eq!(fresh.frame.selections.scrollbars[0].view, before);
    }

    #[test]
    fn sysreq_release_restores_physical_cells_without_rewinding_the_scrollbar() {
        use crate::{
            aid_keys::AidKey,
            datastream::input::{InputAction, InputKey},
        };
        for (ccsid, row, col) in [(37, 5, 10), (939, 8, 14)] {
            for off in [0, 2] {
                let mut state = state();
                state.config.ccsid = ccsid;
                apply(&mut state, &[4, 0x40]).unwrap();
                let mut bar = [0, 0, 0, 0, 1, 0x2c, 0, 0, 0, 100, 8];
                order(&mut state, row + off, col, 0x53, &bar).unwrap();
                state.frame.controls.keyboard_locked = false;
                let expected = state.frame.selections.scrollbars[0].view;
                let saved = saved_tail(&mut state, &[4, 2]);
                apply(&mut state, &[4, 0x40]).unwrap();
                bar[9] = 16;
                order(&mut state, row, col, 0x53, &bar).unwrap();
                let old = state.frame.selections.scrollbars[0].view;
                let old_thumb = old.origin + 1 + 2 * 80;
                state.frame.controls.keyboard_locked = false;
                state.input(InputAction::Aid(AidKey::SysReq)).unwrap();
                apply(&mut state, &saved).unwrap();
                assert_eq!(state.frame.selections.scrollbars[0].view, expected);
                assert_ne!(state.frame.cells[old_thumb].host, 0x5c);
                state.input(InputAction::Key(InputKey::Reset)).unwrap();
                assert_eq!(state.frame.cells[old_thumb].host, 0x5c);
                assert_eq!(state.frame.selections.scrollbars[0].view, expected);
            }
        }
    }
    #[test]
    fn horizontal_bar_draws_in_the_final_cells_even_when_its_fft_record_cannot_fit() {
        for (ccsid, rows, cols) in [(37, 24, 80), (939, 27, 132)] {
            let mut state = state();
            state.config.ccsid = ccsid;
            let clear = if rows == 27 {
                state.config.alternate = ScreenSize::Size27x132;
                &[4, 0x20, 0][..]
            } else {
                &[4, 0x40][..]
            };
            for (col, registered) in [(cols - 9, true), (cols - 8, false), (cols - 7, false)] {
                apply(&mut state, clear).unwrap();
                let result = order(
                    &mut state,
                    rows,
                    col,
                    0x53,
                    &[0x80, 0, 0, 0, 1, 0x2c, 0, 0, 0, 16, 8],
                )
                .unwrap();
                assert!(result.effects.is_empty());
                assert_eq!(result.screen.scrollbars().len(), usize::from(registered));
                let origin = usize::from(rows - 1) * usize::from(cols) + usize::from(col - 1);
                let physical =
                    std::array::from_fn::<_, 8, _>(|i| state.frame.cells[origin + i].host);
                assert_eq!(physical, [0x22, 0x4c, 0x60, 0x5c, 0x60, 0x60, 0x6e, 0x20]);
            }
        }
    }
    #[test]
    fn stationary_drag_repaints_a_bar_outside_the_saved_region_without_sending_an_aid() {
        use crate::{
            datastream::input::{InputAction, ScrollbarTarget},
            screen::scrollbar::ScrollbarPaint,
        };

        for (ccsid, row, col) in [(37, 5, 10), (939, 8, 14)] {
            let mut state = state();
            state.config.ccsid = ccsid;
            apply(&mut state, &[4, 0x40]).unwrap();
            order(
                &mut state,
                row,
                col,
                0x53,
                &[0, 0, 0, 0, 1, 0x2c, 0, 0, 0, 100, 8],
            )
            .unwrap();
            let saved = saved_tail(&mut state, &[4, 3, 20, 5, 0, 1, 10]);
            apply(&mut state, &[4, 0x40]).unwrap();
            apply(&mut state, &saved).unwrap();
            apply(&mut state, &[4, 0x11, 0, 8, 4, 0x52, 0, 8]).unwrap();
            let entry = state.frame.selections.scrollbars[0];
            assert_eq!(entry.view.thumb_offset, 3);
            let thumb = super::super::scrollbar::coordinate(entry.view, 3, 80);
            assert_eq!(state.frame.cells[thumb].host, 0);
            let screen = state.screen(&ScreenLimits::default()).unwrap();
            assert_eq!(screen.scrollbar_glyph_at(thumb), None);
            let target = screen.scrollbar_cell(entry.view, 3).unwrap();
            assert!(target.can_click && target.can_drag);
            assert_eq!(target.at, thumb);
            let moved = state
                .input(InputAction::ScrollbarDrag {
                    target: ScrollbarTarget::Standalone(0),
                    from: 3,
                    to: 3,
                })
                .unwrap();
            assert!(moved.applied.effects.is_empty());
            assert_eq!(state.frame.cells[thumb].host, 0x5c);
            assert_eq!(
                moved
                    .applied
                    .screen
                    .scrollbar_glyph_at(thumb)
                    .unwrap()
                    .paint,
                ScrollbarPaint::Thumb
            );
            let entry = state.frame.selections.scrollbars[0];
            assert_eq!(
                (entry.view.thumb_offset, entry.increment, entry.mdt),
                (3, 0, false)
            );
            assert_eq!(
                logical_reply(&apply(&mut state, &[4, 0x83]).unwrap()).len(),
                3
            );
            let previous = entry.view.origin + 1;
            let saved = saved_tail(&mut state, &[4, 2]);
            apply(&mut state, &[4, 0x40]).unwrap();
            let restored = apply(&mut state, &saved).unwrap();
            assert_eq!(
                restored.screen.scrollbar_glyph_at(previous).unwrap().paint,
                ScrollbarPaint::Previous
            );
            let overwritten =
                apply(&mut state, &[4, 0x11, 0, 8, 0x11, row, col + 1, 0xc1]).unwrap();
            assert_eq!(overwritten.screen.scrollbar_glyph_at(previous), None);
            assert_eq!(
                overwritten
                    .screen
                    .snapshot(&ScreenLimits::default())
                    .unwrap()
                    .cells()[previous]
                    .content
                    .semantic(),
                Some('A')
            );
        }
    }

    #[test]
    fn wrapped_horizontal_drag_uses_the_release_column() {
        use crate::datastream::input::{InputAction, ScrollbarTarget};

        for (ccsid, row) in [(37, 5), (939, 8)] {
            for cols in [80, 132] {
                let mut state = state();
                state.config.ccsid = ccsid;
                if cols == 132 {
                    state.config.alternate = ScreenSize::Size27x132;
                    apply(&mut state, &[4, 0x20, 0]).unwrap();
                } else {
                    apply(&mut state, &[4, 0x40]).unwrap();
                }
                let col = cols - 3;
                let painted = order(
                    &mut state,
                    row,
                    col,
                    0x53,
                    &[0x80, 0, 0, 0, 1, 0x2c, 0, 0, 0, 100, 8],
                )
                .unwrap();
                let bar = painted.screen.scrollbars()[0];
                let target = painted.screen.scrollbar_cell(bar, 7).unwrap();
                assert_eq!(target.at, usize::from(row) * usize::from(cols) + 3);
                assert!(!target.can_click && !target.can_drag);
                assert!(
                    painted.screen.scrollbar_glyph_at(target.at - 1).is_some(),
                    "the next arrow remains painted after wrapping"
                );
                apply(&mut state, &[4, 0x11, 0, 8, 4, 0x52, 0, 8]).unwrap();
                state.frame.controls.cursor = 2;
                let moved = state
                    .input(InputAction::ScrollbarDrag {
                        target: ScrollbarTarget::Standalone(0),
                        from: 3,
                        to: 7,
                    })
                    .unwrap();
                let entry = state.frame.selections.scrollbars[0];
                let expected = [1, 3, 0xd9, 0x11, row, col + 1, 0, 0, 0, 100];
                assert_eq!(logical_reply(&moved.applied), expected);
                assert_eq!(
                    (entry.view.thumb_offset, entry.view.first, entry.increment),
                    (2, 100, 100)
                );
                assert!(entry.mdt);
                let mut immediate = expected;
                immediate[2] = 0;
                assert_eq!(
                    logical_reply(&apply(&mut state, &[4, 0x83]).unwrap()),
                    immediate
                );
            }
        }
    }
}
