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
    pub(crate) const ALL: [Self; 4] = [Self::Top, Self::Bottom, Self::Left, Self::Right];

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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridStroke {
    pub color: u8,
    pub line_style: u8,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct GridCell([Option<GridStroke>; 4]);

impl GridCell {
    /// Read only the edge owned by this cell; a neighbor's coincident edge remains separate.
    pub const fn stroke(&self, direction: GridDirection) -> Option<GridStroke> {
        self.0[direction as usize]
    }

    pub(crate) fn is_empty(self) -> bool {
        self.0.iter().all(Option::is_none)
    }

    /// Select the strokes presented in a region while retaining their original owner.
    pub(crate) fn select_visible(
        mut self,
        owner: usize,
        geometry: Geometry,
        includes: impl Fn(usize) -> bool,
    ) -> Self {
        for direction in GridDirection::ALL {
            if !includes(direction.displayed_at(owner, geometry)) {
                self.0[direction as usize] = None;
            }
        }
        self
    }

    pub(crate) fn with_stroke(
        mut self,
        direction: GridDirection,
        stroke: Option<GridStroke>,
    ) -> Self {
        self.0[direction as usize] = stroke;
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
        self.edges += cell.0.iter().flatten().count();
        self.cells[index] = cell;
    }

    pub(crate) fn stroke(
        &mut self,
        index: usize,
        direction: GridDirection,
        stroke: Option<GridStroke>,
    ) {
        let slot = &mut self.cells[index].0[direction as usize];
        let previous = std::mem::replace(slot, stroke);
        self.edges += usize::from(stroke.is_some());
        self.edges -= usize::from(previous.is_some());
    }

    pub(crate) fn clear_cell(&mut self, index: usize) {
        let old = std::mem::take(&mut self.cells[index]);
        self.edges -= old.0.iter().flatten().count();
    }

    /// Clear by presentation location without moving independently owned strokes.
    pub(crate) fn erase_visible(&mut self, geometry: Geometry, includes: impl Fn(usize) -> bool) {
        for (index, cell) in self.cells.iter_mut().enumerate() {
            for direction in GridDirection::ALL {
                let stroke = &mut cell.0[direction as usize];
                if stroke.is_some() && includes(direction.displayed_at(index, geometry)) {
                    *stroke = None;
                    self.edges -= 1;
                }
            }
        }
        self.release_if_empty();
    }

    pub(crate) fn release_if_empty(&mut self) {
        if self.edges == 0 {
            self.cells = Box::new([]);
        }
    }
}
