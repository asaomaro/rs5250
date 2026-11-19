//! Physical GUI decoration uses the same host cells and translation context as normal WTD.

use super::{
    error::DisplayError,
    frame::{DbcsRole, Frame, PhysicalCell, Translated},
    limits::Ledger,
    text,
};
use crate::screen::{
    attributes::DisplayAttribute, error::ScreenResource as R, scrollbar::ScrollbarGlyph,
};

pub(super) struct Painter<'a> {
    pub(super) frame: &'a mut Frame,
    ledger: &'a mut Ledger,
    ccsid: u32,
    extended: bool,
    touched: Option<(usize, usize)>,
}

impl<'a> Painter<'a> {
    pub(super) fn new(frame: &'a mut Frame, ledger: &'a mut Ledger, ccsid: u32) -> Self {
        Self {
            frame,
            ledger,
            ccsid,
            extended: false,
            touched: None,
        }
    }

    pub(super) fn finish(self, start: usize, length: usize) -> Result<(), DisplayError> {
        text::finish_run(
            self.frame,
            start,
            length,
            self.extended,
            self.ccsid,
            self.ledger,
        )
    }

    pub(super) fn finish_writes(self) -> Result<(), DisplayError> {
        if let Some((first, last)) = self.touched {
            self.finish(first, last - first + 1)?;
        }
        Ok(())
    }

    pub(super) fn cell(&mut self, index: usize, value: u16) -> Result<(), DisplayError> {
        let marker = u8::try_from(value)
            .ok()
            .and_then(|byte| DisplayAttribute::new(byte).ok());
        self.write(index, (value & 0xff) as u8, marker)
    }

    /// Choice labels carry host text, so a byte that looks like an attribute stays data.
    pub(super) fn data(&mut self, index: usize, value: u8) -> Result<(), DisplayError> {
        self.write(index, value, None)
    }

    fn write(
        &mut self,
        index: usize,
        host: u8,
        marker: Option<DisplayAttribute>,
    ) -> Result<(), DisplayError> {
        self.ledger.screen.charge(R::Work, 1)?;
        let old = self.frame.physical(index)?;
        self.extended |=
            old.dbcs != DbcsRole::None || old.field_attribute || matches!(host, 14 | 15);
        let translated = match (marker, host) {
            (_, 0) => Translated::WireUnit(0),
            (Some(_), _) => Translated::Scalar(' '),
            _ => Translated::Scalar(text::byte_text(self.ccsid, host)?),
        };
        *self.frame.physical_mut(index)? = PhysicalCell {
            host,
            scrollbar: None,
            unicode: None,
            nls: None,
            dbcs: DbcsRole::None,
            translated,
            marker,
            attribute: old.attribute,
            input_mdt: false,
            field_attribute: marker.is_some(),
        };
        self.touched = Some(self.touched.map_or((index, index), |(first, last)| {
            (first.min(index), last.max(index))
        }));
        Ok(())
    }

    pub(super) fn line(
        &mut self,
        start: usize,
        stride: usize,
        count: usize,
        value: u16,
    ) -> Result<(), DisplayError> {
        for offset in 0..count {
            self.cell(start + offset * stride, value)?;
        }
        Ok(())
    }

    pub(super) fn scrollbar(
        &mut self,
        start: usize,
        stride: usize,
        count: usize,
        glyph: ScrollbarGlyph,
    ) -> Result<(), DisplayError> {
        for offset in 0..count {
            let at = start + offset * stride;
            self.cell(at, glyph.paint.wire(glyph.axis))?;
            self.frame.physical_mut(at)?.scrollbar = Some(glyph);
        }
        Ok(())
    }
}
