//! 実OS保存ダイアログ（Linux GTK3 `FileChooserDialog` / macOS `osascript` `choose file name` /
//! Windows Win32 `GetSaveFileNameW`）、
//! 書込み可能性の非破壊検査、およびダイアログ終了後のフォーカス復帰。

use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

static PROBE_SEQ: AtomicU64 = AtomicU64::new(0);

/// 進行中のダウンロードを URL ごとに追跡し、別 URL のキャンセル通知が
/// 進行中ダウンロードの状態を壊さないようにする。
#[derive(Default)]
pub struct PendingDownloads {
    counts: Mutex<HashMap<String, usize>>,
}

impl PendingDownloads {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&self, url: &str) {
        let mut counts = self.counts.lock().unwrap();
        *counts.entry(url.to_owned()).or_insert(0) += 1;
    }

    pub fn take(&self, url: &str) -> bool {
        let mut counts = self.counts.lock().unwrap();
        let Some(count) = counts.get_mut(url) else {
            return false;
        };
        if *count <= 1 {
            counts.remove(url);
        } else {
            *count -= 1;
        }
        true
    }
}

#[cfg_attr(
    not(any(target_os = "linux", target_os = "macos", target_os = "windows")),
    allow(dead_code)
)]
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

#[cfg_attr(
    not(any(target_os = "linux", target_os = "macos", target_os = "windows")),
    allow(dead_code)
)]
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
            let probe = parent.join(format!(".rs5250-write-probe-{}-{seq}", std::process::id()));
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
    pending_downloads: &PendingDownloads,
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
            capture_active_element(webview);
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
            dialog.set_do_overwrite_confirmation(true);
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
            pending_downloads.register(url.as_str());
            true
        }
        tauri::webview::DownloadEvent::Finished { url, success, .. } => {
            // 取消・拒否で false を返した直後の WebKitGTK cancel 由来の Finished は無視する。
            if !pending_downloads.take(url.as_str()) {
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

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn capture_active_element(webview: &tauri::Webview) {
    const CAPTURE_SCRIPT: &str = "(function(){\
        const active=document.activeElement;\
        if(active && active!==document.body && active!==document.documentElement){\
            window.__rs5250PrevFocus=active;\
        }else{\
            window.__rs5250PrevFocus=null;\
        }\
    })();";
    let _ = webview.eval(CAPTURE_SCRIPT);
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn dispatch_save_dialog_event(webview: &tauri::Webview, status: &str, message: &str, smoke: bool) {
    let status_json = serde_json::to_string(status).unwrap_or_else(|_| "\"failed\"".to_string());
    let message_json =
        serde_json::to_string(message).unwrap_or_else(|_| "\"保存に失敗しました\"".to_string());
    let script = format!(
        "(function(){{\
            const detail={{status:{status_json},message:{message_json}}};\
            window.dispatchEvent(new CustomEvent('rs5250:save-dialog',{{detail}}));\
            window.dispatchEvent(new CustomEvent('ts5250:save-dialog',{{detail}}));\
            const prev=window.__rs5250PrevFocus;\
            window.__rs5250PrevFocus=null;\
            if(prev && prev.isConnected && typeof prev.focus==='function' && !prev.disabled){{\
                prev.focus();\
            }}else if(!document.activeElement || document.activeElement===document.body || document.activeElement===document.documentElement){{\
                const target=document.querySelector('input.grid-input:not([readonly]), input:not([type=\"hidden\"]):not([disabled]):not([readonly]), textarea:not([disabled]):not([readonly])');\
                if(target && typeof target.focus==='function'){{target.focus();}}\
            }}\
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

#[cfg(target_os = "linux")]
fn notify_and_restore_focus(webview: &tauri::Webview, status: &str, message: &str, smoke: bool) {
    use gtk::prelude::*;

    if let Ok(win) = webview.window().gtk_window() {
        win.present();
    }
    let _ = webview.set_focus();
    dispatch_save_dialog_event(webview, status, message, smoke);
}

/// macOS `osascript` の非0終了がユーザーキャンセル（-128 / "User canceled"）かを判定する。
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn is_macos_user_cancel(stderr: &str) -> bool {
    stderr.contains("-128") || stderr.contains("User canceled")
}

#[cfg(target_os = "macos")]
mod macos {
    use std::{
        path::{Path, PathBuf},
        process::{Command, Stdio},
    };

    const CHOOSE_FILE_NAME_SCRIPT: &str = r#"on run argv
  set defaultName to item 1 of argv
  if (count of argv) >= 2 then
    set defaultDir to POSIX file (item 2 of argv)
    set chosenFile to choose file name with prompt "保存先を選択" default name defaultName default location defaultDir
  else
    set chosenFile to choose file name with prompt "保存先を選択" default name defaultName
  end if
  return POSIX path of chosenFile
end run"#;

    pub(super) enum SavePickOutcome {
        Selected(PathBuf),
        Cancelled,
        Failed,
    }

    /// macOS 実 OS の保存ダイアログ（`/usr/bin/osascript` `choose file name`）を同期モーダルで開き、選択結果を返す。
    pub(super) fn pick_save_path(
        initial_dir: Option<&Path>,
        default_name: &str,
    ) -> SavePickOutcome {
        let mut cmd = Command::new("/usr/bin/osascript");
        cmd.arg("-e")
            .arg(CHOOSE_FILE_NAME_SCRIPT)
            .arg("--")
            .arg(default_name);
        if let Some(dir) = initial_dir.filter(|p| p.is_dir()) {
            cmd.arg(dir.as_os_str());
        }
        let Ok(output) = cmd
            .stdin(Stdio::null())
            .stderr(Stdio::piped())
            .output()
        else {
            return SavePickOutcome::Failed;
        };
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            if super::is_macos_user_cancel(&stderr) {
                return SavePickOutcome::Cancelled;
            }
            return SavePickOutcome::Failed;
        }
        let Ok(raw) = String::from_utf8(output.stdout) else {
            return SavePickOutcome::Failed;
        };
        let trimmed = raw.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            return SavePickOutcome::Failed;
        }
        SavePickOutcome::Selected(PathBuf::from(trimmed))
    }
}

#[cfg(target_os = "macos")]
pub fn handle_download_event(
    webview: &tauri::Webview,
    event: tauri::webview::DownloadEvent<'_>,
    expected_origin: Option<&tauri::Url>,
    pending_downloads: &PendingDownloads,
    smoke: bool,
) -> bool {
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
            capture_active_element(webview);
            let initial_dir = destination
                .parent()
                .filter(|p| p.is_dir())
                .map(Path::to_path_buf)
                .or_else(|| std::env::current_dir().ok());
            let default_name = sanitize_filename(destination);

            let path = match macos::pick_save_path(initial_dir.as_deref(), &default_name) {
                macos::SavePickOutcome::Selected(path) => path,
                macos::SavePickOutcome::Cancelled => {
                    notify_and_restore_focus(
                        webview,
                        "cancelled",
                        "保存をキャンセルしました",
                        smoke,
                    );
                    return false;
                }
                macos::SavePickOutcome::Failed => {
                    notify_and_restore_focus(
                        webview,
                        "failed",
                        "保存ダイアログを開けませんでした",
                        smoke,
                    );
                    return false;
                }
            };
            if let Err(message) = check_destination_writable(&path) {
                notify_and_restore_focus(webview, "failed", message, smoke);
                return false;
            }
            *destination = path;
            pending_downloads.register(url.as_str());
            true
        }
        tauri::webview::DownloadEvent::Finished { url, success, .. } => {
            // 取消・拒否で false を返した直後の cancel 由来 Finished を無視する。
            if !pending_downloads.take(url.as_str()) {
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

#[cfg(target_os = "macos")]
fn notify_and_restore_focus(webview: &tauri::Webview, status: &str, message: &str, smoke: bool) {
    let _ = webview.window().set_focus();
    let _ = webview.set_focus();
    dispatch_save_dialog_event(webview, status, message, smoke);
}

#[cfg(target_os = "windows")]
mod win32 {
    use std::{
        ffi::{c_void, OsString},
        os::windows::ffi::{OsStrExt, OsStringExt},
        path::{Path, PathBuf},
    };

    const OFN_OVERWRITEPROMPT: u32 = 0x0000_0002;
    const OFN_HIDEREADONLY: u32 = 0x0000_0004;
    const OFN_NOCHANGEDIR: u32 = 0x0000_0008;
    const OFN_PATHMUSTEXIST: u32 = 0x0000_0800;
    const OFN_EXPLORER: u32 = 0x0008_0000;

    #[repr(C)]
    struct OpenFileNameW {
        l_struct_size: u32,
        hwnd_owner: *mut c_void,
        h_instance: *mut c_void,
        lpstr_filter: *const u16,
        lpstr_custom_filter: *mut u16,
        n_max_cust_filter: u32,
        n_filter_index: u32,
        lpstr_file: *mut u16,
        n_max_file: u32,
        lpstr_file_title: *mut u16,
        n_max_file_title: u32,
        lpstr_initial_dir: *const u16,
        lpstr_title: *const u16,
        flags: u32,
        n_file_offset: u16,
        n_file_extension: u16,
        lpstr_def_ext: *const u16,
        l_cust_data: isize,
        lpfn_hook: *const c_void,
        lp_template_name: *const u16,
        pv_reserved: *mut c_void,
        dw_reserved: u32,
        flags_ex: u32,
    }

    #[link(name = "comdlg32")]
    unsafe extern "system" {
        fn GetSaveFileNameW(lpofn: *mut OpenFileNameW) -> i32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn SetForegroundWindow(hwnd: *mut c_void) -> i32;
    }

    fn encode_wide_nul(s: &std::ffi::OsStr) -> Vec<u16> {
        s.encode_wide().chain(std::iter::once(0)).collect()
    }

    /// Windows 実 OS の保存ダイアログ（`GetSaveFileNameW`）を同期モーダルで開き、選択先を返す。
    pub(super) fn pick_save_path(
        hwnd_owner: *mut c_void,
        initial_dir: Option<&Path>,
        default_name: &str,
    ) -> Option<PathBuf> {
        let mut file_buf = vec![0u16; 32_768];
        let default_wide: Vec<u16> = default_name.encode_utf16().collect();
        let copy_len = default_wide.len().min(file_buf.len().saturating_sub(1));
        file_buf[..copy_len].copy_from_slice(&default_wide[..copy_len]);

        let title_wide = encode_wide_nul(std::ffi::OsStr::new("保存先を選択"));
        let initial_dir_wide = initial_dir.map(|p| encode_wide_nul(p.as_os_str()));

        let mut ofn = OpenFileNameW {
            l_struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
            hwnd_owner,
            h_instance: std::ptr::null_mut(),
            lpstr_filter: std::ptr::null(),
            lpstr_custom_filter: std::ptr::null_mut(),
            n_max_cust_filter: 0,
            n_filter_index: 0,
            lpstr_file: file_buf.as_mut_ptr(),
            n_max_file: file_buf.len() as u32,
            lpstr_file_title: std::ptr::null_mut(),
            n_max_file_title: 0,
            lpstr_initial_dir: initial_dir_wide
                .as_ref()
                .map_or(std::ptr::null(), |v| v.as_ptr()),
            lpstr_title: title_wide.as_ptr(),
            // 既存ファイルのサイレント上書きを防ぐため OS 標準の上書き確認を有効化する。
            flags: OFN_OVERWRITEPROMPT
                | OFN_EXPLORER
                | OFN_NOCHANGEDIR
                | OFN_PATHMUSTEXIST
                | OFN_HIDEREADONLY,
            n_file_offset: 0,
            n_file_extension: 0,
            lpstr_def_ext: std::ptr::null(),
            l_cust_data: 0,
            lpfn_hook: std::ptr::null(),
            lp_template_name: std::ptr::null(),
            pv_reserved: std::ptr::null_mut(),
            dw_reserved: 0,
            flags_ex: 0,
        };

        let accepted = unsafe { GetSaveFileNameW(&mut ofn) } != 0;
        if !accepted {
            return None;
        }
        let nul_pos = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
        if nul_pos == 0 {
            return None;
        }
        Some(PathBuf::from(OsString::from_wide(&file_buf[..nul_pos])))
    }

    pub(super) fn foreground_window(hwnd: *mut c_void) {
        if !hwnd.is_null() {
            unsafe {
                let _ = SetForegroundWindow(hwnd);
            }
        }
    }
}

#[cfg(target_os = "windows")]
pub fn handle_download_event(
    webview: &tauri::Webview,
    event: tauri::webview::DownloadEvent<'_>,
    expected_origin: Option<&tauri::Url>,
    pending_downloads: &PendingDownloads,
    smoke: bool,
) -> bool {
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
            capture_active_element(webview);
            let hwnd_owner = webview
                .window()
                .hwnd()
                .map(|h| h.0)
                .unwrap_or(std::ptr::null_mut());
            let initial_dir = destination
                .parent()
                .filter(|p| p.is_dir())
                .map(Path::to_path_buf)
                .or_else(|| std::env::current_dir().ok());
            let default_name = sanitize_filename(destination);

            let Some(path) =
                win32::pick_save_path(hwnd_owner, initial_dir.as_deref(), &default_name)
            else {
                notify_and_restore_focus(webview, "cancelled", "保存をキャンセルしました", smoke);
                return false;
            };
            if let Err(message) = check_destination_writable(&path) {
                notify_and_restore_focus(webview, "failed", message, smoke);
                return false;
            }
            *destination = path;
            pending_downloads.register(url.as_str());
            true
        }
        tauri::webview::DownloadEvent::Finished { url, success, .. } => {
            // 取消・拒否で false を返した直後の cancel 由来 Finished を無視する。
            if !pending_downloads.take(url.as_str()) {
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

#[cfg(target_os = "windows")]
fn notify_and_restore_focus(webview: &tauri::Webview, status: &str, message: &str, smoke: bool) {
    if let Ok(hwnd) = webview.window().hwnd() {
        win32::foreground_window(hwnd.0);
    }
    let _ = webview.window().set_focus();
    let _ = webview.set_focus();
    dispatch_save_dialog_event(webview, status, message, smoke);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn pending_downloads_tracks_urls_independently() {
        let pending = PendingDownloads::new();
        let url_a = "http://127.0.0.1:18525/api/printers/1/file";
        let url_b = "http://127.0.0.1:18525/api/printers/2/file";

        pending.register(url_a);
        // Cancelling B (never registered) must not decrement or corrupt in-flight A.
        assert!(!pending.take(url_b));
        assert!(pending.take(url_a));
        assert!(!pending.take(url_a));

        // Concurrent downloads of the same URL are counted independently.
        pending.register(url_a);
        pending.register(url_a);
        assert!(pending.take(url_a));
        assert!(pending.take(url_a));
        assert!(!pending.take(url_a));
    }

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

    #[test]
    fn macos_user_cancel_distinguishes_cancel_from_real_errors() {
        assert!(is_macos_user_cancel(
            "execution error: User canceled. (-128)"
        ));
        assert!(is_macos_user_cancel("error: -128"));
        assert!(is_macos_user_cancel("User canceled"));
        assert!(!is_macos_user_cancel(
            "execution error: Not authorized to send Apple events (-1743)"
        ));
        assert!(!is_macos_user_cancel(""));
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

    #[cfg(windows)]
    #[test]
    fn check_destination_writable_preserves_readonly_files_and_rejects_dirs_on_windows() {
        let base =
            std::env::temp_dir().join(format!("ts5250-save-dialog-win-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();

        // Writable new path
        let new_file = base.join("fresh.txt");
        assert!(check_destination_writable(&new_file).is_ok());
        assert!(!new_file.exists(), "probe must not create target file");

        // Read-only existing file must be rejected without modifying content
        let ro_file = base.join("readonly.txt");
        let original = b"KEEP-EXACT-BYTES-WIN-12345";
        fs::write(&ro_file, original).unwrap();
        let mut perms = fs::metadata(&ro_file).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(&ro_file, perms).unwrap();
        assert_eq!(
            check_destination_writable(&ro_file),
            Err("保存先へ書き込めません")
        );
        assert_eq!(fs::read(&ro_file).unwrap(), original);

        // Directory itself and empty path must be rejected
        assert_eq!(
            check_destination_writable(&base),
            Err("保存先へ書き込めません")
        );
        assert_eq!(
            check_destination_writable(&PathBuf::new()),
            Err("保存先へ書き込めません")
        );

        // Cleanup
        let mut rw = fs::metadata(&ro_file).unwrap().permissions();
        rw.set_readonly(false);
        let _ = fs::set_permissions(&ro_file, rw);
        let _ = fs::remove_dir_all(&base);
    }
}
