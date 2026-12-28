//! Native screen ownership separates host bytes, Unicode scalars and physical columns.
//! 20261115-native-screen-model D2/D4: hidden sources form a union before publication.
//! 20261115-native-display-datastream D3/D5: close that union over every physical glyph/Trail span.
use super::{
    attributes::DisplayAttribute,
    error::{ScreenError, ScreenResource as R},
    field::FieldSpec,
    geometry::Geometry,
    grid::{GRID_PLACEMENTS, GridCell, GridDirection, GridEdge},
    limits::{Budget, ScreenLimits},
    scrollbar::{ScreenScrollbar, ScrollbarCell, ScrollbarGlyph, ScrollbarPart},
    selection::{ScreenSelection, SelectionFocus, SelectionView},
    window::{Window, WindowSet},
};
use crate::protocol::constants::{control_data_text, is_control_data};
use std::fmt;

/// Physical occupancy is supplied by the producer, never guessed from Unicode width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Columns {
    One,
    Two,
    Four,
}
impl Columns {
    /// Return physical occupancy without inferring width from the semantic scalar (20261115-native-display-datastream D3).
    pub const fn count(self) -> usize {
        match self {
            Self::One => 1,
            Self::Two => 2,
            Self::Four => 4,
        }
    }
}

/// A tiny owned input value preserves unknown host encodings without exposing them in diagnostics.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct RawGlyph {
    bytes: [u8; 4],
    len: u8,
    scrollbar: Option<ScrollbarGlyph>,
}
impl RawGlyph {
    /// Reject invalid sizes before copying; every valid glyph carries one to four host bytes.
    pub fn new(bytes: &[u8]) -> Result<Self, ScreenError> {
        if bytes.is_empty() || bytes.len() > 4 {
            return Err(ScreenError::InvalidModel);
        }
        let mut stored = [0; 4];
        stored[..bytes.len()].copy_from_slice(bytes);
        Ok(Self {
            bytes: stored,
            len: bytes.len() as u8,
            scrollbar: None,
        })
    }
    pub(crate) fn with_scrollbar(mut self, scrollbar: Option<ScrollbarGlyph>) -> Self {
        self.scrollbar = scrollbar;
        self
    }
    /// Inspect only the logical byte cost; the owned Screen has no public raw getter.
    pub const fn len(&self) -> usize {
        self.len as usize
    }
    /// Construction excludes empty host encodings.
    pub const fn is_empty(&self) -> bool {
        false
    }
}
impl fmt::Debug for RawGlyph {
    /// Debug must not turn an input byte sequence into an accidental trace.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RawGlyph").field("len", &self.len).finish()
    }
}

/// Typed structures avoid embedding host controls or continuation sentinels in semantic strings.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CellContent {
    Null,
    Glyph {
        ch: char,
        columns: Columns,
        raw: RawGlyph,
    },
    Trail,
    Attribute,
    ShiftOut,
    ShiftIn,
    Control(u8),
}
impl fmt::Debug for CellContent {
    /// Show structural metadata only; even visible input characters can later belong to hidden fields.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Glyph { columns, raw, .. } => f
                .debug_struct("Glyph")
                .field("columns", columns)
                .field("raw", raw)
                .finish(),
            Self::Null => f.write_str("Null"),
            Self::Trail => f.write_str("Trail"),
            Self::Attribute => f.write_str("Attribute"),
            Self::ShiftOut => f.write_str("ShiftOut"),
            Self::ShiftIn => f.write_str("ShiftIn"),
            Self::Control(_) => f.write_str("Control"),
        }
    }
}

/// Construction metadata may be copied by a caller but cannot mutate an accepted screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellSpec {
    pub content: CellContent,
    pub attribute: DisplayAttribute,
}

/// Public content is already masked and contains no host bytes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PublicContent {
    Blank,
    Null,
    Glyph { ch: char, columns: Columns },
    Trail,
    Attribute,
    ShiftOut,
    ShiftIn,
    Control(u8),
}
impl fmt::Debug for PublicContent {
    /// Public getters permit characters; automatic diagnostics deliberately do not copy them.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Glyph { columns, .. } => {
                f.debug_struct("Glyph").field("columns", columns).finish()
            }
            Self::Blank => f.write_str("Blank"),
            Self::Null => f.write_str("Null"),
            Self::Trail => f.write_str("Trail"),
            Self::Attribute => f.write_str("Attribute"),
            Self::ShiftOut => f.write_str("ShiftOut"),
            Self::ShiftIn => f.write_str("ShiftIn"),
            Self::Control(_) => f.write_str("Control"),
        }
    }
}
impl PublicContent {
    /// A screen's masked scalar for text extraction. A continuation cell adds no scalar.
    pub const fn semantic(self) -> Option<char> {
        match self {
            Self::Glyph { ch, .. } => Some(ch),
            Self::Trail => None,
            Self::Control(0x1c) => Some('*'),
            Self::Control(0x1e) => Some(';'),
            Self::Control(byte) => Some(control_data_text(byte)),
            _ => Some(' '),
        }
    }
}

