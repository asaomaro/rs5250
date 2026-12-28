//! Private physical state is the source of truth; public Screen is a bounded immutable projection.
//! NLS/Unicode overlays are added with their actual T6 producers, not unused placeholder state.
use super::{
    DisplayState,
    error::{DisplayError, DisplayResource as D},
    limits::{DisplayLimits, Ledger},
    selection::SelectionSet,
};
use crate::screen::{
    attributes::DisplayAttribute,
    field::FieldSpec,
    geometry::Geometry,
    grid::{GRID_PLACEMENTS, GridCell, GridPlane},
    model::NavigationState,
    window::WindowSet,
};

/// Unit roles describe physical occupation without storing surrogate values in the public scalar model.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum UnicodeRole {
    One,
    Lead,
    Trail,
    EncodedByte,
}
/// Explicit NLS boundaries are independent of SO/SI bytes and Unicode unit roles.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum NlsMarker {
    Begin,
    End,
}
/// Field-kind markers and current pair/shift occupation are closed native classes, not unvalidated plane bytes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DbcsRole {
    None,
    Lead,
    Trail,
    Broken,
    FieldOnly,
    FieldPure,
    FieldEither,
    FieldOpen,
    ShiftOut,
    ShiftIn,
}
/// Translation is irreversible for an unfinished pair; current display values cannot be reconstructed from host bytes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Translated {
    Scalar(char),
    WireUnit(u16),
}
/// A marker's host identity and effective display attribute are distinct protocol facts.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct PhysicalCell {
    pub(super) host: u8,
    pub(super) scrollbar: Option<crate::screen::scrollbar::ScrollbarGlyph>,
    pub(super) nls: Option<NlsMarker>,
    pub(super) dbcs: DbcsRole,
    pub(super) unicode: Option<UnicodeRole>,
    pub(super) translated: Translated,
    pub(super) input_mdt: bool,
    pub(super) field_attribute: bool,
    pub(super) marker: Option<DisplayAttribute>,
    pub(super) attribute: DisplayAttribute,
}
/// Retained metadata uses the screen owner's native type without duplicating field text.
#[derive(Clone, Copy)]
pub(super) struct FrameField {
    /// A standard field and GUI construct share one FFT declaration order (selection D5).
    pub(super) order: usize,
    pub(super) spec: FieldSpec,
    /// Entering an Either field with SO/SI is retained input state, not reconstructible from later host bytes (F50).
    pub(super) either_active: bool,
    /// Runtime field completion is retained independently of declarative FFW bits (native-display-input D9).
    pub(super) exit_ready: bool,
    /// The head's FCW 0x8680 governs all members, while a standalone field must cross a row (wrap-and-unicode F1).
    pub(super) word_wrap: bool,
    pub(super) pointer_aid: Option<std::num::NonZeroU8>,
    pub(super) highlight: Option<super::highlight::Highlight>,
}
/// Only controls currently implemented by WTD/orders are retained; complete keyboard handling is separate.
#[derive(Debug, Clone, Copy)]
pub(super) struct Controls {
    pub(super) write_address: usize,
    pub(super) cursor: usize,
    pub(super) highlight_focus: Option<super::highlight::Focus>,
    /// Vertical caret movement remembers its unadjusted physical column when the visible landing cell is a DBCS trail (20261115-native-display-input F77).
    pub(super) vertical_hint: Option<usize>,
    pub(super) ic: Option<usize>,
    pub(super) mc: Option<usize>,
    pub(super) message_row: usize,
    pub(super) row1_col0: bool,
    pub(super) cursor_move_input: bool,
    pub(super) pf_keys: [u8; 3],
    pub(super) keyboard_locked: bool,
    pub(super) keyboard_changed: bool,
    pub(super) unlock_pending: bool,
    pub(super) pending_cc2: u8,
    pub(super) home: usize,
    pub(super) insert_mode: bool,
    pub(super) pending_read: u8,
    pub(super) read_pending: bool,
    pub(super) read_imm: u8,
    pub(super) last_cc1: u8,
    pub(super) last_cc2: u8,
    pub(super) pending_aid: u8,
    pub(super) pending_aid_id: Option<super::effects::PendingAidId>,
    pub(super) pending_aid_first: Option<usize>,
    pub(super) message_waiting: bool,
    pub(super) error_mode: bool,
    /// Input/read global state is not reconstructed from the current FFW collection (native-display-input F7/D9).
    pub(super) master_mdt: bool,
    pub(super) field_exited: bool,
    pub(super) error_help: bool,
    /// A rejected AID during Sysreq temporarily releases the saved lock until Reset restores it.
    pub(super) error_during_sysreq: Option<bool>,
    /// WEC's private identifier survives message/Reset/save lifecycle independently (native-display-input D43).
    pub(super) error_text: super::control::ErrorText,
    /// WECW 1-based inclusive column range `(first, last)` while active; `None` for full-row WEC.
    pub(super) error_cols: Option<(u16, u16)>,
    pub(super) opcode: u8,
    pub(super) preprocessed: bool,
    pub(super) cleared: bool,
    pub(super) cleared_in_record: bool,
    pub(super) restored: bool,
}
impl Controls {
    /// Host snapshots retain AID byte codes but never a live input request identity.
    pub(super) fn set_pending_aid(&mut self, code: u8, id: Option<super::effects::PendingAidId>) {
        self.pending_aid = code;
        self.pending_aid_id = id;
        self.pending_aid_first = None;
    }
}
/// Detached host formats retain only their real table metadata, never a second copy of text.
pub(super) struct FormatTable {
    pub(super) fields: Box<[FrameField]>,
    /// Clearing an unfinished FFT chain retains its admission latch (continued-format F3).
    pub(super) continuation_orphaned: bool,
    pub(super) navigation: NavigationState,
    pub(super) cursor_move_input: bool,
}
impl FormatTable {
    /// Table arrays have no hidden capacity and fixed headers already belong to their enclosing owner.
    pub(super) fn bytes(&self, limits: &DisplayLimits) -> Result<usize, DisplayError> {
        limits.checked_product(D::RetainedBytes, self.fields.len(), size_of::<FrameField>())
    }
    /// A cumulative transaction reserves the entire actual table before copying its entries.
    pub(super) fn scratch(
        &self,
        limits: &DisplayLimits,
        ledger: &mut Ledger,
    ) -> Result<Self, DisplayError> {
        ledger.reserve(self.bytes(limits)?)?;
        ledger.screen.charge(
            crate::screen::error::ScreenResource::Work,
            self.fields.len(),
        )?;
        Ok(Self {
            fields: self.fields.to_vec().into_boxed_slice(),
            continuation_orphaned: self.continuation_orphaned,
            navigation: self.navigation,
            cursor_move_input: self.cursor_move_input,
        })
    }
}
/// Exact-length owned slices avoid retaining hidden spare capacity in physical state.
pub(super) struct Frame {
    pub(super) geometry: Geometry,
    pub(super) dirty: Option<(usize, usize)>,
    /// WEA segment state persists independently of NLS markers and survives clear commands (F50).
    pub(super) ext_nls_active: bool,
    pub(super) cells: Box<[PhysicalCell]>,
    /// Visited flat cells survive CU shrink without public projection; pending flat translation still reaches them (D33/D34).
    pub(super) inactive: Box<[PhysicalCell]>,
    pub(super) fields: Box<[FrameField]>,
    /// Clearing an unfinished FFT chain retains its admission latch (continued-format F3).
    pub(super) continuation_orphaned: bool,
    pub(super) grid: GridPlane,
    /// None borrows the source. Some(empty) is a deliberately blank visible plane (grid-snapshot D1).
    visible_grid: Option<GridPlane>,
    pub(super) windows: WindowSet,
    pub(super) selections: SelectionSet,
    pub(super) mouse: super::mouse::Mouse,
    pub(super) navigation: NavigationState,
    pub(super) row1_default: DisplayAttribute,
    pub(super) controls: Controls,
}
impl Frame {
    /// Both bounded slices are real private storage; only the active slice belongs to public geometry.
    pub(super) fn physical_len(&self) -> usize {
        self.cells.len() + self.inactive.len()
    }

