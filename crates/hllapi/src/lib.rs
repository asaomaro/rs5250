//! Thin native C ABI HLLAPI / EHLLAPI bridge for `ts5250-server`.
//!
//! Exports the 4 standard HLLAPI entry points (`hllapi`, `HLLAPI`, `WinHLLAPI`, `hllc`)
//! using `extern "system"` (stdcall on 32-bit Windows, C ABI on 64-bit Windows and Linux).
//! All session state, authorization, masking, and key/screen semantics live in `ts5250-server`.

mod b64;
mod http;
mod json;

use std::ffi::{c_char, c_int};

/// Parameter error (null function/length pointer, invalid argument).
pub const HRC_PARAMETER_ERROR: c_int = 2;
/// Buffer too small; output was truncated to fit caller capacity.
pub const HRC_DATA_ERROR: c_int = 6;
/// Transport, authentication (non-200 HTTP), or malformed response failure.
pub const HRC_SYSTEM_ERROR: c_int = 9;

/// EHLLAPI function 14 (`Query Field Attribute`): returns the attribute byte in `*len`
/// (and optionally in `data[0]` when caller supplies a non-null buffer with `cap > 0`).
const HF_QUERY_FIELD_ATTR: c_int = 14;

const MAX_INPUT_BYTES: usize = 64 * 1024;

/// Read up to `len` raw bytes from caller buffer without relying on NUL termination.
///
/// # Safety
/// When `data` is non-null and `len > 0`, `data` must be readable for `len` bytes.
unsafe fn read_bytes(data: *const u8, len: usize) -> Vec<u8> {
    if data.is_null() || len == 0 {
        return Vec::new();
    }
    let bounded = len.min(MAX_INPUT_BYTES);
    unsafe { std::slice::from_raw_parts(data, bounded) }.to_vec()
}

/// Write response bytes into caller buffer without exceeding `cap` or appending NUL.
/// Returns `true` when `value` had to be truncated to fit `cap`.
///
/// # Safety
/// When `data` is non-null and `cap > 0`, `data` must be writable for `cap` bytes.
unsafe fn write_bytes(data: *mut c_char, cap: usize, value: &[u8]) -> bool {
    if data.is_null() || cap == 0 {
        return !value.is_empty();
    }
    let n = value.len().min(cap);
    unsafe { std::ptr::copy_nonoverlapping(value.as_ptr(), data as *mut u8, n) };
    value.len() > cap
}

/// Core HLLAPI 4-pointer dispatch shared by all exported symbol aliases.
///
/// # Safety
/// Non-null pointers must point to valid memory for the duration of the call.
unsafe fn dispatch(
    func: *mut c_int,
    data: *mut c_char,
    len: *mut c_int,
    rc: *mut c_int,
    endpoint_override: Option<(&str, Option<&str>)>,
) {
    if rc.is_null() {
        return;
    }
    if func.is_null() || len.is_null() {
        unsafe { *rc = HRC_PARAMETER_ERROR };
        return;
    }

    let function = unsafe { *func };
    let length = unsafe { *len };
    let pos = unsafe { *rc };
    let cap = if length > 0 { length as usize } else { 0 };
    let input = unsafe { read_bytes(data as *const u8, cap) };

    let body = json::build_request(function, &b64::encode(&input), length, pos);
    let response = match endpoint_override {
        Some((url, token)) => http::post_json_to(url, token, &body),
        None => http::post_json(&body),
    };
    let Some(response) = response else {
        unsafe { *rc = HRC_SYSTEM_ERROR };
        return;
    };
    let Some(server_rc) = json::number_field(&response, "rc") else {
        unsafe { *rc = HRC_SYSTEM_ERROR };
        return;
    };

    let mut result = server_rc as c_int;
    if function == HF_QUERY_FIELD_ATTR {
        // Per EHLLAPI spec, function 14 returns the attribute byte in `*len` (and optionally in
        // `data[0]` if caller supplied a buffer), never overwriting `*len` with the written count.
        let mut attr_byte: Option<u8> = None;
        if let Some(encoded) = json::string_field(&response, "dataB64") {
            let Some(out) = b64::decode(&encoded) else {
                unsafe { *rc = HRC_SYSTEM_ERROR };
                return;
            };
            attr_byte = out.first().copied();
            if !data.is_null() && cap > 0 && !out.is_empty() {
                let _ = unsafe { write_bytes(data, cap, &out) };
            }
        }
        if let Some(resp_len) = json::number_field(&response, "length") {
            unsafe { *len = resp_len as c_int };
        } else if let Some(attr) = attr_byte {
            unsafe { *len = attr as c_int };
        }
        unsafe { *rc = result };
        return;
    }
    if let Some(encoded) = json::string_field(&response, "dataB64") {
        let Some(out) = b64::decode(&encoded) else {
            unsafe { *rc = HRC_SYSTEM_ERROR };
            return;
        };
        let truncated = unsafe { write_bytes(data, cap, &out) };
        if truncated && result == 0 {
            result = HRC_DATA_ERROR;
        }
        let written = if data.is_null() { 0 } else { out.len().min(cap) };
        unsafe { *len = written as c_int };
    } else if let Some(resp_len) = json::number_field(&response, "length") {
        unsafe { *len = resp_len as c_int };
    }
    unsafe { *rc = result };
}

