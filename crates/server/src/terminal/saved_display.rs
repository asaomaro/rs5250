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
    screen::{Color, Terminal, Width},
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
}

pub(crate) struct VersionedFrame {
    pub(super) display: u64,
    pub(super) input: Option<u64>,
    pub(super) frame: Arc<Frame>,
}

impl Serialize for VersionedFrame {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Public<'a> {
            version: String,
            #[serde(skip_serializing_if = "Option::is_none")]
            input_version: Option<String>,
            #[serde(flatten)]
            frame: &'a Frame,
        }
        Public {
            version: self.display.to_string(),
            input_version: self.input.map(input_token),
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

impl Frame {
    pub(super) fn from_3270(view: View3270) -> Self {
        let screen = view.screen;
        let dimensions = screen.dimensions;
        let cursor = usize::from(screen.cursor);
        let input_masked = screen
            .cells
            .get(cursor)
            .is_some_and(|cell| cell.kind == CellKind::Hidden);
        let cells = screen
            .cells
            .into_iter()
            .map(|cell| {
                let width = match cell.kind {
                    CellKind::DbcsLead => 2,
                    CellKind::DbcsTrail => 0,
                    _ => 1,
                };
                let flags = match cell.attributes.highlight {
                    0xf1 => BLINK,
                    0xf2 => REVERSE,
                    0xf4 => UNDERLINE,
                    _ => 0,
                } | if cell.protected { PROTECTED } else { 0 }
                    | if cell.display == Display::Intensified {
                        BOLD
                    } else {
                        0
                    }
                    | if cell.kind == CellKind::Hidden {
                        HIDDEN
                    } else {
                        0
                    }
                    | if cell.kind == CellKind::Field {
                        FIELD
                    } else {
                        0
                    };
                // PS3270::getParameter selects the default ink by field role
                // and intensity. Explicit foreground and background stay distinct.
                let foreground = color_3270(cell.attributes.foreground).or_else(|| {
                    (cell.kind != CellKind::Hidden).then_some({
                        Ink::Index(match (cell.protected, cell.display) {
                            (true, Display::Intensified) => 7,
                            (false, Display::Intensified) => 1,
                            (true, _) => 6,
                            (false, _) => 2,
                        })
                    })
                });
                Cell(
                    cell.character.map(|ch| ch.to_string()),
                    width,
                    foreground,
                    color_3270(cell.attributes.background),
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
        }
    }

    pub(super) fn from_vt(terminal: &Terminal) -> Self {
        let screen = terminal.buffer();
        let size = screen.size();
        let modes = terminal.modes();
        let position = screen.cursor();
        let coords =
            usize::from(position.row) * usize::from(size.columns()) + usize::from(position.column);
        let cells = (0..size.rows())
            .filter_map(|row| screen.row(row))
            .flatten()
            .map(|cell| {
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
                let flags = (if style.reverse ^ modes.reverse_video {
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
            })
            .collect();
        Self {
            rows: size.rows(),
            cols: size.columns(),
            cells,
            cursor: modes.cursor_visible.then_some(coords),
            input_masked: false,
            locked: false,
            insert: modes.insert,
            alternate: screen.alternate(),
        }
    }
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
