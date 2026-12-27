//! Device-type and function negotiation for the empty TN3270E function set (F2, RFC 2355).
use super::TelnetError;
use crate::terminal::{TerminalOptions, valid_resource};
use zeroize::Zeroizing;

const CONNECT: u8 = 1;
const DEVICE_TYPE: u8 = 2;
const FUNCTIONS: u8 = 3;
const IS: u8 = 4;
const REASON: u8 = 5;
const REJECT: u8 = 6;
const REQUEST: u8 = 7;
const SEND: u8 = 8;

#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub(super) enum Extended {
    #[default]
    Idle,
    DeviceOffer,
    DeviceResult,
    Functions {
        countered: bool,
    },
    Ready,
}

impl Extended {
    pub(super) fn receive(
        &mut self,
        body: &[u8],
        options: &TerminalOptions,
        assigned: &mut Option<Zeroizing<String>>,
    ) -> Result<Option<Zeroizing<Vec<u8>>>, TelnetError> {
        let mut response = Zeroizing::new(Vec::new());
        match (*self, body) {
            (Self::DeviceOffer, [SEND, DEVICE_TYPE]) => {
                let terminal = options.terminal_type(true);
                let name = options.resource_name();
                let length = 2 + terminal.len() + name.map_or(0, |name| 1 + name.len());
                response
                    .try_reserve_exact(length)
                    .map_err(|_| TelnetError::Allocation)?;
                response.extend_from_slice(&[DEVICE_TYPE, REQUEST]);
                response.extend_from_slice(terminal.as_bytes());
                if let Some(name) = name {
                    response.push(CONNECT);
                    response.extend_from_slice(name.as_bytes());
                }
                *self = Self::DeviceResult;
            }
            (Self::DeviceResult, [DEVICE_TYPE, REJECT, REASON, code]) => {
                return Err(TelnetError::DeviceRejected(*code));
            }
            (Self::DeviceResult, [DEVICE_TYPE, IS, info @ ..]) => {
                let (device_type, device_name) = match info.iter().position(|&byte| byte == CONNECT)
                {
                    Some(index) => (&info[..index], Some(&info[index + 1..])),
                    None => (info, None),
                };
                if device_type.is_empty() || !device_type.iter().all(u8::is_ascii_graphic) {
                    return Err(TelnetError::InvalidSubnegotiation);
                }
                // ACS accepts the confirmed type even when the host omits its assigned name (F2).
                if let Some(device) = device_name {
                    if !valid_resource(device) {
                        return Err(TelnetError::InvalidSubnegotiation);
                    }
                    let device = std::str::from_utf8(device).expect("validated ASCII device name");
                    *assigned = Some(Zeroizing::new(device.into()));
                }
                response.extend_from_slice(&[FUNCTIONS, REQUEST]);
                *self = Self::Functions { countered: false };
            }
            (Self::Functions { .. }, [FUNCTIONS, IS]) => {
                *self = Self::Ready;
                return Ok(None);
            }
            (Self::Functions { .. }, [FUNCTIONS, REQUEST]) => {
                response.extend_from_slice(&[FUNCTIONS, IS]);
                *self = Self::Ready;
            }
            (Self::Functions { countered: false }, [FUNCTIONS, REQUEST, ..]) => {
                response.extend_from_slice(&[FUNCTIONS, REQUEST]);
                *self = Self::Functions { countered: true };
            }
            _ => return Err(TelnetError::UnexpectedNegotiation),
        }
        Ok(Some(response))
    }
}