    pub(super) fn grid_bytes(&self) -> usize {
        size_of_val(self.grid.cells()) + self.grid_view_bytes()
    }

    pub(super) fn window_bytes(&self) -> usize {
        size_of_val(&*self.windows.items)
    }

    /// Leave the intervening order for the scrollbar that a new selection may also register.
    pub(super) fn next_format_order(&self) -> Result<usize, DisplayError> {
        let standard = self.fields.last().map_or(0, |field| field.order);
        let selection = self.selections.fields.last().map_or(0, |field| field.order);
        let scrollbar = self
            .selections
            .scrollbars
            .last()
            .map_or(0, |field| field.order);
        standard
            .max(selection)
            .max(scrollbar)
            .checked_add(2)
            .ok_or(DisplayError::InvalidFrame)
    }

    pub(super) fn selection_bytes(&self) -> usize {
        self.selections.owned_bytes()
    }

    pub(super) fn grid_view_bytes(&self) -> usize {
        self.visible_grid
            .as_ref()
            .map_or(0, |grid| size_of_val(grid.cells()))
    }

    pub(super) fn visible_grid(&self) -> &[GridCell] {
        self.grid_view().cells()
    }

    fn grid_view(&self) -> &GridPlane {
        self.visible_grid.as_ref().unwrap_or(&self.grid)
    }

