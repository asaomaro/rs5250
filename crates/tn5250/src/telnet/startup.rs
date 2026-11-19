//! Original anchors: packages/tn5250/src/telnet/startup-record.ts::parseStartupResponse/nameOf
//! and packages/tn5250/src/telnet/startup-codes.ts exports.
//! ACS DS5250::processStartUpConfirmation/extractNameFromStartUpConfirmationRecord supply
//! CP037/raw-tail-trim facts. Session acceptance policy remains outside this pure candidate parser.
use crate::Utf16;
use std::fmt;
use ts5250_ebcdic::{Codec, codec_for_ccsid};

/// Candidate fields remain raw UTF16; unknown but well-shaped codes are not discarded here.
#[derive(Clone, PartialEq, Eq)]
pub struct StartupResponse {
    pub code: Utf16,
    pub system: Utf16,
    pub device: Utf16,
}
impl fmt::Debug for StartupResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StartupResponse")
            .field("code_units", &self.code.len())
            .field("system_units", &self.system.len())
            .field("device_units", &self.device.len())
            .finish()
    }
}
/// Strip only raw trailing NUL/space bytes; leading or embedded characters belong to the name.
fn name_of(codec: &Codec, bytes: &[u8]) -> Utf16 {
    let end = bytes
        .iter()
        .rposition(|byte| !matches!(byte, 0 | 0x40))
        .map_or(0, |index| index + 1);
    codec.decode(&bytes[..end])
}
/// Recognize the ASCII code shape without requiring a known code or interpreting unrelated GDS fields.
pub fn parse_startup_response(record: &[u8]) -> Option<StartupResponse> {
    // The header byte bounds at <=261, so fixed-width field offsets cannot overflow.
    let at = 6 + usize::from(record.get(6).copied().unwrap_or(4));
    parse_startup_at(record, at + 5)
}

/// Share diagnostics and name decoding with the printer's fixed-position startup record.
pub(crate) fn parse_startup_at(record: &[u8], diagnostic: usize) -> Option<StartupResponse> {
    let diagnostic_end = diagnostic.checked_add(4)?;
    let codec = codec_for_ccsid(37).expect("CP037 is a built-in codec");
    let code = codec.decode(record.get(diagnostic..diagnostic_end)?);
    if code.len() != 4
        || !matches!(code[0],48..=57|65..=90)
        || !code[1..].iter().all(|unit| (48..=57).contains(unit))
    {
        return None;
    }
    let (system, device) = startup_names_at(record, diagnostic_end).unwrap_or_default();
    Some(StartupResponse {
        code,
        system,
        device,
    })
}

pub(crate) fn startup_names_at(record: &[u8], names: usize) -> Option<(Utf16, Utf16)> {
    let fields = record.get(names..names.checked_add(18)?)?;
    let codec = codec_for_ccsid(37).expect("CP037 is a built-in codec");
    Some((name_of(&codec, &fields[..8]), name_of(&codec, &fields[8..])))
}

/// Code vocabulary uses exact UTF16 comparison; iteration order is not an API contract.
/// This owner does not import or initialize any codec.
pub mod codes {
    macro_rules! entries {
        ($(($code:expr,$meaning:literal)),+$(,)?)=>{
            const MEANINGS:&[(&[u16],&str)]=&[$(($code,$meaning)),+];
            const KNOWN:&[&[u16]]=&[$($code),+];
        };
    }
    entries! {
        (&[50, 55, 48, 50],"Device description not found."),
        (&[50, 55, 48, 51],"Controller description not found."),
        (&[50, 55, 55, 55],"Damaged device description."),
        (&[56, 57, 48, 49],"Device not varied on."),
        (&[56, 57, 48, 50],"Device not available."),
        (&[56, 57, 48, 51],"Device not valid for session."),
        (&[56, 57, 48, 54],"Session initiation failed."),
        (&[56, 57, 48, 55],"Session failure."),
        (&[56, 57, 49, 48],"Controller not valid for session."),
        (&[56, 57, 49, 54],"No matching device found."),
        (&[56, 57, 49, 55],"Not authorized to object."),
        (&[56, 57, 49, 56],"Job canceled."),
        (&[56, 57, 50, 48],"Object partially damaged."),
        (&[56, 57, 50, 49],"Communications error."),
        (&[56, 57, 50, 50],"Negative response received."),
        (&[56, 57, 50, 51],"Startup record built incorrectly."),
        (&[56, 57, 50, 53],"Creation of device failed."),
        (&[56, 57, 50, 56],"Change of device failed."),
        (&[56, 57, 50, 57],"Vary on or vary off failed."),
        (&[56, 57, 51, 48],"Message queue does not exist."),
        (&[56, 57, 51, 52],"Start-up for S/36 WSF received."),
        (&[56, 57, 51, 53],"Session rejected."),
        (&[56, 57, 51, 54],"Security failure on session attempt."),
        (&[56, 57, 51, 55],"Automatic sign-on rejected."),
        (&[56, 57, 52, 48],"Automatic configuration failed or not allowed."),
        (&[73, 57, 48, 49],"Virtual device has less function than source device."),
        (&[73, 57, 48, 50],"Session successfully started."),
        (&[73, 57, 48, 54],"Automatic sign-on requested, but not allowed. A sign-on screen will follow."),
        (&[73, 57, 48, 52],"Source system at incompatible release."),
    }
    /// The shared successful-session vocabulary is separate from candidate detection.
    pub const STARTUP_SUCCESS_CODES: &[&[u16]] =
        &[&[73, 57, 48, 49], &[73, 57, 48, 50], &[73, 57, 48, 54]];
    /// Enumerate the known code set without promising a particular order.
    pub fn known_startup_codes() -> &'static [&'static [u16]] {
        KNOWN
    }
    /// Return a meaning only for an exact whole code; inherited-property names remain unknown.
    pub fn startup_code_meaning(code: &[u16]) -> &'static str {
        MEANINGS
            .iter()
            .find(|(candidate, _)| *candidate == code)
            .map_or("unknown startup response", |(_, meaning)| *meaning)
    }
    /// Distinguish known meanings from merely well-shaped startup candidates.
    pub fn is_known_startup_code(code: &[u16]) -> bool {
        MEANINGS.iter().any(|(candidate, _)| *candidate == code)
    }
    /// Query the success vocabulary without choosing a display/printer session policy.
    pub fn is_success_startup_code(code: &[u16]) -> bool {
        STARTUP_SUCCESS_CODES.contains(&code)
    }
}
