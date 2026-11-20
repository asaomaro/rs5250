use std::fmt;

use crate::geometry::Dimensions;
use crate::screen::{ExtendedAttributes, FieldAttributes, ReplyMode, Screen, Size};

use super::{MAX_RECORD_BYTES, MAX_WORK_CELLS, structured};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecordErrorKind {
    TooLarge,
    WorkLimit,
    Truncated,
    InvalidAddress,
    InvalidStructure,
    UnsupportedCommand,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RecordError {
    pub kind: RecordErrorKind,
    pub offset: usize,
}

impl fmt::Display for RecordError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{:?} at record offset {}",
            self.kind, self.offset
        )
    }
}

impl std::error::Error for RecordError {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReadKind {
    Buffer,
    Modified,
    ModifiedAll,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Request {
    Read {
        kind: ReadKind,
        from_partition: bool,
    },
    Query(structured::QueryRequest),
    QueryResend,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Effect {
    Alarm,
    KeyboardRestored,
    Request(Request),
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Applied {
    pub effects: Vec<Effect>,
}

pub(super) struct Reader<'a> {
    remaining: &'a [u8],
    offset: usize,
}

impl<'a> Reader<'a> {
    pub(super) fn new(remaining: &'a [u8], offset: usize) -> Self {
        Self { remaining, offset }
    }

    pub(super) fn offset(&self) -> usize {
        self.offset
    }

    pub(super) fn remaining(&self) -> &'a [u8] {
        self.remaining
    }

    pub(super) fn take(&mut self, length: usize) -> Result<&'a [u8], RecordError> {
        let (data, remaining) = self
            .remaining
            .split_at_checked(length)
            .ok_or_else(|| self.error(RecordErrorKind::Truncated))?;
        self.remaining = remaining;
        self.offset += length;
        Ok(data)
    }

    pub(super) fn byte(&mut self) -> Result<u8, RecordError> {
        Ok(self.take(1)?[0])
    }

    fn address(&mut self, dimensions: Dimensions) -> Result<u16, RecordError> {
        let error = self.error(RecordErrorKind::InvalidAddress);
        let [high, low] = self
            .take(2)?
            .try_into()
            .expect("requested two address bytes");
        dimensions.decode_address([high, low]).ok_or(error)
    }

    pub(super) fn end(&self) -> Result<(), RecordError> {
        if self.remaining.is_empty() {
            Ok(())
        } else {
            Err(self.error(RecordErrorKind::InvalidStructure))
        }
    }

