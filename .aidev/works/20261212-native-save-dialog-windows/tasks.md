# Tasks: Windows実OS保存ダイアログ（T5.save-dialog-windows）

- [x] T1: `crates/desktop/src/save_dialog.rs` と `crates/desktop/src/main.rs` に Windows 実 OS 保存ダイアログ（`GetSaveFileNameW`）・非破壊書込検査・フォーカス復帰・Windows ユニットテストを実装する
      対象: `crates/desktop/src/save_dialog.rs`, `crates/desktop/src/main.rs`
      壊れ得る操作: Linux 保存ダイアログ、Windows `--fixture-downloads` 経路（`terminal-webview-smoke.py`）
      確認: Windows MSVC `cargo.exe build -p ts5250-desktop --offline --locked`・`cargo.exe test -p ts5250-desktop --offline --locked`、Linux `cargo test -p ts5250-desktop --offline --locked`
      AC: AC1, AC2, AC3, AC4, AC5

- [x] T2: `scripts/save-dialog-windows-smoke.py` を作成し、Windows 11 実 WebView2 ＋ 実 Win32 保存ダイアログで取消・確定・読取専用失敗・フォーカス復帰・パス非漏洩を 2 ラウンド連続検証する
      対象: `scripts/save-dialog-windows-smoke.py`
      壊れ得る操作: なし（新規検証スクリプト）
      確認: Node 非依存 PATH 上で `py -3 -I scripts\save-dialog-windows-smoke.py --rounds 2`、Linux `DISPLAY=:98 python3 scripts/save-dialog-linux-smoke.py`、`DISPLAY=:98 aidev smoke`
      AC: AC1, AC2, AC3, AC4, AC5