/// A snapshot cell retains layout metadata after hidden content has become Blank.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PublicCell {
    pub content: PublicContent,
    pub attribute: DisplayAttribute,
}

/// Navigation state can survive field-table clearing; field definitions cannot reconstruct it (D8).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct NavigationState {
    pub cursor_progress: bool,
}

/// An owned publication has no raw-bearing member and no mutable connection to the source screen.
pub struct PublicScreen {
    geometry: Geometry,
    navigation: NavigationState,
    cells: Vec<PublicCell>,
    fields: Vec<FieldSpec>,
    grid: Box<[GridCell]>,
    windows: WindowSet,
    selections: SelectionView,
    message_row: u8,
    error_cols: Option<(u16, u16)>,
    has_mouse_definitions: bool,
    cleared: bool,
    restored: bool,
}
impl PublicScreen {
    /// Geometry continues to describe physical cells rather than scalar or UTF8 length.
    pub const fn geometry(&self) -> Geometry {
        self.geometry
    }
    /// Preserve native navigation state without reconstructing it from the remaining fields.
    pub const fn navigation(&self) -> NavigationState {
        self.navigation
    }
    /// Expose only the already-masked raw-free cell sequence.
    pub fn cells(&self) -> &[PublicCell] {
        &self.cells
    }
    /// Field metadata contains no duplicated content or host bytes.
    pub fn fields(&self) -> &[FieldSpec] {
        &self.fields
    }

    /// Empty when clear, otherwise one entry per physical cell in row-major order.
    pub fn grid(&self) -> &[GridCell] {
        &self.grid
    }

    /// Visible DDS strokes and GUI edges, including coincident edges with independent styles.
    pub fn grid_edges(&self) -> impl Iterator<Item = GridEdge> + '_ {
        self.grid.iter().enumerate().flat_map(move |(owner, cell)| {
            let strokes = GRID_PLACEMENTS
                .into_iter()
                .filter_map(move |(side, anchored)| {
                    cell.get_stroke(side, anchored).map(|stroke| {
                        let target = GridCell::displayed_at(side, anchored, owner, self.geometry);
                        // A DDS bottom/right edge at the following cell draws on its near boundary.
                        let side = match (side, target != owner) {
                            (GridDirection::Bottom, true) => GridDirection::Top,
                            (GridDirection::Right, true) => GridDirection::Left,
                            _ => side,
                        };
                        GridEdge {
                            cell: target,
                            side,
                            stroke: Some(stroke),
                        }
                    })
                });
            let buttons = GRID_PLACEMENTS[..4].iter().filter_map(move |&(side, _)| {
                cell.button_edge(side).then_some(GridEdge {
                    cell: owner,
                    side,
                    stroke: None,
                })
            });
            strokes.chain(buttons)
        })
    }

    /// Declared windows in creation order, with labels referring to the masked cell sequence.
    pub fn windows(&self) -> &[Window] {
        &self.windows.items
    }

    /// Index of the current window, even after its cursor restriction has been lifted.
    pub const fn active_window(&self) -> Option<usize> {
        self.windows.active
    }

    /// Selection fields share the same physical cells as this publication.
    pub fn selections(&self) -> &[ScreenSelection] {
        &self.selections.fields
    }

    /// Standalone scrollbars follow their declaration order.
    pub fn scrollbars(&self) -> &[super::scrollbar::ScreenScrollbar] {
        &self.selections.scrollbars
    }

    /// Current focus indexes the public field and choice lists.
    pub const fn selection_focus(&self) -> Option<SelectionFocus> {
        self.selections.focus
    }

    /// 1-based SOH message row configured on this screen.
    pub const fn message_row(&self) -> u8 {
        self.message_row
    }

    /// 1-based inclusive WECW column range `(first, last)` when active.
    pub const fn error_cols(&self) -> Option<(u16, u16)> {
        self.error_cols
    }

    /// Whether the host currently has any programmable mouse event definitions registered.
    pub const fn has_mouse_definitions(&self) -> bool {
        self.has_mouse_definitions
    }

    /// Whether the last display write included Clear Unit or Clear Unit Alternate.
    pub const fn cleared(&self) -> bool {
        self.cleared
    }

    /// Whether the last display write was a Restore Screen command.
    pub const fn restored(&self) -> bool {
        self.restored
    }
}
impl fmt::Debug for PublicScreen {
    /// Counts are useful diagnostics; the entire visible body is intentionally omitted.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PublicScreen")
            .field("geometry", &self.geometry)
            .field("cells", &self.cells.len())
            .field("fields", &self.fields.len())
            .finish()
    }
}

