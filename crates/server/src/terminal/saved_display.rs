//! Only the library projections reach the saved display API. They have already
//! removed hidden characters and their continuation structure where required.

use std::sync::Arc;

use serde::{Serialize, Serializer};
use ts5250_tn3270::{
    client as tn3270,
    geometry::Dimensions,
    screen::{CellKind, Display},
    session::View as View3270,
    terminal::TerminalOptions,
};
use ts5250_tn5250::session::{config::DisplayOptions, transport::TransportConfig};
use ts5250_vt::{
    client as vt,
    screen::{CellView, Color, MouseMode, Terminal, Width},
    session::Config as VtConfig,
};

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DisplayProtocol {
    Tn5250,
    Tn3270,
    Vt,
}

impl DisplayProtocol {
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Tn5250 => "tn5250",
            Self::Tn3270 => "tn3270",
            Self::Vt => "vt",
        }
    }
}

/// Each variant carries the native transport and options from the same saved
/// configuration. The protocol cannot be changed by a later input request.
pub(crate) enum ConnectPlan {
    Tn5250(
        Box<(
            TransportConfig,
            DisplayOptions,
            Option<crate::printer::Prepared>,
        )>,
    ),
    Tn3270(tn3270::ConnectionConfig, TerminalOptions),
    Vt(vt::ConnectionConfig, VtConfig),
}

impl ConnectPlan {
    pub(super) const fn protocol(&self) -> DisplayProtocol {
        match self {
            Self::Tn5250(_) => DisplayProtocol::Tn5250,
            Self::Tn3270(..) => DisplayProtocol::Tn3270,
            Self::Vt(..) => DisplayProtocol::Vt,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FailedConnection {
    Connect,
    Negotiation,
    Tls,
    Protocol,
    Communication,
    AssociatedPrinter,
}

impl FailedConnection {
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Connect => "connect",
            Self::Negotiation => "negotiation",
            Self::Tls => "tls",
            Self::Protocol => "protocol",
            Self::Communication => "communication",
            Self::AssociatedPrinter => "associated_printer",
        }
    }
}

/// The frame is immutable and shared between concurrent HTTP publications.
#[derive(Serialize)]
pub(super) struct Frame {
    rows: u16,
    cols: u16,
    cells: Vec<Cell>,
    cursor: Option<usize>,
    input_masked: bool,
    locked: bool,
    insert: bool,
    alternate: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    assigned_device: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    is_ibm_i: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    unformatted: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fields: Option<Vec<FrameField>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) alarm_count: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    host_echoes: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mouse_mode: Option<bool>,
    #[serde(skip_serializing)]
    pub reserved_by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    scrollback: Option<Vec<Vec<Cell>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    scrollback_dropped: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    scrollback_total: Option<u64>,
}

#[derive(Serialize)]
struct FrameField {
    row: u16,
    column: u16,
    length: u16,
    protected: bool,
    numeric: bool,
    hidden: bool,
    intensified: bool,
    mdt: bool,
    auto_skip: bool,
    dbcs: bool,
    mixed_dbcs: bool,
}

pub(crate) struct VersionedFrame {
    pub(super) display: u64,
    pub(super) input: Option<u64>,
    pub(super) frame: Arc<Frame>,
    pub(super) reserved_by: Option<String>,
    pub(super) reserved_rev: u64,
}

impl Serialize for VersionedFrame {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Public<'a> {
            version: String,
            #[serde(skip_serializing_if = "Option::is_none")]
            input_version: Option<String>,
            reserved_by: Option<&'a str>,
            #[serde(flatten)]
            frame: &'a Frame,
        }
        Public {
            version: self.display.to_string(),
            input_version: self.input.map(input_token),
            reserved_by: self
                .frame
                .reserved_by
                .as_deref()
                .or(self.reserved_by.as_deref()),
            frame: &self.frame,
        }
        .serialize(serializer)
    }
}

pub(super) fn input_token(version: u64) -> String {
    format!("vt-{version}")
}

#[derive(Serialize)]
#[serde(untagged)]
enum Ink {
    Index(u8),
    Rgb([u8; 3]),
}

