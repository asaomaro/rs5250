//! Grid edges belong to physical cells and are independent of their character and field content.

/// An edge is relative to its owner cell. Coincident edges can belong to two different cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridDirection {
    Top,
    Bottom,
    Left,
    Right,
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

    pub(crate) fn release_if_empty(&mut self) {
        if self.edges == 0 {
            self.cells = Box::new([]);
        }
    }
}
