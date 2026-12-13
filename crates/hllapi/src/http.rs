//! Synchronous loopback HTTP/1.1 POST client for `POST /api/hllapi` using only `std`.

use std::{
    env,
    io::{Read, Write},
    net::TcpStream,
    time::Duration,
};

const ENV_URL: &str = "TS5250_HLLAPI_URL";
const ENV_TOKEN: &str = "TS5250_API_TOKEN";
const DEFAULT_URL: &str = "http://127.0.0.1:3400/api/hllapi";
const TIMEOUT: Duration = Duration::from_secs(45);
const MAX_RESPONSE_BYTES: usize = 512 * 1024;

/// Parse an `http://host[:port][/path]` URL. Non-HTTP schemes are rejected.
pub(crate) fn split_url(url: &str) -> Option<(String, u16, String)> {
    let rest = url.strip_prefix("http://")?;
    let (authority, path) = match rest.find('/') {
        Some(at) => (&rest[..at], &rest[at..]),
        None => (rest, "/"),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse::<u16>().ok()?),
        None => (authority.to_string(), 80),
    };
    if host.is_empty() || host.contains(char::is_whitespace) || path.contains(char::is_whitespace) {
        return None;
    }
    Some((host, port, path.to_string()))
}

/// Post JSON to `POST /api/hllapi` and return the body only when HTTP status is 200.
pub(crate) fn post_json(body: &str) -> Option<String> {
    let url = env::var(ENV_URL).unwrap_or_else(|_| DEFAULT_URL.to_string());
    let token = env::var(ENV_TOKEN).ok().filter(|t| !t.is_empty());
    post_json_to(&url, token.as_deref(), body)
}

/// Post JSON to an explicit URL and optional bearer token (used by both runtime and tests).
pub(crate) fn post_json_to(url: &str, token: Option<&str>, body: &str) -> Option<String> {
    let (host, port, path) = split_url(url)?;
    let mut stream = TcpStream::connect((host.as_str(), port)).ok()?;
    stream.set_read_timeout(Some(TIMEOUT)).ok()?;
    stream.set_write_timeout(Some(TIMEOUT)).ok()?;

    let auth = match token {
        Some(t) if !t.contains('\r') && !t.contains('\n') => {
            format!("Authorization: Bearer {t}\r\n")
        }
        Some(_) => return None,
        None => String::new(),
    };
    let req = format!(
        "POST {path} HTTP/1.1\r\n\
         Host: {host}:{port}\r\n\
         Origin: http://{host}:{port}\r\n\
         Content-Type: application/json\r\n\
         Content-Length: {len}\r\n\
         {auth}\
         Connection: close\r\n\
         \r\n\
         {body}",
        len = body.len()
    );
    stream.write_all(req.as_bytes()).ok()?;
    stream.flush().ok()?;

    let mut raw = Vec::new();
    stream
        .take((MAX_RESPONSE_BYTES + 1) as u64)
        .read_to_end(&mut raw)
        .ok()?;
    if raw.len() > MAX_RESPONSE_BYTES {
        return None;
    }
    let text = String::from_utf8(raw).ok()?;
    parse_ok_body(&text)
}

/// Verify HTTP 200 status and return the response body (decoding chunked transfer if present).
pub(crate) fn parse_ok_body(response: &str) -> Option<String> {
    let (head, body) = response
        .split_once("\r\n\r\n")
        .or_else(|| response.split_once("\n\n"))?;
    let status_line = head.lines().next()?;
    let status_code = status_line.split_whitespace().nth(1)?;
    if status_code != "200" {
        return None;
    }
    let is_chunked = head.lines().skip(1).any(|line| {
        line.split_once(':').is_some_and(|(k, v)| {
            k.trim().eq_ignore_ascii_case("transfer-encoding")
                && v.to_ascii_lowercase().contains("chunked")
        })
    });
    if is_chunked {
        decode_chunked(body)
    } else {
        Some(body.to_string())
    }
}

fn decode_chunked(mut rest: &str) -> Option<String> {
    let mut out = String::new();
    loop {
        let (size_line, after) = rest.split_once("\r\n")?;
        let size_hex = size_line.split(';').next()?.trim();
        let size = usize::from_str_radix(size_hex, 16).ok()?;
        if size == 0 {
            return Some(out);
        }
        if after.len() < size + 2 {
            return None;
        }
        out.push_str(&after[..size]);
        if !after[size..].starts_with("\r\n") {
            return None;
        }
        rest = &after[size + 2..];
    }
}
