//! RFC 1572 response encoding shared by the character and 3270 terminals.
//! Values come only from the caller's allowlist.

use zeroize::Zeroizing;

const VAR: u8 = 0;
const VALUE: u8 = 1;
const ESC: u8 = 2;
const USERVAR: u8 = 3;
const SEND: u8 = 1;
const IS: u8 = 0;

pub const MAX_BYTES: usize = 4096;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EnvironmentError {
    Malformed,
    Limit,
    Allocation,
}

/// Build a complete IS payload in the peer's requested order. A requested
/// name without an allowed value is represented as undefined.
pub fn reply(
    request: &[u8],
    variables: &[(&[u8], Option<&str>)],
) -> Result<Zeroizing<Vec<u8>>, EnvironmentError> {
    if request.len() > MAX_BYTES {
        return Err(EnvironmentError::Limit);
    }
    let mut request = request
        .strip_prefix(&[SEND])
        .ok_or(EnvironmentError::Malformed)?;
    let mut out = Zeroizing::new(Vec::new());
    out.try_reserve_exact(MAX_BYTES)
        .map_err(|_| EnvironmentError::Allocation)?;
    out.push(IS);
    if request.is_empty() {
        write_default(&mut out, variables)?;
    }
    let mut name = Zeroizing::new(Vec::new());
    name.try_reserve_exact(request.len())
        .map_err(|_| EnvironmentError::Allocation)?;
    while let Some((&kind, tail)) = request.split_first() {
        if kind != VAR && kind != USERVAR {
            return Err(EnvironmentError::Malformed);
        }
        let mut used = 0;
        name.clear();
        while let Some(&byte) = tail.get(used) {
            match byte {
                VAR | USERVAR => break,
                VALUE => return Err(EnvironmentError::Malformed),
                ESC => {
                    let escaped = tail
                        .get(used + 1)
                        .copied()
                        .filter(|&value| value <= USERVAR)
                        .ok_or(EnvironmentError::Malformed)?;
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
                write_default(&mut out, variables)?;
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
) -> Result<(), EnvironmentError> {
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
) -> Result<(), EnvironmentError> {
    let length = 1 + escaped_len(name) + value.map_or(0, |text| 1 + escaped_len(text.as_bytes()));
    if out.len() + length > MAX_BYTES {
        return Err(EnvironmentError::Limit);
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