    /// Preserve what was visible before the first source edit in a candidate record.
    pub(super) fn preserve_grid_view(
        &mut self,
        limits: &DisplayLimits,
        ledger: &mut Ledger,
    ) -> Result<(), DisplayError> {
        if self.visible_grid.is_some() {
            return Ok(());
        }
        let visible = size_of_val(self.grid.cells());
        let total = limits.checked_add(D::RetainedBytes, visible, visible)?;
        ledger.check_retained_with_grid(self.physical_len(), self.fields.len(), total)?;
        ledger.reserve(visible)?;
        ledger.screen.charge(
            crate::screen::error::ScreenResource::Work,
            self.grid.cells().len(),
        )?;
        self.visible_grid = Some(self.grid.clone());
        ledger.set_grid(total);
        Ok(())
    }

    /// Completed remote processing exposes the source; a local restore can display its own plane.
    pub(super) fn recompose_grid(&mut self, ledger: &mut Ledger) {
        self.visible_grid = None;
        ledger.set_grid(self.grid_bytes());
    }

    pub(super) fn clear_grid_view(&mut self, ledger: &mut Ledger) {
        self.visible_grid = Some(GridPlane::default());
        ledger.set_grid(self.grid_bytes());
    }

    /// Snapshot restore has already reserved both owned grids for the target geometry.
    pub(super) fn replace_saved_grids(
        &mut self,
        grid: GridPlane,
        visible: Option<GridPlane>,
        ledger: &mut Ledger,
    ) {
        self.grid = grid;
        self.visible_grid = visible;
        ledger.set_grid(self.grid_bytes());
    }

    /// Recording a visible-area edit leaves the source grid available for the next host record.
    pub(super) fn erase_grid_view(
        &mut self,
        limits: &DisplayLimits,
        ledger: &mut Ledger,
        includes: impl Fn(usize) -> bool,
    ) -> Result<(), DisplayError> {
        use crate::screen::error::ScreenResource::Work;

        if self.visible_grid().is_empty() {
            return Ok(());
        }
        ledger.screen.charge(
            Work,
            limits.screen.checked_product(
                Work,
                self.visible_grid().len(),
                GRID_PLACEMENTS.len(),
            )?,
        )?;
        self.preserve_grid_view(limits, ledger)?;
        let visible = self
            .visible_grid
            .as_mut()
            .ok_or(DisplayError::InvalidFrame)?;
        visible.erase_visible(self.geometry, includes);
        ledger.set_grid(self.grid_bytes());
        Ok(())
    }

    /// Acknowledging WEC replaces only the saved presentation interval (grid snapshot D5).
    pub(super) fn restore_grid_region(
        &mut self,
        range: std::ops::Range<usize>,
        saved: &[(usize, GridCell)],
        limits: &DisplayLimits,
        ledger: &mut Ledger,
    ) -> Result<(), DisplayError> {
        use crate::screen::error::ScreenResource::Work;

        self.erase_grid_view(limits, ledger, |position| range.contains(&position))?;
        if saved.is_empty() {
            return Ok(());
        }
        let work = limits
            .screen
            .checked_product(Work, saved.len(), GRID_PLACEMENTS.len())?;
        ledger.screen.charge(Work, work)?;
        if self.visible_grid().is_empty() {
            let len = self.geometry.len();
            let bytes = limits.checked_product(D::WorkingBytes, len, size_of::<GridCell>())?;
            let total = limits.checked_add(D::RetainedBytes, self.grid_bytes(), bytes)?;
            ledger.check_retained_with_grid(self.physical_len(), self.fields.len(), total)?;
            ledger.reserve(bytes)?;
            ledger.screen.charge(Work, len)?;
            self.visible_grid = Some(GridPlane::new(len));
        }
        let visible = self
            .visible_grid
            .as_mut()
            .ok_or(DisplayError::InvalidFrame)?;
        for &(owner, cell) in saved {
            for (side, anchored) in GRID_PLACEMENTS {
                if let Some(stroke) = cell.get_stroke(side, anchored) {
                    visible.present_stroke(owner, side, Some(stroke), anchored);
                }
            }
        }
        ledger.set_grid(self.grid_bytes());
        Ok(())
    }

