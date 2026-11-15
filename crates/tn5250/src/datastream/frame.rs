//! Private physical state is the source of truth; public Screen is a bounded immutable projection.
//! NLS/Unicode overlays are added with their actual T6 producers, not unused placeholder state.
use super::{
    DisplayState,
    error::{DisplayError, DisplayResource as D},
    limits::{DisplayLimits, Ledger},
};
use crate::screen::{
    attributes::DisplayAttribute, field::FieldSpec, geometry::Geometry, model::NavigationState,
};

/// A marker's host identity and effective display attribute are distinct protocol facts.
#[derive(Clone, Copy)]
pub(super) struct PhysicalCell {
    pub(super) host: u8,
    pub(super) marker: Option<DisplayAttribute>,
    pub(super) attribute: DisplayAttribute,
}
/// Retained metadata uses the screen owner's native type without duplicating field text.
#[derive(Clone, Copy)]
pub(super) struct FrameField {
    pub(super) spec: FieldSpec,
}
/// Exact-length owned slices avoid retaining hidden spare capacity in physical state.
pub(super) struct Frame {
    pub(super) geometry: Geometry,
    pub(super) cells: Box<[PhysicalCell]>,
    pub(super) fields: Box<[FrameField]>,
    pub(super) navigation: NavigationState,
    pub(super) row1_default: DisplayAttribute,
}
impl Frame {
    /// Constructor observations are all-zero planes, not the different explicit CLEAR result (D11).
    pub(super) fn new(limits: &DisplayLimits, ledger: &mut Ledger) -> Result<Self, DisplayError> {
        let geometry = Geometry::new(24, 80, &limits.screen)?;
        limits.screen.check(
            crate::screen::error::ScreenResource::RawBytes,
            geometry.len(),
        )?;
        limits.screen.check(
            crate::screen::error::ScreenResource::TextBytes,
            geometry.len(),
        )?;
        let retained = retained_bytes(limits, geometry.len(), 0)?;
        limits.check(D::RetainedBytes, retained)?;
        // Initial PhysicalCell storage and the fixed DisplayState header are reserved as one ownership set.
        ledger.reserve(retained)?;
        ledger
            .screen
            .charge(crate::screen::error::ScreenResource::Work, geometry.len())?;
        let row1_default = DisplayAttribute::default();
        let cells = vec![
            PhysicalCell {
                host: 0,
                marker: None,
                attribute: row1_default
            };
            geometry.len()
        ]
        .into_boxed_slice();
        Ok(Self {
            geometry,
            cells,
            fields: Box::new([]),
            navigation: NavigationState::default(),
            row1_default,
        })
    }
}
/// Logical retained formula includes the owner header once, plus each live array's exact length.
pub(super) fn retained_bytes(
    limits: &DisplayLimits,
    cells: usize,
    fields: usize,
) -> Result<usize, DisplayError> {
    let physical = limits.checked_product(D::RetainedBytes, cells, size_of::<PhysicalCell>())?;
    let field = limits.checked_product(D::RetainedBytes, fields, size_of::<FrameField>())?;
    let arrays = limits.checked_add(D::RetainedBytes, physical, field)?;
    limits.checked_add(D::RetainedBytes, size_of::<DisplayState>(), arrays)
}
