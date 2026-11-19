//! ACS DS5250::processWSF layout and synthetic observations in native-tn5250-session F8.
use super::effects::QueryKind;
use crate::{
    WireError,
    protocol::gds::{self, RecordOptions},
    terminal_type::{ScreenSize, is_dbcs_ccsid},
};

const PUT_GET: u8 = 3;
const INPUT_HEADER: [u8; 3] = [0, 0, 0x88];
const WSF_CLASS: u8 = 0xd9;
const DEVICE_QUERY: u8 = 0x70;
const CHARSET_QUERY: u8 = 0x72;
const DEVICE_FIELD_BYTES: usize = 68;
const EOR_BYTES: u16 = 2;
const CHARSET_SUMMARY: [u8; 9] = [0, 9, WSF_CLASS, CHARSET_QUERY, 0x80, 0, 3, 1, 4];
const CHARSET_UNICODE: [u8; 12] = [
    0,
    12,
    WSF_CLASS,
    CHARSET_QUERY,
    0xc0,
    0,
    0x34,
    0xb0,
    0x44,
    0xb0,
    0x04,
    0xb0,
];
const GDS_HEADER_BYTES: usize = 10;

/// Compute the logical reply bound before generating the buffer or adding Telnet framing.
pub const fn query_reply_gds_len(query: QueryKind) -> usize {
    let field_len = match query {
        QueryKind::DeviceCapabilities => DEVICE_FIELD_BYTES,
        QueryKind::Unicode => CHARSET_UNICODE.len(),
        QueryKind::CharsetSummary => CHARSET_SUMMARY.len(),
    };
    GDS_HEADER_BYTES + INPUT_HEADER.len() + field_len
}

/// The caller selects which advertised feature group its presentation can operate.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum DisplayProfile {
    #[default]
    Standard,
    Enhanced,
}

/// Display capabilities come from the same declaration and geometry as the display owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayCapabilities {
    pub ccsid: u32,
    pub alternate: ScreenSize,
    pub unicode: bool,
    pub profile: DisplayProfile,
}

/// Compose the ACS D9/70 fields from the selected profile (webview-capabilities F1/F2).
fn device_field(capabilities: DisplayCapabilities) -> [u8; DEVICE_FIELD_BYTES] {
    let mut field = [0; DEVICE_FIELD_BYTES];
    let dbcs = is_dbcs_ccsid(capabilities.ccsid);
    field[0..2].copy_from_slice(&(DEVICE_FIELD_BYTES as u16).to_be_bytes());
    field[2..5].copy_from_slice(&[WSF_CLASS, DEVICE_QUERY, 0x80]);
    field[5] = if dbcs { 5 } else { 6 };
    field[7..9].copy_from_slice(&[3, 2]);
    field[26] = 1;
    let display_type = if dbcs {
        [0xf5, 0xf5, 0xf5, 0xf5, 0xc3, 0xf0, 0xf1]
    } else {
        [0xf3, 0xf1, 0xf7, 0xf9, 0xf0, 0xf0, 0xf2]
    };
    field[27..34].copy_from_slice(&display_type);
    field[34..36].fill(1);
    field[39..43].copy_from_slice(&[0x70, 0x12, 1, 0xf4]);
    field[43] = if capabilities.unicode { 0x40 } else { 0 };
    field[46] = 0x7b;
    field[47] = match capabilities.alternate {
        ScreenSize::Size24x80 => 0x11,
        ScreenSize::Size27x132 => 0x31,
    };
    field[49] = (if dbcs { 0x40 } else { 0 }) | u8::from(capabilities.unicode);
    if capabilities.profile == DisplayProfile::Enhanced {
        field[50..52].copy_from_slice(&[0x0f, 0xc8]);
        if dbcs {
            field[58..60].fill(1);
        }
    }
    field
}

/// Make the GDS bytes consumed by Telnet framing. Only D9/72 declares the separate EOR bytes.
/// Do not pass this outbound exception to a normal inbound GDS parser (native-tn5250-session F8).
pub fn query_reply(
    query: QueryKind,
    capabilities: DisplayCapabilities,
) -> Result<Vec<u8>, WireError> {
    let device;
    let field: &[u8] = match query {
        QueryKind::DeviceCapabilities => {
            device = device_field(capabilities);
            &device
        }
        QueryKind::Unicode => &CHARSET_UNICODE,
        QueryKind::CharsetSummary => &CHARSET_SUMMARY,
    };
    let mut input = [0; INPUT_HEADER.len() + DEVICE_FIELD_BYTES];
    input[..INPUT_HEADER.len()].copy_from_slice(&INPUT_HEADER);
    let end = query_reply_gds_len(query) - GDS_HEADER_BYTES;
    input[INPUT_HEADER.len()..end].copy_from_slice(field);
    let mut reply = gds::build_record(
        PUT_GET,
        &input[..end],
        RecordOptions {
            flag2: 0x80,
            ..Default::default()
        },
    )?;
    if query != QueryKind::DeviceCapabilities {
        // Both possible charset replies are fixed below 32 bytes.
        let declared = reply.len() as u16 + EOR_BYTES;
        reply[..2].copy_from_slice(&declared.to_be_bytes());
    }
    Ok(reply)
}
