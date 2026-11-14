//! 配布済みの信頼された静的資産だけを起動時に読む。HTTP中はfilesystemへ戻らない。
use crate::{ServerError, check_cancelled};
use axum::body::Bytes;
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::Path,
    sync::{Arc, atomic::AtomicBool},
};

const MAX_BYTES: u64 = 64 * 1024 * 1024;
const MAX_FILES: usize = 4096;
const MAX_DEPTH: usize = 16;
const ROOT_FILES: &[&str] = &[
    "index.html",
    "embed.html",
    "favicon.ico",
    "favicon.svg",
    "apple-touch-icon.png",
];

#[derive(Clone)]
pub(crate) struct Asset {
    pub bytes: Bytes,
    pub mime: &'static str,
    pub html: bool,
}

#[derive(Clone)]
pub(crate) struct Snapshot(Arc<BTreeMap<String, Asset>>);

impl Snapshot {
    /// 許可された入口とassetsだけを検証し、総量に上限を持つ不変snapshotへ取り込む。
    pub fn load(root: &Path, cancelled: &AtomicBool) -> Result<Self, ServerError> {
        check_cancelled(cancelled)?;
        reject_symlink_components(root, cancelled)?;
        let metadata = fs::symlink_metadata(root).map_err(|_| ServerError::InvalidAssets)?;
        if !metadata.is_dir() {
            return Err(ServerError::InvalidAssets);
        }
        let mut builder = Builder {
            files: BTreeMap::new(),
            total: 0,
            cancelled,
        };
        for name in ROOT_FILES {
            check_cancelled(cancelled)?;
            let path = root.join(name);
            match fs::symlink_metadata(&path) {
                Ok(metadata) => {
                    if !metadata.is_file() || metadata.file_type().is_symlink() {
                        return Err(ServerError::InvalidAssets);
                    }
                    builder.add(&path, format!("/{name}"))?;
                }
                Err(error)
                    if error.kind() == std::io::ErrorKind::NotFound && *name != "index.html" => {}
                Err(_) => return Err(ServerError::InvalidAssets),
            }
        }
        let index = builder
            .files
            .get("/index.html")
            .ok_or(ServerError::InvalidAssets)?;
        let text = std::str::from_utf8(&index.bytes).map_err(|_| ServerError::InvalidAssets)?;
        check_cancelled(cancelled)?;
        if !has_vue_root(text) {
            return Err(ServerError::InvalidAssets);
        }
        check_cancelled(cancelled)?;
        let assets = root.join("assets");
        match fs::symlink_metadata(&assets) {
            Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {
                builder.walk(&assets, "/assets", 1)?;
            }
            Ok(_) => return Err(ServerError::InvalidAssets),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(ServerError::InvalidAssets),
        }
        check_cancelled(cancelled)?;
        Ok(Self(Arc::new(builder.files)))
    }

    pub fn get(&self, path: &str) -> Option<&Asset> {
        self.0.get(if path == "/" { "/index.html" } else { path })
    }
}

/// コメント中の文字列ではなく、実際のdiv入口を確認する（既存Vueのindex.html形式）。
fn has_vue_root(text: &str) -> bool {
    let mut remaining = text;
    while let Some(start) = remaining.find('<') {
        remaining = &remaining[start..];
        if remaining.starts_with("<!--") {
            let Some(end) = remaining.find("-->") else {
                return false;
            };
            remaining = &remaining[end + 3..];
            continue;
        }
        let Some(end) = remaining.find('>') else {
            return false;
        };
        let tag = &remaining[..end];
        if tag.strip_prefix("<div").is_some_and(|attrs| {
            attrs.starts_with(char::is_whitespace)
                && attrs
                    .split_whitespace()
                    .any(|attr| attr == "id=\"app\"" || attr == "id='app'")
        }) {
            return true;
        }
        remaining = &remaining[end + 1..];
    }
    false
}

/// root自体と途中のsymlinkも拒否し、資産の出所を明示指定の通常directoryに限定する。
fn reject_symlink_components(path: &Path, cancelled: &AtomicBool) -> Result<(), ServerError> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|_| ServerError::InvalidAssets)?
            .join(path)
    };
    let mut part = std::path::PathBuf::new();
    for component in absolute.components() {
        check_cancelled(cancelled)?;
        part.push(component);
        if fs::symlink_metadata(&part)
            .map_err(|_| ServerError::InvalidAssets)?
            .file_type()
            .is_symlink()
        {
            return Err(ServerError::InvalidAssets);
        }
    }
    Ok(())
}

