//! Grid edges belong to physical cells and are independent of their character and field content.

use super::geometry::Geometry;

/// An edge is relative to its owner cell. Coincident edges can belong to two different cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridDirection {
    Top,
    Bottom,
    Left,
    Right,
}

impl GridDirection {
    /// ACS presents bottom and right strokes at the next cell unless they are already at the outer edge.
    pub(crate) fn displayed_at(self, owner: usize, geometry: Geometry) -> usize {
        match self {
            Self::Bottom if owner < geometry.len() - geometry.cols() => owner + geometry.cols(),
            Self::Right if !(owner + 1).is_multiple_of(geometry.cols()) => owner + 1,
            _ => owner,
        }
    }
}

/// The host's effective DDS codes, after inheriting the major field's defaults.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct GridStroke {
    pub color: u8,
    pub line_style: u8,
}

/// A visible edge at its physical draw cell. A GUI button or marker has no DDS stroke.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridEdge {
    pub cell: usize,
    pub side: GridDirection,
    pub stroke: Option<GridStroke>,
}

/// The first four slots preserve the DDS owners. The second four retain presentation across a reshape.
pub(crate) const GRID_PLACEMENTS: [(GridDirection, bool); 8] = [
    (GridDirection::Top, false),
    (GridDirection::Bottom, false),
    (GridDirection::Left, false),
    (GridDirection::Right, false),
    (GridDirection::Top, true),
    (GridDirection::Bottom, true),
    (GridDirection::Left, true),
    (GridDirection::Right, true),
];

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct GridCell {
    strokes: [GridStroke; GRID_PLACEMENTS.len()],
    occupancy: u8,
    button_edges: u8,
}

impl GridCell {
    /// The choice box can share a physical edge with a DDS stroke without replacing its style.
    pub const fn button_edge(&self, direction: GridDirection) -> bool {
        self.button_edges & (1 << direction as u8) != 0
    }

    pub(crate) fn add_button_edge(&mut self, direction: GridDirection) {
        self.button_edges |= 1 << direction as u8;
    }

    /// Read an edge by its DDS cell owner. A neighbor's coincident edge remains separate.
    pub const fn stroke(&self, direction: GridDirection) -> Option<GridStroke> {
        self.get_stroke(direction, false)
    }

    /// Read an edge fixed to this physical cell and side by a saved presentation's reshape.
    /// The same cell can also hold an independently owned DDS edge of this direction.
    pub const fn anchored_stroke(&self, direction: GridDirection) -> Option<GridStroke> {
        self.get_stroke(direction, true)
    }

    const fn slot(direction: GridDirection, anchored: bool) -> usize {
        anchored as usize * 4 + direction as usize
    }

    pub(crate) const fn get_stroke(
        &self,
        direction: GridDirection,
        anchored: bool,
    ) -> Option<GridStroke> {
        let slot = Self::slot(direction, anchored);
        if self.occupancy & (1 << slot) == 0 {
            None
        } else {
            Some(self.strokes[slot])
        }
    }

    pub(crate) const fn mask(&self) -> u8 {
        self.occupancy
    }

    pub(crate) fn displayed_at(
        direction: GridDirection,
        anchored: bool,
        owner: usize,
        geometry: Geometry,
    ) -> usize {
        if anchored {
            owner
        } else {
            direction.displayed_at(owner, geometry)
        }
    }

    /// Preserve the displayed cell and side. A fixed slot keeps a neighbor's style when no DDS owner fits.
    pub(crate) fn rebase_presentation(
        side: GridDirection,
        anchored: bool,
        owner: usize,
        previous: Geometry,
        current: Geometry,
    ) -> Option<(usize, GridDirection, bool)> {
        use GridDirection::{Bottom, Left, Right, Top};
        let target = Self::displayed_at(side, anchored, owner, previous);
        if target >= current.len() {
            return None;
        }
        Some(match side {
            Bottom if target != owner && target >= current.cols() => {
                (target - current.cols(), Bottom, false)
            }
            Bottom if target != owner => (target, Top, true),
            Right if target != owner && !target.is_multiple_of(current.cols()) => {
                (target - 1, Right, false)
            }
            Right if target != owner => (target, Left, true),
            _ => (
                owner,
                side,
                anchored || side.displayed_at(owner, current) != owner,
            ),
        })
    }

    pub(crate) fn is_empty(self) -> bool {
        self.occupancy == 0
    }

    /// Select by presentation while retaining each edge's ownership and style.
    pub(crate) fn select_visible(
        mut self,
        owner: usize,
        geometry: Geometry,
        includes: impl Fn(usize) -> bool,
    ) -> Self {
        for (side, anchored) in GRID_PLACEMENTS {
            if !includes(Self::displayed_at(side, anchored, owner, geometry)) {
                self = self.with_stroke(side, anchored, None);
            }
        }
        self
    }

    pub(crate) fn with_stroke(
        mut self,
        direction: GridDirection,
        anchored: bool,
        stroke: Option<GridStroke>,
    ) -> Self {
        let slot = Self::slot(direction, anchored);
        let mask = 1 << slot;
        self.strokes[slot] = stroke.unwrap_or_default();
        self.occupancy = (self.occupancy & !mask) | (u8::from(stroke.is_some()) << slot);
        self
    }
}

/// Exactly one slot per physical cell while populated, with no allocation for a blank plane.
#[derive(Clone, Default)]
pub(crate) struct GridPlane {
    cells: Box<[GridCell]>,
    edges: usize,
}

impl GridPlane {
    pub(crate) fn new(cells: usize) -> Self {
        Self {
            cells: vec![GridCell::default(); cells].into_boxed_slice(),
            edges: 0,
        }
    }

    pub(crate) fn cells(&self) -> &[GridCell] {
        &self.cells
    }

    pub(crate) fn replace_cell(&mut self, index: usize, cell: GridCell) {
        self.clear_cell(index);
        self.edges += cell.occupancy.count_ones() as usize;
        self.cells[index] = cell;
    }

    pub(crate) fn stroke(
        &mut self,
        index: usize,
        direction: GridDirection,
        stroke: Option<GridStroke>,
    ) {
        self.present_stroke(index, direction, stroke, false);
    }

    pub(crate) fn present_stroke(
        &mut self,
        index: usize,
        direction: GridDirection,
        stroke: Option<GridStroke>,
        anchored: bool,
    ) {
        let cell = &mut self.cells[index];
        let previous = cell.get_stroke(direction, anchored);
        *cell = cell.with_stroke(direction, anchored, stroke);
        self.edges += usize::from(stroke.is_some());
        self.edges -= usize::from(previous.is_some());
    }

    pub(crate) fn clear_cell(&mut self, index: usize) {
        let old = std::mem::take(&mut self.cells[index]);
        self.edges -= old.occupancy.count_ones() as usize;
    }

    /// Clear by presentation location without moving independently owned strokes.
    pub(crate) fn erase_visible(&mut self, geometry: Geometry, includes: impl Fn(usize) -> bool) {
        for (index, cell) in self.cells.iter_mut().enumerate() {
            let selected = cell.select_visible(index, geometry, |target| !includes(target));
            self.edges -= (cell.occupancy ^ selected.occupancy).count_ones() as usize;
            *cell = selected;
        }
        self.release_if_empty();
    }

    pub(crate) fn release_if_empty(&mut self) {
        if self.edges == 0 {
            self.cells = Box::new([]);
        }
    }
}
