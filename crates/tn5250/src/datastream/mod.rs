//! Private native display ownership; atomic record application and cooperative message acknowledgement share one ledger.
//! No socket, callbacks, environment or GUI access occurs here.
pub mod apply;
mod commands;
mod continued;
mod control;
#[cfg(test)]
mod control_tests;
pub mod effects;
pub mod error;
mod field;
mod frame;
mod grid;
mod highlight;
pub mod input;
pub mod limits;
mod mouse;
mod paint;
mod projection;
pub mod query_reply;
mod reply;
mod saved;
mod scrollbar;
mod selection;
mod structured;
mod text;
mod text_tables;
#[cfg(test)]
mod text_tests;
mod transaction;
mod unicode_width;
mod window;
mod write;
use crate::{
    screen::{limits::ScreenLimits, model::Screen},
    terminal_type::ScreenSize,
};
use error::{DisplayError, DisplayResource};
use frame::Frame;
use limits::{DisplayLimits, Ledger, screen_min};

/// Encoding and alternate geometry are explicit configuration, independent of initial normal geometry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayConfig {
    pub ccsid: u32,
    pub alternate: ScreenSize,
}
/// Private physical owner; bounded public outputs cannot expose or mutate host bytes/message tapes.
pub struct DisplayState {
    config: DisplayConfig,
    limits: DisplayLimits,
    frame: Frame,
    aux: transaction::Aux,
    pending: Option<apply::Pending>,
    // Saved screen state can restore old key bytes, but never rewinds local input identities.
    input_sequence: u64,
    pointer_interval: std::time::Duration,
}
impl std::fmt::Debug for DisplayState {
    /// Body and host bytes never participate in automatic diagnostics.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DisplayState")
            .field("geometry", &self.frame.geometry)
            .field("fields", &self.frame.fields.len())
            .field("row1_default", &self.frame.row1_default)
            .field("controls", &self.frame.controls)
            .finish()
    }
}
impl DisplayState {
    /// Expose fixed keyboard metadata at the same committed point as screen(), without reading field content.
    pub fn input_status(&self) -> input::InputStatus {
        input::InputStatus::from_frame(&self.frame, self.aux.sysreq.is_some())
    }
    /// Count each live retained owner once; caller-owned results never become hidden state.
    fn owned_bytes(&self) -> Result<usize, DisplayError> {
        let mut bytes = frame::retained_bytes(
            &self.limits,
            self.frame.physical_len(),
            self.frame.fields.len(),
        )?;
        bytes = self.limits.checked_add(
            DisplayResource::RetainedBytes,
            bytes,
            self.frame.grid_bytes(),
        )?;
        bytes = self.limits.checked_add(
            DisplayResource::RetainedBytes,
            bytes,
            self.frame.window_bytes(),
        )?;
        bytes = self.limits.checked_add(
            DisplayResource::RetainedBytes,
            bytes,
            self.frame.selection_bytes(),
        )?;
        bytes = self.limits.checked_add(
            DisplayResource::RetainedBytes,
            bytes,
            self.aux.bytes(&self.limits)?,
        )?;
        if let Some(pending) = &self.pending {
            bytes = self.limits.checked_add(
                DisplayResource::RetainedBytes,
                bytes,
                pending
                    .tape
                    .len()
                    .checked_add(pending.partial.as_ref().map_or(0, |body| body.len()))
                    .ok_or(DisplayError::InvalidFrame)?,
            )?;
        }
        Ok(bytes)
    }
    /// Create bounded normal geometry with actual initial all-zero host state, not an implicit CLEAR.
    pub fn new(config: DisplayConfig, limits: DisplayLimits) -> Result<Self, DisplayError> {
        if !text_tables::supports(config.ccsid) {
            return Err(DisplayError::Encoding);
        }
        ts5250_ebcdic::codec_for_ccsid(config.ccsid).map_err(|_| DisplayError::Encoding)?;
        let mut ledger = Ledger::new(limits, 0)?;
        let frame = Frame::new(&limits, &mut ledger)?;
        Ok(Self {
            config,
            limits,
            frame,
            aux: transaction::Aux::default(),
            pending: None,
            input_sequence: 0,
            pointer_interval: mouse::DOUBLE_CLICK_INTERVAL,
        })
    }
    /// Publish an immutable screen under the owner's and caller's minimum screen limits.
    pub fn screen(&self, caller: &ScreenLimits) -> Result<Screen, DisplayError> {
        let mut limits = self.limits;
        limits.screen = screen_min(limits.screen, *caller);
        let retained = self.owned_bytes()?;
        self.limits
            .check(DisplayResource::RetainedBytes, retained)?;
        let mut ledger = Ledger::new(limits, retained)?;
        projection::project(&self.frame, &self.aux, &limits, &mut ledger)
    }
}

