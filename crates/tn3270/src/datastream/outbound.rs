//! Outbound display records use the host plane. Only the transport-facing
//! byte owner can expose the contents, including data from non-display fields.

use zeroize::Zeroizing;

use crate::{
    geometry::coded_six,
    screen::{Data, ExtendedAttributes, FieldAttributes, ReplyMode, Screen, Slot},
    telnet::WireBytes,
};

use super::{
    MAX_RECORD_BYTES,
    inbound::{Effect, ReadKind, RecordError, RecordErrorKind, Request, apply_with},
    query,
};

const MAX_REPLY_BYTES: usize = 256 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FunctionKey(u8);

impl FunctionKey {
    pub const fn new(number: u8) -> Option<Self> {
        if number >= 1 && number <= 24 {
            Some(Self(number))
        } else {
            None
        }
    }

    pub const fn number(self) -> u8 {
        self.0
    }

    const fn code(self) -> u8 {
        match self.0 {
            1..=9 => 0xf0 + self.0,
            10..=12 => 0x7a + (self.0 - 10),
            13..=21 => 0xc1 + (self.0 - 13),
            _ => 0x4a + (self.0 - 22),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Aid {
    Enter,
    Clear,
    Pa1,
    Pa2,
    Pa3,
    Pf(FunctionKey),
}

impl Aid {
    const fn code(self) -> u8 {
        match self {
            Self::Enter => 0x7d,
            Self::Clear => 0x6d,
            Self::Pa1 => 0x6c,
            Self::Pa2 => 0x6e,
            Self::Pa3 => 0x6b,
            Self::Pf(key) => key.code(),
        }
    }

    /// Submit this AID without checking `keyboard_locked`, used for host
    /// interrupt keys (e.g. IBM i Attention / System Request).
    pub(crate) fn submit_bypass_lock(self, screen: &mut Screen) -> WireBytes {
        screen.aid = self.code();
        screen.keyboard_locked = true;
        if self == Self::Clear {
            screen.erase_contents();
        }
        WireBytes::from_owned(read(screen, ReadKind::Modified))
    }
}

#[derive(Debug, Eq, PartialEq)]
pub enum HostEvent {
    Send(WireBytes),
    Alarm,
    KeyboardRestored,
}

/// Apply a host record and prepare its responses at their positions within
/// that record, with one commit point for both the responses and the screen.
pub fn apply_host_record(
    screen: &mut Screen,
    record: &[u8],
    extended: bool,
) -> Result<Vec<HostEvent>, RecordError> {
    let mut remaining = MAX_REPLY_BYTES;
    apply_with(screen, record, |state, effect| {
        let limit_error = RecordError {
            kind: RecordErrorKind::WorkLimit,
            offset: record.len(),
        };
        let data = match effect {
            Effect::Alarm => return Ok(HostEvent::Alarm),
            Effect::KeyboardRestored => return Ok(HostEvent::KeyboardRestored),
            Effect::Request(Request::Query(request)) => bounded_query(
                query::build(state, request, extended),
                &mut remaining,
                limit_error,
            )?,
            Effect::Request(Request::QueryResend) => {
                bounded_query(query::resend(state, extended), &mut remaining, limit_error)?
            }
            Effect::Request(Request::Read { kind, .. }) => {
                let capacity = read_capacity(state, kind);
                remaining = remaining
                    .checked_sub(capacity)
                    .filter(|_| capacity <= MAX_RECORD_BYTES - 5)
                    .ok_or(limit_error)?;
                read(state, kind)
            }
        };
        Ok(HostEvent::Send(WireBytes::from_owned(data)))
    })
}

fn bounded_query(
    data: Vec<u8>,
    remaining: &mut usize,
    error: RecordError,
) -> Result<Zeroizing<Vec<u8>>, RecordError> {
    *remaining = remaining.checked_sub(data.capacity()).ok_or(error)?;
    Ok(Zeroizing::new(data))
}

/// Send a keyboard AID from an unlocked screen and retain it for a later
/// host-initiated Read. Clear also discards the contents of the active screen.
pub fn submit_aid(screen: &mut Screen, aid: Aid) -> Option<WireBytes> {
    if screen.keyboard_locked() {
        return None;
    }
    Some(aid.submit_bypass_lock(screen))
}

fn short_read(screen: &Screen, kind: ReadKind) -> bool {
    kind == ReadKind::Modified && (0x6b..=0x6e).contains(&screen.aid)
}

fn read_capacity(screen: &Screen, kind: ReadKind) -> usize {
    if short_read(screen, kind) {
        return 1;
    }
    // Size the owned bytes once so a reallocation cannot leave decoded field
    // data in the previous allocation. Each slot has one bounded representation.
    let bytes_per_slot = match (screen.reply_mode(), kind) {
        (ReplyMode::Character { .. }, _) => 14,
        (ReplyMode::ExtendedField, ReadKind::Buffer) => 14,
        (_, ReadKind::Buffer) => 2,
        _ => 3,
    };
    usize::from(screen.dimensions().cells()) * bytes_per_slot + 3
}

fn read(screen: &Screen, kind: ReadKind) -> Zeroizing<Vec<u8>> {
    let mut bytes = Zeroizing::new(Vec::with_capacity(read_capacity(screen, kind)));
    bytes.push(screen.aid);
    if short_read(screen, kind) {
        return bytes;
    }
    let mut writer = ScreenWriter {
        bytes,
        requested: match screen.reply_mode() {
            ReplyMode::Character { attributes } => attributes,
            _ => &[],
        },
        previous: ExtendedAttributes::default(),
    };
    writer.address(screen, screen.cursor());
    match kind {
        ReadKind::Buffer => writer.buffer(screen),
        ReadKind::Modified | ReadKind::ModifiedAll => writer.modified(screen),
    }
    writer.bytes
}

const ATTRIBUTE_ORDER: [u8; 5] = [0x41, 0x42, 0x45, 0x43, 0xfe];

struct ScreenWriter<'a> {
    bytes: Zeroizing<Vec<u8>>,
    requested: &'a [u8],
    previous: ExtendedAttributes,
}

impl ScreenWriter<'_> {
    fn address(&mut self, screen: &Screen, position: u16) {
        self.bytes.extend(
            screen
                .dimensions()
                .encode_address(position)
                .expect("valid screen position"),
        );
    }

    fn buffer(&mut self, screen: &Screen) {
        let mut field_charset = screen
            .field_at(0)
            .map_or(0, |field| field.attributes.extended.charset);
        for slot in screen.slots() {
            match *slot {
                Slot::Field(attributes) => {
                    field_charset = attributes.extended.charset;
                    self.field(attributes, screen.reply_mode());
                }
                Slot::Data(data) => self.data(data, field_charset),
            }
        }
    }

    fn modified(&mut self, screen: &Screen) {
        let slots = screen.slots();
        let mut formatted = false;
        for (index, slot) in slots.iter().enumerate() {
            let Slot::Field(field) = *slot else {
                continue;
            };
            formatted = true;
            if !field.is_modified() {
                continue;
            }
            let start = screen.next_position(index as u16);
            self.bytes.push(0x11);
            self.address(screen, start);
            for slot in slots[index + 1..].iter().chain(&slots[..index]) {
                let Slot::Data(data) = *slot else {
                    break;
                };
                if data.byte != 0 {
                    self.data(data, field.extended.charset);
                }
            }
        }
        if !formatted {
            for slot in slots {
                if let Slot::Data(data) = *slot
                    && data.byte != 0
                {
                    self.data(data, 0);
                }
            }
        }
    }

    fn field(&mut self, attributes: FieldAttributes, mode: &ReplyMode) {
        let basic = attributes.basic();
        if *mode == ReplyMode::Field {
            self.bytes.extend([0x1d, coded_six(basic)]);
            return;
        }

        // ACS omits the basic pair in SFE when the value is zero (F6).
        let start = self.bytes.len();
        self.bytes.extend([0x29, 0]);
        if basic != 0 {
            self.bytes.extend([0xc0, coded_six(basic)]);
        }
        for code in ATTRIBUTE_ORDER {
            let value = attribute_value(attributes.extended, code);
            if value != 0 {
                self.bytes.extend([code, value]);
            }
        }
        self.bytes[start + 1] = ((self.bytes.len() - start - 2) / 2) as u8;
    }

    fn data(&mut self, data: Data, field_charset: u8) {
        for code in ATTRIBUTE_ORDER {
            if code == 0xfe || !self.requested.contains(&code) {
                continue;
            }
            let value = attribute_value(data.attributes, code);
            if attribute_value(self.previous, code) != value {
                self.bytes.extend([0x28, code, value]);
            }
        }
        self.previous = data.attributes;
        let charset = if data.attributes.charset == 0 {
            field_charset
        } else {
            data.attributes.charset
        };
        let charset_sent = data.attributes.charset == 0xf1 && self.requested.contains(&0x43);
        if data.graphic || (charset == 0xf1 && !charset_sent) {
            self.bytes.push(0x08);
        }
        self.bytes.push(data.byte);
    }
}

fn attribute_value(attributes: ExtendedAttributes, id: u8) -> u8 {
    match id {
        0x41 => attributes.highlight,
        0x42 => attributes.foreground,
        0x43 => attributes.charset,
        0x45 => attributes.background,
        0xfe => attributes.input_control,
        _ => unreachable!("the serializer only visits supported attribute types"),
    }
}