/// Standard lowercase HLLAPI entry point.
///
/// # Safety
/// Caller must pass valid pointers matching the HLLAPI 4-pointer ABI (or null for error return).
#[unsafe(no_mangle)]
pub unsafe extern "system" fn hllapi(
    func: *mut c_int,
    data: *mut c_char,
    len: *mut c_int,
    rc: *mut c_int,
) {
    unsafe { dispatch(func, data, len, rc, None) }
}

/// Uppercase HLLAPI entry point alias.
///
/// # Safety
/// Same contract as [`hllapi`].
#[unsafe(no_mangle)]
#[allow(non_snake_case)]
pub unsafe extern "system" fn HLLAPI(
    func: *mut c_int,
    data: *mut c_char,
    len: *mut c_int,
    rc: *mut c_int,
) {
    unsafe { dispatch(func, data, len, rc, None) }
}

/// Windows EHLLAPI entry point alias.
///
/// # Safety
/// Same contract as [`hllapi`].
#[unsafe(no_mangle)]
#[allow(non_snake_case)]
pub unsafe extern "system" fn WinHLLAPI(
    func: *mut c_int,
    data: *mut c_char,
    len: *mut c_int,
    rc: *mut c_int,
) {
    unsafe { dispatch(func, data, len, rc, None) }
}