impl Ink {
    fn from_vt(color: Color) -> Option<Self> {
        match color {
            Color::Default => None,
            Color::Indexed(index) => Some(Self::Index(index)),
            Color::Rgb { red, green, blue } => Some(Self::Rgb([red, green, blue])),
        }
    }
}

/// The style bits are shared by both saved display families.
#[derive(Serialize)]
struct Cell(Option<String>, u8, Option<Ink>, Option<Ink>, u16);

const REVERSE: u16 = 1 << 0;
const UNDERLINE: u16 = 1 << 1;
const BLINK: u16 = 1 << 2;
const BOLD: u16 = 1 << 3;
const DIM: u16 = 1 << 4;
const ITALIC: u16 = 1 << 5;
const STRIKE: u16 = 1 << 6;
const PROTECTED: u16 = 1 << 7;
const HIDDEN: u16 = 1 << 8;
const FIELD: u16 = 1 << 9;
const SHIFT_OUT: u16 = 1 << 12;
const SHIFT_IN: u16 = 1 << 13;

impl Frame {
    pub(super) fn from_3270(
        view: View3270,
        is_ibm_i: bool,
        assigned_device: Option<String>,
        alarm_count: u64,
    ) -> Self {
        let screen = view.screen;
        let dimensions = screen.dimensions;
        let cols = usize::from(dimensions.columns());
        let total = usize::from(dimensions.cells());
        let cursor = usize::from(screen.cursor);
        let input_masked = screen
            .cells
            .get(cursor)
            .is_some_and(|cell| cell.kind == CellKind::Hidden);
        let unformatted = screen.fields.is_empty();
        let fields = screen
            .fields
            .into_iter()
            .map(|field| {
                // `Field.position` is the attribute byte slot; field data starts
                // at the following cell, wrapping around the end of the buffer.
                let data_pos = (usize::from(field.position) + 1) % total;
                FrameField {
                    row: (data_pos / cols) as u16,
                    column: (data_pos % cols) as u16,
                    length: field.length,
                    protected: field.attributes.is_protected(),
                    numeric: field.attributes.is_numeric(),
                    hidden: field.attributes.display() == Display::Hidden,
                    intensified: field.attributes.display() == Display::Intensified,
                    mdt: field.attributes.is_modified(),
                    auto_skip: field.attributes.is_auto_skip(),
                    dbcs: field.attributes.extended.charset == 0xf8,
                    mixed_dbcs: field.attributes.extended.input_control == 1,
                }
            })
            .collect();
        let cells = screen
            .cells
            .into_iter()
            .map(|cell| {
                let width = match cell.kind {
                    CellKind::DbcsLead => 2,
                    CellKind::DbcsTrail => 0,
                    _ => 1,
                };
                let is_field = cell.kind == CellKind::Field;
                let flags = (if is_field {
                    0
                } else {
                    (match cell.attributes.highlight {
                        0xf1 => BLINK,
                        0xf2 => REVERSE,
                        0xf4 => UNDERLINE,
                        _ => 0,
                    }) | if cell.display == Display::Intensified {
                        BOLD
                    } else {
                        0
                    }
                }) | if cell.protected { PROTECTED } else { 0 }
                    | if cell.kind == CellKind::Hidden {
                        HIDDEN
                    } else {
                        0
                    }
                    | if is_field { FIELD } else { 0 }
                    | if cell.kind == CellKind::ShiftOut {
                        SHIFT_OUT
                    } else {
                        0
                    }
                    | if cell.kind == CellKind::ShiftIn {
                        SHIFT_IN
                    } else {
                        0
                    };
                // PS3270::getParameter selects the default ink by field role
                // and intensity. Explicit foreground and background stay distinct.
                // Field attribute marker cells occupy a blank display position without visual style.
                let foreground = (!is_field).then(|| {
                    color_3270(cell.attributes.foreground).or_else(|| {
                        (cell.kind != CellKind::Hidden).then_some({
                            Ink::Index(match (cell.protected, cell.display) {
                                (true, Display::Intensified) => 7,
                                (false, Display::Intensified) => 1,
                                (true, _) => 6,
                                (false, _) => 2,
                            })
                        })
                    })
                }).flatten();
                let background = (!is_field)
                    .then(|| color_3270(cell.attributes.background))
                    .flatten();
                Cell(
                    cell.character.map(|ch| ch.to_string()),
                    width,
                    foreground,
                    background,
                    flags,
                )
            })
            .collect();
        Self {
            rows: dimensions.rows(),
            cols: dimensions.columns(),
            cells,
            cursor: Some(cursor),
            input_masked,
            locked: view.keyboard_locked,
            insert: view.insert_mode,
            alternate: dimensions != Dimensions::PRIMARY,
            assigned_device,
            is_ibm_i: Some(is_ibm_i),
            unformatted: Some(unformatted),
            fields: Some(fields),
            title: None,
            alarm_count: Some(alarm_count),
            host_echoes: None,
            mouse_mode: None,
            reserved_by: None,
            scrollback: None,
            scrollback_dropped: None,
            scrollback_total: None,
        }
    }

