use super::{MAX_HEADER_BYTES, Parameter, Sequence};

pub(super) const MAX_PARAMETERS: usize = 32;
pub(super) const MAX_SUBPARAMETERS: usize = 8;

#[derive(Default)]
pub(super) struct Header {
    length: usize,
    prefix: Option<u8>,
    parameters: Vec<Parameter>,
    intermediates: Vec<u8>,
    has_arguments: bool,
    value: Option<u16>,
    group: Option<Vec<Option<u16>>>,
}

impl Header {
    pub(super) fn push(&mut self, byte: u8) -> bool {
        if self.length == MAX_HEADER_BYTES {
            return false;
        }
        match byte {
            0x20..=0x2f => self.intermediates.push(byte),
            0x30..=0x3b if self.intermediates.is_empty() => {
                if !self.push_argument(byte) {
                    return false;
                }
            }
            0x3c..=0x3f if self.length == 0 => self.prefix = Some(byte),
            _ => return false,
        }
        self.length += 1;
        true
    }

    // Detect overflow on the offending byte so even an embedded C0 cannot
    // have a side effect after the control entered its discard state.
    fn push_argument(&mut self, byte: u8) -> bool {
        self.has_arguments = true;
        match byte {
            b';' => {
                if self.parameters.len() == MAX_PARAMETERS - 1 {
                    return false;
                }
                self.finish_parameter();
            }
            b':' => {
                let group = self.group.get_or_insert_with(Vec::new);
                if group.len() == MAX_SUBPARAMETERS - 1 {
                    return false;
                }
                group.push(self.value.take());
            }
            _ => {
                let Some(value) = append_digit(self.value.unwrap_or_default(), byte) else {
                    return false;
                };
                self.value = Some(value);
            }
        }
        true
    }

    /// Preserve omitted values separately from zero, including colon forms.
    fn finish_parameter(&mut self) {
        let value = self.value.take();
        let parameter = match self.group.take() {
            Some(mut parts) => {
                parts.push(value);
                Parameter::Group(parts)
            }
            None => Parameter::Value(value),
        };
        self.parameters.push(parameter);
    }

    pub(super) fn finish(mut self, final_byte: u8) -> Sequence {
        if self.has_arguments {
            self.finish_parameter();
        }
        Sequence {
            prefix: self.prefix,
            intermediates: self.intermediates,
            final_byte,
            parameters: self.parameters,
        }
    }
}

pub(super) fn number(bytes: &[u8]) -> Option<u16> {
    bytes
        .iter()
        .try_fold(0u16, |value, &byte| append_digit(value, byte))
}

fn append_digit(value: u16, byte: u8) -> Option<u16> {
    if !byte.is_ascii_digit() {
        return None;
    }
    value.checked_mul(10)?.checked_add(u16::from(byte - b'0'))
}
