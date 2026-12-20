//! Embed built Vue static assets (`ui/dist`) into `ts5250-server` at compile time.
//! Uses the exact same allowlist as `assets::Snapshot::load` (root HTML/icons + `assets/**`, no symlinks/dotfiles).
use std::{
    env,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

const ROOT_FILES: &[&str] = &[
    "index.html",
    "embed.html",
    "favicon.ico",
    "favicon.svg",
    "apple-touch-icon.png",
];

fn main() {
    let manifest_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let ui_dist = manifest_dir.join("../../ui/dist");
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let dest = out_dir.join("embedded_assets.rs");

    println!("cargo:rerun-if-changed={}", ui_dist.display());

    let mut entries: Vec<(String, PathBuf)> = Vec::new();
    let index_path = ui_dist.join("index.html");
    if index_path.is_file() {
        for name in ROOT_FILES {
            let path = ui_dist.join(name);
            if let Ok(meta) = fs::symlink_metadata(&path)
                && meta.is_file()
                && !meta.file_type().is_symlink()
            {
                let canon = fs::canonicalize(&path).expect("canonicalize root asset");
                println!("cargo:rerun-if-changed={}", canon.display());
                entries.push((format!("/{name}"), canon));
            }
        }
        let assets_dir = ui_dist.join("assets");
        if let Ok(meta) = fs::symlink_metadata(&assets_dir)
            && meta.is_dir()
            && !meta.file_type().is_symlink()
        {
            println!("cargo:rerun-if-changed={}", assets_dir.display());
            collect_dir(&assets_dir, "/assets", &mut entries);
        }
    }

    entries.sort_by(|a, b| a.0.cmp(&b.0));

    let mut out = fs::File::create(&dest).expect("create embedded_assets.rs");
    writeln!(out, "pub(crate) const EMBEDDED_ASSETS: &[(&str, &[u8])] = &[").unwrap();
    for (route, path) in &entries {
        // Normalize backslashes on Windows so include_bytes! literal is portable.
        let path_str = path.to_string_lossy().replace('\\', "/");
        writeln!(out, "    ({route:?}, include_bytes!({path_str:?})),").unwrap();
    }
    writeln!(out, "];").unwrap();
}

fn collect_dir(dir: &Path, prefix: &str, entries: &mut Vec<(String, PathBuf)>) {
    let mut children: Vec<_> = fs::read_dir(dir)
        .expect("read assets dir")
        .filter_map(Result::ok)
        .collect();
    children.sort_by_key(|e| e.file_name());
    for entry in children {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_symlink() {
            continue;
        }
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if name.starts_with('.') || name.contains(['\\', '%', '?', '#']) {
            continue;
        }
        let route = format!("{prefix}/{name}");
        let path = entry.path();
        if kind.is_dir() {
            println!("cargo:rerun-if-changed={}", path.display());
            collect_dir(&path, &route, entries);
        } else if kind.is_file() {
            let canon = fs::canonicalize(&path).expect("canonicalize asset file");
            println!("cargo:rerun-if-changed={}", canon.display());
            entries.push((route, canon));
        }
    }
}
