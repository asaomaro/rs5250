//! Linux実OS保存ダイアログ（GTK3 `FileChooserDialog`）、書込み可能性の非破壊検査、
//! およびダイアログ終了後のフォーカス復帰。

use std::{
    fs::{self, OpenOptions},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

static PROBE_SEQ: AtomicU64 = AtomicU64::new(0);

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
/// 既定ファイル名からパス区切り・制御文字・前後空白を除き、安全なベース名へ整える。
pub fn sanitize_filename(path: &Path) -> String {
    let Some(raw) = path.file_name() else {
        return "download".to_string();
    };
    let lossy = raw.to_string_lossy();
    let cleaned: String = lossy
        .chars()
        .filter(|ch| !ch.is_control() && *ch != '/' && *ch != '\\')
        .take(128)
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        "download".to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
/// 既存ファイルを1バイトも変更・切り詰めずに、保存先へ書込み可能かだけを検査する。
pub fn check_destination_writable(path: &Path) -> Result<(), &'static str> {
    if path.as_os_str().is_empty() {
        return Err("保存先へ書き込めません");
    }
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.is_dir() {
                return Err("保存先へ書き込めません");
            }
            // truncate(false) のまま write(true) で開けることだけを確認し、既存内容を保全する。
            OpenOptions::new()
                .write(true)
                .open(path)
                .map(|_| ())
                .map_err(|_| "保存先へ書き込めません")
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) else {
                return Err("保存先へ書き込めません");
            };
            let Ok(meta) = fs::metadata(parent) else {
                return Err("保存先へ書き込めません");
            };
            if !meta.is_dir() {
                return Err("保存先へ書き込めません");
            }
            let seq = PROBE_SEQ.fetch_add(1, Ordering::Relaxed);
            let probe = parent.join(format!(".ts5250-write-probe-{}-{seq}", std::process::id()));
            match OpenOptions::new().write(true).create_new(true).open(&probe) {
                Ok(file) => {
                    drop(file);
                    let _ = fs::remove_file(&probe);
                    Ok(())
                }
                Err(_) => Err("保存先へ書き込めません"),
            }
        }
        Err(_) => Err("保存先へ書き込めません"),
    }
}

#[cfg(target_os = "linux")]
pub fn handle_download_event(
    webview: &tauri::Webview,
    event: tauri::webview::DownloadEvent<'_>,
    expected_origin: Option<&tauri::Url>,
    pending_downloads: &std::sync::atomic::AtomicUsize,
    smoke: bool,
) -> bool {
    use gtk::prelude::*;

    match event {
        tauri::webview::DownloadEvent::Requested { url, destination } => {
            if !crate::policy::allowed_download(&url, expected_origin) {
                notify_and_restore_focus(
                    webview,
                    "failed",
                    "この保存要求は許可されていません",
                    smoke,
                );
                return false;
            }
            let parent = webview.window().gtk_window().ok();
            let dialog = gtk::FileChooserDialog::with_buttons(
                Some("保存先を選択"),
                parent.as_ref(),
                gtk::FileChooserAction::Save,
                &[
                    ("キャンセル", gtk::ResponseType::Cancel),
                    ("保存", gtk::ResponseType::Accept),
                ],
            );
            dialog.set_modal(true);
            dialog.set_do_overwrite_confirmation(false);
            if let Some(dir) = destination.parent().filter(|p| p.is_dir()) {
                let _ = dialog.set_current_folder(dir);
            } else if let Ok(cwd) = std::env::current_dir() {
                let _ = dialog.set_current_folder(cwd);
            }
            dialog.set_current_name(&sanitize_filename(destination));

            let response = dialog.run();
            let chosen = dialog.filename();
            dialog.hide();
            // フォーカス復帰前にモーダルを同期破棄し、非同期 delete-event との競合を防ぐ。
            unsafe {
                dialog.destroy();
            }

            if response != gtk::ResponseType::Accept {
                notify_and_restore_focus(webview, "cancelled", "保存をキャンセルしました", smoke);
                return false;
            }
            let Some(path) = chosen else {
                notify_and_restore_focus(webview, "cancelled", "保存をキャンセルしました", smoke);
                return false;
            };
            if let Err(message) = check_destination_writable(&path) {
                notify_and_restore_focus(webview, "failed", message, smoke);
                return false;
            }
            *destination = path;
            pending_downloads.fetch_add(1, Ordering::SeqCst);
            true
        }
        tauri::webview::DownloadEvent::Finished { success, .. } => {
            // 取消・拒否で false を返した直後の WebKitGTK cancel 由来の Finished は無視する。
            let was_pending = pending_downloads
                .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
                .is_ok();
            if !was_pending {
                return true;
            }
            if success {
                notify_and_restore_focus(webview, "saved", "保存しました", smoke);
            } else {
                notify_and_restore_focus(webview, "failed", "保存に失敗しました", smoke);
            }
            true
        }
        _ => true,
    }
}

