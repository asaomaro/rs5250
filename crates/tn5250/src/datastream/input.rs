//! Fixed input metadata is available before any keyboard operation is implemented (native-display-input T1).
//! Character actions/dispatch are added by their real consumers; this module contains no accepted no-op input.
use super::frame::Frame;

/// A committed keyboard/caret view carries no field values, host bytes or pending input text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputStatus {
    pub cursor: usize,
    pub locked: bool,
    pub insert: bool,
    pub awaiting_help: bool,
    pub sysreq: bool,
}
impl InputStatus {
    /// Status is derived from its protocol owner, never inferred from visible screen text.
    pub(super) fn from_frame(frame: &Frame) -> Self {
        Self {
            cursor: frame.controls.cursor,
            locked: frame.controls.keyboard_locked,
            insert: frame.controls.insert_mode,
            awaiting_help: frame.controls.error_help,
            // No Sysreq owner or producer exists in T1; T9 will derive this from the actual snapshot owner.
            sysreq: false,
        }
    }
}

// Private preparation shares physical span truth with publication; it does not expose an accepted input stub.
mod character;
pub(super) mod edit;
mod tables;
