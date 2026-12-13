//! Minimal JSON builder and response field reader using only `std`.

/// Build the `POST /api/hllapi` JSON payload.
pub(crate) fn build_request(function: i32, data_b64: &str, length: i32, pos: i32) -> String {
    format!(
        "{{\"function\":{function},\"dataB64\":\"{data_b64}\",\"length\":{length},\"pos\":{pos}}}"
    )
}

fn find_field_value<'a>(json: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("\"{name}\"");
    let bytes = json.as_bytes();
    let mut i = 0;
    let mut in_str = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            if bytes[i..].starts_with(key.as_bytes()) {
                let mut j = i + key.len();
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b':' {
                    j += 1;
                    while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    return Some(&json[j..]);
                }
            }
            in_str = true;
        }
        i += 1;
    }
    None
}

/// Extract a signed integer field from a flat JSON object.
pub(crate) fn number_field(json: &str, name: &str) -> Option<i64> {
    let rest = find_field_value(json, name)?;
    let bytes = rest.as_bytes();
    let mut end = 0;
    if bytes.first() == Some(&b'-') {
        end = 1;
    }
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
    }
    if end == 0 || (end == 1 && bytes[0] == b'-') {
        return None;
    }
    rest[..end].parse::<i64>().ok()
}

/// Extract an unescaped string field (such as Base64 `dataB64`) from a flat JSON object.
pub(crate) fn string_field(json: &str, name: &str) -> Option<String> {
    let rest = find_field_value(json, name)?;
    let bytes = rest.as_bytes();
    if bytes.first() != Some(&b'"') {
        return None;
    }
    let mut out = String::new();
    let mut i = 1;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => return Some(out),
            b'\\' => {
                let next = *bytes.get(i + 1)?;
                match next {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    _ => return None,
                }
                i += 2;
            }
            ch => {
                out.push(ch as char);
                i += 1;
            }
        }
    }
    None
}