/// Validated private storage is immutable; every public content path uses PublicWalker.
pub struct Screen {
    geometry: Geometry,
    navigation: NavigationState,
    cells: Vec<CellSpec>,
    fields: Vec<FieldSpec>,
    hidden: Vec<bool>,
    grid: Box<[GridCell]>,
    windows: WindowSet,
    selections: SelectionView,
    message_row: u8,
    error_cols: Option<(u16, u16)>,
    has_mouse_definitions: bool,
    cleared: bool,
    restored: bool,
}
impl fmt::Debug for Screen {
    /// Hidden host data must not escape merely because an owner logs its screen object.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Screen")
            .field("geometry", &self.geometry)
            .field("cells", &self.cells.len())
            .field("fields", &self.fields.len())
            .finish()
    }
}
impl Screen {
    /// Borrow-preflight all shape and cumulative costs before allocating the privacy cache.
    pub fn new(
        geometry: Geometry,
        cells: Vec<CellSpec>,
        fields: Vec<FieldSpec>,
        navigation: NavigationState,
        limits: &ScreenLimits,
    ) -> Result<Self, ScreenError> {
        let mut budget = Budget::new(*limits);
        Self::with_budget(geometry, cells, fields, navigation, limits, &mut budget)
    }
    /// Datastream projection shares cumulative Work; failed construction commits no partial counter changes.
    pub(crate) fn with_budget(
        geometry: Geometry,
        cells: Vec<CellSpec>,
        fields: Vec<FieldSpec>,
        navigation: NavigationState,
        limits: &ScreenLimits,
        shared: &mut Budget,
    ) -> Result<Self, ScreenError> {
        Self::with_budget_masks(
            geometry,
            cells,
            fields,
            navigation,
            limits,
            shared,
            std::iter::empty(),
        )
    }
    /// Borrowed additional declaration masks share the cache and span closure with ordinary hidden fields.
    pub(crate) fn with_budget_masks(
        geometry: Geometry,
        cells: Vec<CellSpec>,
        fields: Vec<FieldSpec>,
        navigation: NavigationState,
        limits: &ScreenLimits,
        shared: &mut Budget,
        ranges: impl Clone + Iterator<Item = std::ops::Range<usize>>,
    ) -> Result<Self, ScreenError> {
        if cells.len() != geometry.len() {
            return Err(ScreenError::InvalidModel);
        }
        let mut budget = shared.clone();
        budget.charge_all(&[(R::Cells, cells.len()), (R::Fields, fields.len())])?;
        let mut wide_columns = 0;
        let mut remaining_trails = 0;
        for (index, cell) in cells.iter().enumerate() {
            budget.charge(R::Work, 1)?;
            let (raw, text) = if remaining_trails > 0 {
                if !matches!(cell.content, CellContent::Trail) {
                    return Err(ScreenError::InvalidModel);
                }
                remaining_trails -= 1;
                (0, 0)
            } else {
                match cell.content {
                    CellContent::Glyph { ch, columns, raw } => {
                        let span = columns.count();
                        if span > cells.len() - index {
                            return Err(ScreenError::InvalidModel);
                        }
                        remaining_trails = span - 1;
                        if span > 1 {
                            wide_columns += span;
                        }
                        (raw.len(), ch.len_utf8())
                    }
                    CellContent::Trail => return Err(ScreenError::InvalidModel),
                    CellContent::Control(byte)
                        if !is_control_data(byte) && !matches!(byte, 0x1c | 0x1e) =>
                    {
                        return Err(ScreenError::InvalidModel);
                    }
                    _ => (1, 1),
                }
            };
            budget.charge_all(&[(R::RawBytes, raw), (R::TextBytes, text)])?;
        }
        let mut hidden_work = 0;
        for field in &fields {
            budget.charge(R::Work, 1)?;
            field.validate_shape(&geometry)?;
            if field.attribute.non_display() {
                hidden_work = limits.checked_add(R::Work, hidden_work, field.len)?;
            }
        }
        // Cache initialization, every closure comparison and all wide-span reads/writes are reserved before allocation.
        let cache_work = limits.checked_product(R::Work, cells.len(), 2)?;
        let span_work = limits.checked_product(R::Work, wide_columns, 2)?;
        budget.charge_all(&[
            (R::Work, cache_work),
            (R::Work, span_work),
            (R::Work, hidden_work),
            (R::Work, fields.len()),
        ])?;
        for range in ranges.clone() {
            if range.start > range.end || range.end > cells.len() {
                return Err(ScreenError::InvalidModel);
            }
            budget.charge(
                R::Work,
                range
                    .len()
                    .checked_add(2)
                    .ok_or(ScreenError::InvalidModel)?,
            )?;
        }
        let mut hidden: Vec<bool> = cells.iter().map(|c| c.attribute.non_display()).collect();
        for range in ranges {
            hidden[range].fill(true);
        }
        for field in &fields {
            if field.attribute.non_display() {
                hidden[field.start..field.start + field.len].fill(true);
            }
        }
        for (index, cell) in cells.iter().enumerate() {
            if let CellContent::Glyph { columns, .. } = cell.content
                && columns.count() > 1
            {
                let end = index + columns.count();
                let mask = hidden[index..end].iter().any(|&value| value);
                hidden[index..end].fill(mask);
            }
        }
        *shared = budget;
        Ok(Self {
            geometry,
            navigation,
            cells,
            fields,
            hidden,
            grid: Box::new([]),
            windows: WindowSet::default(),
            selections: SelectionView::default(),
            message_row: 24,
            error_cols: None,
            has_mouse_definitions: false,
            cleared: false,
            restored: false,
        })
    }