    pub(super) fn error(&self, kind: RecordErrorKind) -> RecordError {
        RecordError {
            kind,
            offset: self.offset,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Command {
    Write,
    Erase(Size),
    EraseUnprotected,
    Read(ReadKind),
    Structured,
}

impl Command {
    pub(super) fn read(reader: &mut Reader<'_>) -> Result<Self, RecordError> {
        let unknown = reader.error(RecordErrorKind::UnsupportedCommand);
        Ok(match reader.byte()? {
            0x01 | 0xf1 => Self::Write,
            0x05 | 0xf5 => Self::Erase(Size::Primary),
            0x0d | 0x7e => Self::Erase(Size::Alternate),
            0x0f | 0x6f => Self::EraseUnprotected,
            0x02 | 0xf2 => Self::Read(ReadKind::Buffer),
            0x06 | 0xf6 => Self::Read(ReadKind::Modified),
            0x0e | 0x6e => Self::Read(ReadKind::ModifiedAll),
            0x11 | 0xf3 => Self::Structured,
            _ => return Err(unknown),
        })
    }
}

/// Apply one complete 3270-DATA payload. The previous screen and its pending
/// effects remain private until framing and every operand have been checked.
pub fn apply_record(screen: &mut Screen, record: &[u8]) -> Result<Applied, RecordError> {
    apply_with(screen, record, |_, effect| Ok(effect)).map(|effects| Applied { effects })
}

/// A read observes the state at its wire position. Only crate code can prepare
/// effects, and the caller receives the buffered results after a full commit.
pub(super) fn apply_with<T>(
    screen: &mut Screen,
    record: &[u8],
    mut prepare: impl FnMut(&Screen, Effect) -> Result<T, RecordError>,
) -> Result<Vec<T>, RecordError> {
    if record.len() > MAX_RECORD_BYTES {
        return Err(RecordError {
            kind: RecordErrorKind::TooLarge,
            offset: MAX_RECORD_BYTES,
        });
    }
    let mut reader = Reader::new(record, 0);
    let command = Command::read(&mut reader)?;
    let mut staged = screen.clone();
    let mut results = Vec::new();
    let mut buffer = |state: &Screen, effect| {
        results.push(prepare(state, effect)?);
        Ok(())
    };
    let mut application = Application {
        buffer: &mut buffer,
        remaining_cells: MAX_WORK_CELLS,
    };
    match command {
        Command::Structured => structured::apply(&mut staged, &mut reader, &mut application)?,
        Command::Read(kind) => {
            reader.end()?;
            let request = if kind == ReadKind::Modified && staged.query_pending {
                Request::QueryResend
            } else {
                if kind == ReadKind::Modified {
                    staged.keyboard_locked = true;
                }
                Request::Read {
                    kind,
                    from_partition: false,
                }
            };
            application.emit(&staged, Effect::Request(request))?;
        }
        _ => apply_write(&mut staged, command, &mut reader, &mut application, false)?,
    }
    *screen = staged;
    Ok(results)
}

pub(super) struct Application<'a> {
    buffer: &'a mut dyn FnMut(&Screen, Effect) -> Result<(), RecordError>,
    remaining_cells: usize,
}

impl Application<'_> {
    pub(super) fn emit(&mut self, screen: &Screen, effect: Effect) -> Result<(), RecordError> {
        (self.buffer)(screen, effect)
    }

    pub(super) fn charge(&mut self, cells: u16, reader: &Reader<'_>) -> Result<(), RecordError> {
        self.remaining_cells = self
            .remaining_cells
            .checked_sub(usize::from(cells))
            .ok_or_else(|| reader.error(RecordErrorKind::WorkLimit))?;
        Ok(())
    }
}

pub(super) fn apply_write(
    screen: &mut Screen,
    command: Command,
    reader: &mut Reader<'_>,
    application: &mut Application<'_>,
    in_partition: bool,
) -> Result<(), RecordError> {
    screen.query_pending = false;
    match command {
        Command::Write => {}
        // Erase/Write enclosed by Outbound 3270DS works in the existing
        // partition. ACS changes dimensions only for the outer command (F4).
        Command::Erase(_) if in_partition => {
            application.charge(screen.dimensions().cells(), reader)?;
            screen.erase_contents();
        }
        Command::Erase(size) => {
            application.charge(screen.dimensions().cells(), reader)?;
            screen.erase(size);
        }
        Command::EraseUnprotected => {
            reader.end()?;
            application.charge(screen.dimensions().cells() * 2, reader)?;
            screen.erase_unprotected(0, 0);
            // ACS returns to zero and retains field MDT in the EAU fixed
            // counterpart. The separate Write WCC bit clears those tags (F4).
            screen.set_cursor(0);
            screen.write_address = 0;
            restore_keyboard(screen, application)?;
            return Ok(());
        }
        _ => return Err(reader.error(RecordErrorKind::UnsupportedCommand)),
    }

    let wcc = reader.byte()?;
    if wcc & 0x40 != 0 && matches!(command, Command::Erase(_)) && !in_partition {
        screen.reply_mode = ReplyMode::Field;
    }
    if wcc & 0x01 != 0 && matches!(command, Command::Write) {
        application.charge(screen.dimensions().cells(), reader)?;
        screen.reset_mdt();
    }
    if wcc & 0x04 != 0 {
        application.emit(screen, Effect::Alarm)?;
    }
    if wcc & 0x02 != 0 {
        restore_keyboard(screen, application)?;
    }

    // ACS PS3270::setDefaultSBA uses the cursor as the initial write address (F4).
    screen.write_address = screen.cursor();
    Orders {
        screen,
        attributes: ExtendedAttributes::default(),
        after_data: false,
    }
    .run(reader, application)
}

fn restore_keyboard(
    screen: &mut Screen,
    application: &mut Application<'_>,
) -> Result<(), RecordError> {
    screen.keyboard_locked = false;
    screen.aid = 0x60;
    application.emit(screen, Effect::KeyboardRestored)
}

struct Orders<'a> {
    screen: &'a mut Screen,
    attributes: ExtendedAttributes,
    after_data: bool,
}

impl Orders<'_> {
    fn run(
        &mut self,
        reader: &mut Reader<'_>,
        application: &mut Application<'_>,
    ) -> Result<(), RecordError> {
        while !reader.remaining().is_empty() {
            let byte = reader.byte()?;
            // SO/SI occupy buffer cells. ACS still recognizes subsequent
            // orders independently of the DBCS rendering context (F4).
            self.after_data = match byte {
                0x05 => {
                    application.charge(self.screen.dimensions().cells() * 2, reader)?;
                    self.screen.program_tab(self.after_data);
                    false
                }
                0x08 => {
                    self.put(reader.byte()?, true);
                    false
                }
                0x11 => {
                    self.screen.write_address = reader.address(self.screen.dimensions())?;
                    false
                }
                0x12 => {
                    let stop = reader.address(self.screen.dimensions())?;
                    let count = span(self.screen.dimensions(), self.screen.write_address, stop);
                    application.charge(self.screen.dimensions().cells() + count, reader)?;
                    self.screen
                        .erase_unprotected(self.screen.write_address, stop);
                    self.screen.write_address = stop;
                    false
                }
                0x13 => {
                    self.screen.set_cursor(self.screen.write_address);
                    false
                }
                0x1d => {
                    self.put_field(FieldAttributes::new(
                        reader.byte()?,
                        ExtendedAttributes::default(),
                    ));
                    false
                }
                0x28 => {
                    let kind = reader.byte()?;
                    let value = reader.byte()?;
                    attributes(&mut self.attributes, kind, value);
                    false
                }
                0x29 => {
                    self.put_field(field_pairs(reader, FieldAttributes::default())?);
                    false
                }
                0x2c => {
                    let old = self.screen.attribute_at(self.screen.write_address);
                    let attributes = field_pairs(reader, old.unwrap_or_default())?;
                    if old.is_some() {
                        self.put_field(attributes);
                    }
                    false
                }
                0x3c => {
                    self.repeat(reader, application)?;
                    false
                }
                _ => {
                    self.put(byte, false);
                    true
                }
            };
        }
        Ok(())
    }