    /// SysReq restores the saved flat prefix using the current screen dimensions (grid snapshot D5).
    pub(super) fn restore_grid_view(
        &mut self,
        saved: GridPlane,
        previous: Geometry,
        limits: &DisplayLimits,
        ledger: &mut Ledger,
    ) -> Result<(), DisplayError> {
        use crate::screen::error::ScreenResource::Work;

        let current = self.geometry;
        let view = if current == previous {
            saved
        } else if saved.cells().is_empty()
            && (current.len() <= previous.len() || self.visible_grid().is_empty())
        {
            GridPlane::default()
        } else {
            let bytes =
                limits.checked_product(D::WorkingBytes, current.len(), size_of::<GridCell>())?;
            let total =
                limits.checked_add(D::RetainedBytes, size_of_val(self.grid.cells()), bytes)?;
            ledger.check_retained_with_grid(self.physical_len(), self.fields.len(), total)?;
            ledger.reserve(bytes)?;
            let prefix = previous.len().min(current.len());
            let tail = if current.len() > prefix {
                self.visible_grid()
            } else {
                &[]
            };
            let work = limits
                .screen
                .checked_add(Work, tail.len(), saved.cells().len())?;
            let work = limits
                .screen
                .checked_product(Work, work, GRID_PLACEMENTS.len())?;
            ledger
                .screen
                .charge(Work, limits.screen.checked_add(Work, work, current.len())?)?;
            let mut view = GridPlane::new(current.len());
            // Recovery can have a newly visited tail. Its visible positions still belong to the host.
            for (owner, cell) in tail.iter().enumerate() {
                view.replace_cell(
                    owner,
                    cell.select_visible(owner, current, |target| target >= prefix),
                );
            }
            for (owner, cell) in saved.cells().iter().enumerate() {
                for (side, anchored) in GRID_PLACEMENTS {
                    if let Some(stroke) = cell.get_stroke(side, anchored)
                        && let Some((destination, direction, fixed)) =
                            GridCell::rebase_presentation(side, anchored, owner, previous, current)
                    {
                        view.present_stroke(destination, direction, Some(stroke), fixed);
                    }
                }
            }
            view.release_if_empty();
            view
        };
        let total = limits.checked_add(
            D::RetainedBytes,
            size_of_val(self.grid.cells()),
            size_of_val(view.cells()),
        )?;
        ledger.check_retained_with_grid(self.physical_len(), self.fields.len(), total)?;
        self.visible_grid = Some(view);
        ledger.set_grid(total);
        Ok(())
    }
    /// Deferred translation may finish in a visited inactive tail after CU shrinks the logical plane.
    pub(super) fn physical(&self, at: usize) -> Result<PhysicalCell, DisplayError> {
        self.cells
            .get(at)
            .or_else(|| {
                at.checked_sub(self.cells.len())
                    .and_then(|tail| self.inactive.get(tail))
            })
            .copied()
            .ok_or(DisplayError::InvalidFrame)
    }
    /// A flat mutable lookup keeps inactive ownership private and never wraps into the active plane.
    pub(super) fn physical_mut(&mut self, at: usize) -> Result<&mut PhysicalCell, DisplayError> {
        let active = self.cells.len();
        if at < active {
            self.cells.get_mut(at)
        } else {
            at.checked_sub(active)
                .and_then(|tail| self.inactive.get_mut(tail))
        }
        .ok_or(DisplayError::InvalidFrame)
    }
    /// Preserve visited flat storage during size changes; previously unvisited cells have the actual initial Null value.
    pub(super) fn resize_flat(
        &mut self,
        geometry: Geometry,
        field_count: usize,
        limits: &DisplayLimits,
        ledger: &mut Ledger,
    ) -> Result<(), DisplayError> {
        if geometry == self.geometry {
            return Ok(());
        }
        let count = self.physical_len().max(geometry.len());
        // ACS keeps its grid at the same size and discards it on a size transition (grid F2/F4).
        ledger.check_retained_with_visuals(count, field_count, 0, 0, 0)?;
        ledger.reserve(limits.checked_product(
            D::WorkingBytes,
            count,
            size_of::<PhysicalCell>(),
        )?)?;
        ledger
            .screen
            .charge(crate::screen::error::ScreenResource::Work, count)?;
        let null = PhysicalCell {
            host: 0,
            scrollbar: None,
            nls: None,
            dbcs: DbcsRole::None,
            unicode: None,
            translated: Translated::WireUnit(0),
            input_mdt: false,
            field_attribute: false,
            marker: None,
            attribute: DisplayAttribute::default(),
        };
        let mut source = self.cells.iter().chain(self.inactive.iter()).copied();
        let mut active = Vec::with_capacity(geometry.len());
        for _ in 0..geometry.len() {
            active.push(source.next().unwrap_or(null));
        }
        let tail_count = count - geometry.len();
        let mut inactive = Vec::with_capacity(tail_count);
        for _ in 0..tail_count {
            inactive.push(source.next().unwrap_or(null));
        }
        self.cells = active.into_boxed_slice();
        self.inactive = inactive.into_boxed_slice();
        self.geometry = geometry;
        self.grid = GridPlane::default();
        self.visible_grid = None;
        self.windows = WindowSet::default();
        self.selections = SelectionSet::default();
        ledger.set_grid(0);
        ledger.set_windows(0);
        ledger.set_selections(0);
        Ok(())
    }
    /// Reserve the entire scratch owner and all clone work before duplicating private arrays.
    pub(super) fn scratch(
        &self,
        limits: &DisplayLimits,
        ledger: &mut Ledger,
    ) -> Result<Self, DisplayError> {
        ledger.reserve(size_of::<DisplayState>())?;
        self.scratch_contents(limits, ledger)
    }
    /// A standalone canonical save clone owns a Frame header, unlike a nested inline Sysreq snapshot or a whole transaction.
    pub(super) fn scratch_standalone(
        &self,
        limits: &DisplayLimits,
        ledger: &mut Ledger,
    ) -> Result<Self, DisplayError> {
        ledger.reserve(size_of::<Self>())?;
        self.scratch_contents(limits, ledger)
    }
    /// Fixed snapshot headers live inline in Aux; count all separately owned arrays here.
    pub(super) fn arrays_bytes(&self, limits: &DisplayLimits) -> Result<usize, DisplayError> {
        self.bytes_with_visuals(
            self.grid_bytes(),
            self.window_bytes(),
            self.selection_bytes(),
            limits,
        )
    }

