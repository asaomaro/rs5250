//! Only explicitly configured terminal attributes are available to NEW-ENVIRON (D1, RFC 1572).
use super::{TelnetError, framing::MAX_SUBNEGOTIATION_BYTES};
use crate::terminal::TerminalOptions;
use zeroize::Zeroizing;

const VAR: u8 = 0;
const VALUE: u8 = 1;
const ESC: u8 = 2;
const USERVAR: u8 = 3;
const SEND: u8 = 1;
const IS: u8 = 0;

pub(super) fn response(
    request: &[u8],
    options: &TerminalOptions,
) -> Result<Zeroizing<Vec<u8>>, TelnetError> {
    let mut request = request
        .strip_prefix(&[SEND])
        .ok_or(TelnetError::InvalidSubnegotiation)?;
    let environment = options.environment();
    let page = environment.map(|v| v.code_page.to_string());
    let charset = environment.map(|v| v.char_set.to_string());
    let variables: [(&[u8], Option<&str>); 4] = [
        (b"KBDTYPE", environment.map(|v| v.kbd_type)),
        (b"CODEPAGE", page.as_deref()),
        (b"CHARSET", charset.as_deref()),
        (b"DEVNAME", options.device_name()),
    ];
    let mut out = Zeroizing::new(Vec::new());
    out.try_reserve_exact(MAX_SUBNEGOTIATION_BYTES)
        .map_err(|_| TelnetError::Allocation)?;
    out.push(IS);
    if request.is_empty() {
        write_default(&mut out, &variables)?;
    }
    let mut name = Zeroizing::new(Vec::new());
    name.try_reserve_exact(request.len())
        .map_err(|_| TelnetError::Allocation)?;
    while let Some((&kind, tail)) = request.split_first() {
        if kind != VAR && kind != USERVAR {
            return Err(TelnetError::InvalidSubnegotiation);
        }
        let mut used = 0;
        name.clear();
        while let Some(&byte) = tail.get(used) {
            match byte {
                VAR | USERVAR => break,
                VALUE => return Err(TelnetError::InvalidSubnegotiation),
                ESC => {
                    let escaped = tail
                        .get(used + 1)
                        .copied()
                        .filter(|&value| value <= USERVAR)
                        .ok_or(TelnetError::InvalidSubnegotiation)?;
                    name.push(escaped);
                    used += 2;
                }
                _ => {
                    name.push(byte);
                    used += 1;
                }
            }
        }
        request = &tail[used..];
        if name.is_empty() {
            if kind == USERVAR {
                write_default(&mut out, &variables)?;
            }
        } else {
            let value = if kind == USERVAR {
                variables
                    .iter()
                    .find(|(key, _)| *key == name.as_slice())
                    .and_then(|(_, value)| *value)
            } else {
                None
            };
            write_variable(&mut out, kind, &name, value)?;
        }
    }
    Ok(out)
}

fn write_default(
    out: &mut Vec<u8>,
    variables: &[(&[u8], Option<&str>)],
) -> Result<(), TelnetError> {
    for (name, value) in variables {
        if let Some(value) = value {
            write_variable(out, USERVAR, name, Some(value))?;
        }
    }
    Ok(())
}

fn write_variable(
    out: &mut Vec<u8>,
    kind: u8,
    name: &[u8],
    value: Option<&str>,
) -> Result<(), TelnetError> {
    let length = 1 + escaped_len(name) + value.map_or(0, |text| 1 + escaped_len(text.as_bytes()));
    if out.len() + length > MAX_SUBNEGOTIATION_BYTES {
        return Err(TelnetError::SubnegotiationLimit);
    }
    out.push(kind);
    append_escaped(out, name);
    if let Some(value) = value {
        out.push(VALUE);
        append_escaped(out, value.as_bytes());
    }
    Ok(())
}

fn escaped_len(bytes: &[u8]) -> usize {
    bytes.len() + bytes.iter().filter(|&&byte| byte <= USERVAR).count()
}

fn append_escaped(out: &mut Vec<u8>, bytes: &[u8]) {
    for &byte in bytes {
        if byte <= USERVAR {
            out.push(ESC);
        }
        out.push(byte);
    }
}
