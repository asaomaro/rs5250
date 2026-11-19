//! Frame ownership keeps host text and unselectable filler slots out of publication (selection D2).

pub(super) mod paint;
mod wire;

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
};

#[derive(Clone)]
pub(super) struct SelectionField {
    pub(super) origin: usize,
    left: usize,
    last: usize,
    pub(super) kind: SelectionKind,
    pub(super) live: bool,
    retain_button_edges: bool,
    mdt: bool,
    pub(super) choices: Box<[Option<ScreenChoice>]>,
    pub(super) scrollbar: Option<SelectionScrollbar>,
    pub(super) operands: Box<[u8]>,
}

impl SelectionField {
    fn allocated_bytes(&self) -> usize {
        size_of::<Self>() + size_of_val(&*self.choices) + self.operands.len()
    }

    fn field_count(&self) -> usize {
        usize::from(self.live) * (1 + usize::from(self.scrollbar.is_some()))
    }
}

#[derive(Clone, Default)]
pub(super) struct SelectionSet {
    pub(super) fields: Box<[SelectionField]>,
    pub(super) focus: Option<SelectionFocus>,
}

pub(super) struct ProjectionSize {
    pub(super) bytes: usize,
    pub(super) fields: usize,
    visible_fields: usize,
}

impl SelectionSet {
    pub(super) fn owned_bytes(&self) -> usize {
        self.fields
            .iter()
            .map(SelectionField::allocated_bytes)
            .sum()
    }

    /// A clone touches the complete owned catalog, including retired decorations and private bytes.
    pub(super) fn copy_work(&self) -> usize {
        self.fields.len()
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
            if let Some(bar) = field.scrollbar {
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
        Ok(ProjectionSize {
            bytes: fields * size_of::<ScreenSelection>() + choices * size_of::<ScreenChoice>(),
            fields: logical_fields,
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
                scrollbar: field.scrollbar,
            });
        }
        SelectionView {
            fields: output.into_boxed_slice(),
            focus,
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
    let mut bytes = to_add.map_or(0, |(prepared, _)| prepared.retained_bytes());
    let mut fields = to_add.map_or(0, |(prepared, _)| prepared.field_count());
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
            let field = definition.build(ccsid, ledger)?;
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
    frame.selections = SelectionSet {
        fields: next.into_boxed_slice(),
        focus,
    };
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
    )
}

pub(super) fn retire(frame: &mut Frame, ledger: &mut Ledger) -> Result<(), DisplayError> {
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
            origin: CHOICE.origin,
            left: CHOICE.origin,
            last: CHOICE.origin + 12,
            kind: SelectionKind::SingleChoice,
            live: true,
            retain_button_edges: true,
            mdt: false,
            choices: Box::new([None, Some(CHOICE)]),
            scrollbar: Some(SelectionScrollbar {
                origin: 344,
                rows: 2,
                total_rows: 300,
                rows_above: 16,
            }),
            operands: Box::new(*b"PRIVATE"),
        };
        let retired = SelectionField {
            kind: SelectionKind::PushButtons,
            live: false,
            retain_button_edges: false,
            ..field.clone()
        };
        SelectionSet {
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
                    rows_above: 16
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
}