    pub(super) fn sysreq_arrays_bytes(
        &self,
        limits: &DisplayLimits,
    ) -> Result<usize, DisplayError> {
        self.bytes_with_visuals(size_of_val(self.visible_grid()), 0, 0, limits)
    }

    fn bytes_with_visuals(
        &self,
        grid: usize,
        windows: usize,
        selections: usize,
        limits: &DisplayLimits,
    ) -> Result<usize, DisplayError> {
        let cells = limits.checked_product(
            D::RetainedBytes,
            self.physical_len(),
            size_of::<PhysicalCell>(),
        )?;
        let arrays = limits.checked_add(
            D::RetainedBytes,
            cells,
            limits.checked_product(D::RetainedBytes, self.fields.len(), size_of::<FrameField>())?,
        )?;
        let visuals = limits.checked_add(D::RetainedBytes, grid, windows)?;
        let visuals = limits.checked_add(D::RetainedBytes, visuals, selections)?;
        limits.checked_add(D::RetainedBytes, arrays, visuals)
    }
    /// Copy a real nested frame without charging a second DisplayState header.
    pub(super) fn scratch_contents(
        &self,
        limits: &DisplayLimits,
        ledger: &mut Ledger,
    ) -> Result<Self, DisplayError> {
        self.copy_contents(
            &self.grid,
            self.visible_grid.as_ref(),
            Some(&self.windows),
            Some(&self.selections),
            limits,
            ledger,
        )
    }

    /// The earlier source is unnecessary during SysReq. Only its presentation belongs to the snapshot.
    pub(super) fn copy_for_sysreq(
        &self,
        limits: &DisplayLimits,
        ledger: &mut Ledger,
    ) -> Result<Self, DisplayError> {
        self.copy_contents(self.grid_view(), None, None, None, limits, ledger)
    }