    /// The datastream producer preflights the shared budget before duplicating the validated plane.
    pub(crate) fn with_grid(mut self, grid: Box<[GridCell]>) -> Self {
        self.grid = grid;
        self
    }

    /// The datastream producer validates the references before constructing the publication.
    pub(crate) fn with_windows(mut self, windows: &WindowSet) -> Self {
        // Keep raw decorations in the display frame for network saves (window D3).
        self.windows = WindowSet {
            items: windows
                .items
                .iter()
                .map(|window| Window {
                    border: window.visible_border(),
                    ..*window
                })
                .collect(),
            active: windows.active,
        };
        self
    }

    pub(crate) fn with_selections(mut self, selections: SelectionView) -> Self {
        self.selections = selections;
        self
    }

    pub(crate) const fn with_display_meta(
        mut self,
        message_row: u8,
        error_cols: Option<(u16, u16)>,
        has_mouse_definitions: bool,
        cleared: bool,
        restored: bool,
    ) -> Self {
        self.message_row = message_row;
        self.error_cols = error_cols;
        self.has_mouse_definitions = has_mouse_definitions;
        self.cleared = cleared;
        self.restored = restored;
        self
    }
    /// Expose checked physical dimensions without allowing mutation.
    pub const fn geometry(&self) -> Geometry {
        self.geometry
    }
    /// Return explicit state independently of any field's progression declaration.
    pub const fn navigation(&self) -> NavigationState {
        self.navigation
    }
    /// Declaration order is retained; no text or host-byte member is publicly borrowed.
    pub fn fields(&self) -> &[FieldSpec] {
        &self.fields
    }

    /// Read only cell-owned display edges. Coincident edges retain their individual strokes.
    pub fn grid(&self) -> &[GridCell] {
        &self.grid
    }

    /// Declared windows in creation order.
    pub fn windows(&self) -> &[Window] {
        &self.windows.items
    }

    /// Index of the current window in the returned declaration order.
    pub const fn active_window(&self) -> Option<usize> {
        self.windows.active
    }

    /// Live fields and displayable choices follow their declaration order.
    pub fn selections(&self) -> &[ScreenSelection] {
        &self.selections.fields
    }

    /// Standalone scrollbars follow their declaration order.
    pub fn scrollbars(&self) -> &[super::scrollbar::ScreenScrollbar] {
        &self.selections.scrollbars
    }

