//! Original anchors: packages/tn5250/src/protocol/constants.ts and telnet/constants.ts exports.
//! Numeric facts saved by the original oracle; names do not imply implemented screen commands.
//! Nested modules own each value and EXPORTS permits complete named comparisons without serde.

/// A named numeric export or a named group of numeric exports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumericExport {
    Value(u16),
    Map(&'static [(&'static str, u16)]),
}

/// AID wire vocabulary.
pub mod aid {
    /// Numeric CLEAR wire value.
    pub const CLEAR: u8 = 0xbd;
    /// Numeric ENTER wire value.
    pub const ENTER: u8 = 0xf1;
    /// Numeric F1 wire value.
    pub const F1: u8 = 0x31;
    /// Numeric F10 wire value.
    pub const F10: u8 = 0x3a;
    /// Numeric F11 wire value.
    pub const F11: u8 = 0x3b;
    /// Numeric F12 wire value.
    pub const F12: u8 = 0x3c;
    /// Numeric F13 wire value.
    pub const F13: u8 = 0xb1;
    /// Numeric F14 wire value.
    pub const F14: u8 = 0xb2;
    /// Numeric F15 wire value.
    pub const F15: u8 = 0xb3;
    /// Numeric F16 wire value.
    pub const F16: u8 = 0xb4;
    /// Numeric F17 wire value.
    pub const F17: u8 = 0xb5;
    /// Numeric F18 wire value.
    pub const F18: u8 = 0xb6;
    /// Numeric F19 wire value.
    pub const F19: u8 = 0xb7;
    /// Numeric F2 wire value.
    pub const F2: u8 = 0x32;
    /// Numeric F20 wire value.
    pub const F20: u8 = 0xb8;
    /// Numeric F21 wire value.
    pub const F21: u8 = 0xb9;
    /// Numeric F22 wire value.
    pub const F22: u8 = 0xba;
    /// Numeric F23 wire value.
    pub const F23: u8 = 0xbb;
    /// Numeric F24 wire value.
    pub const F24: u8 = 0xbc;
    /// Numeric F3 wire value.
    pub const F3: u8 = 0x33;
    /// Numeric F4 wire value.
    pub const F4: u8 = 0x34;
    /// Numeric F5 wire value.
    pub const F5: u8 = 0x35;
    /// Numeric F6 wire value.
    pub const F6: u8 = 0x36;
    /// Numeric F7 wire value.
    pub const F7: u8 = 0x37;
    /// Numeric F8 wire value.
    pub const F8: u8 = 0x38;
    /// Numeric F9 wire value.
    pub const F9: u8 = 0x39;
    /// Numeric HELP wire value.
    pub const HELP: u8 = 0xf3;
    /// Numeric PA1 wire value.
    pub const PA1: u8 = 0x6c;
    /// Numeric PA2 wire value.
    pub const PA2: u8 = 0x6e;
    /// Numeric PA3 wire value.
    pub const PA3: u8 = 0x6b;
    /// Numeric PAGE_DOWN wire value.
    pub const PAGE_DOWN: u8 = 0xf5;
    /// Numeric PAGE_UP wire value.
    pub const PAGE_UP: u8 = 0xf4;
    /// Numeric PRINT wire value.
    pub const PRINT: u8 = 0xf6;
    /// Numeric RECORD_BACKSPACE wire value.
    pub const RECORD_BACKSPACE: u8 = 0xf8;
    /// Complete named values for contract comparisons.
    pub const ALL: &[(&str, u16)] = &[
        ("CLEAR", CLEAR as u16),
        ("ENTER", ENTER as u16),
        ("F1", F1 as u16),
        ("F10", F10 as u16),
        ("F11", F11 as u16),
        ("F12", F12 as u16),
        ("F13", F13 as u16),
        ("F14", F14 as u16),
        ("F15", F15 as u16),
        ("F16", F16 as u16),
        ("F17", F17 as u16),
        ("F18", F18 as u16),
        ("F19", F19 as u16),
        ("F2", F2 as u16),
        ("F20", F20 as u16),
        ("F21", F21 as u16),
        ("F22", F22 as u16),
        ("F23", F23 as u16),
        ("F24", F24 as u16),
        ("F3", F3 as u16),
        ("F4", F4 as u16),
        ("F5", F5 as u16),
        ("F6", F6 as u16),
        ("F7", F7 as u16),
        ("F8", F8 as u16),
        ("F9", F9 as u16),
        ("HELP", HELP as u16),
        ("PA1", PA1 as u16),
        ("PA2", PA2 as u16),
        ("PA3", PA3 as u16),
        ("PAGE_DOWN", PAGE_DOWN as u16),
        ("PAGE_UP", PAGE_UP as u16),
        ("PRINT", PRINT as u16),
        ("RECORD_BACKSPACE", RECORD_BACKSPACE as u16),
    ];
}
/// COMMAND wire vocabulary.
pub mod command {
    /// Numeric CLEAR_FORMAT_TABLE wire value.
    pub const CLEAR_FORMAT_TABLE: u8 = 0x50;
    /// Numeric CLEAR_UNIT wire value.
    pub const CLEAR_UNIT: u8 = 0x40;
    /// Numeric CLEAR_UNIT_ALTERNATE wire value.
    pub const CLEAR_UNIT_ALTERNATE: u8 = 0x20;
    /// Numeric READ_IMMEDIATE wire value.
    pub const READ_IMMEDIATE: u8 = 0x72;
    /// Numeric READ_IMMEDIATE_ALT wire value.
    pub const READ_IMMEDIATE_ALT: u8 = 0x83;
    /// Numeric READ_INPUT_FIELDS wire value.
    pub const READ_INPUT_FIELDS: u8 = 0x42;
    /// Numeric READ_MDT_FIELDS wire value.
    pub const READ_MDT_FIELDS: u8 = 0x52;
    /// Numeric READ_MDT_FIELDS_ALT wire value.
    pub const READ_MDT_FIELDS_ALT: u8 = 0x82;
    /// Numeric READ_SCREEN wire value.
    pub const READ_SCREEN: u8 = 0x62;
    /// Numeric READ_SCREEN_EXTENDED wire value.
    pub const READ_SCREEN_EXTENDED: u8 = 0x64;
    /// Numeric READ_SCREEN_TO_PRINT wire value.
    pub const READ_SCREEN_TO_PRINT: u8 = 0x66;
    /// Numeric READ_SCREEN_TO_PRINT_EXTENDED wire value.
    pub const READ_SCREEN_TO_PRINT_EXTENDED: u8 = 0x68;
    /// Numeric READ_SCREEN_TO_PRINT_EXT_GRID wire value.
    pub const READ_SCREEN_TO_PRINT_EXT_GRID: u8 = 0x6c;
    /// Numeric READ_SCREEN_TO_PRINT_GRID wire value.
    pub const READ_SCREEN_TO_PRINT_GRID: u8 = 0x6a;
    /// Numeric RESTORE_PARTIAL_SCREEN wire value.
    pub const RESTORE_PARTIAL_SCREEN: u8 = 0x13;
    /// Numeric RESTORE_SCREEN wire value.
    pub const RESTORE_SCREEN: u8 = 0x12;
    /// Numeric ROLL wire value.
    pub const ROLL: u8 = 0x23;
    /// Numeric SAVE_PARTIAL_SCREEN wire value.
    pub const SAVE_PARTIAL_SCREEN: u8 = 0x3;
    /// Numeric SAVE_SCREEN wire value.
    pub const SAVE_SCREEN: u8 = 0x2;
    /// Numeric WRITE_ERROR_CODE wire value.
    pub const WRITE_ERROR_CODE: u8 = 0x21;
    /// Numeric WRITE_ERROR_CODE_WINDOW wire value.
    pub const WRITE_ERROR_CODE_WINDOW: u8 = 0x22;
    /// Numeric WRITE_STRUCTURED_FIELD wire value.
    pub const WRITE_STRUCTURED_FIELD: u8 = 0xf3;
    /// Numeric WRITE_TO_DISPLAY wire value.
    pub const WRITE_TO_DISPLAY: u8 = 0x11;
    /// Complete named values for contract comparisons.
    pub const ALL: &[(&str, u16)] = &[
        ("CLEAR_FORMAT_TABLE", CLEAR_FORMAT_TABLE as u16),
        ("CLEAR_UNIT", CLEAR_UNIT as u16),
        ("CLEAR_UNIT_ALTERNATE", CLEAR_UNIT_ALTERNATE as u16),
        ("READ_IMMEDIATE", READ_IMMEDIATE as u16),
        ("READ_IMMEDIATE_ALT", READ_IMMEDIATE_ALT as u16),
        ("READ_INPUT_FIELDS", READ_INPUT_FIELDS as u16),
        ("READ_MDT_FIELDS", READ_MDT_FIELDS as u16),
        ("READ_MDT_FIELDS_ALT", READ_MDT_FIELDS_ALT as u16),
        ("READ_SCREEN", READ_SCREEN as u16),
        ("READ_SCREEN_EXTENDED", READ_SCREEN_EXTENDED as u16),
        ("READ_SCREEN_TO_PRINT", READ_SCREEN_TO_PRINT as u16),
        (
            "READ_SCREEN_TO_PRINT_EXTENDED",
            READ_SCREEN_TO_PRINT_EXTENDED as u16,
        ),
        (
            "READ_SCREEN_TO_PRINT_EXT_GRID",
            READ_SCREEN_TO_PRINT_EXT_GRID as u16,
        ),
        (
            "READ_SCREEN_TO_PRINT_GRID",
            READ_SCREEN_TO_PRINT_GRID as u16,
        ),
        ("RESTORE_PARTIAL_SCREEN", RESTORE_PARTIAL_SCREEN as u16),
        ("RESTORE_SCREEN", RESTORE_SCREEN as u16),
        ("ROLL", ROLL as u16),
        ("SAVE_PARTIAL_SCREEN", SAVE_PARTIAL_SCREEN as u16),
        ("SAVE_SCREEN", SAVE_SCREEN as u16),
        ("WRITE_ERROR_CODE", WRITE_ERROR_CODE as u16),
        ("WRITE_ERROR_CODE_WINDOW", WRITE_ERROR_CODE_WINDOW as u16),
        ("WRITE_STRUCTURED_FIELD", WRITE_STRUCTURED_FIELD as u16),
        ("WRITE_TO_DISPLAY", WRITE_TO_DISPLAY as u16),
    ];
}
/// Numeric ESC wire value.
pub const ESC: u8 = 0x4;
/// FFW wire vocabulary.
pub mod ffw {
    /// Numeric ADJUST_MANDATORY_FILL wire value.
    pub const ADJUST_MANDATORY_FILL: u16 = 0x7;
    /// Numeric ADJUST_MASK wire value.
    pub const ADJUST_MASK: u16 = 0x7;
    /// Numeric ADJUST_RIGHT_BLANK wire value.
    pub const ADJUST_RIGHT_BLANK: u16 = 0x6;
    /// Numeric ADJUST_RIGHT_ZERO wire value.
    pub const ADJUST_RIGHT_ZERO: u16 = 0x5;
    /// Numeric AUTO_ENTER wire value.
    pub const AUTO_ENTER: u16 = 0x80;
    /// Numeric BYPASS wire value.
    pub const BYPASS: u16 = 0x2000;
    /// Numeric DUP_ENABLE wire value.
    pub const DUP_ENABLE: u16 = 0x1000;
    /// Numeric FIELD_EXIT_REQUIRED wire value.
    pub const FIELD_EXIT_REQUIRED: u16 = 0x40;
    /// Numeric ID_MASK wire value.
    pub const ID_MASK: u16 = 0xc000;
    /// Numeric ID_VALUE wire value.
    pub const ID_VALUE: u16 = 0x4000;
    /// Numeric MANDATORY_ENTER wire value.
    pub const MANDATORY_ENTER: u16 = 0x8;
    /// Numeric MDT wire value.
    pub const MDT: u16 = 0x800;
    /// Numeric MONOCASE wire value.
    pub const MONOCASE: u16 = 0x20;
    /// Numeric SHIFT_ALPHA wire value.
    pub const SHIFT_ALPHA: u16 = 0x0;
    /// Numeric SHIFT_ALPHA_ONLY wire value.
    pub const SHIFT_ALPHA_ONLY: u16 = 0x100;
    /// Numeric SHIFT_DIGITS_ONLY wire value.
    pub const SHIFT_DIGITS_ONLY: u16 = 0x500;
    /// Numeric SHIFT_IO wire value.
    pub const SHIFT_IO: u16 = 0x600;
    /// Numeric SHIFT_KATAKANA wire value.
    pub const SHIFT_KATAKANA: u16 = 0x400;
    /// Numeric SHIFT_MASK wire value.
    pub const SHIFT_MASK: u16 = 0x700;
    /// Numeric SHIFT_NUMERIC_ONLY wire value.
    pub const SHIFT_NUMERIC_ONLY: u16 = 0x300;
    /// Numeric SHIFT_NUMERIC_SHIFT wire value.
    pub const SHIFT_NUMERIC_SHIFT: u16 = 0x200;
    /// Numeric SHIFT_SIGNED_NUMERIC wire value.
    pub const SHIFT_SIGNED_NUMERIC: u16 = 0x700;
    /// Complete named values for contract comparisons.
    pub const ALL: &[(&str, u16)] = &[
        ("ADJUST_MANDATORY_FILL", ADJUST_MANDATORY_FILL),
        ("ADJUST_MASK", ADJUST_MASK),
        ("ADJUST_RIGHT_BLANK", ADJUST_RIGHT_BLANK),
        ("ADJUST_RIGHT_ZERO", ADJUST_RIGHT_ZERO),
        ("AUTO_ENTER", AUTO_ENTER),
        ("BYPASS", BYPASS),
        ("DUP_ENABLE", DUP_ENABLE),
        ("FIELD_EXIT_REQUIRED", FIELD_EXIT_REQUIRED),
        ("ID_MASK", ID_MASK),
        ("ID_VALUE", ID_VALUE),
        ("MANDATORY_ENTER", MANDATORY_ENTER),
        ("MDT", MDT),
        ("MONOCASE", MONOCASE),
        ("SHIFT_ALPHA", SHIFT_ALPHA),
        ("SHIFT_ALPHA_ONLY", SHIFT_ALPHA_ONLY),
        ("SHIFT_DIGITS_ONLY", SHIFT_DIGITS_ONLY),
        ("SHIFT_IO", SHIFT_IO),
        ("SHIFT_KATAKANA", SHIFT_KATAKANA),
        ("SHIFT_MASK", SHIFT_MASK),
        ("SHIFT_NUMERIC_ONLY", SHIFT_NUMERIC_ONLY),
        ("SHIFT_NUMERIC_SHIFT", SHIFT_NUMERIC_SHIFT),
        ("SHIFT_SIGNED_NUMERIC", SHIFT_SIGNED_NUMERIC),
    ];
}
/// Numeric GDS_TYPE wire value.
pub const GDS_TYPE: u16 = 0x12a0;
/// HDR_FLAG wire vocabulary.
pub mod hdr_flag {
    /// Numeric ATN wire value.
    pub const ATN: u8 = 0x40;
    /// Numeric ERR wire value.
    pub const ERR: u8 = 0x80;
    /// Numeric HLP wire value.
    pub const HLP: u8 = 0x1;
    /// Numeric SRQ wire value.
    pub const SRQ: u8 = 0x4;
    /// Numeric TRQ wire value.
    pub const TRQ: u8 = 0x2;
    /// Complete named values for contract comparisons.
    pub const ALL: &[(&str, u16)] = &[
        ("ATN", ATN as u16),
        ("ERR", ERR as u16),
        ("HLP", HLP as u16),
        ("SRQ", SRQ as u16),
        ("TRQ", TRQ as u16),
    ];
}
/// OPCODE wire vocabulary.
pub mod opcode {
    /// Numeric CANCEL_INVITE wire value.
    pub const CANCEL_INVITE: u8 = 0xa;
    /// Numeric INVITE wire value.
    pub const INVITE: u8 = 0x1;
    /// Numeric MESSAGE_LIGHT_OFF wire value.
    pub const MESSAGE_LIGHT_OFF: u8 = 0xc;
    /// Numeric MESSAGE_LIGHT_ON wire value.
    pub const MESSAGE_LIGHT_ON: u8 = 0xb;
    /// Numeric NOOP wire value.
    pub const NOOP: u8 = 0x0;
    /// Numeric OUTPUT_ONLY wire value.
    pub const OUTPUT_ONLY: u8 = 0x2;
    /// Numeric PUT_GET wire value.
    pub const PUT_GET: u8 = 0x3;
    /// Numeric READ_IMMEDIATE wire value.
    pub const READ_IMMEDIATE: u8 = 0x6;
    /// Numeric READ_SCREEN wire value.
    pub const READ_SCREEN: u8 = 0x8;
    /// Numeric RESTORE_SCREEN wire value.
    pub const RESTORE_SCREEN: u8 = 0x5;
    /// Numeric SAVE_SCREEN wire value.
    pub const SAVE_SCREEN: u8 = 0x4;
    /// Complete named values for contract comparisons.
    pub const ALL: &[(&str, u16)] = &[
        ("CANCEL_INVITE", CANCEL_INVITE as u16),
        ("INVITE", INVITE as u16),
        ("MESSAGE_LIGHT_OFF", MESSAGE_LIGHT_OFF as u16),
        ("MESSAGE_LIGHT_ON", MESSAGE_LIGHT_ON as u16),
        ("NOOP", NOOP as u16),
        ("OUTPUT_ONLY", OUTPUT_ONLY as u16),
        ("PUT_GET", PUT_GET as u16),
        ("READ_IMMEDIATE", READ_IMMEDIATE as u16),
        ("READ_SCREEN", READ_SCREEN as u16),
        ("RESTORE_SCREEN", RESTORE_SCREEN as u16),
        ("SAVE_SCREEN", SAVE_SCREEN as u16),
    ];
}
/// ORDER wire vocabulary.
pub mod order {
    /// Numeric EA wire value.
    pub const EA: u8 = 0x3;
    /// Numeric IC wire value.
    pub const IC: u8 = 0x13;
    /// Numeric MC wire value.
    pub const MC: u8 = 0x14;
    /// Numeric RA wire value.
    pub const RA: u8 = 0x2;
    /// Numeric SBA wire value.
    pub const SBA: u8 = 0x11;
    /// Numeric SF wire value.
    pub const SF: u8 = 0x1d;
    /// Numeric SOH wire value.
    pub const SOH: u8 = 0x1;
    /// Numeric TD wire value.
    pub const TD: u8 = 0x10;
    /// Numeric UNKNOWN_1C wire value.
    pub const UNKNOWN_1C: u8 = 0x1c;
    /// Numeric UNKNOWN_1E wire value.
    pub const UNKNOWN_1E: u8 = 0x1e;
    /// Numeric WDSF wire value.
    pub const WDSF: u8 = 0x15;
    /// Numeric WEA wire value.
    pub const WEA: u8 = 0x12;
    /// Complete named values for contract comparisons.
    pub const ALL: &[(&str, u16)] = &[
        ("EA", EA as u16),
        ("IC", IC as u16),
        ("MC", MC as u16),
        ("RA", RA as u16),
        ("SBA", SBA as u16),
        ("SF", SF as u16),
        ("SOH", SOH as u16),
        ("TD", TD as u16),
        ("UNKNOWN_1C", UNKNOWN_1C as u16),
        ("UNKNOWN_1E", UNKNOWN_1E as u16),
        ("WDSF", WDSF as u16),
        ("WEA", WEA as u16),
    ];
}
/// Numeric UNMAPPABLE wire value.
pub const UNMAPPABLE: u8 = 0x1f;
/// All exports, including every nested named value.
pub const EXPORTS: &[(&str, NumericExport)] = &[
    ("AID", NumericExport::Map(aid::ALL)),
    ("COMMAND", NumericExport::Map(command::ALL)),
    ("ESC", NumericExport::Value(ESC as u16)),
    ("FFW", NumericExport::Map(ffw::ALL)),
    ("GDS_TYPE", NumericExport::Value(GDS_TYPE)),
    ("HDR_FLAG", NumericExport::Map(hdr_flag::ALL)),
    ("OPCODE", NumericExport::Map(opcode::ALL)),
    ("ORDER", NumericExport::Map(order::ALL)),
    ("UNMAPPABLE", NumericExport::Value(UNMAPPABLE as u16)),
];