    fn copy_contents(
        &self,
        grid: &GridPlane,
        visible_grid: Option<&GridPlane>,
        windows: Option<&WindowSet>,
        selections: Option<&SelectionSet>,
        limits: &DisplayLimits,
        ledger: &mut Ledger,
    ) -> Result<Self, DisplayError> {
        let grid_bytes = limits.checked_add(
            D::RetainedBytes,
            size_of_val(grid.cells()),
            visible_grid.map_or(0, |view| size_of_val(view.cells())),
        )?;
        let window_bytes = windows.map_or(0, |set| size_of_val(&*set.items));
        let selection_bytes = selections.map_or(0, SelectionSet::owned_bytes);
        ledger.reserve(self.bytes_with_visuals(
            grid_bytes,
            window_bytes,
            selection_bytes,
            limits,
        )?)?;
        ledger.screen.charge(
            crate::screen::error::ScreenResource::Work,
            self.physical_len()
                .checked_add(self.fields.len())
                .and_then(|count| count.checked_add(grid.cells().len()))
                .and_then(|count| {
                    count.checked_add(visible_grid.map_or(0, |view| view.cells().len()))
                })
                .and_then(|count| count.checked_add(windows.map_or(0, |set| set.items.len())))
                .and_then(|count| count.checked_add(selections.map_or(0, SelectionSet::copy_work)))
                .ok_or(DisplayError::InvalidFrame)?,
        )?;
        Ok(Self {
            geometry: self.geometry,
            dirty: self.dirty,
            ext_nls_active: self.ext_nls_active,
            cells: self.cells.to_vec().into_boxed_slice(),
            inactive: self.inactive.to_vec().into_boxed_slice(),
            fields: self.fields.to_vec().into_boxed_slice(),
            continuation_orphaned: self.continuation_orphaned,
            grid: grid.clone(),
            visible_grid: visible_grid.cloned(),
            windows: windows.cloned().unwrap_or_default(),
            selections: selections.cloned().unwrap_or_default(),
            mouse: self.mouse,
            navigation: self.navigation,
            row1_default: self.row1_default,
            controls: self.controls,
        })
    }
    /// Moving the current PS table preserves DS alias identity without allocating another copy.
    pub(super) fn take_format(&mut self) -> FormatTable {
        FormatTable {
            fields: std::mem::replace(&mut self.fields, Box::new([])),
            continuation_orphaned: std::mem::take(&mut self.continuation_orphaned),
            navigation: self.navigation,
            cursor_move_input: self.controls.cursor_move_input,
        }
    }
    /// Rebinding PS changes only table-owned metadata, never unrelated DS runtime.
    pub(super) fn put_format(&mut self, table: FormatTable) {
        self.fields = table.fields;
        self.continuation_orphaned = table.continuation_orphaned;
        self.navigation = table.navigation;
        self.controls.cursor_move_input = table.cursor_move_input;
    }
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
                scrollbar: None,
                unicode: None,
                nls: None,
                dbcs: DbcsRole::None,
                translated: Translated::WireUnit(0),
                input_mdt: false,
                field_attribute: false,
                marker: None,
                attribute: row1_default
            };
            geometry.len()
        ]
        .into_boxed_slice();
        Ok(Self {
            geometry,
            dirty: None,
            ext_nls_active: false,
            cells,
            inactive: Box::new([]),
            fields: Box::new([]),
            continuation_orphaned: false,
            grid: GridPlane::default(),
            visible_grid: None,
            windows: WindowSet::default(),
            selections: SelectionSet::default(),
            mouse: super::mouse::Mouse::default(),
            navigation: NavigationState::default(),
            row1_default,
            controls: Controls {
                write_address: 0,
                cursor: 0,
                highlight_focus: None,
                vertical_hint: None,
                ic: None,
                mc: None,
                message_row: 24,
                row1_col0: false,
                cursor_move_input: false,
                pf_keys: [0; 3],
                keyboard_locked: false,
                keyboard_changed: false,
                unlock_pending: false,
                pending_cc2: 0,
                home: 0,
                insert_mode: false,
                pending_read: 0,
                read_pending: false,
                read_imm: 0,
                last_cc1: 0,
                last_cc2: 0,
                pending_aid: 0,
                pending_aid_id: None,
                pending_aid_first: None,
                message_waiting: false,
                error_mode: false,
                master_mdt: false,
                field_exited: false,
                error_help: false,
                error_during_sysreq: None,
                error_text: super::control::ErrorText::default(),
                error_cols: None,
                opcode: 0,
                preprocessed: false,
                cleared: false,
                cleared_in_record: false,
                restored: false,
            },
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
