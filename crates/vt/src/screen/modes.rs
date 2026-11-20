//! Modes shared by the display dispatcher and input encoding.

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MouseMode {
    #[default]
    Off,
    Click,
    Drag,
    Any,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MouseEncoding {
    #[default]
    X10,
    Sgr,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Modes {
    pub application_cursor: bool,
    pub application_keypad: bool,
    pub origin: bool,
    pub auto_wrap: bool,
    pub cursor_visible: bool,
    pub reverse_video: bool,
    pub insert: bool,
    pub new_line: bool,
    pub bracketed_paste: bool,
    pub mouse: MouseMode,
    pub mouse_encoding: MouseEncoding,
    pub columns_132: bool,
}

impl Default for Modes {
    fn default() -> Self {
        Self {
            application_cursor: false,
            application_keypad: false,
            origin: false,
            auto_wrap: true,
            cursor_visible: true,
            reverse_video: false,
            insert: false,
            new_line: false,
            bracketed_paste: false,
            mouse: MouseMode::Off,
            mouse_encoding: MouseEncoding::X10,
            columns_132: false,
        }
    }
}
