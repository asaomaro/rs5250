//! Frame ownership keeps host text and unselectable filler slots out of publication (selection D2).

use crate::screen::{
    error::{ScreenError, ScreenResource as R},
    geometry::Geometry,
    selection::{
        ScreenChoice, ScreenSelection, SelectionFocus, SelectionKind, SelectionScrollbar,
        SelectionView,
    },
};

use super::limits::Ledger;

#[derive(Clone)]
pub(super) struct SelectionField {
    pub(super) origin: usize,
    pub(super) kind: SelectionKind,
    pub(super) live: bool,
    pub(super) choices: Box<[Option<ScreenChoice>]>,
    pub(super) scrollbar: Option<SelectionScrollbar>,
    pub(super) operands: Box<[u8]>,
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
        size_of_val(&*self.fields)
            + self
                .fields
                .iter()
                .map(|field| size_of_val(&*field.choices) + field.operands.len())
                .sum::<usize>()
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
            kind: SelectionKind::SingleChoice,
            live: true,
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
}