    /// Current focus indexes the same field and choice lists.
    pub const fn selection_focus(&self) -> Option<SelectionFocus> {
        self.selections.focus
    }

    /// 1-based SOH message row configured on this screen.
    pub const fn message_row(&self) -> u8 {
        self.message_row
    }

    /// 1-based inclusive WECW column range `(first, last)` when active.
    pub const fn error_cols(&self) -> Option<(u16, u16)> {
        self.error_cols
    }

    /// Whether the host currently has any programmable mouse event definitions registered.
    pub const fn has_mouse_definitions(&self) -> bool {
        self.has_mouse_definitions
    }

    /// Whether the last display write included Clear Unit or Clear Unit Alternate.
    pub const fn cleared(&self) -> bool {
        self.cleared
    }

    /// Whether the last display write was a Restore Screen command.
    pub const fn restored(&self) -> bool {
        self.restored
    }
    /// Report the same cell mask used by snapshot and semantic text extraction.
    pub fn is_hidden_at(&self, index: usize) -> Option<bool> {
        self.hidden.get(index).copied()
    }

    /// Preserve hit geometry independently of the painted plane (scrollbar F7/F19/F20).
    pub fn scrollbar_cell(&self, bar: ScreenScrollbar, offset: usize) -> Option<ScrollbarCell> {
        if offset >= usize::from(bar.span) {
            return None;
        }
        let cols = self.geometry.cols();
        let at = bar.coordinate(offset, cols)?;
        self.cells.get(at)?;
        let can_click = bar.click_cell(offset, cols).is_some();
        Some(ScrollbarCell {
            at,
            can_click,
            can_drag: can_click && bar.part(offset) == ScrollbarPart::Thumb,
        })
    }

    /// Preserve GUI paint provenance even where a bar is unregistered or a normal byte is identical.
    pub fn scrollbar_glyph_at(&self, at: usize) -> Option<ScrollbarGlyph> {
        if let Some(false) = self.is_hidden_at(at)
            && let CellContent::Glyph {
                columns: Columns::One,
                raw,
                ..
            } = self.cells[at].content
        {
            return raw.scrollbar;
        }
        None
    }

    /// Publish through the shared mask before counting text costs or allocating output buffers.
    pub fn snapshot(&self, limits: &ScreenLimits) -> Result<PublicScreen, ScreenError> {
        let mut budget = Budget::new(*limits);
        budget.charge_all(&[(R::Cells, self.cells.len()), (R::Fields, self.fields.len())])?;
        budget.charge(R::Fields, self.selections.scrollbars.len())?;
        budget.charge(R::Work, self.selections.scrollbars.len())?;
        for field in &self.selections.fields {
            budget.charge(R::Fields, 1 + usize::from(field.scrollbar.is_some()))?;
            budget.charge(R::Work, 2)?;
            budget.charge(R::Work, field.choices.len())?;
        }
        for cell in self.public_cells() {
            budget.charge(R::Work, 1)?;
            if let Some(ch) = cell.content.semantic() {
                budget.charge(R::TextBytes, ch.len_utf8())?;
            }
        }
        // Emission and metadata copy work is reserved before output arrays are allocated.
        budget.charge_all(&[
            (R::Work, self.cells.len()),
            (R::Work, self.fields.len()),
            (R::Work, self.grid.len()),
            (R::Work, self.windows.items.len()),
        ])?;
        Ok(PublicScreen {
            geometry: self.geometry,
            navigation: self.navigation,
            cells: self.public_cells().collect(),
            fields: self.fields.clone(),
            grid: self.grid.clone(),
            windows: self.windows.clone(),
            selections: self.selections.clone(),
            message_row: self.message_row,
            error_cols: self.error_cols,
            has_mouse_definitions: self.has_mouse_definitions,
            cleared: self.cleared,
            restored: self.restored,
        })
    }
    /// Row consumers start directly at a checked physical range, without a free skipped-prefix scan.
    pub(super) fn public_range(
        &self,
        start: usize,
        end: usize,
    ) -> impl Iterator<Item = PublicCell> + '_ {
        PublicWalker {
            screen: self,
            position: start,
            end,
        }
    }
    /// Layout-only metadata does not reveal host text or bytes to reference consumers.
    pub(super) fn is_shift_out(&self, position: usize) -> bool {
        matches!(self.cells[position].content, CellContent::ShiftOut)
    }
    /// Column separators use layout attributes even when text is hidden.
    pub(super) fn layout(&self, position: usize) -> (DisplayAttribute, bool) {
        (
            self.cells[position].attribute,
            matches!(self.cells[position].content, CellContent::Attribute),
        )
    }
    /// Future semantic consumers reuse this already-masked traversal rather than accessing private raw.
    pub(super) fn public_cells(&self) -> impl Iterator<Item = PublicCell> + '_ {
        PublicWalker {
            screen: self,
            position: 0,
            end: self.cells.len(),
        }
    }
}