/// SunLink EHLLAPI entry point alias.
///
/// # Safety
/// Same contract as [`hllapi`].
#[unsafe(no_mangle)]
pub unsafe extern "system" fn hllc(
    func: *mut c_int,
    data: *mut c_char,
    len: *mut c_int,
    rc: *mut c_int,
) {
    unsafe { dispatch(func, data, len, rc, None) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
    };

    fn spawn_once_http(status: &str, body: &str) -> (String, thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let resp = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).unwrap_or(0);
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
            String::from_utf8_lossy(&buf[..n]).into_owned()
        });
        (format!("http://127.0.0.1:{}/api/hllapi", addr.port()), handle)
    }

    #[test]
    fn b64_roundtrip_and_invalid_rejected() {
        for sample in [&b""[..], b"A", b"AB", b"ABC", b"Hello\0World!"] {
            let enc = b64::encode(sample);
            assert_eq!(b64::decode(&enc).as_deref(), Some(sample));
        }
        assert!(b64::decode("abc").is_none());
        assert!(b64::decode("!!!!").is_none());
    }

    #[test]
    fn null_pointers_return_parameter_error_safely() {
        let mut rc: c_int = 0;
        let mut len: c_int = 0;
        unsafe {
            dispatch(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut len,
                &mut rc,
                None,
            );
        }
        assert_eq!(rc, HRC_PARAMETER_ERROR);

        let mut func: c_int = 1;
        rc = 0;
        unsafe {
            dispatch(
                &mut func,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut rc,
                None,
            );
        }
        assert_eq!(rc, HRC_PARAMETER_ERROR);
    }

    #[test]
    fn loopback_roundtrip_truncation_and_unauthorized_rejection() {
        // 1. Successful roundtrip with bearer token and pos forwarding
        let payload = b64::encode(b"SCREEN-OK");
        let (url, server) = spawn_once_http(
            "200 OK",
            &format!("{{\"rc\":0,\"dataB64\":\"{payload}\"}}"),
        );
        let mut func: c_int = 8;
        let mut buf = [0u8; 16];
        let mut len: c_int = buf.len() as c_int;
        let mut rc: c_int = 42;
        unsafe {
            dispatch(
                &mut func,
                buf.as_mut_ptr() as *mut c_char,
                &mut len,
                &mut rc,
                Some((&url, Some("tok-123"))),
            );
        }
        let req = server.join().unwrap();
        assert!(req.contains("Authorization: Bearer tok-123\r\n"));
        assert!(req.contains("\"function\":8"));
        assert!(req.contains("\"pos\":42"));
        assert_eq!(rc, 0);
        assert_eq!(len, 9);
        assert_eq!(&buf[..9], b"SCREEN-OK");

        // 2. Buffer truncation sets HRC_DATA_ERROR (6) and actual written length
        let (url, server) = spawn_once_http(
            "200 OK",
            &format!("{{\"rc\":0,\"dataB64\":\"{}\"}}", b64::encode(b"ABCDEFGH")),
        );
        let mut func: c_int = 5;
        let mut small = [0u8; 4];
        let mut len: c_int = small.len() as c_int;
        let mut rc: c_int = 0;
        unsafe {
            dispatch(
                &mut func,
                small.as_mut_ptr() as *mut c_char,
                &mut len,
                &mut rc,
                Some((&url, None)),
            );
        }
        let _ = server.join().unwrap();
        assert_eq!(rc, HRC_DATA_ERROR);
        assert_eq!(len, 4);
        assert_eq!(&small, b"ABCD");

        // 3. HTTP 401 maps fail-closed to HRC_SYSTEM_ERROR (9)
        let (url, server) = spawn_once_http("401 Unauthorized", "{\"error\":\"unauthorized\"}");
        let mut func: c_int = 10;
        let mut len: c_int = 0;
        let mut rc: c_int = 0;
        unsafe {
            dispatch(
                &mut func,
                std::ptr::null_mut(),
                &mut len,
                &mut rc,
                Some((&url, None)),
            );
        }
        let _ = server.join().unwrap();
        assert_eq!(rc, HRC_SYSTEM_ERROR);
    }

    #[test]
    fn query_field_attr_preserves_length_attribute_byte_and_optional_data() {
        let attr: u8 = 0x28; // protected + high-intensity
        let payload = b64::encode(&[attr]);

        // Caller with null data buffer and len=0 receives attribute byte in *len without truncation error
        let (url, server) = spawn_once_http(
            "200 OK",
            &format!("{{\"rc\":0,\"dataB64\":\"{payload}\",\"length\":{attr}}}"),
        );
        let mut func: c_int = HF_QUERY_FIELD_ATTR;
        let mut len: c_int = 0;
        let mut rc: c_int = 12;
        unsafe {
            dispatch(
                &mut func,
                std::ptr::null_mut(),
                &mut len,
                &mut rc,
                Some((&url, None)),
            );
        }
        let _ = server.join().unwrap();
        assert_eq!(rc, 0);
        assert_eq!(len, c_int::from(attr));

        // Caller with 1-byte buffer receives attribute byte in BOTH *len and data[0]
        let (url, server) = spawn_once_http(
            "200 OK",
            &format!("{{\"rc\":0,\"dataB64\":\"{payload}\",\"length\":{attr}}}"),
        );
        let mut func: c_int = HF_QUERY_FIELD_ATTR;
        let mut buf = [0u8; 1];
        let mut len: c_int = 1;
        let mut rc: c_int = 12;
        unsafe {
            dispatch(
                &mut func,
                buf.as_mut_ptr() as *mut c_char,
                &mut len,
                &mut rc,
                Some((&url, None)),
            );
        }
        let _ = server.join().unwrap();
        assert_eq!(rc, 0);
        assert_eq!(len, c_int::from(attr));
        assert_eq!(buf[0], attr);
    }
}
