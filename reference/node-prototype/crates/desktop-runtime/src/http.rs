//! 起動確認だけのloopback HTTP。一般URLやリダイレクトは扱わない。

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use serde_json::Value;

const LIMIT: u64 = 128 * 1024;

/// bodyを上限まで読み、HTTP/1.0のclose framingで切れた応答を拒否する。
fn get(port: u16, path: &str, deadline: Instant) -> io::Result<Vec<u8>> {
    let remaining = deadline
        .saturating_duration_since(Instant::now())
        .min(Duration::from_millis(500));
    if remaining.is_zero() {
        return Err(io::ErrorKind::TimedOut.into());
    }
    let address = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&address, remaining)?;
    stream.set_read_timeout(Some(remaining))?;
    stream.set_write_timeout(Some(remaining))?;
    write!(
        stream,
        "GET {path} HTTP/1.0\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
    )?;
    let mut bytes = Vec::new();
    let mut chunk = [0_u8; 4096];
    loop {
        // 短いreadを繰り返す相手にも起動全体の期限を守る。
        let remaining = deadline
            .saturating_duration_since(Instant::now())
            .min(Duration::from_millis(500));
        if remaining.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        stream.set_read_timeout(Some(remaining))?;
        let count = stream.read(&mut chunk)?;
        if count == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..count]);
        if bytes.len() as u64 > LIMIT {
            return Err(io::ErrorKind::InvalidData.into());
        }
    }
    let split = bytes
        .windows(4)
        .position(|x| x == b"\r\n\r\n")
        .ok_or(io::ErrorKind::InvalidData)?;
    let header = std::str::from_utf8(&bytes[..split]).map_err(|_| io::ErrorKind::InvalidData)?;
    let mut lines = header.split("\r\n");
    let status = lines.next().ok_or(io::ErrorKind::InvalidData)?;
    if status.split_whitespace().nth(1) != Some("200") {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let body = &bytes[split + 4..];
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            return Err(io::ErrorKind::InvalidData.into());
        };
        if name.eq_ignore_ascii_case("transfer-encoding") {
            // HTTP/1.0へchunkedを返す対象には対応済みと偽らず失敗させる。
            return Err(io::ErrorKind::InvalidData.into());
        }
        if name.eq_ignore_ascii_case("content-length") {
            let len = value
                .trim()
                .parse::<usize>()
                .map_err(|_| io::ErrorKind::InvalidData)?;
            if len != body.len() {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
        }
    }
    Ok(body.to_vec())
}

/// 空のセッション状態とVueのrootを確認する。単なる200だけでは成功にしない。
pub(super) fn check(port: u16, deadline: Instant) -> io::Result<()> {
    let health = get(port, "/healthz", deadline)?;
    let value: Value = serde_json::from_slice(&health).map_err(|_| io::ErrorKind::InvalidData)?;
    if value.get("status").and_then(Value::as_str) != Some("ok")
        || value.get("sessions").and_then(Value::as_u64) != Some(0)
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let index = get(port, "/", deadline)?;
    let html = std::str::from_utf8(&index).map_err(|_| io::ErrorKind::InvalidData)?;
    if !html.contains("id=\"app\"") || !html.contains("<script") {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(())
}