    pub(super) fn from_vt(terminal: &Terminal, host_echoes: bool, alarm_count: u64) -> Self {
        let screen = terminal.buffer();
        let size = screen.size();
        let modes = terminal.modes();
        let position = screen.cursor();
        let coords =
            usize::from(position.row) * usize::from(size.columns()) + usize::from(position.column);
        let cells = (0..size.rows())
            .filter_map(|row| screen.row(row))
            .flatten()
            .map(|cell| vt_cell(cell, modes.reverse_video))
            .collect();
        let history_len = screen.history_len();
        let history_total = screen.history_total();
        let scrollback = (0..history_len)
            .filter_map(|index| screen.history_row(index))
            .map(|row| row.map(|cell| vt_cell(cell, modes.reverse_video)).collect())
            .collect();
        let scrollback_dropped = history_total.saturating_sub(history_len as u64);
        let title = (!terminal.title().is_empty()).then(|| terminal.title().to_owned());
        Self {
            rows: size.rows(),
            cols: size.columns(),
            cells,
            cursor: modes.cursor_visible.then_some(coords),
            input_masked: false,
            locked: false,
            insert: modes.insert,
            alternate: screen.alternate(),
            assigned_device: None,
            is_ibm_i: None,
            unformatted: None,
            fields: None,
            title,
            alarm_count: Some(alarm_count),
            host_echoes: Some(host_echoes),
            mouse_mode: Some(modes.mouse != MouseMode::Off),
            reserved_by: None,
            scrollback: Some(scrollback),
            scrollback_dropped: Some(scrollback_dropped),
            scrollback_total: Some(history_total),
        }
    }
}

fn vt_cell(cell: CellView<'_>, reverse_video: bool) -> Cell {
    let text = cell.scalar.map(|scalar| {
        let mut text = String::from(scalar);
        text.extend(cell.combining);
        text
    });
    let width = match cell.width {
        Width::Single => 1,
        Width::Wide => 2,
        Width::Continuation => 0,
    };
    let style = cell.style;
    let flags = (if style.reverse ^ reverse_video {
        REVERSE
    } else {
        0
    }) | (if style.underline { UNDERLINE } else { 0 })
        | (if style.blink { BLINK } else { 0 })
        | (if style.bold { BOLD } else { 0 })
        | (if style.dim { DIM } else { 0 })
        | (if style.italic { ITALIC } else { 0 })
        | (if style.strike { STRIKE } else { 0 })
        | (if style.hidden { HIDDEN } else { 0 });
    Cell(
        text,
        width,
        Ink::from_vt(style.foreground),
        Ink::from_vt(style.background),
        flags,
    )
}

fn color_3270(color: u8) -> Option<Ink> {
    Some(Ink::Index(match color {
        0xf1 => 4,
        0xf2 => 1,
        0xf3 => 5,
        0xf4 => 2,
        0xf5 => 6,
        0xf6 => 3,
        0xf7 => 7,
        0xf8 => 0,
        _ => return None,
    }))
}
