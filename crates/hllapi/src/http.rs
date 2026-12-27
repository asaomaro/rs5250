//! Synchronous loopback HTTP/1.1 POST client for `POST /api/hllapi` using only `std`.

use std::{
    env,
    io::{Read, Write},
    net::TcpStream,
    time::Duration,
};

const ENV_HLLAPI_URL_PRIMARY: &str = "RS5250_HLLAPI_URL";
const ENV_HLLAPI_URL_FALLBACK: &str = "TS5250_HLLAPI_URL";
const ENV_BASE_URL_PRIMARY: &str = "RS5250_URL";
const ENV_BASE_URL_FALLBACK: &str = "TS5250_URL";
const ENV_TOKEN_VARS: [&str; 4] = [
    "RS5250_API_TOKEN",
    "RS5250_BEARER",
    "TS5250_API_TOKEN",
    "TS5250_BEARER",
];
const DEFAULT_URL: &str = "http://127.0.0.1:8080/api/hllapi";
const TIMEOUT: Duration = Duration::from_secs(45);
const MAX_RESPONSE_BYTES: usize = 512 * 1024;

/// Parse an `http://host[:port][/path]` or `http://[ipv6][:port][/path]` URL.
/// Non-HTTP schemes are rejected. Returned `host` is unbracketed for `TcpStream::connect`.
pub(crate) fn split_url(url: &str) -> Option<(String, u16, String)> {
    let rest = url.strip_prefix("http://")?;
    let (authority, path) = match rest.find('/') {
        Some(at) => (&rest[..at], &rest[at..]),
        None => (rest, "/"),
    };
    let (host, port) = if let Some(inner) = authority.strip_prefix('[') {
        let end = inner.find(']')?;
        let host_part = &inner[..end];
        let after = &inner[end + 1..];
        let port = if after.is_empty() {
            80
        } else if let Some(p) = after.strip_prefix(':') {
            p.parse::<u16>().ok()?
        } else {
            return None;
        };
        (host_part.to_string(), port)
    } else {
        match authority.rsplit_once(':') {
            Some((h, p)) => (h.to_string(), p.parse::<u16>().ok()?),
            None => (authority.to_string(), 80),
        }
    };
    if host.is_empty() || host.contains(char::is_whitespace) || path.contains(char::is_whitespace) {
        return None;
    }
    Some((host, port, path.to_string()))
}

fn resolve_hllapi_url(
    hllapi_primary: Option<String>,
    hllapi_fallback: Option<String>,
    base_primary: Option<String>,
    base_fallback: Option<String>,
) -> String {
    if let Some(url) = hllapi_primary
        .filter(|s| !s.trim().is_empty())
        .or_else(|| hllapi_fallback.filter(|s| !s.trim().is_empty()))
    {
        return url.trim().to_owned();
    }
    if let Some(base) = base_primary
        .filter(|s| !s.trim().is_empty())
        .or_else(|| base_fallback.filter(|s| !s.trim().is_empty()))
    {
        let trimmed = base.trim().trim_end_matches('/');
        if trimmed.ends_with("/api/hllapi") {
            return trimmed.to_owned();
        }
        return format!("{trimmed}/api/hllapi");
    }
    DEFAULT_URL.to_string()
}

/// Post JSON to `POST /api/hllapi` and return the body only when HTTP status is 200.
pub(crate) fn post_json(body: &str) -> Option<String> {
    let url = resolve_hllapi_url(
        env::var(ENV_HLLAPI_URL_PRIMARY).ok(),
        env::var(ENV_HLLAPI_URL_FALLBACK).ok(),
        env::var(ENV_BASE_URL_PRIMARY).ok(),
        env::var(ENV_BASE_URL_FALLBACK).ok(),
    );
    let token = ENV_TOKEN_VARS
        .iter()
        .find_map(|name| env::var(name).ok().filter(|t| !t.is_empty()));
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
    let header_host = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.clone()
    };
    let req = format!(
        "POST {path} HTTP/1.1\r\n\
         Host: {header_host}:{port}\r\n\
         Origin: http://{header_host}:{port}\r\n\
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
    parse_ok_body(&raw)
}

/// Verify HTTP 200 status and return the response body (decoding chunked transfer if present).
pub(crate) fn parse_ok_body(response: &[u8]) -> Option<String> {
    let (head_bytes, body) = if let Some(pos) = response.windows(4).position(|w| w == b"\r\n\r\n") {
        (&response[..pos], &response[pos + 4..])
    } else if let Some(pos) = response.windows(2).position(|w| w == b"\n\n") {
        (&response[..pos], &response[pos + 2..])
    } else {
        return None;
    };
    let head = std::str::from_utf8(head_bytes).ok()?;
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
        String::from_utf8(body.to_vec()).ok()
    }
}