    fn put(&mut self, byte: u8, graphic: bool) {
        let address = self.screen.write_address;
        self.screen
            .write_data(address, byte, self.attributes, graphic);
        self.screen.write_address = self.screen.next_position(address);
    }

    fn put_field(&mut self, attributes: FieldAttributes) {
        let address = self.screen.write_address;
        self.screen.write_field(address, attributes);
        self.screen.write_address = self.screen.next_position(address);
    }

    fn repeat(
        &mut self,
        reader: &mut Reader<'_>,
        application: &mut Application<'_>,
    ) -> Result<(), RecordError> {
        let dimensions = self.screen.dimensions();
        let end = reader.address(dimensions)?;
        let start = self.screen.write_address;
        let count = span(dimensions, start, end);
        application.charge(count, reader)?;
        let first = reader.byte()?;
        if first == 0x08 {
            let graphic = reader.byte()?;
            for _ in 0..count {
                self.put(graphic, true);
            }
            return Ok(());
        }
        let first = if matches!(first, 0x01 | 0xff) {
            0
        } else {
            first
        };
        let mut trail = None;
        let lead_max = super::dbcs_lead_max(self.screen.ccsid());
        if self.screen.dbcs_enabled()
            && self.attributes.charset != 0xf1
            && (first == 0 || (0x40..=lead_max).contains(&first))
        {
            if self.attributes.charset != 0xf8 {
                application.charge(dimensions.cells() * 2, reader)?;
            }
            if self.screen.repeat_uses_dbcs(start, self.attributes) {
                match reader.remaining().first().copied() {
                    Some(second) if repeat_pair(first, second, lead_max) => {
                        trail = Some(reader.byte()?)
                    }
                    None if first != 0 => return Err(reader.error(RecordErrorKind::Truncated)),
                    _ => {}
                }
            }
        }
        let operand = [first, trail.unwrap_or(first)];
        for offset in 0..count {
            self.put(operand[usize::from(offset % 2)], false);
        }
        // ACS completes a DBCS pair over an odd stop but leaves the write
        // address there for the next order (F4).
        if let Some(trail) = trail.filter(|_| !count.is_multiple_of(2)) {
            application.charge(1, reader)?;
            self.screen.write_data(end, trail, self.attributes, false);
        }
        Ok(())
    }
}

fn repeat_pair(first: u8, second: u8, lead_max: u8) -> bool {
    // The RA grammar accepts the DBCS space, the control pairs, and the
    // graphic range independently of the page's assigned characters (F4).
    match first {
        0 => matches!(second, 0 | 0x0c | 0x0d | 0x15 | 0x19 | 0x1c | 0x1e),
        0x40 => second == 0x40,
        0x41.. if first <= lead_max => (0x41..=0xfe).contains(&second),
        _ => false,
    }
}

fn span(dimensions: Dimensions, start: u16, end: u16) -> u16 {
    if start < end {
        end - start
    } else {
        dimensions.cells() - start + end
    }
}

fn field_pairs(
    reader: &mut Reader<'_>,
    previous: FieldAttributes,
) -> Result<FieldAttributes, RecordError> {
    let count = usize::from(reader.byte()?);
    let mut basic = previous.basic();
    let mut extended = previous.extended;
    for pair in reader.take(count * 2)?.as_chunks::<2>().0 {
        if pair[0] == 0xc0 {
            basic = pair[1];
        } else {
            attributes(&mut extended, pair[0], pair[1]);
        }
    }
    Ok(FieldAttributes::new(basic, extended))
}

fn attributes(attributes: &mut ExtendedAttributes, kind: u8, value: u8) {
    match kind {
        0x00 => *attributes = ExtendedAttributes::default(),
        0x41 => attributes.highlight = value,
        0x42 => attributes.foreground = value,
        0x43 => attributes.charset = value,
        0x45 => attributes.background = value,
        0xfe => attributes.input_control = value,
        _ => {}
    }
}