/// A single content gate ensures hidden Trail and lead cells cannot take different public paths.
struct PublicWalker<'a> {
    screen: &'a Screen,
    position: usize,
    end: usize,
}
impl Iterator for PublicWalker<'_> {
    type Item = PublicCell;
    /// Mask before constructing any public glyph value; a hidden cell's original kind is not exposed.
    fn next(&mut self) -> Option<Self::Item> {
        if self.position >= self.end {
            return None;
        }
        let cell = self.screen.cells.get(self.position)?;
        let content = if self.screen.hidden[self.position] {
            PublicContent::Blank
        } else {
            match cell.content {
                CellContent::Glyph { ch, columns, .. } => PublicContent::Glyph { ch, columns },
                CellContent::Null => PublicContent::Null,
                CellContent::Trail => PublicContent::Trail,
                CellContent::Attribute => PublicContent::Attribute,
                CellContent::ShiftOut => PublicContent::ShiftOut,
                CellContent::ShiftIn => PublicContent::ShiftIn,
                CellContent::Control(byte) => PublicContent::Control(byte),
            }
        };
        self.position += 1;
        Some(PublicCell {
            content,
            attribute: cell.attribute,
        })
    }
    /// Exact remaining physical count lets bounded snapshot emission allocate once.
    fn size_hint(&self) -> (usize, Option<usize>) {
        let n = self.end - self.position;
        (n, Some(n))
    }
}
impl ExactSizeIterator for PublicWalker<'_> {}

#[cfg(test)]
mod tests {
    use super::*;

    /// Privacy changes publication only; a later datastream still needs the original owned bytes.
    #[test]
    fn private_host_bytes_survive_hidden_publication() {
        let limits = ScreenLimits::default();
        let raw = RawGlyph::new(&[0xde, 0xad, 0xbe, 0xef]).unwrap();
        let screen = Screen::new(
            Geometry::new(1, 1, &limits).unwrap(),
            vec![CellSpec {
                content: CellContent::Glyph {
                    ch: '秘',
                    columns: Columns::One,
                    raw,
                },
                attribute: DisplayAttribute::new(0x27).unwrap(),
            }],
            vec![],
            NavigationState::default(),
            &limits,
        )
        .unwrap();
        assert_eq!(
            screen.snapshot(&limits).unwrap().cells()[0].content,
            PublicContent::Blank
        );
        assert_eq!(screen.is_hidden_at(0), Some(true));
        assert_eq!(screen.is_hidden_at(1), None);
        let CellContent::Glyph { raw: retained, .. } = screen.cells[0].content else {
            panic!("glyph shape changed");
        };
        assert_eq!(retained.bytes, [0xde, 0xad, 0xbe, 0xef]);
        assert_eq!(retained.len(), 4);
    }
}

#[cfg(test)]
mod shared_budget_tests {
    use super::*;

    /// Projection work remains charged on success, and failed construction commits no partial ledger update.
    #[test]
    fn construction_preserves_existing_work_and_is_counter_atomic() {
        for (limit, succeeds) in [(6, true), (5, false)] {
            let limits = ScreenLimits {
                max_work: limit,
                ..ScreenLimits::default()
            };
            let geometry = Geometry::new(1, 1, &limits).unwrap();
            let mut budget = Budget::new(limits);
            budget.charge(R::Work, 3).unwrap();
            let result = Screen::with_budget(
                geometry,
                vec![CellSpec {
                    content: CellContent::Null,
                    attribute: DisplayAttribute::default(),
                }],
                vec![],
                NavigationState::default(),
                &limits,
                &mut budget,
            );
            assert_eq!(result.is_ok(), succeeds);
            assert_eq!(budget.used(R::Work), if succeeds { 6 } else { 3 });
            assert_eq!(budget.used(R::RawBytes), usize::from(succeeds));
        }
    }
}