#[cfg(test)]
mod window_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::{
        attributes::DisplayAttribute,
        error::{ScreenError, ScreenResource as R},
        field::{ContinuedSegment, DbcsType, Ffw, FieldSpec, Progression},
        model::PublicContent,
    };
    use frame::{FrameField, PhysicalCell};

    /// Synthetic private input tests projection without making a raw mutation API part of the product.
    fn config(ccsid: u32) -> DisplayConfig {
        DisplayConfig {
            ccsid,
            alternate: ScreenSize::Size24x80,
        }
    }

    /// Exact retained and simultaneous old-state/output ownership are checked before allocation.
    #[test]
    fn retained_and_working_exact_bounds_account_each_owner_once() {
        let base = DisplayLimits::default();
        let retained = frame::retained_bytes(&base, 1920, 0).unwrap();
        let projection = size_of::<Screen>()
            + 1920 * (size_of::<crate::screen::model::CellSpec>() + size_of::<bool>());
        let exact = DisplayLimits {
            max_retained_bytes: retained,
            max_working_bytes: retained + projection,
            ..base
        };
        let state = DisplayState::new(config(37), exact).unwrap();
        assert!(state.screen(&base.screen).is_ok());
        assert!(matches!(
            DisplayState::new(
                config(37),
                DisplayLimits {
                    max_retained_bytes: retained - 1,
                    ..exact
                }
            ),
            Err(DisplayError::Limit {
                resource: DisplayResource::RetainedBytes,
                ..
            })
        ));
        assert!(matches!(
            DisplayState::new(
                config(37),
                DisplayLimits {
                    max_working_bytes: retained - 1,
                    ..exact
                }
            ),
            Err(DisplayError::Limit {
                resource: DisplayResource::WorkingBytes,
                ..
            })
        ));
        let state = DisplayState::new(
            config(37),
            DisplayLimits {
                max_working_bytes: retained + projection - 1,
                ..exact
            },
        )
        .unwrap();
        assert!(matches!(
            state.screen(&base.screen),
            Err(DisplayError::Limit {
                resource: DisplayResource::WorkingBytes,
                ..
            })
        ));
        let exact_ctor = DisplayLimits {
            max_working_bytes: retained,
            ..base
        };
        assert!(DisplayState::new(config(37), exact_ctor).is_ok());
        assert_eq!(state.frame.cells.len(), 1920);
        assert_eq!(state.frame.fields.len(), 0);
    }

    /// The private translated owner is exercised through real runs rather than by mutating host bytes alone.
    #[test]
    fn physical_projection_preserves_host_bytes_and_translated_shift_structure() {
        let limits = DisplayLimits::default();
        for ccsid in [37, 939, 1399] {
            let mut state = DisplayState::new(config(ccsid), limits).unwrap();
            let record = crate::protocol::gds::build_record(
                2,
                &[4, 17, 0, 0, 14, 15, 193],
                crate::protocol::gds::RecordOptions::default(),
            )
            .unwrap();
            let screen = state.apply_record(&record).unwrap().screen;
            let public = screen.snapshot(&limits.screen).unwrap();
            assert_eq!(public.cells()[0].content, PublicContent::ShiftOut);
            assert_eq!(public.cells()[1].content, PublicContent::ShiftIn);
            assert!(matches!(
                public.cells()[2].content,
                PublicContent::Glyph { ch: 'A', .. }
            ));
            assert_eq!(state.frame.cells[2].host, 193);
            assert!(!format!("{state:?}").contains("193"));
        }
        let mut state = DisplayState::new(config(37), limits).unwrap();
        state.frame.cells[0].marker = Some(DisplayAttribute::new(0x27).unwrap());
        assert!(matches!(
            state.screen(&limits.screen),
            Err(DisplayError::InvalidFrame)
        ));
        state.frame.cells[0].host = 0x27;
        state.frame.cells[0].attribute = DisplayAttribute::new(0x27).unwrap();
        let p = state
            .screen(&limits.screen)
            .unwrap()
            .snapshot(&limits.screen)
            .unwrap();
        assert_eq!(p.cells()[0].content, PublicContent::Blank);
    }

    /// Shared work includes projection count/emit and the screen constructor; input text/raw is charged only once.
    #[test]
    fn projection_work_is_cumulative_and_input_costs_are_not_double_charged() {
        let base = DisplayLimits::default();
        let limits = DisplayLimits {
            screen: ScreenLimits {
                max_work: 9600,
                max_raw_bytes: 1920,
                max_text_bytes: 1920,
                ..base.screen
            },
            ..base
        };
        let state = DisplayState::new(config(37), limits).unwrap();
        assert!(state.screen(&limits.screen).is_ok());
        assert!(matches!(
            state.screen(&ScreenLimits {
                max_work: 9599,
                ..limits.screen
            }),
            Err(DisplayError::Screen(ScreenError::Limit {
                resource: R::Work,
                ..
            }))
        ));
        assert!(state.screen(&limits.screen).is_ok());
        let mut state = state;
        state.frame.fields = vec![FrameField {
            order: 0,
            either_active: false,
            exit_ready: false,
            word_wrap: false,
            pointer_aid: None,
            highlight: None,
            spec: FieldSpec {
                start: 0,
                len: 1,
                input_len: 1,
                ffw: Ffw::new(0),
                attribute: DisplayAttribute::new(0x27).unwrap(),
                dbcs: DbcsType::None,
                continued: ContinuedSegment::None,
                progress: Progression::To(255),
                unicode: None,
                max_return_bytes: None,
                self_check: None,
            },
        }]
        .into_boxed_slice();
        state.limits.screen.max_work = 9606;
        assert!(state.screen(&state.limits.screen).is_ok());
        assert!(matches!(
            state.screen(&ScreenLimits {
                max_work: 9605,
                ..state.limits.screen
            }),
            Err(DisplayError::Screen(ScreenError::Limit {
                resource: R::Work,
                ..
            }))
        ));
        // Private field state also owns Either activation; its size is accounted as FrameField, not public metadata.
        assert!(size_of::<PhysicalCell>() > 0);
    }

    /// Allocation ledgers check arithmetic and never refund a successful reservation after an unrelated failure.
    #[test]
    fn ledger_overflow_and_failed_reservations_are_atomic() {
        let limits = DisplayLimits {
            max_working_bytes: usize::MAX,
            ..DisplayLimits::default()
        };
        let mut ledger = Ledger::new(limits, usize::MAX - 1).unwrap();
        ledger.reserve(1).unwrap();
        assert!(ledger.reserve(1).is_err());
        assert!(ledger.reserve(0).is_ok());
        let mut ledger = Ledger::new(
            DisplayLimits {
                max_working_bytes: 5,
                ..limits
            },
            2,
        )
        .unwrap();
        assert!(ledger.reserve(4).is_err());
        assert!(ledger.reserve(3).is_ok());
        assert!(ledger.reserve(1).is_err());
        assert!(frame::retained_bytes(&limits, usize::MAX, 1).is_err());
    }
}
