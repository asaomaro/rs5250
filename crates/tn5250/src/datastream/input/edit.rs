//! Immutable span truth is shared with publication; later edits preserve complete scalar/wire occupation (native-display-input D7/F30).
use super::super::{error::DisplayError, frame::Frame, limits::Ledger};
use crate::screen::{error::ScreenResource as R, model::Columns};
/// Only complete role/text correspondence forms a span; partial overwritten cells retain their independent values (20261115-native-display-datastream D25).
pub(in crate::datastream) fn pair(frame: &Frame, index: usize) -> bool {
    use super::super::frame::{DbcsRole as D, UnicodeRole as U};
    let Some(next) = frame.cells.get(index + 1) else {
        return false;
    };
    let cell = frame.cells[index];
    cell.dbcs == D::Lead
        && next.dbcs == D::Trail
        && cell.translated == next.translated
        && matches!(
            (cell.unicode, next.unicode),
            (Some(U::Lead), Some(U::Trail))
                | (None | Some(U::EncodedByte), None | Some(U::EncodedByte))
        )
}
/// A supplementary wire pair combines two complete unit pairs; a codec supplementary scalar remains a two-column glyph.
pub(in crate::datastream) fn four(frame: &Frame, index: usize) -> bool {
    use super::super::frame::{Translated as T, UnicodeRole as U};
    if !pair(frame, index)
        || !frame
            .cells
            .get(index + 2)
            .is_some_and(|_| pair(frame, index + 2))
    {
        return false;
    }
    matches!((frame.cells[index].translated,frame.cells[index+2].translated,frame.cells[index].unicode,frame.cells[index+2].unicode),(T::WireUnit(high),T::WireUnit(low),Some(U::Lead),Some(U::Lead)) if(0xd800..=0xdbff).contains(&high)&&(0xdc00..=0xdfff).contains(&low))
}