#[cfg(target_os = "linux")]
fn notify_and_restore_focus(webview: &tauri::Webview, status: &str, message: &str, smoke: bool) {
    use gtk::prelude::*;

    if let Ok(win) = webview.window().gtk_window() {
        win.present();
    }
    let _ = webview.set_focus();

    let status_json = serde_json::to_string(status).unwrap_or_else(|_| "\"failed\"".to_string());
    let message_json =
        serde_json::to_string(message).unwrap_or_else(|_| "\"保存に失敗しました\"".to_string());
    let script = format!(
        "(function(){{\
            const detail={{status:{status_json},message:{message_json}}};\
            window.dispatchEvent(new CustomEvent('ts5250:save-dialog',{{detail}}));\
            const target=document.querySelector('input.grid-input:not([readonly]), input:not([type=\"hidden\"]):not([disabled]):not([readonly]), textarea:not([disabled]):not([readonly])');\
            if(target && typeof target.focus==='function'){{target.focus();}}\
        }})();"
    );
    let _ = webview.eval(&script);
    if smoke {
        println!(
            "{}",
            serde_json::json!({"event":"save-dialog","status":status})
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn sanitize_filename_strips_paths_controls_and_blank_names() {
        assert_eq!(
            sanitize_filename(Path::new("/tmp/report.html")),
            "report.html"
        );
        assert_eq!(sanitize_filename(Path::new("  spaced.txt  ")), "spaced.txt");
        assert_eq!(sanitize_filename(Path::new("   ")), "download");
        assert_eq!(sanitize_filename(Path::new("..")), "download");
        assert_eq!(sanitize_filename(Path::new(".")), "download");
        assert_eq!(sanitize_filename(Path::new("")), "download");
        assert_eq!(sanitize_filename(Path::new("a\nb\rc\0.txt")), "abc.txt");
    }

    #[cfg(unix)]
    #[test]
    fn check_destination_writable_preserves_readonly_files_and_rejects_readonly_dirs() {
        use std::os::unix::fs::PermissionsExt;

        let base =
            std::env::temp_dir().join(format!("ts5250-save-dialog-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();

        // Writable new path
        let new_file = base.join("fresh.txt");
        assert!(check_destination_writable(&new_file).is_ok());
        assert!(!new_file.exists(), "probe must not create target file");

        // Read-only existing file must be rejected without modifying content
        let ro_file = base.join("readonly.txt");
        let original = b"KEEP-EXACT-BYTES-12345";
        fs::write(&ro_file, original).unwrap();
        fs::set_permissions(&ro_file, fs::Permissions::from_mode(0o444)).unwrap();
        assert!(check_destination_writable(&ro_file).is_err());
        assert_eq!(fs::read(&ro_file).unwrap(), original);

        // Read-only directory must be rejected
        let ro_dir = base.join("ro_dir");
        fs::create_dir_all(&ro_dir).unwrap();
        fs::set_permissions(&ro_dir, fs::Permissions::from_mode(0o555)).unwrap();
        assert!(check_destination_writable(&ro_dir.join("out.txt")).is_err());

        // Directory itself must be rejected
        assert!(check_destination_writable(&base).is_err());
        assert!(check_destination_writable(&PathBuf::new()).is_err());

        // Cleanup
        let _ = fs::set_permissions(&ro_dir, fs::Permissions::from_mode(0o755));
        let _ = fs::set_permissions(&ro_file, fs::Permissions::from_mode(0o644));
        let _ = fs::remove_dir_all(&base);
    }
}