struct Builder<'a> {
    files: BTreeMap<String, Asset>,
    total: u64,
    cancelled: &'a AtomicBool,
}

impl Builder<'_> {
    fn add(&mut self, path: &Path, key: String) -> Result<(), ServerError> {
        check_cancelled(self.cancelled)?;
        if self.files.len() >= MAX_FILES {
            return Err(ServerError::AssetLimit);
        }
        let metadata = fs::symlink_metadata(path).map_err(|_| ServerError::InvalidAssets)?;
        if !metadata.is_file() || metadata.file_type().is_symlink() {
            return Err(ServerError::InvalidAssets);
        }
        let remaining = MAX_BYTES - self.total;
        if metadata.len() > remaining {
            return Err(ServerError::AssetLimit);
        }
        check_cancelled(self.cancelled)?;
        let file = fs::File::open(path).map_err(|_| ServerError::InvalidAssets)?;
        let bytes = read_bounded(file, remaining, self.cancelled)?;
        self.total += bytes.len() as u64;
        self.files.insert(
            key,
            Asset {
                bytes: Bytes::from(bytes),
                mime: mime(path),
                html: path.extension().is_some_and(|value| value == "html"),
            },
        );
        Ok(())
    }

    fn walk(&mut self, directory: &Path, prefix: &str, depth: usize) -> Result<(), ServerError> {
        check_cancelled(self.cancelled)?;
        if depth > MAX_DEPTH {
            return Err(ServerError::AssetLimit);
        }
        for entry in fs::read_dir(directory).map_err(|_| ServerError::InvalidAssets)? {
            check_cancelled(self.cancelled)?;
            let entry = entry.map_err(|_| ServerError::InvalidAssets)?;
            let kind = entry.file_type().map_err(|_| ServerError::InvalidAssets)?;
            if kind.is_symlink() || (!kind.is_file() && !kind.is_dir()) {
                return Err(ServerError::InvalidAssets);
            }
            let name = entry.file_name();
            let name = name.to_str().ok_or(ServerError::InvalidAssets)?;
            if name.starts_with('.') {
                continue;
            }
            if name.contains(['\\', '%', '?', '#']) {
                return Err(ServerError::InvalidAssets);
            }
            let key = format!("{prefix}/{name}");
            if kind.is_dir() {
                self.walk(&entry.path(), &key, depth + 1)?;
            } else {
                self.add(&entry.path(), key)?;
            }
        }
        Ok(())
    }
}

/// metadata確認後の増大もtakeで抑え、各read前後の中止判定で大きな資産を一括読込しない。
fn read_bounded(
    reader: impl Read,
    remaining: u64,
    cancelled: &AtomicBool,
) -> Result<Vec<u8>, ServerError> {
    let mut reader = reader.take(remaining + 1);
    let mut bytes = Vec::new();
    let mut chunk = [0; 64 * 1024];
    loop {
        check_cancelled(cancelled)?;
        let count = reader
            .read(&mut chunk)
            .map_err(|_| ServerError::InvalidAssets)?;
        check_cancelled(cancelled)?;
        if count == 0 {
            return Ok(bytes);
        }
        if bytes.len() as u64 + count as u64 > remaining {
            return Err(ServerError::AssetLimit);
        }
        bytes.extend_from_slice(&chunk[..count]);
    }
}

fn mime(path: &Path) -> &'static str {
    match path.extension().and_then(|value| value.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json" | "map") => "application/json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("avif") => "image/avif",
        Some("ico") => "image/x-icon",
        Some("woff") => "font/woff",
        Some("woff2") => "font/woff2",
        Some("ttf") => "font/ttf",
        Some("otf") => "font/otf",
        Some("wasm") => "application/wasm",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;

    struct CancelOnRead<'a> {
        cancelled: &'a AtomicBool,
        reads: usize,
    }

    impl Read for CancelOnRead<'_> {
        fn read(&mut self, output: &mut [u8]) -> std::io::Result<usize> {
            self.reads += 1;
            assert_eq!(self.reads, 1, "中止後の追加readは禁止");
            assert!(output.len() <= 64 * 1024);
            output.fill(1);
            self.cancelled.store(true, Ordering::Release);
            Ok(output.len())
        }
    }

    #[test]
    fn cancellation_during_read_stops_before_any_further_read() {
        let cancelled = AtomicBool::new(false);
        let mut reader = CancelOnRead {
            cancelled: &cancelled,
            reads: 0,
        };
        assert_eq!(
            read_bounded(&mut reader, MAX_BYTES, &cancelled).unwrap_err(),
            ServerError::Cancelled
        );
        assert_eq!(reader.reads, 1);
    }
}