/// A half-open physical span carries locations only; no copied text or host payload can leak through its diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::datastream) struct Span {
    pub(in crate::datastream) start: usize,
    pub(in crate::datastream) end: usize,
}
/// The same complete Two/Four truth used by projection closes all positions inside a glyph, without wrapping the plane end.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "native-display-input T4 preparation; T5 editing consumes glyph_span"
    )
)]
pub(in crate::datastream) fn glyph_span(
    frame: &Frame,
    position: usize,
    ledger: &mut Ledger,
) -> Result<Span, DisplayError> {
    if position >= frame.cells.len() {
        return Err(DisplayError::InvalidAddress { offset: 0 });
    } // Four starts and pair predicates have a fixed conservative32-visit cost.
    ledger.screen.charge(R::Work, 32)?;
    for start in position.saturating_sub(3)..=position {
        if four(frame, start) && position < start + 4 {
            return Ok(Span {
                start,
                end: start + 4,
            });
        }
    }
    for start in position.saturating_sub(1)..=position {
        if pair(frame, start) && position < start + 2 {
            return Ok(Span {
                start,
                end: start + 2,
            });
        }
    }
    Ok(Span {
        start: position,
        end: position + 1,
    })
}
/// A replacement plan identifies existing whole glyphs to remove and new scalar width, without changing any cell/control/MDT.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "native-display-input T4 immutable preparation; T5 owns application"
    )
)]
pub(in crate::datastream) struct EditPlan {
    pub(in crate::datastream) replaced: Span,
    pub(in crate::datastream) columns: Columns,
}
impl EditPlan {
    /// The caller supplies its already-decided writable field extent; T4 does not impose future Unicode expansion or READ policy.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "native-display-input T4 preparation; T5 editing consumes replacement"
        )
    )]
    pub(in crate::datastream) fn replacement(
        frame: &Frame,
        allowed: Span,
        position: usize,
        columns: Columns,
        ledger: &mut Ledger,
    ) -> Result<Self, DisplayError> {
        ledger.screen.charge(R::Work, 8)?;
        if allowed.start >= allowed.end
            || allowed.end > frame.cells.len()
            || position < allowed.start
            || position >= allowed.end
        {
            return Err(DisplayError::InvalidAddress { offset: 0 });
        }
        if columns == Columns::Four {
            return Err(DisplayError::Encoding);
        }
        let first = glyph_span(frame, position, ledger)?;
        let end = first
            .start
            .checked_add(columns.count())
            .ok_or(DisplayError::InvalidAddress { offset: 0 })?;
        let mut replaced = Span {
            start: first.start,
            end: end.max(first.end),
        };
        if replaced.start < allowed.start || replaced.end > allowed.end {
            return Err(DisplayError::InvalidAddress { offset: 0 });
        }
        let mut next = replaced.start;
        while next < replaced.end {
            let span = glyph_span(frame, next, ledger)?;
            replaced.end = replaced.end.max(span.end);
            if replaced.end > allowed.end {
                return Err(DisplayError::InvalidAddress { offset: 0 });
            }
            next = span.end;
        }
        Ok(Self { replaced, columns })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        datastream::{
            DisplayConfig, DisplayState,
            frame::{DbcsRole, Translated, UnicodeRole},
            limits::DisplayLimits,
        },
        screen::{limits::ScreenLimits, model::PublicContent},
        terminal_type::ScreenSize,
    };
    /// Synthetic physical occupation is independent of source object formats and public mutable state.
    fn state() -> DisplayState {
        DisplayState::new(
            DisplayConfig {
                ccsid: 1399,
                alternate: ScreenSize::Size24x80,
            },
            DisplayLimits::default(),
        )
        .unwrap()
    }
    /// Set a complete two-column pair while preserving metadata-only debug and the producer's explicit physical width.
    fn pair_at(frame: &mut Frame, at: usize, text: Translated, unicode: bool) {
        for (i, role) in [DbcsRole::Lead, DbcsRole::Trail].into_iter().enumerate() {
            let cell = &mut frame.cells[at + i];
            cell.host = 64;
            cell.translated = text;
            cell.dbcs = role;
            cell.unicode = if unicode {
                Some(if i == 0 {
                    UnicodeRole::Lead
                } else {
                    UnicodeRole::Trail
                })
            } else {
                None
            };
        }
    }
    /// Full scalar Two and genuine wire-unit Four share their exact span truth with the public projection, including row crossing.
    #[test]
    fn scalar_two_wire_four_and_public_projection_use_identical_complete_spans() {
        let mut s = state();
        pair_at(&mut s.frame, 79, Translated::Scalar('漢'), false);
        pair_at(&mut s.frame, 100, Translated::WireUnit(0xd840), true);
        pair_at(&mut s.frame, 102, Translated::WireUnit(0xdc0b), true);
        pair_at(&mut s.frame, 200, Translated::Scalar('𠀋'), true);
        for (at, start, end) in [
            (79, 79, 81),
            (80, 79, 81),
            (100, 100, 104),
            (101, 100, 104),
            (102, 100, 104),
            (103, 100, 104),
            (200, 200, 202),
            (201, 200, 202),
        ] {
            assert_eq!(
                glyph_span(&s.frame, at, &mut Ledger::new(s.limits, 0).unwrap()).unwrap(),
                Span { start, end }
            );
        }
        let screen = s
            .screen(&ScreenLimits::default())
            .unwrap()
            .snapshot(&ScreenLimits::default())
            .unwrap();
        assert!(matches!(
            screen.cells()[79].content,
            PublicContent::Glyph {
                columns: Columns::Two,
                ch: '漢'
            }
        ));
        assert!(matches!(
            screen.cells()[100].content,
            PublicContent::Glyph {
                columns: Columns::Four,
                ch: '𠀋'
            }
        ));
        assert!(matches!(
            screen.cells()[200].content,
            PublicContent::Glyph {
                columns: Columns::Two,
                ch: '𠀋'
            }
        ));
        for at in [80, 101, 102, 103, 201] {
            assert_eq!(screen.cells()[at].content, PublicContent::Trail);
        }
    }
    /// Replacement closes every touched glyph and refuses to cross an allowed field extent rather than dropping a neighboring half.
    #[test]
    fn replacement_is_nonmutating_and_closes_both_ends_inside_bounded_extent() {
        let mut s = state();
        pair_at(&mut s.frame, 79, Translated::Scalar('漢'), false);
        let before = s.frame.cells.clone();
        let plan = EditPlan::replacement(
            &s.frame,
            Span { start: 78, end: 84 },
            80,
            Columns::One,
            &mut Ledger::new(s.limits, 0).unwrap(),
        )
        .unwrap();
        assert_eq!(plan.replaced, Span { start: 79, end: 81 });
        let plan = EditPlan::replacement(
            &s.frame,
            Span { start: 78, end: 84 },
            78,
            Columns::Two,
            &mut Ledger::new(s.limits, 0).unwrap(),
        )
        .unwrap();
        assert_eq!(plan.replaced, Span { start: 78, end: 81 });
        assert!(s.frame.cells.iter().zip(before.iter()).all(|(a, b)| a == b));
        for allowed in [
            Span { start: 80, end: 84 },
            Span { start: 78, end: 80 },
            Span {
                start: 0,
                end: usize::MAX,
            },
        ] {
            assert!(
                EditPlan::replacement(
                    &s.frame,
                    allowed,
                    80,
                    Columns::One,
                    &mut Ledger::new(s.limits, 0).unwrap()
                )
                .is_err()
            );
        }
        assert_eq!(
            EditPlan::replacement(
                &s.frame,
                Span {
                    start: 0,
                    end: 1920
                },
                1919,
                Columns::Two,
                &mut Ledger::new(s.limits, 0).unwrap()
            )
            .unwrap_err(),
            DisplayError::InvalidAddress { offset: 0 }
        );
        assert_eq!(
            EditPlan::replacement(
                &s.frame,
                Span {
                    start: 0,
                    end: 1920
                },
                2,
                Columns::Four,
                &mut Ledger::new(s.limits, 0).unwrap()
            )
            .unwrap_err(),
            DisplayError::Encoding
        );
    }
    /// Broken role correspondence preserves independent cells, and position/budget bounds are fixed failures without payload.
    #[test]
    fn broken_pairs_and_resource_bounds_never_invent_a_span_or_expose_text() {
        let mut s = state();
        pair_at(&mut s.frame, 2, Translated::Scalar('秘'), false);
        s.frame.cells[3].translated = Translated::Scalar('密');
        let span = glyph_span(&s.frame, 3, &mut Ledger::new(s.limits, 0).unwrap()).unwrap();
        assert_eq!(span, Span { start: 3, end: 4 });
        assert!(!format!("{span:?}").contains("秘密"));
        for work in [0, 31, 32] {
            let limits = DisplayLimits {
                screen: ScreenLimits {
                    max_work: work,
                    ..Default::default()
                },
                ..Default::default()
            };
            assert_eq!(
                glyph_span(&s.frame, 3, &mut Ledger::new(limits, 0).unwrap()).is_ok(),
                work == 32
            );
        }
        assert!(glyph_span(&s.frame, usize::MAX, &mut Ledger::new(s.limits, 0).unwrap()).is_err());
        assert_eq!(
            glyph_span(&s.frame, 1919, &mut Ledger::new(s.limits, 0).unwrap()).unwrap(),
            Span {
                start: 1919,
                end: 1920
            }
        );
    }
}