/// Telnet facts stay here until the later engine owns receive state.
pub mod telnet {
    /// CMD wire vocabulary.
    pub mod cmd {
        /// Numeric DO wire value.
        pub const DO: u8 = 0xfd;
        /// Numeric DONT wire value.
        pub const DONT: u8 = 0xfe;
        /// Numeric EOR wire value.
        pub const EOR: u8 = 0xef;
        /// Numeric SB wire value.
        pub const SB: u8 = 0xfa;
        /// Numeric SE wire value.
        pub const SE: u8 = 0xf0;
        /// Numeric WILL wire value.
        pub const WILL: u8 = 0xfb;
        /// Numeric WONT wire value.
        pub const WONT: u8 = 0xfc;
        /// Complete named values for contract comparisons.
        pub const ALL: &[(&str, u16)] = &[
            ("DO", DO as u16),
            ("DONT", DONT as u16),
            ("EOR", EOR as u16),
            ("SB", SB as u16),
            ("SE", SE as u16),
            ("WILL", WILL as u16),
            ("WONT", WONT as u16),
        ];
    }
    /// Numeric ENV_ESC wire value.
    pub const ENV_ESC: u8 = 0x2;
    /// Numeric ENV_IS wire value.
    pub const ENV_IS: u8 = 0x0;
    /// Numeric ENV_SEND wire value.
    pub const ENV_SEND: u8 = 0x1;
    /// Numeric ENV_USERVAR wire value.
    pub const ENV_USERVAR: u8 = 0x3;
    /// Numeric ENV_VALUE wire value.
    pub const ENV_VALUE: u8 = 0x1;
    /// Numeric ENV_VAR wire value.
    pub const ENV_VAR: u8 = 0x0;
    /// Numeric IAC wire value.
    pub const IAC: u8 = 0xff;
    /// OPT wire vocabulary.
    pub mod opt {
        /// Numeric BINARY wire value.
        pub const BINARY: u8 = 0x0;
        /// Numeric EOR wire value.
        pub const EOR: u8 = 0x19;
        /// Numeric NEW_ENVIRON wire value.
        pub const NEW_ENVIRON: u8 = 0x27;
        /// Numeric SGA wire value.
        pub const SGA: u8 = 0x3;
        /// Numeric TERMINAL_TYPE wire value.
        pub const TERMINAL_TYPE: u8 = 0x18;
        /// Complete named values for contract comparisons.
        pub const ALL: &[(&str, u16)] = &[
            ("BINARY", BINARY as u16),
            ("EOR", EOR as u16),
            ("NEW_ENVIRON", NEW_ENVIRON as u16),
            ("SGA", SGA as u16),
            ("TERMINAL_TYPE", TERMINAL_TYPE as u16),
        ];
    }
    /// Numeric TT_IS wire value.
    pub const TT_IS: u8 = 0x0;
    /// Numeric TT_SEND wire value.
    pub const TT_SEND: u8 = 0x1;
    /// All exports, including every nested named value.
    pub const EXPORTS: &[(&str, super::NumericExport)] = &[
        ("CMD", super::NumericExport::Map(cmd::ALL)),
        ("ENV_ESC", super::NumericExport::Value(ENV_ESC as u16)),
        ("ENV_IS", super::NumericExport::Value(ENV_IS as u16)),
        ("ENV_SEND", super::NumericExport::Value(ENV_SEND as u16)),
        (
            "ENV_USERVAR",
            super::NumericExport::Value(ENV_USERVAR as u16),
        ),
        ("ENV_VALUE", super::NumericExport::Value(ENV_VALUE as u16)),
        ("ENV_VAR", super::NumericExport::Value(ENV_VAR as u16)),
        ("IAC", super::NumericExport::Value(IAC as u16)),
        ("OPT", super::NumericExport::Map(opt::ALL)),
        ("TT_IS", super::NumericExport::Value(TT_IS as u16)),
        ("TT_SEND", super::NumericExport::Value(TT_SEND as u16)),
    ];
}

/// Only the saved control-data ranges participate; SO/SI/NUL remain separate bytes.
pub const fn is_control_data(byte: u8) -> bool {
    matches!(byte,0x05..=0x0d|0x16..=0x1b)
}
/// Attribute bytes occupy the fixed 0x20..=0x3f interval.
pub const fn is_attribute(byte: u8) -> bool {
    matches!(byte, 0x20..=0x3f)
}
/// The reserved 0x07 marker displays DEL; other control data displays an ordinary space.
pub const fn control_data_text(byte: u8) -> char {
    if byte == 7 { '\u{7f}' } else { ' ' }
}