fn decode_chunked(mut rest: &[u8]) -> Option<String> {
    let mut out = Vec::new();
    loop {
        let crlf = rest.windows(2).position(|w| w == b"\r\n")?;
        let size_line = std::str::from_utf8(&rest[..crlf]).ok()?;
        let size_hex = size_line.split(';').next()?.trim();
        let size = usize::from_str_radix(size_hex, 16).ok()?;
        rest = &rest[crlf + 2..];
        if size == 0 {
            return String::from_utf8(out).ok();
        }
        if rest.len() < size + 2 {
            return None;
        }
        if &rest[size..size + 2] != b"\r\n" {
            return None;
        }
        out.extend_from_slice(&rest[..size]);
        if out.len() > MAX_RESPONSE_BYTES {
            return None;
        }
        rest = &rest[size + 2..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_url_handles_ipv4_and_bracketed_ipv6() {
        assert_eq!(
            split_url("http://127.0.0.1:8080/api/hllapi"),
            Some(("127.0.0.1".to_owned(), 8080, "/api/hllapi".to_owned()))
        );
        assert_eq!(
            split_url("http://[::1]:8080/api/hllapi"),
            Some(("::1".to_owned(), 8080, "/api/hllapi".to_owned()))
        );
        assert_eq!(
            split_url("http://[::1]/api/hllapi"),
            Some(("::1".to_owned(), 80, "/api/hllapi".to_owned()))
        );
        assert_eq!(split_url("http://[::1/api/hllapi"), None);
        assert_eq!(split_url("http://[::1]abc/api/hllapi"), None);
        assert_eq!(split_url("https://[::1]:8080/api/hllapi"), None);
    }

    #[test]
    fn resolve_hllapi_url_prefers_rs5250_and_defaults_to_8080() {
        assert_eq!(
            resolve_hllapi_url(None, None, None, None),
            "http://127.0.0.1:8080/api/hllapi"
        );
        assert_eq!(
            resolve_hllapi_url(None, None, Some("http://[::1]:9000/".to_owned()), None),
            "http://[::1]:9000/api/hllapi"
        );
        assert_eq!(
            resolve_hllapi_url(
                None,
                None,
                Some("http://127.0.0.1:8081".to_owned()),
                Some("http://127.0.0.1:8082".to_owned()),
            ),
            "http://127.0.0.1:8081/api/hllapi"
        );
        assert_eq!(
            resolve_hllapi_url(None, None, None, Some("http://127.0.0.1:8082".to_owned())),
            "http://127.0.0.1:8082/api/hllapi"
        );
    }

    #[test]
    fn resolve_hllapi_url_falls_back_when_primary_is_empty_or_whitespace_and_trims() {
        assert_eq!(
            resolve_hllapi_url(
                Some(String::new()),
                Some("  http://127.0.0.1:9090/api/hllapi  ".to_owned()),
                None,
                None,
            ),
            "http://127.0.0.1:9090/api/hllapi"
        );
        assert_eq!(
            resolve_hllapi_url(
                Some("   ".to_owned()),
                Some("  ".to_owned()),
                Some(String::new()),
                Some("  http://127.0.0.1:9091/  ".to_owned()),
            ),
            "http://127.0.0.1:9091/api/hllapi"
        );
        assert_eq!(
            resolve_hllapi_url(
                Some("  http://127.0.0.1:9092/api/hllapi\t".to_owned()),
                Some("http://127.0.0.1:9093/api/hllapi".to_owned()),
                None,
                None,
            ),
            "http://127.0.0.1:9092/api/hllapi"
        );
    }

    #[test]
    fn decode_chunked_handles_multibyte_utf8_boundaries_without_panicking() {
        // Split 3-byte UTF-8 character '漢' (0xE6 0xBC 0xA2) across two chunks.
        let mut split_utf8 = Vec::new();
        split_utf8.extend_from_slice(b"2\r\n");
        split_utf8.extend_from_slice(&[0xE6, 0xBC]);
        split_utf8.extend_from_slice(b"\r\n1\r\n");
        split_utf8.extend_from_slice(&[0xA2]);
        split_utf8.extend_from_slice(b"\r\n0\r\n\r\n");
        assert_eq!(decode_chunked(&split_utf8), Some("漢".to_owned()));

        // Chunk size landing mid-character followed by non-CRLF returns None without panicking.
        let bad = "1\r\n漢\r\n0\r\n\r\n".as_bytes();
        assert_eq!(decode_chunked(bad), None);
    }
}
