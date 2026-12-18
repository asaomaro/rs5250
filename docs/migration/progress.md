# rs5250の利用経路別受入進捗

基準版 rs5250-acceptance-v1、集計日 2026-12-18、製品証拠の基準commit `1876293a82183f259f74f95ca0ba056a936d0fb4`。

**受入達成度 98.3％**（受入重み 413/30／14）。
補助の完全受入率 85.7％（全経路受入済み 12／14分類）。

固定された受入範囲の達成度を示す。工数、納期、タスク・work・テスト・commit件数は計算に使用しない。
旧概算60％、旧親チェック8／14とは基準が異なり比較不能。初版の再算定による数字の差は開発増分へ加算しない。

同一基準の前回差 0／14（+0.0ポイント）。
新たな受入経路 なし。
受入の取り消し なし。

前回の公表JSONを保存して比較する。初版の比較元は同じ初回スナップショットであり、差は0となる。

| 分類 | 対象 | 受入重み／1 | 完全受入 |
|---|---|---:|---|
| T1 | Cargo workspace・toolchainと移行対象一覧を整備する | 1 | 済 |
| T2 | GUI非依存のsidecar所有ライブラリと寿命bootstrapを実装・単体検証する | 1 | 済 |
| T3 | 比較CLIと実起動smoke・プロセス異常系試験を実装する | 1 | 済 |
| T4 | Tauri候補の外枠を追加し、同一originの既存Vueをnative engineで表示する | 1 | 済 |
| T5 | OS別の端末操作・印刷・保存とGUI寿命を検証する | 14/15 | 残あり |
| T6 | 全プロセスの反復計測と長時間運転を行い、採用済みTauriの実運用条件を記録する | 1 | 済 |
| T7 | 新規設定・秘密・永続状態の保存と失敗原子性を設計・実装・検証する | 1 | 済 |
| T8 | wireとTS公開APIの互換範囲を整理し、合成fixtureと契約を言語から独立させる | 1 | 済 |
| T9 | base・EBCDIC・SCSのRust移植を領域別に追加設計し、互換検証する | 1 | 済 |
| T10 | ACS原典と実機測定に基づきTN5250全領域を追加設計・実装・検証する | 5/6 | 残あり |
| T11 | hostserverの各サービスを追加設計し、Rustで契約・認可・実機互換を検証する | 1 | 済 |
| T12 | TN3270・VTをそれぞれ追加設計し、Rustで既存契約を検証する | 1 | 済 |
| T13 | GUI非依存のRustサーバーと全提供形態をnative APIで接続し、認可・秘密・MCP等を検証する | 1 | 済 |
| T14 | OS/CPU別配布・ランタイム・新規インストール・新製品データ保全を検証し、配布の受け入れ結果を記録する | 1 | 済 |

## 経路と証拠

### T1 Cargo workspace・toolchainと移行対象一覧を整備する

既存の独立受入2単位へ均等配分。

- `T1.workspace` [受入済み] 開発者がNodeなしで製品workspaceをビルドする（Linux / Windows、重み 1/2）
  - 受入条件 — Rustの通常ビルドから旧Node試作を除外し、現行の製品とサンプルを起動できる。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [Cargo.toml](../../Cargo.toml)
  - integration — [.aidev/works/20261115-native-fresh-install/test-result.md](../../.aidev/works/20261115-native-fresh-install/test-result.md)
  - review — [.aidev/works/20261115-native-fresh-install/review.md](../../.aidev/works/20261115-native-fresh-install/review.md)
- `T1.inventory` [受入済み] 開発者が移行対象と公開境界を特定する（資料・独立契約、重み 1/2）
  - 受入条件 — 機能一覧と言語非依存の契約索引を参照し、移行対象と後続の所有元を判別できる。
  - 判定 — 一覧と独立契約の整理を対象とする。HTTP/MCP等の製品実装はT13で別途受け入れる。
  - implementation — [docs/reference/migration-inventory.json](../../docs/reference/migration-inventory.json)
  - integration — [.aidev/works/20261114-native-api-contracts/test-result.md](../../.aidev/works/20261114-native-api-contracts/test-result.md)
  - review — [.aidev/works/20261114-native-api-contracts/review.md](../../.aidev/works/20261114-native-api-contracts/review.md)

### T2 GUI非依存のsidecar所有ライブラリと寿命bootstrapを実装・単体検証する

現行の起動所有をOS別、正常終了と異常回収の2操作へ均等配分。Node試作の履歴件数は使わない。

- `T2.owned-start-stop-linux` [受入済み] 利用者が起動・画面閉鎖して所有listenerを終了する（linux x86_64、重み 1/4）
  - 受入条件 — NodeなしでRust単独HTTP/Tauriを起動し、ウィンドウ閉鎖で所有サーバーを回収する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/desktop/src/main.rs](../../crates/desktop/src/main.rs)
  - integration — [.aidev/works/20261115-native-fresh-install/test-result.md](../../.aidev/works/20261115-native-fresh-install/test-result.md)
  - review — [.aidev/works/20261115-native-fresh-install/review.md](../../.aidev/works/20261115-native-fresh-install/review.md)
- `T2.owned-start-stop-windows` [受入済み] 利用者が起動・画面閉鎖して所有listenerを終了する（windows x86_64、重み 1/4）
  - 受入条件 — NodeなしでRust単独HTTP/Tauriを起動し、ウィンドウ閉鎖で所有サーバーを回収する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/desktop/src/main.rs](../../crates/desktop/src/main.rs)
  - integration — [.aidev/works/20261115-native-fresh-install/test-result.md](../../.aidev/works/20261115-native-fresh-install/test-result.md)
  - review — [.aidev/works/20261115-native-fresh-install/review.md](../../.aidev/works/20261115-native-fresh-install/review.md)
- `T2.owned-failure-linux` [受入済み] 利用者が起動失敗から終了し資源を回収する（linux x86_64、重み 1/4）
  - 受入条件 — 資産不足、サーバー早期終了・異常終了で固定エラーを表示し、所有したプロセス・listenerを解放する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [scripts/native-smoke.py](../../scripts/native-smoke.py)
  - integration — [.aidev/works/20261115-native-fresh-install/test-result.md](../../.aidev/works/20261115-native-fresh-install/test-result.md)
  - review — [.aidev/works/20261115-native-fresh-install/review.md](../../.aidev/works/20261115-native-fresh-install/review.md)
- `T2.owned-failure-windows` [受入済み] 利用者が起動失敗から終了し資源を回収する（windows x86_64、重み 1/4）
  - 受入条件 — 資産不足、サーバー早期終了・異常終了で固定エラーを表示し、所有したプロセス・listenerを解放する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [scripts/native-smoke.py](../../scripts/native-smoke.py)
  - integration — [.aidev/works/20261115-native-fresh-install/test-result.md](../../.aidev/works/20261115-native-fresh-install/test-result.md)
  - review — [.aidev/works/20261115-native-fresh-install/review.md](../../.aidev/works/20261115-native-fresh-install/review.md)

### T3 比較CLIと実起動smoke・プロセス異常系試験を実装する

診断・回帰の独立利用を2経路へ均等配分。通常のCLI端末はT13。

- `T3.startup-probe` [受入済み] 開発者が起動smokeで正常・異常終了を検査する（Linux / Windows、重み 1/2）
  - 受入条件 — 検証用コマンドを実行し、Nodeなしで各起動シナリオの結果と終了を得る。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [scripts/native-smoke.py](../../scripts/native-smoke.py)
  - integration — [.aidev/works/20261115-native-fresh-install/test-result.md](../../.aidev/works/20261115-native-fresh-install/test-result.md)
  - review — [.aidev/works/20261115-native-fresh-install/review.md](../../.aidev/works/20261115-native-fresh-install/review.md)
- `T3.session-replay` [受入済み] 開発者がセッション診断を採取・合成再生する（Linux / Windows、重み 1/2）
  - 受入条件 — 表示とプリンターの有界トレースを記録・再生し、機密境界、入力誤り、EOFと終了を検証する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/tn5250/src/session/trace.rs](../../crates/tn5250/src/session/trace.rs)
  - integration — [.aidev/works/20261119-native-tn5250-trace/test-result.md](../../.aidev/works/20261119-native-tn5250-trace/test-result.md)
  - review — [.aidev/works/20261119-native-tn5250-trace/review.md](../../.aidev/works/20261119-native-tn5250-trace/review.md)

### T4 Tauri候補の外枠を追加し、同一originの既存Vueをnative engineで表示する

現行Tauriの入口を必須OSの2経路へ均等配分。実OS入力はT5、インストーラーはT14。

- `T4.desktop-linux` [受入済み] 利用者がTauriを起動してローカル画面を操作し閉じる（linux x86_64、重み 1/2）
  - 受入条件 — Nodeなしの製品をビルド・起動し、同一originの画面と起動エラーを表示し、閉じる。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/desktop/src/main.rs](../../crates/desktop/src/main.rs)
  - integration — [.aidev/works/20261115-native-fresh-install/test-result.md](../../.aidev/works/20261115-native-fresh-install/test-result.md)
  - review — [.aidev/works/20261115-native-fresh-install/review.md](../../.aidev/works/20261115-native-fresh-install/review.md)
- `T4.desktop-windows` [受入済み] 利用者がTauriを起動してローカル画面を操作し閉じる（windows x86_64、重み 1/2）
  - 受入条件 — Nodeなしの製品をビルド・起動し、同一originの画面と起動エラーを表示し、閉じる。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/desktop/src/main.rs](../../crates/desktop/src/main.rs)
  - integration — [.aidev/works/20261115-native-fresh-install/test-result.md](../../.aidev/works/20261115-native-fresh-install/test-result.md)
  - review — [.aidev/works/20261115-native-fresh-install/review.md](../../.aidev/works/20261115-native-fresh-install/review.md)

### T5 OS別の端末操作・印刷・保存とGUI寿命を検証する

必須OSの各7操作と、未確定macOSの1独立受入単位を均等配分。

- `T5.keyboard-linux` [受入済み] 保存端末でキー入力・欄移動・切断する（linux x86_64、重み 1/15）
  - 受入条件 — 5250のTab/Shift+Tab/矢印/Enter/Fキーを実WebViewで入力し、ホスト応答と切断を確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [ui/src/components/ScreenGrid.vue](../../ui/src/components/ScreenGrid.vue)、[ui/src/components/EmulatorPane.vue](../../ui/src/components/EmulatorPane.vue)、[ui/src/session-controller.ts](../../ui/src/session-controller.ts)
  - integration — [.aidev/works/20261119-native-tn5250-webview-capabilities/test-result.md](../../.aidev/works/20261119-native-tn5250-webview-capabilities/test-result.md)、[scripts/vue-webview-smoke.py](../../scripts/vue-webview-smoke.py)、[.aidev/works/20261217-native-vue-unification/task-results.md](../../.aidev/works/20261217-native-vue-unification/task-results.md)
  - review — [.aidev/works/20261119-native-tn5250-webview-capabilities/review.md](../../.aidev/works/20261119-native-tn5250-webview-capabilities/review.md)
- `T5.keyboard-windows` [受入済み] 保存端末でキー入力・欄移動・切断する（windows x86_64、重み 1/15）
  - 受入条件 — 5250のTab/Shift+Tab/矢印/Enter/Fキーを実WebViewで入力し、ホスト応答と切断を確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [ui/src/components/ScreenGrid.vue](../../ui/src/components/ScreenGrid.vue)、[ui/src/components/EmulatorPane.vue](../../ui/src/components/EmulatorPane.vue)、[ui/src/session-controller.ts](../../ui/src/session-controller.ts)
  - integration — [.aidev/works/20261119-native-tn5250-webview-capabilities/test-result.md](../../.aidev/works/20261119-native-tn5250-webview-capabilities/test-result.md)、[scripts/vue-webview-smoke.py](../../scripts/vue-webview-smoke.py)、[.aidev/works/20261217-native-vue-unification/task-results.md](../../.aidev/works/20261217-native-vue-unification/task-results.md)
  - review — [.aidev/works/20261119-native-tn5250-webview-capabilities/review.md](../../.aidev/works/20261119-native-tn5250-webview-capabilities/review.md)
- `T5.extended-linux` [受入済み] 拡張欄とポインターを操作して表示に戻る（linux x86_64、重み 1/15）
  - 受入条件 — 固定対向が能力申告を受けて拡張画面を送り、実WebViewの選択・スクロールバー・マウスの入力結果を受け取る。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [ui/src/components/ScreenGrid.vue](../../ui/src/components/ScreenGrid.vue)、[ui/src/native/screen.ts](../../ui/src/native/screen.ts)、[ui/src/session-controller.ts](../../ui/src/session-controller.ts)
  - integration — [.aidev/works/20261119-native-tn5250-webview-capabilities/test-result.md](../../.aidev/works/20261119-native-tn5250-webview-capabilities/test-result.md)、[scripts/vue-webview-smoke.py](../../scripts/vue-webview-smoke.py)、[.aidev/works/20261217-native-vue-unification/task-results.md](../../.aidev/works/20261217-native-vue-unification/task-results.md)
  - review — [.aidev/works/20261119-native-tn5250-webview-capabilities/review.md](../../.aidev/works/20261119-native-tn5250-webview-capabilities/review.md)
- `T5.extended-windows` [受入済み] 拡張欄とポインターを操作して表示に戻る（windows x86_64、重み 1/15）
  - 受入条件 — 固定対向が能力申告を受けて拡張画面を送り、実WebViewの選択・スクロールバー・マウスの入力結果を受け取る。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [ui/src/components/ScreenGrid.vue](../../ui/src/components/ScreenGrid.vue)、[ui/src/native/screen.ts](../../ui/src/native/screen.ts)、[ui/src/session-controller.ts](../../ui/src/session-controller.ts)
  - integration — [.aidev/works/20261119-native-tn5250-webview-capabilities/test-result.md](../../.aidev/works/20261119-native-tn5250-webview-capabilities/test-result.md)、[scripts/vue-webview-smoke.py](../../scripts/vue-webview-smoke.py)、[.aidev/works/20261217-native-vue-unification/task-results.md](../../.aidev/works/20261217-native-vue-unification/task-results.md)
  - review — [.aidev/works/20261119-native-tn5250-webview-capabilities/review.md](../../.aidev/works/20261119-native-tn5250-webview-capabilities/review.md)
- `T5.ime-linux` [受入済み] 日本語IMEでDBCS欄へ入力し確定・取消する（linux x86_64、重み 1/15）
  - 受入条件 — 実OSの日本語IME、行跨ぎDBCS、選択置換、挿入・上書き、Enter/Escの非誤送信を一連で確認する。
  - 判定 — Linux Xvfb :98上の独立dbus-run-session+fcitx5-mozcから未改造ts5250-desktop --web-root ui/dist（Node非依存PATH）へX11/Xtst実打鍵し、行跨ぎDBCS確定・変換取消（Enter/Esc非誤送信）・上書き/挿入/選択置換・CCSID 939 SO/SI電文到達を連続2ラウンド検証し、独立最終レビューAPPROVED。
  - implementation — [ui/src/components/ScreenGrid.vue](../../ui/src/components/ScreenGrid.vue)、[scripts/ime-linux-smoke.py](../../scripts/ime-linux-smoke.py)
  - integration — [.aidev/works/20261213-native-ime-linux/test-result.md](../../.aidev/works/20261213-native-ime-linux/test-result.md)
  - review — [.aidev/works/20261213-native-ime-linux/review.md](../../.aidev/works/20261213-native-ime-linux/review.md)
- `T5.ime-windows` [受入済み] 日本語IMEでDBCS欄へ入力し確定・取消する（windows x86_64、重み 1/15）
  - 受入条件 — 実OSの日本語IME、行跨ぎDBCS、選択置換、挿入・上書き、Enter/Escの非誤送信を一連で確認する。
  - 判定 — Windows 11実OS Microsoft日本語IME（HKL 0x4110411, ImmIsIME=1, conv_mode=0x19）＋Win32 SendInput実打鍵で未改造ts5250-desktop.exe --web-root ui/dist（Node非依存PATH）を駆動し、行跨ぎDBCS確定・変換取消（Enter/Esc非誤送信）・上書き/挿入/選択置換・CCSID 939 SO/SI 3欄厳密照合・CTRL_BREAK_EVENT exit 0を連続2ラウンド検証し、独立最終レビューAPPROVED。
  - implementation — [ui/src/components/ScreenGrid.vue](../../ui/src/components/ScreenGrid.vue)、[scripts/ime-windows-smoke.py](../../scripts/ime-windows-smoke.py)
  - integration — [.aidev/works/20261213-native-ime-windows/test-result.md](../../.aidev/works/20261213-native-ime-windows/test-result.md)
  - review — [.aidev/works/20261213-native-ime-windows/review.md](../../.aidev/works/20261213-native-ime-windows/review.md)
- `T5.clipboard-linux` [受入済み] VTへOSクリップボードから貼り付ける（linux x86_64 / X11、重み 1/15）
  - 受入条件 — 隔離X11の実クリップボードからVTへ貼り付け、ホストのbracketed pasteと終了を確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [scripts/terminal-webview-smoke.py](../../scripts/terminal-webview-smoke.py)
  - integration — [.aidev/works/20261120-native-multiprotocol-webview/test-result.md](../../.aidev/works/20261120-native-multiprotocol-webview/test-result.md)
  - review — [.aidev/works/20261120-native-multiprotocol-webview/review.md](../../.aidev/works/20261120-native-multiprotocol-webview/review.md)
- `T5.clipboard-windows` [受入済み] VTへOSクリップボードから貼り付ける（windows x86_64、重み 1/15）
  - 受入条件 — Windows実クリップボードから貼り付け、本文・予約キー・終了を確認する。
  - 判定 — Windows 11実WebView2（ts5250-desktop.exe・既存Vue ui/dist VtPane.vue・Node無しPATH）でWin32実OSクリップボード（OpenClipboard/SetClipboardData(CF_UNICODETEXT)、JSへ本文非渡し、finally復元）からCtrl+Shift+VでVTへ貼り付け、bracketed paste（ESC[200~..ESC[201~）・予約キー（ArrowUp/Enter）・タブ閉鎖・CTRL_BREAK_EVENT通常終了とEOFを2ラウンド連続確認・独立最終レビュー承認。実機・IMEは対象外。
  - implementation — [ui/src/components/VtPane.vue](../../ui/src/components/VtPane.vue)、[ui/src/session-controller.ts](../../ui/src/session-controller.ts)
  - integration — [scripts/native-clipboard-windows.py](../../scripts/native-clipboard-windows.py)、[.aidev/works/20261212-native-clipboard-windows/task-results.md](../../.aidev/works/20261212-native-clipboard-windows/task-results.md)、[.aidev/works/20261212-native-clipboard-windows/test-result.md](../../.aidev/works/20261212-native-clipboard-windows/test-result.md)
  - review — [.aidev/works/20261212-native-clipboard-windows/review.md](../../.aidev/works/20261212-native-clipboard-windows/review.md)
- `T5.save-dialog-linux` [受入済み] 保存ダイアログを確定・取消して入力へ戻る（linux x86_64、重み 1/15）
  - 受入条件 — 実OSの保存先選択、既存データを保つ取消・失敗通知、入力フォーカス復帰まで確認する。
  - 判定 — Linux native ts5250-desktop の実 GTK3 FileChooserDialog（Save）に対し、Node 非依存 PATH・Xvfb :98 上で X11/Xtst 実打鍵により取消（existing.txt 保全＋フォーカス復帰）・確定（saved.txt 生成＋フォーカス復帰）・読取専用失敗（0444 readonly.txt 保全＋固定日本語通知＋フォーカス復帰）・パス非漏洩と独立最終レビューを確認。Windows・macOS・実機・OS IME は未検証。
  - implementation — [crates/desktop/src/policy.rs](../../crates/desktop/src/policy.rs)、[crates/desktop/src/save_dialog.rs](../../crates/desktop/src/save_dialog.rs)、[crates/desktop/src/main.rs](../../crates/desktop/src/main.rs)
  - integration — [scripts/save-dialog-linux-smoke.py](../../scripts/save-dialog-linux-smoke.py)、[.aidev/works/20261212-native-save-dialog-linux/test-result.md](../../.aidev/works/20261212-native-save-dialog-linux/test-result.md)
  - review — [.aidev/works/20261212-native-save-dialog-linux/review.md](../../.aidev/works/20261212-native-save-dialog-linux/review.md)
- `T5.save-dialog-windows` [受入済み] 保存ダイアログを確定・取消して入力へ戻る（windows x86_64、重み 1/15）
  - 受入条件 — 実OSの保存先選択、既存データを保つ取消・失敗通知、入力フォーカス復帰まで確認する。
  - 判定 — Windows native ts5250-desktop.exe の実 Win32 GetSaveFileNameW 保存ダイアログ（タイトル「保存先を選択」）に対し、Node 非依存 PATH・Windows 11 実 WebView2 上で 2 ラウンド連続の取消（existing.txt 保全＋フォーカス復帰）・確定（saved.txt 生成＋フォーカス復帰）・書込不可失敗（NTFS (WD,AD) 拒否 E2E と FILE_ATTRIBUTE_READONLY ユニットテストによる既存バイト保全＋固定日本語通知＋フォーカス復帰）・パス／ユーザー名非漏洩・Linux 非退行・独立最終レビューを確認。macOS・印刷ダイアログ・OS IME・実 IBM i ホストは未検証。
  - implementation — [crates/desktop/src/policy.rs](../../crates/desktop/src/policy.rs)、[crates/desktop/src/save_dialog.rs](../../crates/desktop/src/save_dialog.rs)、[crates/desktop/src/main.rs](../../crates/desktop/src/main.rs)
  - integration — [scripts/save-dialog-windows-smoke.py](../../scripts/save-dialog-windows-smoke.py)、[.aidev/works/20261212-native-save-dialog-windows/test-result.md](../../.aidev/works/20261212-native-save-dialog-windows/test-result.md)
  - review — [.aidev/works/20261212-native-save-dialog-windows/review.md](../../.aidev/works/20261212-native-save-dialog-windows/review.md)
- `T5.print-linux` [受入済み] 帳票のOS印刷を取消して入力へ戻る（linux x86_64 / WebKitGTK、重み 1/15）
  - 受入条件 — 実印刷ダイアログを開いて取消し、入力フォーカス復帰とEOJ非送信を確認する。
  - 判定 — T6はWindows条件待ち。Linuxの独立OS印刷取消はnative-printing.jsonとtaskcheck・reviewで確認。
  - implementation — [ui/src/components/PrinterPane.vue](../../ui/src/components/PrinterPane.vue)、[ui/src/native/printer-client.ts](../../ui/src/native/printer-client.ts)
  - integration — [.aidev/works/20261120-native-printer-application/verification/native-printing.json](../../.aidev/works/20261120-native-printer-application/verification/native-printing.json)、[scripts/vue-webview-smoke.py](../../scripts/vue-webview-smoke.py)、[.aidev/works/20261217-native-vue-unification/task-results.md](../../.aidev/works/20261217-native-vue-unification/task-results.md)
  - review — [.aidev/works/20261120-native-printer-application/review.md](../../.aidev/works/20261120-native-printer-application/review.md)
- `T5.print-windows` [受入済み] 帳票のOS印刷を取消して入力へ戻る（windows x86_64 / WebView2、重み 1/15）
  - 受入条件 — 実印刷ダイアログの取消、フォーカス復帰とEOJ非送信を確認する。
  - 判定 — Windows 11 native ts5250-desktop.exe（WebView2・Node 非依存 PATH）上で合成 TN5250 プリンターセッションの帳票 HTML プレビューから実印刷プレビュー（edge://print/）を開き、Escape で取消して印刷プレビュー消滅・#printer-print へのフォーカス復帰＋Tab による #printer-written 遷移・EOJ 非送信（host_events.empty()）・後続の明示的出力判定電文到達を 2 ラウンド連続で確認。既存 Vue UI（ui/src/components/PrinterPane.vue:307-311）の同一 contentWindow.print() 経路整合、Linux aidev smoke 19/19、独立最終レビューを通過。実物理プリンター紙出力・macOS・OS IME・実 IBM i ホストは対象外。
  - implementation — [ui/src/components/PrinterPane.vue](../../ui/src/components/PrinterPane.vue)、[ui/src/native/printer-client.ts](../../ui/src/native/printer-client.ts)
  - integration — [scripts/terminal-webview-smoke.py](../../scripts/terminal-webview-smoke.py)、[.aidev/works/20261212-native-print-windows/test-result.md](../../.aidev/works/20261212-native-print-windows/test-result.md)、[scripts/vue-webview-smoke.py](../../scripts/vue-webview-smoke.py)、[.aidev/works/20261217-native-vue-unification/task-results.md](../../.aidev/works/20261217-native-vue-unification/task-results.md)
  - review — [.aidev/works/20261212-native-print-windows/review.md](../../.aidev/works/20261212-native-print-windows/review.md)
- `T5.lifecycle-linux` [受入済み] 通常終了・二重起動・クラッシュ後の利用を確認する（linux x86_64、重み 1/15）
  - 受入条件 — 実端末接続中の通常終了、二重起動、サーバー異常、デスクトップクラッシュと新規保存の保全をOS上で一連に確認する。
  - 判定 — Linux WebKitGTK実デスクトップと同一--state-dir上で、実5250接続中のSIGTERM通常終了（待受け閉鎖・TCP EOF）、二重起動のsettings.lock排他と1台目継続、クラッシュ直前新規保存＋SIGKILL後の再起動復元と新規5250 AID、サーバー異常起動（early-exit/missing-assets）を2ラウンド連続確認。Windows・実機は未確認。
  - implementation — [crates/desktop/src/main.rs](../../crates/desktop/src/main.rs)、[crates/server/src/settings/disk.rs](../../crates/server/src/settings/disk.rs)
  - integration — [.aidev/works/20261211-native-lifecycle-linux/task-results.md](../../.aidev/works/20261211-native-lifecycle-linux/task-results.md)、[scripts/native-lifecycle-linux.py](../../scripts/native-lifecycle-linux.py)
  - review — [.aidev/works/20261211-native-lifecycle-linux/review.md](../../.aidev/works/20261211-native-lifecycle-linux/review.md)
- `T5.lifecycle-windows` [受入済み] 通常終了・二重起動・クラッシュ後の利用を確認する（windows x86_64、重み 1/15）
  - 受入条件 — 実端末接続中の通常終了、二重起動、サーバー異常、デスクトップクラッシュと新規保存の保全をOS上で一連に確認する。
  - 判定 — Windows 11 WebView2実デスクトップ（既存Vue ui/dist・Node無しPATH）と同一--state-dir上で、実5250接続中のCTRL_BREAK_EVENT通常終了（待受け閉鎖・TCP閉鎖）、二重起動のsettings.lock排他と1台目継続、クラッシュ直前新規保存＋TerminateProcess後の再起動復元と新規5250 AID、異常起動（early-exit/missing-assets）を2ラウンド連続確認・独立レビュー承認。実機・電源断は対象外。
  - implementation — [crates/desktop/src/main.rs](../../crates/desktop/src/main.rs)、[crates/server/src/settings/disk.rs](../../crates/server/src/settings/disk.rs)
  - integration — [scripts/native-lifecycle-windows.py](../../scripts/native-lifecycle-windows.py)、[.aidev/works/20261212-native-lifecycle-windows/task-results.md](../../.aidev/works/20261212-native-lifecycle-windows/task-results.md)、[.aidev/works/20261212-native-lifecycle-windows/test-result.md](../../.aidev/works/20261212-native-lifecycle-windows/test-result.md)
  - review — [.aidev/works/20261212-native-lifecycle-windows/review.md](../../.aidev/works/20261212-native-lifecycle-windows/review.md)
- `T5.macos-scope` [未検証] macOSの対象条件と利用経路を確定し受け入れる（macOS / CPU未確定、重み 1/15）
  - 受入条件 — 対応するOS/CPUと検証環境を確定し、起動・接続・入力・保存・終了を確認する。
  - 判定 — 対応範囲を macOS arm64 (GitHub Actions macos-latest) へ確定し、サーバー起動・Vue配信・合成5250往復・配布導入/更新/削除は Run 50171263579 で検証済み（T14.macos 受入）。一方、実機不在により macOS GUI WebView 操作・OS IME・OS 印刷は利用者決定Bに基づき未検証のまま remaining とする。

### T6 全プロセスの反復計測と長時間運転を行い、採用済みTauriの実運用条件を記録する

採用済みRust構成の必須OS×待機・操作・長時間の3経路へ均等配分。

- `T6.idle-linux` [受入済み] 待機・起動の総資源を反復計測する（linux x86_64、重み 1/6）
  - 受入条件 — 現行Rust製品の全関連プロセスを同条件で2回以上測り、条件・運用目標・制約を記録して独立確認する。
  - 判定 — Linux x86_64・Node無しPATH・専用Xvfb上でts5250-desktop＋WebKitWebProcess＋WebKitNetworkProcess（計3プロセス）の起動・5秒待機を3回反復計測（UI到達中央値1,095ms、最大PSS 228,002kB、終了後残存0）し、運用目標と制約を記録・独立確認。Windows・GPU・実機は未確認。
  - implementation — [scripts/native-resource-benchmark-linux.py](../../scripts/native-resource-benchmark-linux.py)、[docs/reference/native-resource-operations-linux.md](../../docs/reference/native-resource-operations-linux.md)
  - integration — [.aidev/works/20261211-native-resource-benchmark-linux/task-results.md](../../.aidev/works/20261211-native-resource-benchmark-linux/task-results.md)
  - review — [.aidev/works/20261211-native-resource-benchmark-linux/review.md](../../.aidev/works/20261211-native-resource-benchmark-linux/review.md)
- `T6.idle-windows` [受入済み] 待機・起動の総資源を反復計測する（windows x86_64、重み 1/6）
  - 受入条件 — 現行Rust製品の全関連プロセスを同条件で2回以上測り、条件・運用目標・制約を記録して独立確認する。
  - 判定 — Windows 11 x86_64・Node無しPATH・既存Vue(ui/dist)でts5250-desktop.exe＋msedgewebview2.exe×6（計7プロセス）の起動・5秒待機を3回反復計測（vue-ui到達中央値1,301ms、最大Private Bytes 317,632kB・親8,752kB、終了後残存0）し、運用目標と制約を記録・独立確認。debug/合成対向条件。
  - implementation — [scripts/native-resource-benchmark-windows.py](../../scripts/native-resource-benchmark-windows.py)、[docs/reference/native-resource-operations-windows.md](../../docs/reference/native-resource-operations-windows.md)
  - integration — [.aidev/works/20261212-native-resource-benchmark-windows/task-results.md](../../.aidev/works/20261212-native-resource-benchmark-windows/task-results.md)、[.aidev/works/20261212-native-resource-benchmark-windows/test-result.md](../../.aidev/works/20261212-native-resource-benchmark-windows/test-result.md)
  - review — [.aidev/works/20261212-native-resource-benchmark-windows/review.md](../../.aidev/works/20261212-native-resource-benchmark-windows/review.md)
- `T6.active-linux` [受入済み] 端末・帳票操作の総資源を反復計測する（linux x86_64、重み 1/6）
  - 受入条件 — 現行Rust製品の全関連プロセスを同条件で2回以上測り、条件・運用目標・制約を記録して独立確認する。
  - 判定 — Linux x86_64・Node無しPATH・専用Xvfb上で5250表示＋5250 SCSプリンター同時操作（AID・プレビュー・ファイル取得・明示EOJ）を2回反復計測（操作中最大PSS 231,527kB、切断/ログアウト後FD回収94→92・全ホストEOF・終了後残存0）し、運用目標と制約を記録・独立確認。Windows・GPU・実機は未確認。
  - implementation — [scripts/native-resource-benchmark-linux.py](../../scripts/native-resource-benchmark-linux.py)、[docs/reference/native-resource-operations-linux.md](../../docs/reference/native-resource-operations-linux.md)
  - integration — [.aidev/works/20261211-native-resource-benchmark-linux/task-results.md](../../.aidev/works/20261211-native-resource-benchmark-linux/task-results.md)
  - review — [.aidev/works/20261211-native-resource-benchmark-linux/review.md](../../.aidev/works/20261211-native-resource-benchmark-linux/review.md)
- `T6.active-windows` [受入済み] 端末・帳票操作の総資源を反復計測する（windows x86_64、重み 1/6）
  - 受入条件 — 現行Rust製品の全関連プロセスを同条件で2回以上測り、条件・運用目標・制約を記録して独立確認する。
  - 判定 — Windows 11 x86_64・Node無しPATH・既存Vue(ui/dist)で5250表示＋5250 SCSプリンター同時操作を2回反復計測（操作中最大Private Bytes 307,868kB、切断/ログアウト後親ハンドル回収388→380・全ホストEOF・終了後残存0）し、運用目標と制約を記録・独立確認。debug/合成対向条件。
  - implementation — [scripts/native-resource-benchmark-windows.py](../../scripts/native-resource-benchmark-windows.py)、[docs/reference/native-resource-operations-windows.md](../../docs/reference/native-resource-operations-windows.md)
  - integration — [.aidev/works/20261212-native-resource-benchmark-windows/task-results.md](../../.aidev/works/20261212-native-resource-benchmark-windows/task-results.md)、[.aidev/works/20261212-native-resource-benchmark-windows/test-result.md](../../.aidev/works/20261212-native-resource-benchmark-windows/test-result.md)
  - review — [.aidev/works/20261212-native-resource-benchmark-windows/review.md](../../.aidev/works/20261212-native-resource-benchmark-windows/review.md)
- `T6.long-run-linux` [受入済み] 多接続と長時間運転の回収を計測する（linux x86_64、重み 1/6）
  - 受入条件 — 現行Rust製品の全関連プロセスを同条件で2回以上測り、条件・運用目標・制約を記録して独立確認する。
  - 判定 — Linux x86_64・Node無しPATH・専用Xvfb上で4系統（5250・TN3270・VT・5250 SCSプリンター）同時×5サイクル＝各20セッションを2回反復計測（計40セッション、サイクル1→5 FD増0・PSS増0.4MiB未満、5秒静定後最大PSS 234,499kB、全ホストEOF・終了後残存0）し、運用目標と制約を記録・独立確認。Windows・実機数時間運転は未確認。
  - implementation — [scripts/native-resource-benchmark-linux.py](../../scripts/native-resource-benchmark-linux.py)、[docs/reference/native-resource-operations-linux.md](../../docs/reference/native-resource-operations-linux.md)
  - integration — [.aidev/works/20261211-native-resource-benchmark-linux/task-results.md](../../.aidev/works/20261211-native-resource-benchmark-linux/task-results.md)
  - review — [.aidev/works/20261211-native-resource-benchmark-linux/review.md](../../.aidev/works/20261211-native-resource-benchmark-linux/review.md)
- `T6.long-run-windows` [受入済み] 多接続と長時間運転の回収を計測する（windows x86_64、重み 1/6）
  - 受入条件 — 現行Rust製品の全関連プロセスを同条件で2回以上測り、条件・運用目標・制約を記録して独立確認する。
  - 判定 — Windows 11 x86_64・Node無しPATH・既存Vue(ui/dist)で4系統（5250・TN3270・VT・5250 SCSプリンター）同時×5サイクル＝各20セッションを2回反復計測（計40セッション、サイクル1→5親ハンドル差0/-6、5秒静定後基準差-2/-3・最大Private Bytes 326,152kB、全ホストEOF・終了後残存0）し、運用目標と制約を記録・独立確認。実機数時間運転は未確認。
  - implementation — [scripts/native-resource-benchmark-windows.py](../../scripts/native-resource-benchmark-windows.py)、[docs/reference/native-resource-operations-windows.md](../../docs/reference/native-resource-operations-windows.md)
  - integration — [.aidev/works/20261212-native-resource-benchmark-windows/task-results.md](../../.aidev/works/20261212-native-resource-benchmark-windows/task-results.md)、[.aidev/works/20261212-native-resource-benchmark-windows/test-result.md](../../.aidev/works/20261212-native-resource-benchmark-windows/test-result.md)
  - review — [.aidev/works/20261212-native-resource-benchmark-windows/review.md](../../.aidev/works/20261212-native-resource-benchmark-windows/review.md)

### T7 新規設定・秘密・永続状態の保存と失敗原子性を設計・実装・検証する

新規永続化の独立4契約へ均等配分。操作画面への結線はT13。

- `T7.config` [受入済み] 開発者が設定を保存・再起動し競合を拒否する（Linux / Windows / Rust保存API、重み 1/4）
  - 受入条件 — 新規形式の公開保存APIで対象操作を実行し、再読込・権限・機密・失敗原子性を確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/server/src/settings](../../crates/server/src/settings)
  - integration — [.aidev/works/20261118-native-settings-state/test-result.md](../../.aidev/works/20261118-native-settings-state/test-result.md)
  - review — [.aidev/works/20261118-native-settings-state/review.md](../../.aidev/works/20261118-native-settings-state/review.md)
- `T7.secret` [受入済み] 運用者が資格情報を暗号化保存・解決する（Linux / Windows / Rust保存API、重み 1/4）
  - 受入条件 — 新規形式の公開保存APIで対象操作を実行し、再読込・権限・機密・失敗原子性を確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/server/src/settings](../../crates/server/src/settings)
  - integration — [.aidev/works/20261118-native-settings-state/test-result.md](../../.aidev/works/20261118-native-settings-state/test-result.md)
  - review — [.aidev/works/20261118-native-settings-state/review.md](../../.aidev/works/20261118-native-settings-state/review.md)
- `T7.personal` [受入済み] 利用者別の外観・キー・マクロ状態を保存する（Linux / Windows / Rust保存API、重み 1/4）
  - 受入条件 — 新規形式の公開保存APIで対象操作を実行し、再読込・権限・機密・失敗原子性を確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/server/src/settings](../../crates/server/src/settings)
  - integration — [.aidev/works/20261118-native-settings-state/test-result.md](../../.aidev/works/20261118-native-settings-state/test-result.md)
  - review — [.aidev/works/20261118-native-settings-state/review.md](../../.aidev/works/20261118-native-settings-state/review.md)
- `T7.atomic` [受入済み] 保存失敗・再起動時に既存データを維持する（Linux / Windows / Rust保存API、重み 1/4）
  - 受入条件 — 新規形式の公開保存APIで対象操作を実行し、再読込・権限・機密・失敗原子性を確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/server/src/settings](../../crates/server/src/settings)
  - integration — [.aidev/works/20261118-native-settings-state/test-result.md](../../.aidev/works/20261118-native-settings-state/test-result.md)
  - review — [.aidev/works/20261118-native-settings-state/review.md](../../.aidev/works/20261118-native-settings-state/review.md)

### T8 wireとTS公開APIの互換範囲を整理し、合成fixtureと契約を言語から独立させる

公開境界の調査と新native契約の成立を各1/2へ配分。旧TS互換の件数は使わない。

- `T8.contract-inventory` [受入済み] 開発者が外部公開境界の移行対象を列挙する（独立契約、重み 1/2）
  - 受入条件 — 旧版の機能・提供形態を列挙し、nativeの公開境界と後続の所有元を区別する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [contracts](../../contracts)
  - integration — [.aidev/works/20261114-native-api-contracts/test-result.md](../../.aidev/works/20261114-native-api-contracts/test-result.md)
  - review — [.aidev/works/20261114-native-api-contracts/review.md](../../.aidev/works/20261114-native-api-contracts/review.md)
- `T8.native-contracts` [受入済み] 全提供形態のnative公開契約を利用側から検証する（HTTP / WS / MCP / CLI / VS Code / HLLAPI、重み 1/2）
  - 受入条件 — 対象提供形態の新契約と利用側の実装、認可・入力境界の結合を検証する。
  - 判定 — HTTP/WebView（旧WS置換のnative HTTP/ETag契約含む）・MCP stdio/HTTP・CLI/TUI・HLLAPI・VS Code拡張の全提供形態について、新契約と利用側実装および認可・Origin・楽観的競合・入力境界の結合検証と独立最終レビューAPPROVEDが揃った。
  - implementation — [crates/server/src/application/mod.rs](../../crates/server/src/application/mod.rs)、[crates/hllapi/src/lib.rs](../../crates/hllapi/src/lib.rs)、[vscode-extension/src/nativeClient.ts](../../vscode-extension/src/nativeClient.ts)
  - integration — [.aidev/works/20261214-native-vscode-extension/test-result.md](../../.aidev/works/20261214-native-vscode-extension/test-result.md)、[.aidev/works/20261212-native-mcp-http/task-results.md](../../.aidev/works/20261212-native-mcp-http/task-results.md)、[.aidev/works/20261212-native-hllapi/test-result.md](../../.aidev/works/20261212-native-hllapi/test-result.md)
  - review — [.aidev/works/20261214-native-vscode-extension/review.md](../../.aidev/works/20261214-native-vscode-extension/review.md)

### T9 base・EBCDIC・SCSのRust移植を領域別に追加設計し、互換検証する

独立ライブラリの4公開契約へ均等配分。アプリ経路はT10/T13。

- `T9.base` [受入済み] CSV・SQL分割・幅と識別子を扱う（Linux / Windows / Rustライブラリ、重み 1/4）
  - 受入条件 — 公開APIから入力を変換し、出力・不正入力・費用上限と秘匿を独立契約・原典照合で検証する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/base/src](../../crates/base/src)
  - integration — [.aidev/works/20261114-native-base-primitives/test-result.md](../../.aidev/works/20261114-native-base-primitives/test-result.md)
  - review — [.aidev/works/20261114-native-base-primitives/review.md](../../.aidev/works/20261114-native-base-primitives/review.md)
- `T9.logging` [受入済み] 共有ログ・診断・設定補助を使う（Linux / Windows / Rustライブラリ、重み 1/4）
  - 受入条件 — 公開APIから入力を変換し、出力・不正入力・費用上限と秘匿を独立契約・原典照合で検証する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/base/src](../../crates/base/src)
  - integration — [.aidev/works/20261114-native-base-support/test-result.md](../../.aidev/works/20261114-native-base-support/test-result.md)
  - review — [.aidev/works/20261114-native-base-support/review.md](../../.aidev/works/20261114-native-base-support/review.md)
- `T9.encoding` [受入済み] CCSID・SBCS・DBCSを変換する（Linux / Windows / Rustライブラリ、重み 1/4）
  - 受入条件 — 公開APIから入力を変換し、出力・不正入力・費用上限と秘匿を独立契約・原典照合で検証する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/ebcdic/src](../../crates/ebcdic/src)
  - integration — [.aidev/works/20261114-native-ebcdic/test-result.md](../../.aidev/works/20261114-native-ebcdic/test-result.md)
  - review — [.aidev/works/20261114-native-ebcdic/review.md](../../.aidev/works/20261114-native-ebcdic/review.md)
- `T9.scs` [受入済み] SCSを論理ページと帳票HTMLへ変換する（Linux / Windows / Rustライブラリ、重み 1/4）
  - 受入条件 — 公開APIから入力を変換し、出力・不正入力・費用上限と秘匿を独立契約・原典照合で検証する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/scs/src](../../crates/scs/src)
  - integration — [.aidev/works/20261114-native-scs/test-result.md](../../.aidev/works/20261114-native-scs/test-result.md)
  - review — [.aidev/works/20261114-native-scs/review.md](../../.aidev/works/20261114-native-scs/review.md)

### T10 ACS原典と実機測定に基づきTN5250全領域を追加設計・実装・検証する

TN5250を表示・拡張・診断・プリンター・関連失敗・実機の6独立目的へ均等配分し、OSを対称に展開する。

- `T10.display-linux` [受入済み] 公開端末を接続・表示・編集・AID・切断する（linux x86_64、重み 1/12）
  - 受入条件 — 固定対向とHTTP経由のネイティブTN5250で表示、READ、非表示欄、TLS検証と切断を確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/tn5250/src/session](../../crates/tn5250/src/session)
  - integration — [.aidev/works/20261119-native-tn5250-webview-capabilities/test-result.md](../../.aidev/works/20261119-native-tn5250-webview-capabilities/test-result.md)
  - review — [.aidev/works/20261119-native-tn5250-webview-capabilities/review.md](../../.aidev/works/20261119-native-tn5250-webview-capabilities/review.md)
- `T10.display-windows` [受入済み] 公開端末を接続・表示・編集・AID・切断する（windows x86_64、重み 1/12）
  - 受入条件 — 固定対向とHTTP経由のネイティブTN5250で表示、READ、非表示欄、TLS検証と切断を確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/tn5250/src/session](../../crates/tn5250/src/session)
  - integration — [.aidev/works/20261119-native-tn5250-webview-capabilities/test-result.md](../../.aidev/works/20261119-native-tn5250-webview-capabilities/test-result.md)
  - review — [.aidev/works/20261119-native-tn5250-webview-capabilities/review.md](../../.aidev/works/20261119-native-tn5250-webview-capabilities/review.md)
- `T10.extended-linux` [受入済み] 公開端末で拡張欄・保存復帰・ポインターを使う（linux x86_64、重み 1/12）
  - 受入条件 — 能力申告を受けた固定対向で拡張画面を選び、実WebView入力と保存復帰・ワイヤを確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/tn5250/src/datastream](../../crates/tn5250/src/datastream)
  - integration — [.aidev/works/20261119-native-tn5250-webview-capabilities/test-result.md](../../.aidev/works/20261119-native-tn5250-webview-capabilities/test-result.md)
  - review — [.aidev/works/20261119-native-tn5250-webview-capabilities/review.md](../../.aidev/works/20261119-native-tn5250-webview-capabilities/review.md)
- `T10.extended-windows` [受入済み] 公開端末で拡張欄・保存復帰・ポインターを使う（windows x86_64、重み 1/12）
  - 受入条件 — 能力申告を受けた固定対向で拡張画面を選び、実WebView入力と保存復帰・ワイヤを確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/tn5250/src/datastream](../../crates/tn5250/src/datastream)
  - integration — [.aidev/works/20261119-native-tn5250-webview-capabilities/test-result.md](../../.aidev/works/20261119-native-tn5250-webview-capabilities/test-result.md)
  - review — [.aidev/works/20261119-native-tn5250-webview-capabilities/review.md](../../.aidev/works/20261119-native-tn5250-webview-capabilities/review.md)
- `T10.trace-linux` [受入済み] 表示・プリンターの診断と合成再生を使う（linux x86_64、重み 1/12）
  - 受入条件 — 公開probeで有界トレース・再生・停止を検証し、機密を投影へ出さない。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/tn5250/src/session/trace.rs](../../crates/tn5250/src/session/trace.rs)
  - integration — [.aidev/works/20261119-native-tn5250-trace/test-result.md](../../.aidev/works/20261119-native-tn5250-trace/test-result.md)
  - review — [.aidev/works/20261119-native-tn5250-trace/review.md](../../.aidev/works/20261119-native-tn5250-trace/review.md)
- `T10.trace-windows` [受入済み] 表示・プリンターの診断と合成再生を使う（windows x86_64、重み 1/12）
  - 受入条件 — 公開probeで有界トレース・再生・停止を検証し、機密を投影へ出さない。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/tn5250/src/session/trace.rs](../../crates/tn5250/src/session/trace.rs)
  - integration — [.aidev/works/20261119-native-tn5250-trace/test-result.md](../../.aidev/works/20261119-native-tn5250-trace/test-result.md)
  - review — [.aidev/works/20261119-native-tn5250-trace/review.md](../../.aidev/works/20261119-native-tn5250-trace/review.md)
- `T10.printer-linux` [受入済み] プリンターセッションでSCS/HPTを受信・応答する（linux x86_64、重み 1/12）
  - 受入条件 — 固定対向からSCS/HPTを受信し、EOJ・CLEAR・明示判断・部分送信・終了を確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/tn5250/src/printer](../../crates/tn5250/src/printer)
  - integration — [.aidev/works/20261119-native-tn5250-printer/test-result.md](../../.aidev/works/20261119-native-tn5250-printer/test-result.md)
  - review — [.aidev/works/20261119-native-tn5250-printer/review.md](../../.aidev/works/20261119-native-tn5250-printer/review.md)
- `T10.printer-windows` [受入済み] プリンターセッションでSCS/HPTを受信・応答する（windows x86_64、重み 1/12）
  - 受入条件 — 固定対向からSCS/HPTを受信し、EOJ・CLEAR・明示判断・部分送信・終了を確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/tn5250/src/printer](../../crates/tn5250/src/printer)
  - integration — [.aidev/works/20261119-native-tn5250-printer/test-result.md](../../.aidev/works/20261119-native-tn5250-printer/test-result.md)
  - review — [.aidev/works/20261119-native-tn5250-printer/review.md](../../.aidev/works/20261119-native-tn5250-printer/review.md)
- `T10.association-failure-linux` [受入済み] 関連プリンター失敗時にもACSに沿う表示動作を得る（linux x86_64、重み 1/12）
  - 受入条件 — 装置名待ちの失敗・期限切れをACSのタイマー経路と実通信で照合し、通知と表示起動を確認する。
  - 判定 — ACS AssociatedPrinterSession5250のタイマー経路と照合し、装置名待ちの失敗（無名応答・TLS失敗・接続拒否・容量到達）および10秒期限切れでプリンターを回収しつつIBMASSOCPRTなしで5250表示端末を起動し/printerのreason経由で通知する動作をRustサーバーと既存Vue（ui/）へ実装。crates/server 104件とLinux WebKitGTK実WebView（--associated-failure 2回連続、--associated-printer回帰2回連続）で確認。Windows・実機は未確認。
  - implementation — [crates/server/src/terminal/registry/runner.rs](../../crates/server/src/terminal/registry/runner.rs)、[crates/server/src/application/terminals.rs](../../crates/server/src/application/terminals.rs)、[ui/src/components/ScreenGrid.vue](../../ui/src/components/ScreenGrid.vue)、[ui/src/components/EmulatorPane.vue](../../ui/src/components/EmulatorPane.vue)、[ui/src/session-controller.ts](../../ui/src/session-controller.ts)
  - integration — [.aidev/works/20261211-native-association-failure/task-results.md](../../.aidev/works/20261211-native-association-failure/task-results.md)、[scripts/terminal-webview-smoke.py](../../scripts/terminal-webview-smoke.py)、[scripts/vue-webview-smoke.py](../../scripts/vue-webview-smoke.py)、[.aidev/works/20261217-native-vue-unification/task-results.md](../../.aidev/works/20261217-native-vue-unification/task-results.md)
  - review — [.aidev/works/20261211-native-association-failure/review.md](../../.aidev/works/20261211-native-association-failure/review.md)
- `T10.association-failure-windows` [受入済み] 関連プリンター失敗時にもACSに沿う表示動作を得る（windows x86_64、重み 1/12）
  - 受入条件 — 装置名待ちの失敗・期限切れをACSのタイマー経路と実通信で照合し、通知と表示起動を確認する。
  - 判定 — Windows 11 x86_64 MSVC（server associated 6試験全通過）および実WebView2（py -3 -I scripts/terminal-webview-smoke.py --associated-failure 2回連続・standard/enhanced両プロファイル・Node無しPATH）で関連プリンター失敗・期限切れ時のIBMASSOCPRTなし5250表示フォールバックと通知・独立最終レビューを確認。実機は対象外。
  - implementation — [crates/server/src/terminal/registry/runner.rs](../../crates/server/src/terminal/registry/runner.rs)、[crates/server/src/application/terminals.rs](../../crates/server/src/application/terminals.rs)、[scripts/terminal-webview-smoke.py](../../scripts/terminal-webview-smoke.py)
  - integration — [crates/server/tests/server.rs](../../crates/server/tests/server.rs)、[.aidev/works/20261212-native-webview2-windows-batch/task-results.md](../../.aidev/works/20261212-native-webview2-windows-batch/task-results.md)、[.aidev/works/20261212-native-webview2-windows-batch/test-result.md](../../.aidev/works/20261212-native-webview2-windows-batch/test-result.md)
  - review — [.aidev/works/20261212-native-webview2-windows-batch/review.md](../../.aidev/works/20261212-native-webview2-windows-batch/review.md)
- `T10.live-host-linux` [未検証] 専用実機の拡張画面とプリンターを操作する（linux x86_64、重み 1/12）
  - 受入条件 — 専用DSMの拡張画面・保存復帰と専用プリンターの帳票受信・返信・関連付けを実機で確認する。
  - 判定 — 2026-12-18 LinuxネイティブからPUB400実機へ接続し、(1) enhanced_live（DisplayProfile::Enhanced＋N5SF v3可逆圧縮によるDSPJOB+F4→F1 SAVE SCREEN→F12 RESTORE SCREEN→SIGNOFF）2/2 PASS、(2) dsm_live（QTEMP一時CRTDSPF ENHDSP(*YES) RSTDSP(*YES)＋CRTBNDCLによる実機D9/51拡張窓・D9/50選択欄・保存復帰）2/2 PASSを確認（docs/reference/t10-codebase-comparison.md）。一方、IBM-3812-1仮想プリンターはPUB400からRFC 4777診断コード8925(Creation of device failed)で拒否されるため、実機プリンター帳票受信/返信/関連付けは未確認のままremaining(unverified)を保持する。
- `T10.live-host-windows` [未検証] 専用実機の拡張画面とプリンターを操作する（windows x86_64、重み 1/12）
  - 受入条件 — 専用DSMの拡張画面・保存復帰と専用プリンターの帳票受信・返信・関連付けを実機で確認する。
  - 判定 — 2026-12-18 Windowsネイティブ(display_session_probe.exe + py.exe -3 -I)からPUB400実機へ接続し、(1) enhanced_live（DisplayProfile::Enhanced＋N5SF v3 SAVE/RESTORE SCREEN）2/2 PASS、(2) dsm_live（QTEMP一時CRTDSPF ENHDSP(*YES) RSTDSP(*YES)＋CRTBNDCLによる実機D9/51拡張窓・D9/50選択欄・保存復帰）2/2 PASSを確認（docs/reference/t10-codebase-comparison.md）。一方、IBM-3812-1仮想プリンターはPUB400からRFC 4777診断コード8925(Creation of device failed)で拒否されるため、実機プリンター帳票受信/返信/関連付けは未確認のままremaining(unverified)を保持する。

### T11 hostserverの各サービスを追加設計し、Rustで契約・認可・実機互換を検証する

ホストサービス10目的に各1/10。各目的をライブラリの完結操作と実機操作に各1/2、必須OSごとに各1/2で配分する。

- `T11.session-api-linux` [受入済み] 認証・接続・終了をnative API/probeで完了する（linux x86_64、重み 1/40）
  - 受入条件 — 公開ライブラリとcompiled probeを固定対向へ結び、対象操作、部分完了、期限・取消、後片付けを確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/hostserver/src/client](../../crates/hostserver/src/client)
  - integration — [.aidev/works/20261116-native-hostserver-client/test-result.md](../../.aidev/works/20261116-native-hostserver-client/test-result.md)
  - review — [.aidev/works/20261116-native-hostserver-client/review.md](../../.aidev/works/20261116-native-hostserver-client/review.md)
- `T11.session-api-windows` [受入済み] 認証・接続・終了をnative API/probeで完了する（windows x86_64、重み 1/40）
  - 受入条件 — 公開ライブラリとcompiled probeを固定対向へ結び、対象操作、部分完了、期限・取消、後片付けを確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/hostserver/src/client](../../crates/hostserver/src/client)
  - integration — [.aidev/works/20261116-native-hostserver-client/test-result.md](../../.aidev/works/20261116-native-hostserver-client/test-result.md)
  - review — [.aidev/works/20261116-native-hostserver-client/review.md](../../.aidev/works/20261116-native-hostserver-client/review.md)
- `T11.session-live-linux` [受入済み] 認証・接続・終了を実機で完了する（linux x86_64、重み 1/40）
  - 受入条件 — 明示の実機対象で対象操作の結果と閉鎖を確認する。TLSは固定対向で検証し、実機は許可済み平文条件。
  - 判定 — 実機の認証・読み取り専用呼出／一覧の受入に限定する。変更を伴う業務操作は別経路。
  - implementation — [crates/hostserver/src/client](../../crates/hostserver/src/client)
  - integration — [.aidev/works/20261116-native-hostserver-client/test-result.md](../../.aidev/works/20261116-native-hostserver-client/test-result.md)
  - review — [.aidev/works/20261116-native-hostserver-client/review.md](../../.aidev/works/20261116-native-hostserver-client/review.md)
- `T11.session-live-windows` [受入済み] 認証・接続・終了を実機で完了する（windows x86_64、重み 1/40）
  - 受入条件 — 明示の実機対象で対象操作の結果と閉鎖を確認する。TLSは固定対向で検証し、実機は許可済み平文条件。
  - 判定 — 実機の認証・読み取り専用呼出／一覧の受入に限定する。変更を伴う業務操作は別経路。
  - implementation — [crates/hostserver/src/client](../../crates/hostserver/src/client)
  - integration — [.aidev/works/20261116-native-hostserver-client/test-result.md](../../.aidev/works/20261116-native-hostserver-client/test-result.md)
  - review — [.aidev/works/20261116-native-hostserver-client/review.md](../../.aidev/works/20261116-native-hostserver-client/review.md)
- `T11.program-api-linux` [受入済み] Command/Program/PCML呼出と結果回収をnative API/probeで完了する（linux x86_64、重み 1/40）
  - 受入条件 — 公開ライブラリとcompiled probeを固定対向へ結び、対象操作、部分完了、期限・取消、後片付けを確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/hostserver/src/client/command](../../crates/hostserver/src/client/command)
  - integration — [.aidev/works/20261116-native-hostserver-program/test-result.md](../../.aidev/works/20261116-native-hostserver-program/test-result.md)
  - review — [.aidev/works/20261116-native-hostserver-program/review.md](../../.aidev/works/20261116-native-hostserver-program/review.md)
- `T11.program-api-windows` [受入済み] Command/Program/PCML呼出と結果回収をnative API/probeで完了する（windows x86_64、重み 1/40）
  - 受入条件 — 公開ライブラリとcompiled probeを固定対向へ結び、対象操作、部分完了、期限・取消、後片付けを確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/hostserver/src/client/command](../../crates/hostserver/src/client/command)
  - integration — [.aidev/works/20261116-native-hostserver-program/test-result.md](../../.aidev/works/20261116-native-hostserver-program/test-result.md)
  - review — [.aidev/works/20261116-native-hostserver-program/review.md](../../.aidev/works/20261116-native-hostserver-program/review.md)
- `T11.program-live-linux` [受入済み] 読み取り専用Program/PCMLの実機呼出を完了する（linux x86_64、重み 1/80）
  - 受入条件 — 明示された読み取り専用シナリオを実機で実行し、返値・メッセージと終了を確認する。型付きCLの業務変更は残件。
  - 判定 — 実機の認証・読み取り専用呼出／一覧の受入に限定する。変更を伴う業務操作は別経路。
  - implementation — [crates/hostserver/src/client/command](../../crates/hostserver/src/client/command)
  - integration — [.aidev/works/20261116-native-hostserver-program/test-result.md](../../.aidev/works/20261116-native-hostserver-program/test-result.md)
  - review — [.aidev/works/20261116-native-hostserver-program/review.md](../../.aidev/works/20261116-native-hostserver-program/review.md)
- `T11.program-live-windows` [受入済み] 読み取り専用Program/PCMLの実機呼出を完了する（windows x86_64、重み 1/80）
  - 受入条件 — 明示された読み取り専用シナリオを実機で実行し、返値・メッセージと終了を確認する。型付きCLの業務変更は残件。
  - 判定 — 実機の認証・読み取り専用呼出／一覧の受入に限定する。変更を伴う業務操作は別経路。
  - implementation — [crates/hostserver/src/client/command](../../crates/hostserver/src/client/command)
  - integration — [.aidev/works/20261116-native-hostserver-program/test-result.md](../../.aidev/works/20261116-native-hostserver-program/test-result.md)
  - review — [.aidev/works/20261116-native-hostserver-program/review.md](../../.aidev/works/20261116-native-hostserver-program/review.md)
- `T11.sql-api-linux` [受入済み] SQL準備・実行・行/LOB取得・取消をnative API/probeで完了する（linux x86_64、重み 1/40）
  - 受入条件 — 公開ライブラリとcompiled probeを固定対向へ結び、対象操作、部分完了、期限・取消、後片付けを確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/hostserver/src/client/database](../../crates/hostserver/src/client/database)
  - integration — [.aidev/works/20261117-native-hostserver-database/06-verification-assets/test-result.md](../../.aidev/works/20261117-native-hostserver-database/06-verification-assets/test-result.md)
  - review — [.aidev/works/20261117-native-hostserver-database/06-verification-assets/review.md](../../.aidev/works/20261117-native-hostserver-database/06-verification-assets/review.md)
- `T11.sql-api-windows` [受入済み] SQL準備・実行・行/LOB取得・取消をnative API/probeで完了する（windows x86_64、重み 1/40）
  - 受入条件 — 公開ライブラリとcompiled probeを固定対向へ結び、対象操作、部分完了、期限・取消、後片付けを確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/hostserver/src/client/database](../../crates/hostserver/src/client/database)
  - integration — [.aidev/works/20261117-native-hostserver-database/06-verification-assets/test-result.md](../../.aidev/works/20261117-native-hostserver-database/06-verification-assets/test-result.md)
  - review — [.aidev/works/20261117-native-hostserver-database/06-verification-assets/review.md](../../.aidev/works/20261117-native-hostserver-database/06-verification-assets/review.md)
- `T11.sql-live-linux` [受入済み] SQL準備・実行・行/LOB取得・取消を実機で完了する（linux x86_64、重み 1/40）
  - 受入条件 — 明示の実機対象で対象操作の結果と閉鎖を確認する。TLSは固定対向で検証し、実機は許可済み平文条件。
  - 判定 — PUB400平文でのread_only/lob/cancel各2/2ラウンド成功（TLSは固定対向で既検証）。cancelは要求受理・両接続閉鎖・元SQL完了（target: completed）の確認であり、実機SQL途中中断およびtransaction/workflow/planは対象外。独立最終レビューAPPROVED。
  - implementation — [crates/hostserver/examples/hostserver_database_probe.rs](../../crates/hostserver/examples/hostserver_database_probe.rs)、[scripts/hostserver-database-live.py](../../scripts/hostserver-database-live.py)
  - integration — [.aidev/works/20261213-native-sql-live/test-result.md](../../.aidev/works/20261213-native-sql-live/test-result.md)
  - review — [.aidev/works/20261213-native-sql-live/review.md](../../.aidev/works/20261213-native-sql-live/review.md)
- `T11.sql-live-windows` [受入済み] SQL準備・実行・行/LOB取得・取消を実機で完了する（windows x86_64、重み 1/40）
  - 受入条件 — 明示の実機対象で対象操作の結果と閉鎖を確認する。TLSは固定対向で検証し、実機は許可済み平文条件。
  - 判定 — PUB400平文でのread_only/lob/cancel各2/2ラウンド成功（TLSは固定対向で既検証）。cancelは要求受理・両接続閉鎖・元SQL完了（target: completed）の確認であり、実機SQL途中中断およびtransaction/workflow/planは対象外。独立最終レビューAPPROVED。
  - implementation — [crates/hostserver/examples/hostserver_database_probe.rs](../../crates/hostserver/examples/hostserver_database_probe.rs)、[scripts/hostserver-database-live.py](../../scripts/hostserver-database-live.py)
  - integration — [.aidev/works/20261213-native-sql-live/test-result.md](../../.aidev/works/20261213-native-sql-live/test-result.md)
  - review — [.aidev/works/20261213-native-sql-live/review.md](../../.aidev/works/20261213-native-sql-live/review.md)
- `T11.lists-api-linux` [受入済み] QGYオブジェクト・利用者・ジョブ一覧をnative API/probeで完了する（linux x86_64、重み 1/40）
  - 受入条件 — 公開ライブラリとcompiled probeを固定対向へ結び、対象操作、部分完了、期限・取消、後片付けを確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/hostserver/src/lists](../../crates/hostserver/src/lists)
  - integration — [.aidev/works/20261119-native-hostserver-lists/test-result.md](../../.aidev/works/20261119-native-hostserver-lists/test-result.md)
  - review — [.aidev/works/20261119-native-hostserver-lists/review.md](../../.aidev/works/20261119-native-hostserver-lists/review.md)
- `T11.lists-api-windows` [受入済み] QGYオブジェクト・利用者・ジョブ一覧をnative API/probeで完了する（windows x86_64、重み 1/40）
  - 受入条件 — 公開ライブラリとcompiled probeを固定対向へ結び、対象操作、部分完了、期限・取消、後片付けを確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/hostserver/src/lists](../../crates/hostserver/src/lists)
  - integration — [.aidev/works/20261119-native-hostserver-lists/test-result.md](../../.aidev/works/20261119-native-hostserver-lists/test-result.md)
  - review — [.aidev/works/20261119-native-hostserver-lists/review.md](../../.aidev/works/20261119-native-hostserver-lists/review.md)
- `T11.lists-live-linux` [受入済み] QGYオブジェクト・利用者・ジョブ一覧を実機で完了する（linux x86_64、重み 1/40）
  - 受入条件 — 明示の実機対象で対象操作の結果と閉鎖を確認する。TLSは固定対向で検証し、実機は許可済み平文条件。
  - 判定 — 実機の認証・読み取り専用呼出／一覧の受入に限定する。変更を伴う業務操作は別経路。
  - implementation — [crates/hostserver/src/lists](../../crates/hostserver/src/lists)
  - integration — [.aidev/works/20261119-native-hostserver-lists/test-result.md](../../.aidev/works/20261119-native-hostserver-lists/test-result.md)
  - review — [.aidev/works/20261119-native-hostserver-lists/review.md](../../.aidev/works/20261119-native-hostserver-lists/review.md)
- `T11.lists-live-windows` [受入済み] QGYオブジェクト・利用者・ジョブ一覧を実機で完了する（windows x86_64、重み 1/40）
  - 受入条件 — 明示の実機対象で対象操作の結果と閉鎖を確認する。TLSは固定対向で検証し、実機は許可済み平文条件。
  - 判定 — 実機の認証・読み取り専用呼出／一覧の受入に限定する。変更を伴う業務操作は別経路。
  - implementation — [crates/hostserver/src/lists](../../crates/hostserver/src/lists)
  - integration — [.aidev/works/20261119-native-hostserver-lists/test-result.md](../../.aidev/works/20261119-native-hostserver-lists/test-result.md)
  - review — [.aidev/works/20261119-native-hostserver-lists/review.md](../../.aidev/works/20261119-native-hostserver-lists/review.md)
- `T11.spool-api-linux` [受入済み] spool本文取得・返信・削除をnative API/probeで完了する（linux x86_64、重み 1/40）
  - 受入条件 — 公開ライブラリとcompiled probeを固定対向へ結び、対象操作、部分完了、期限・取消、後片付けを確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/hostserver/src/spool](../../crates/hostserver/src/spool)
  - integration — [.aidev/works/20261119-native-hostserver-spool/test-result.md](../../.aidev/works/20261119-native-hostserver-spool/test-result.md)
  - review — [.aidev/works/20261119-native-hostserver-spool/review.md](../../.aidev/works/20261119-native-hostserver-spool/review.md)
- `T11.spool-api-windows` [受入済み] spool本文取得・返信・削除をnative API/probeで完了する（windows x86_64、重み 1/40）
  - 受入条件 — 公開ライブラリとcompiled probeを固定対向へ結び、対象操作、部分完了、期限・取消、後片付けを確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/hostserver/src/spool](../../crates/hostserver/src/spool)
  - integration — [.aidev/works/20261119-native-hostserver-spool/test-result.md](../../.aidev/works/20261119-native-hostserver-spool/test-result.md)
  - review — [.aidev/works/20261119-native-hostserver-spool/review.md](../../.aidev/works/20261119-native-hostserver-spool/review.md)
- `T11.spool-live-linux` [受入済み] spool本文取得・返信・削除を実機で完了する（linux x86_64、重み 1/40）
  - 受入条件 — 明示の実機対象で対象操作の結果と閉鎖を確認する。TLSは固定対向で検証し、実機は許可済み平文条件。
  - 判定 — Linux x86_64でhostserver_spool_live_probeとscripts/hostserver-spool-live.pyを用い、利用者許可のもとPUB400実機（平文条件）の本人ジョブ専用スプール(QPRTLIBL/USRDTA=RS5250SP)で作成・一覧特定・属性取得・待ちメッセージ確認・本文取得・ハンドル閉鎖・SCS復号・削除・不在確認・閉鎖の全13工程を連続2ラウンド検証（MSGW返信は固定対向試験で既検証）、独立最終レビューAPPROVED。
  - implementation — [crates/hostserver/examples/hostserver_spool_live_probe.rs](../../crates/hostserver/examples/hostserver_spool_live_probe.rs)、[scripts/hostserver-spool-live.py](../../scripts/hostserver-spool-live.py)
  - integration — [.aidev/works/20261214-native-spool-live/test-result.md](../../.aidev/works/20261214-native-spool-live/test-result.md)
  - review — [.aidev/works/20261214-native-spool-live/review.md](../../.aidev/works/20261214-native-spool-live/review.md)
- `T11.spool-live-windows` [受入済み] spool本文取得・返信・削除を実機で完了する（windows x86_64、重み 1/40）
  - 受入条件 — 明示の実機対象で対象操作の結果と閉鎖を確認する。TLSは固定対向で検証し、実機は許可済み平文条件。
  - 判定 — Windows 11 x86_64でhostserver_spool_live_probe.exeとC:\Windows\py.exe -3 -I scripts\hostserver-spool-live.pyを用い、利用者許可のもとPUB400実機（平文条件）の本人ジョブ専用スプール(QPRTLIBL/USRDTA=RS5250SP)で作成・一覧特定・属性取得・待ちメッセージ確認・本文取得・ハンドル閉鎖・SCS復号・削除・不在確認・閉鎖の全13工程を連続2ラウンド検証（MSGW返信は固定対向試験で既検証）、独立最終レビューAPPROVED。
  - implementation — [crates/hostserver/examples/hostserver_spool_live_probe.rs](../../crates/hostserver/examples/hostserver_spool_live_probe.rs)、[scripts/hostserver-spool-live.py](../../scripts/hostserver-spool-live.py)
  - integration — [.aidev/works/20261214-native-spool-live/test-result.md](../../.aidev/works/20261214-native-spool-live/test-result.md)
  - review — [.aidev/works/20261214-native-spool-live/review.md](../../.aidev/works/20261214-native-spool-live/review.md)
- `T11.ifs-api-linux` [受入済み] IFS一覧・読書き・変更・閉鎖をnative API/probeで完了する（linux x86_64、重み 1/40）
  - 受入条件 — 公開ライブラリとcompiled probeを固定対向へ結び、対象操作、部分完了、期限・取消、後片付けを確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/hostserver/src/ifs](../../crates/hostserver/src/ifs)
  - integration — [.aidev/works/20261119-native-hostserver-ifs/test-result.md](../../.aidev/works/20261119-native-hostserver-ifs/test-result.md)
  - review — [.aidev/works/20261119-native-hostserver-ifs/review.md](../../.aidev/works/20261119-native-hostserver-ifs/review.md)
- `T11.ifs-api-windows` [受入済み] IFS一覧・読書き・変更・閉鎖をnative API/probeで完了する（windows x86_64、重み 1/40）
  - 受入条件 — 公開ライブラリとcompiled probeを固定対向へ結び、対象操作、部分完了、期限・取消、後片付けを確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/hostserver/src/ifs](../../crates/hostserver/src/ifs)
  - integration — [.aidev/works/20261119-native-hostserver-ifs/test-result.md](../../.aidev/works/20261119-native-hostserver-ifs/test-result.md)
  - review — [.aidev/works/20261119-native-hostserver-ifs/review.md](../../.aidev/works/20261119-native-hostserver-ifs/review.md)
- `T11.ifs-live-linux` [受入済み] IFS一覧・読書き・変更・閉鎖を実機で完了する（linux x86_64、重み 1/40）
  - 受入条件 — 明示の実機対象で対象操作の結果と閉鎖を確認する。TLSは固定対向で検証し、実機は許可済み平文条件。
  - 判定 — Linux x86_64でhostserver_ifs_live_probeとscripts/hostserver-ifs-live.pyを用い、利用者許可のもとPUB400実機（平文条件）の本人ホーム配下/home/<profile>/ts5250_ifs_liveでmkdir・作成書込・一覧・読取・上書更新・改名・改名後読取・ファイル削除・ディレクトリ削除・不在確認・閉鎖の全12工程を連続2ラウンド検証し、独立最終レビューAPPROVED。
  - implementation — [crates/hostserver/examples/hostserver_ifs_live_probe.rs](../../crates/hostserver/examples/hostserver_ifs_live_probe.rs)、[scripts/hostserver-ifs-live.py](../../scripts/hostserver-ifs-live.py)
  - integration — [.aidev/works/20261214-native-ifs-live/test-result.md](../../.aidev/works/20261214-native-ifs-live/test-result.md)
  - review — [.aidev/works/20261214-native-ifs-live/review.md](../../.aidev/works/20261214-native-ifs-live/review.md)
- `T11.ifs-live-windows` [受入済み] IFS一覧・読書き・変更・閉鎖を実機で完了する（windows x86_64、重み 1/40）
  - 受入条件 — 明示の実機対象で対象操作の結果と閉鎖を確認する。TLSは固定対向で検証し、実機は許可済み平文条件。
  - 判定 — Windows 11 x86_64でhostserver_ifs_live_probe.exeとC:\Windows\py.exe -3 -I scripts\hostserver-ifs-live.pyを用い、利用者許可のもとPUB400実機（平文条件）の本人ホーム配下/home/<profile>/ts5250_ifs_liveでmkdir・作成書込・一覧・読取・上書更新・改名・改名後読取・ファイル削除・ディレクトリ削除・不在確認・閉鎖の全12工程を連続2ラウンド検証し、独立最終レビューAPPROVED。
  - implementation — [crates/hostserver/examples/hostserver_ifs_live_probe.rs](../../crates/hostserver/examples/hostserver_ifs_live_probe.rs)、[scripts/hostserver-ifs-live.py](../../scripts/hostserver-ifs-live.py)
  - integration — [.aidev/works/20261214-native-ifs-live/test-result.md](../../.aidev/works/20261214-native-ifs-live/test-result.md)
  - review — [.aidev/works/20261214-native-ifs-live/review.md](../../.aidev/works/20261214-native-ifs-live/review.md)
- `T11.dtaq-api-linux` [受入済み] DTAQ送受信・待機・作成・削除をnative API/probeで完了する（linux x86_64、重み 1/40）
  - 受入条件 — 公開ライブラリとcompiled probeを固定対向へ結び、対象操作、部分完了、期限・取消、後片付けを確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/hostserver/src/data_queue](../../crates/hostserver/src/data_queue)
  - integration — [.aidev/works/20261119-native-hostserver-data-queue/test-result.md](../../.aidev/works/20261119-native-hostserver-data-queue/test-result.md)
  - review — [.aidev/works/20261119-native-hostserver-data-queue/review.md](../../.aidev/works/20261119-native-hostserver-data-queue/review.md)
- `T11.dtaq-api-windows` [受入済み] DTAQ送受信・待機・作成・削除をnative API/probeで完了する（windows x86_64、重み 1/40）
  - 受入条件 — 公開ライブラリとcompiled probeを固定対向へ結び、対象操作、部分完了、期限・取消、後片付けを確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/hostserver/src/data_queue](../../crates/hostserver/src/data_queue)
  - integration — [.aidev/works/20261119-native-hostserver-data-queue/test-result.md](../../.aidev/works/20261119-native-hostserver-data-queue/test-result.md)
  - review — [.aidev/works/20261119-native-hostserver-data-queue/review.md](../../.aidev/works/20261119-native-hostserver-data-queue/review.md)
- `T11.dtaq-live-linux` [受入済み] DTAQ送受信・待機・作成・削除を実機で完了する（linux x86_64、重み 1/40）
  - 受入条件 — 明示の実機対象で対象操作の結果と閉鎖を確認する。TLSは固定対向で検証し、実機は許可済み平文条件。
  - 判定 — Linux x86_64でhostserver_dtaq_live_probeとscripts/hostserver-dtaq-live.pyを用い、PUB400実機（許可済み平文条件）のジョブ固有QTEMP/TS5250DQで作成・属性確認・送信・参照・受信・1秒待機空応答・削除・削除後不在確認(0xf001/QueueNotFound)・接続閉鎖の全10工程を連続2ラウンド検証し、独立最終レビューAPPROVED。
  - implementation — [crates/hostserver/examples/hostserver_dtaq_live_probe.rs](../../crates/hostserver/examples/hostserver_dtaq_live_probe.rs)、[scripts/hostserver-dtaq-live.py](../../scripts/hostserver-dtaq-live.py)
  - integration — [.aidev/works/20261213-native-dtaq-live/test-result.md](../../.aidev/works/20261213-native-dtaq-live/test-result.md)
  - review — [.aidev/works/20261213-native-dtaq-live/review.md](../../.aidev/works/20261213-native-dtaq-live/review.md)
- `T11.dtaq-live-windows` [受入済み] DTAQ送受信・待機・作成・削除を実機で完了する（windows x86_64、重み 1/40）
  - 受入条件 — 明示の実機対象で対象操作の結果と閉鎖を確認する。TLSは固定対向で検証し、実機は許可済み平文条件。
  - 判定 — Windows 11 x86_64でhostserver_dtaq_live_probe.exeとC:\Windows\py.exe -3 -I scripts\hostserver-dtaq-live.pyを用い、PUB400実機（許可済み平文条件）のジョブ固有QTEMP/TS5250DQで作成・属性確認・送信・参照・受信・1秒待機空応答・削除・削除後不在確認(0xf001/QueueNotFound)・接続閉鎖の全10工程を連続2ラウンド検証し、独立最終レビューAPPROVED。
  - implementation — [crates/hostserver/examples/hostserver_dtaq_live_probe.rs](../../crates/hostserver/examples/hostserver_dtaq_live_probe.rs)、[scripts/hostserver-dtaq-live.py](../../scripts/hostserver-dtaq-live.py)
  - integration — [.aidev/works/20261213-native-dtaq-live/test-result.md](../../.aidev/works/20261213-native-dtaq-live/test-result.md)
  - review — [.aidev/works/20261213-native-dtaq-live/review.md](../../.aidev/works/20261213-native-dtaq-live/review.md)
- `T11.ddm-api-linux` [受入済み] DDMメンバー開閉・レコード書込みをnative API/probeで完了する（linux x86_64、重み 1/40）
  - 受入条件 — 公開ライブラリとcompiled probeを固定対向へ結び、対象操作、部分完了、期限・取消、後片付けを確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/hostserver/src/ddm](../../crates/hostserver/src/ddm)
  - integration — [.aidev/works/20261119-native-hostserver-ddm/test-result.md](../../.aidev/works/20261119-native-hostserver-ddm/test-result.md)
  - review — [.aidev/works/20261119-native-hostserver-ddm/review.md](../../.aidev/works/20261119-native-hostserver-ddm/review.md)
- `T11.ddm-api-windows` [受入済み] DDMメンバー開閉・レコード書込みをnative API/probeで完了する（windows x86_64、重み 1/40）
  - 受入条件 — 公開ライブラリとcompiled probeを固定対向へ結び、対象操作、部分完了、期限・取消、後片付けを確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/hostserver/src/ddm](../../crates/hostserver/src/ddm)
  - integration — [.aidev/works/20261119-native-hostserver-ddm/test-result.md](../../.aidev/works/20261119-native-hostserver-ddm/test-result.md)
  - review — [.aidev/works/20261119-native-hostserver-ddm/review.md](../../.aidev/works/20261119-native-hostserver-ddm/review.md)
- `T11.ddm-live-linux` [受入済み] DDMメンバー開閉・レコード書込みを実機で完了する（linux x86_64、重み 1/40）
  - 受入条件 — 明示の実機対象で対象操作の結果と閉鎖を確認する。TLSは固定対向で検証し、実機は許可済み平文条件。
  - 判定 — Linux x86_64でhostserver_ddm_live_probeとscripts/hostserver-ddm-live.pyを用い、利用者許可のもとPUB400実機（平文条件）の本人ライブラリー上の一時PF TS5250DMで作成・DDM認証・メンバーopen（S38OPNFB後続S38IOFB実機仕様修正含む）・単一/一括レコード書込・メンバー/DDM close・PF削除・不在確認の全12工程を連続2ラウンド検証し、独立最終レビューAPPROVED。
  - implementation — [crates/hostserver/src/client/ddm/member.rs](../../crates/hostserver/src/client/ddm/member.rs)、[crates/hostserver/examples/hostserver_ddm_live_probe.rs](../../crates/hostserver/examples/hostserver_ddm_live_probe.rs)、[scripts/hostserver-ddm-live.py](../../scripts/hostserver-ddm-live.py)
  - integration — [.aidev/works/20261214-native-ddm-live/test-result.md](../../.aidev/works/20261214-native-ddm-live/test-result.md)
  - review — [.aidev/works/20261214-native-ddm-live/review.md](../../.aidev/works/20261214-native-ddm-live/review.md)
- `T11.ddm-live-windows` [受入済み] DDMメンバー開閉・レコード書込みを実機で完了する（windows x86_64、重み 1/40）
  - 受入条件 — 明示の実機対象で対象操作の結果と閉鎖を確認する。TLSは固定対向で検証し、実機は許可済み平文条件。
  - 判定 — Windows 11 x86_64でhostserver_ddm_live_probe.exeとC:\Windows\py.exe -3 -I scripts\hostserver-ddm-live.pyを用い、利用者許可のもとPUB400実機（平文条件）の本人ライブラリー上の一時PF TS5250DMで作成・DDM認証・メンバーopen（S38OPNFB後続S38IOFB実機仕様修正含む）・単一/一括レコード書込・メンバー/DDM close・PF削除・不在確認の全12工程を連続2ラウンド検証し、独立最終レビューAPPROVED。
  - implementation — [crates/hostserver/src/client/ddm/member.rs](../../crates/hostserver/src/client/ddm/member.rs)、[crates/hostserver/examples/hostserver_ddm_live_probe.rs](../../crates/hostserver/examples/hostserver_ddm_live_probe.rs)、[scripts/hostserver-ddm-live.py](../../scripts/hostserver-ddm-live.py)
  - integration — [.aidev/works/20261214-native-ddm-live/test-result.md](../../.aidev/works/20261214-native-ddm-live/test-result.md)
  - review — [.aidev/works/20261214-native-ddm-live/review.md](../../.aidev/works/20261214-native-ddm-live/review.md)
- `T11.sql-workflow-api-linux` [受入済み] SQL取込・INSERT・バッチをnative API/probeで完了する（linux x86_64、重み 1/40）
  - 受入条件 — 公開ライブラリとcompiled probeを固定対向へ結び、対象操作、部分完了、期限・取消、後片付けを確認する。
  - 判定 — ts5250-hostserver client::database へ有界 CSV/TSV 取込パーサー・execute_batch_insert・execute_sql_batch（確定件数と不確定範囲の分離、明示的後片付け、秘匿 Debug）および hostserver_database_probe の workflow シナリオを実装。非同期単体試験（部分完了・Future Drop 取消含む）・Node なし compiled probe の合成 TCP ループバック結合試験・受領契約異常系試験・独立最終レビュー承認を確認。実 IBM i ホスト・別接続 cancel・Windows・HTTP/MCP/UI 結線は未検証。
  - implementation — [crates/hostserver/src/client/database/workflow.rs](../../crates/hostserver/src/client/database/workflow.rs)、[crates/hostserver/examples/hostserver_database_probe/workflow.rs](../../crates/hostserver/examples/hostserver_database_probe/workflow.rs)、[crates/hostserver/examples/hostserver_database_probe.rs](../../crates/hostserver/examples/hostserver_database_probe.rs)、[scripts/hostserver_database_contract.py](../../scripts/hostserver_database_contract.py)
  - integration — [scripts/tests/test_hostserver_database_probe.py](../../scripts/tests/test_hostserver_database_probe.py)、[scripts/tests/test_hostserver_database_live.py](../../scripts/tests/test_hostserver_database_live.py)、[.aidev/works/20261212-native-sql-workflow-plan-linux/task-results.md](../../.aidev/works/20261212-native-sql-workflow-plan-linux/task-results.md)
  - review — [.aidev/works/20261212-native-sql-workflow-plan-linux/review.md](../../.aidev/works/20261212-native-sql-workflow-plan-linux/review.md)
- `T11.sql-workflow-api-windows` [受入済み] SQL取込・INSERT・バッチをnative API/probeで完了する（windows x86_64、重み 1/40）
  - 受入条件 — 公開ライブラリとcompiled probeを固定対向へ結び、対象操作、部分完了、期限・取消、後片付けを確認する。
  - 判定 — native Windows x86_64 MSVC で examples ビルド・全ターゲット試験・Node なし固定対向結合検証（22 cases passed）・独立最終レビューを通過。
  - implementation — [crates/hostserver/src/client/database/workflow.rs](../../crates/hostserver/src/client/database/workflow.rs)、[crates/hostserver/src/client/database/plan.rs](../../crates/hostserver/src/client/database/plan.rs)、[crates/hostserver/examples/hostserver_database_probe.rs](../../crates/hostserver/examples/hostserver_database_probe.rs)、[crates/hostserver/examples/hostserver_database_probe/workflow.rs](../../crates/hostserver/examples/hostserver_database_probe/workflow.rs)、[crates/hostserver/examples/hostserver_database_probe/plan.rs](../../crates/hostserver/examples/hostserver_database_probe/plan.rs)
  - integration — [scripts/tests/test_hostserver_database_live.py](../../scripts/tests/test_hostserver_database_live.py)、[scripts/tests/test_hostserver_database_probe.py](../../scripts/tests/test_hostserver_database_probe.py)、[.aidev/works/20261212-native-sql-workflow-plan-windows/test-result.md](../../.aidev/works/20261212-native-sql-workflow-plan-windows/test-result.md)
  - review — [.aidev/works/20261212-native-sql-workflow-plan-windows/review.md](../../.aidev/works/20261212-native-sql-workflow-plan-windows/review.md)
- `T11.sql-workflow-live-linux` [受入済み] SQL取込・INSERT・バッチを実機で完了する（linux x86_64、重み 1/40）
  - 受入条件 — 明示の実機対象で対象操作の結果と閉鎖を確認する。TLSは固定対向で検証し、実機は許可済み平文条件。
  - 判定 — PUB400平文でCSV取込・QTEMP一時表DECLARE(+7905/01567警告受理)・パラメータ付きバッチINSERT(2件)・順序バッチ・QTEMP DROPまでLinux/Windows各2/2ラウンド成功（TLSは固定対向で既検証）。独立最終レビューAPPROVED。
  - implementation — [crates/hostserver/src/client/database/execute.rs](../../crates/hostserver/src/client/database/execute.rs)、[crates/hostserver/examples/hostserver_database_probe/workflow.rs](../../crates/hostserver/examples/hostserver_database_probe/workflow.rs)
  - integration — [.aidev/works/20261213-native-sql-workflow-plan-live/test-result.md](../../.aidev/works/20261213-native-sql-workflow-plan-live/test-result.md)
  - review — [.aidev/works/20261213-native-sql-workflow-plan-live/review.md](../../.aidev/works/20261213-native-sql-workflow-plan-live/review.md)
- `T11.sql-workflow-live-windows` [受入済み] SQL取込・INSERT・バッチを実機で完了する（windows x86_64、重み 1/40）
  - 受入条件 — 明示の実機対象で対象操作の結果と閉鎖を確認する。TLSは固定対向で検証し、実機は許可済み平文条件。
  - 判定 — PUB400平文でCSV取込・QTEMP一時表DECLARE(+7905/01567警告受理)・パラメータ付きバッチINSERT(2件)・順序バッチ・QTEMP DROPまでLinux/Windows各2/2ラウンド成功（TLSは固定対向で既検証）。独立最終レビューAPPROVED。
  - implementation — [crates/hostserver/src/client/database/execute.rs](../../crates/hostserver/src/client/database/execute.rs)、[crates/hostserver/examples/hostserver_database_probe/workflow.rs](../../crates/hostserver/examples/hostserver_database_probe/workflow.rs)
  - integration — [.aidev/works/20261213-native-sql-workflow-plan-live/test-result.md](../../.aidev/works/20261213-native-sql-workflow-plan-live/test-result.md)
  - review — [.aidev/works/20261213-native-sql-workflow-plan-live/review.md](../../.aidev/works/20261213-native-sql-workflow-plan-live/review.md)
- `T11.sql-plan-api-linux` [受入済み] SQLプラン・キャッシュ・取得をnative API/probeで完了する（linux x86_64、重み 1/40）
  - 受入条件 — 公開ライブラリとcompiled probeを固定対向へ結び、対象操作、部分完了、期限・取消、後片付けを確認する。
  - 判定 — ts5250-hostserver client::database へ MonitorRecord/PlanSummary/PlanDetail モデル、SQLCODE -443 / SQLSTATE 38501 厳格権限不足分類、list_plan_cache・capture_self_plan（有界 fetch、QTEMP 後片付け、秘匿 Debug）および hostserver_database_probe の plan シナリオを実装。非同期単体試験・Node なし compiled probe の合成 TCP ループバック結合試験（正常・権限不足・1 行取得後部分失敗・期限超過）・受領契約異常系試験・独立最終レビュー承認を確認。実 IBM i ホスト・別接続 cancel・Windows・HTTP/MCP/UI 結線は未検証。
  - implementation — [crates/hostserver/src/client/database/plan.rs](../../crates/hostserver/src/client/database/plan.rs)、[crates/hostserver/examples/hostserver_database_probe/plan.rs](../../crates/hostserver/examples/hostserver_database_probe/plan.rs)、[crates/hostserver/examples/hostserver_database_probe.rs](../../crates/hostserver/examples/hostserver_database_probe.rs)、[scripts/hostserver_database_contract.py](../../scripts/hostserver_database_contract.py)
  - integration — [scripts/tests/test_hostserver_database_probe.py](../../scripts/tests/test_hostserver_database_probe.py)、[scripts/tests/test_hostserver_database_live.py](../../scripts/tests/test_hostserver_database_live.py)、[.aidev/works/20261212-native-sql-workflow-plan-linux/task-results.md](../../.aidev/works/20261212-native-sql-workflow-plan-linux/task-results.md)
  - review — [.aidev/works/20261212-native-sql-workflow-plan-linux/review.md](../../.aidev/works/20261212-native-sql-workflow-plan-linux/review.md)
- `T11.sql-plan-api-windows` [受入済み] SQLプラン・キャッシュ・取得をnative API/probeで完了する（windows x86_64、重み 1/40）
  - 受入条件 — 公開ライブラリとcompiled probeを固定対向へ結び、対象操作、部分完了、期限・取消、後片付けを確認する。
  - 判定 — native Windows x86_64 MSVC で examples ビルド・全ターゲット試験・Node なし固定対向結合検証（22 cases passed）・独立最終レビューを通過。
  - implementation — [crates/hostserver/src/client/database/workflow.rs](../../crates/hostserver/src/client/database/workflow.rs)、[crates/hostserver/src/client/database/plan.rs](../../crates/hostserver/src/client/database/plan.rs)、[crates/hostserver/examples/hostserver_database_probe.rs](../../crates/hostserver/examples/hostserver_database_probe.rs)、[crates/hostserver/examples/hostserver_database_probe/workflow.rs](../../crates/hostserver/examples/hostserver_database_probe/workflow.rs)、[crates/hostserver/examples/hostserver_database_probe/plan.rs](../../crates/hostserver/examples/hostserver_database_probe/plan.rs)
  - integration — [scripts/tests/test_hostserver_database_live.py](../../scripts/tests/test_hostserver_database_live.py)、[scripts/tests/test_hostserver_database_probe.py](../../scripts/tests/test_hostserver_database_probe.py)、[.aidev/works/20261212-native-sql-workflow-plan-windows/test-result.md](../../.aidev/works/20261212-native-sql-workflow-plan-windows/test-result.md)
  - review — [.aidev/works/20261212-native-sql-workflow-plan-windows/review.md](../../.aidev/works/20261212-native-sql-workflow-plan-windows/review.md)
- `T11.sql-plan-live-linux` [受入済み] SQLプラン・キャッシュ・取得を実機で完了する（linux x86_64、重み 1/40）
  - 受入条件 — 明示の実機対象で対象操作の結果と閉鎖を確認する。TLSは固定対向で検証し、実機は許可済み平文条件。
  - 判定 — PUB400平文でCALL QSYS2.DUMP_PLAN_CACHE_TOPN('QTEMP','TS5250PLN',5,'RUNTIME')の一般権限-443/38501(error_class=1)権限不足分類(availability:unavailable)と閉鎖をLinux/Windows各2/2ラウンド確認（特権有りの採取・構築およびTLSは固定対向で既検証）。独立最終レビューAPPROVED。
  - implementation — [crates/hostserver/src/client/database/execute.rs](../../crates/hostserver/src/client/database/execute.rs)、[crates/hostserver/examples/hostserver_database_probe/plan.rs](../../crates/hostserver/examples/hostserver_database_probe/plan.rs)
  - integration — [.aidev/works/20261213-native-sql-workflow-plan-live/test-result.md](../../.aidev/works/20261213-native-sql-workflow-plan-live/test-result.md)
  - review — [.aidev/works/20261213-native-sql-workflow-plan-live/review.md](../../.aidev/works/20261213-native-sql-workflow-plan-live/review.md)
- `T11.sql-plan-live-windows` [受入済み] SQLプラン・キャッシュ・取得を実機で完了する（windows x86_64、重み 1/40）
  - 受入条件 — 明示の実機対象で対象操作の結果と閉鎖を確認する。TLSは固定対向で検証し、実機は許可済み平文条件。
  - 判定 — PUB400平文でCALL QSYS2.DUMP_PLAN_CACHE_TOPN('QTEMP','TS5250PLN',5,'RUNTIME')の一般権限-443/38501(error_class=1)権限不足分類(availability:unavailable)と閉鎖をLinux/Windows各2/2ラウンド確認（特権有りの採取・構築およびTLSは固定対向で既検証）。独立最終レビューAPPROVED。
  - implementation — [crates/hostserver/src/client/database/execute.rs](../../crates/hostserver/src/client/database/execute.rs)、[crates/hostserver/examples/hostserver_database_probe/plan.rs](../../crates/hostserver/examples/hostserver_database_probe/plan.rs)
  - integration — [.aidev/works/20261213-native-sql-workflow-plan-live/test-result.md](../../.aidev/works/20261213-native-sql-workflow-plan-live/test-result.md)
  - review — [.aidev/works/20261213-native-sql-workflow-plan-live/review.md](../../.aidev/works/20261213-native-sql-workflow-plan-live/review.md)
- `T11.program-business-linux` [受入済み] 型付きCLの業務操作を実機で完了する（linux x86_64、重み 1/80）
  - 受入条件 — 専用対象で型付きCLの業務結果と後片付けを確認する。
  - 判定 — Linux x86_64で既存hostserver_program_probe(--scenario queue)とscripts/hostserver-program-live.pyを用い、PUB400実機（許可済み平文条件）のジョブ固有QTEMP/VERIFYQで型付きCL(CHKOBJ/CRTMSGQ/DLTMSGQ)＋QMHSNDM/QMHRCVM 3サイクル＋1秒空待機＋削除・不在確認(CPF9801)の全32工程を連続2ラウンド検証し、独立最終レビューAPPROVED。
  - implementation — [crates/hostserver/examples/hostserver_program_probe/queue.rs](../../crates/hostserver/examples/hostserver_program_probe/queue.rs)、[scripts/hostserver-program-live.py](../../scripts/hostserver-program-live.py)
  - integration — [.aidev/works/20261213-native-program-business-live/test-result.md](../../.aidev/works/20261213-native-program-business-live/test-result.md)
  - review — [.aidev/works/20261213-native-program-business-live/review.md](../../.aidev/works/20261213-native-program-business-live/review.md)
- `T11.program-business-windows` [受入済み] 型付きCLの業務操作を実機で完了する（windows x86_64、重み 1/80）
  - 受入条件 — 専用対象で型付きCLの業務結果と後片付けを確認する。
  - 判定 — Windows 11 x86_64で既存hostserver_program_probe.exe(--scenario queue)とC:\Windows\py.exe -3 -I scripts\hostserver-program-live.pyを用い、PUB400実機（許可済み平文条件）のジョブ固有QTEMP/VERIFYQで型付きCL(CHKOBJ/CRTMSGQ/DLTMSGQ)＋QMHSNDM/QMHRCVM 3サイクル＋1秒空待機＋削除・不在確認(CPF9801)の全32工程を連続2ラウンド検証し、独立最終レビューAPPROVED。
  - implementation — [crates/hostserver/examples/hostserver_program_probe/queue.rs](../../crates/hostserver/examples/hostserver_program_probe/queue.rs)、[scripts/hostserver-program-live.py](../../scripts/hostserver-program-live.py)
  - integration — [.aidev/works/20261213-native-program-business-live/test-result.md](../../.aidev/works/20261213-native-program-business-live/test-result.md)
  - review — [.aidev/works/20261213-native-program-business-live/review.md](../../.aidev/works/20261213-native-program-business-live/review.md)

### T12 TN3270・VTをそれぞれ追加設計し、Rustで既存契約を検証する

2プロトコル×2必須OS×固定対向の操作と匿名実機接続へ均等配分。

- `T12.tn3270-operation-linux` [受入済み] TN3270を表示・入力・送信・切断する（linux x86_64、重み 1/8）
  - 受入条件 — 公開端末と固定対向で表示、入力、キーとAID／VT貼り付け・寸法通知、秘匿、終了を検証する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [ui/src/components/ScreenGrid.vue](../../ui/src/components/ScreenGrid.vue)、[ui/src/components/EmulatorPane.vue](../../ui/src/components/EmulatorPane.vue)、[ui/src/session-controller.ts](../../ui/src/session-controller.ts)
  - integration — [.aidev/works/20261120-native-multiprotocol-webview/test-result.md](../../.aidev/works/20261120-native-multiprotocol-webview/test-result.md)、[scripts/vue-webview-smoke.py](../../scripts/vue-webview-smoke.py)、[.aidev/works/20261217-native-vue-unification/task-results.md](../../.aidev/works/20261217-native-vue-unification/task-results.md)
  - review — [.aidev/works/20261120-native-multiprotocol-webview/review.md](../../.aidev/works/20261120-native-multiprotocol-webview/review.md)
- `T12.tn3270-operation-windows` [受入済み] TN3270を表示・入力・送信・切断する（windows x86_64、重み 1/8）
  - 受入条件 — 公開端末と固定対向で表示、入力、キーとAID／VT貼り付け・寸法通知、秘匿、終了を検証する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [ui/src/components/ScreenGrid.vue](../../ui/src/components/ScreenGrid.vue)、[ui/src/components/EmulatorPane.vue](../../ui/src/components/EmulatorPane.vue)、[ui/src/session-controller.ts](../../ui/src/session-controller.ts)
  - integration — [.aidev/works/20261120-native-multiprotocol-webview/test-result.md](../../.aidev/works/20261120-native-multiprotocol-webview/test-result.md)、[scripts/vue-webview-smoke.py](../../scripts/vue-webview-smoke.py)、[.aidev/works/20261217-native-vue-unification/task-results.md](../../.aidev/works/20261217-native-vue-unification/task-results.md)
  - review — [.aidev/works/20261120-native-multiprotocol-webview/review.md](../../.aidev/works/20261120-native-multiprotocol-webview/review.md)
- `T12.tn3270-anonymous-linux` [受入済み] TN3270の匿名実機初期画面を取得し終了する（linux x86_64、重み 1/8）
  - 受入条件 — 匿名初期画面を実ホストから取得し、ラベルと秘匿を照合して閉じる。実機での認証・業務入力はこの単位に含めない。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [scripts/native-multiprotocol-live.py](../../scripts/native-multiprotocol-live.py)
  - integration — [.aidev/works/20261120-native-multiprotocol-webview/test-result.md](../../.aidev/works/20261120-native-multiprotocol-webview/test-result.md)
  - review — [.aidev/works/20261120-native-multiprotocol-webview/review.md](../../.aidev/works/20261120-native-multiprotocol-webview/review.md)
- `T12.tn3270-anonymous-windows` [受入済み] TN3270の匿名実機初期画面を取得し終了する（windows x86_64、重み 1/8）
  - 受入条件 — 匿名初期画面を実ホストから取得し、ラベルと秘匿を照合して閉じる。実機での認証・業務入力はこの単位に含めない。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [scripts/native-multiprotocol-live.py](../../scripts/native-multiprotocol-live.py)
  - integration — [.aidev/works/20261120-native-multiprotocol-webview/test-result.md](../../.aidev/works/20261120-native-multiprotocol-webview/test-result.md)
  - review — [.aidev/works/20261120-native-multiprotocol-webview/review.md](../../.aidev/works/20261120-native-multiprotocol-webview/review.md)
- `T12.vt-operation-linux` [受入済み] VTを表示・入力・送信・切断する（linux x86_64、重み 1/8）
  - 受入条件 — 公開端末と固定対向で表示、入力、キーとAID／VT貼り付け・寸法通知、秘匿、終了を検証する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [ui/src/components/ScreenGrid.vue](../../ui/src/components/ScreenGrid.vue)、[ui/src/components/EmulatorPane.vue](../../ui/src/components/EmulatorPane.vue)、[ui/src/session-controller.ts](../../ui/src/session-controller.ts)
  - integration — [.aidev/works/20261120-native-multiprotocol-webview/test-result.md](../../.aidev/works/20261120-native-multiprotocol-webview/test-result.md)、[scripts/vue-webview-smoke.py](../../scripts/vue-webview-smoke.py)、[.aidev/works/20261217-native-vue-unification/task-results.md](../../.aidev/works/20261217-native-vue-unification/task-results.md)
  - review — [.aidev/works/20261120-native-multiprotocol-webview/review.md](../../.aidev/works/20261120-native-multiprotocol-webview/review.md)
- `T12.vt-operation-windows` [受入済み] VTを表示・入力・送信・切断する（windows x86_64、重み 1/8）
  - 受入条件 — 公開端末と固定対向で表示、入力、キーとAID／VT貼り付け・寸法通知、秘匿、終了を検証する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [ui/src/components/ScreenGrid.vue](../../ui/src/components/ScreenGrid.vue)、[ui/src/components/EmulatorPane.vue](../../ui/src/components/EmulatorPane.vue)、[ui/src/session-controller.ts](../../ui/src/session-controller.ts)
  - integration — [.aidev/works/20261120-native-multiprotocol-webview/test-result.md](../../.aidev/works/20261120-native-multiprotocol-webview/test-result.md)、[scripts/vue-webview-smoke.py](../../scripts/vue-webview-smoke.py)、[.aidev/works/20261217-native-vue-unification/task-results.md](../../.aidev/works/20261217-native-vue-unification/task-results.md)
  - review — [.aidev/works/20261120-native-multiprotocol-webview/review.md](../../.aidev/works/20261120-native-multiprotocol-webview/review.md)
- `T12.vt-anonymous-linux` [受入済み] VTの匿名実機初期画面を取得し終了する（linux x86_64、重み 1/8）
  - 受入条件 — 匿名初期画面を実ホストから取得し、ラベルと秘匿を照合して閉じる。実機での認証・業務入力はこの単位に含めない。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [scripts/native-multiprotocol-live.py](../../scripts/native-multiprotocol-live.py)
  - integration — [.aidev/works/20261120-native-multiprotocol-webview/test-result.md](../../.aidev/works/20261120-native-multiprotocol-webview/test-result.md)
  - review — [.aidev/works/20261120-native-multiprotocol-webview/review.md](../../.aidev/works/20261120-native-multiprotocol-webview/review.md)
- `T12.vt-anonymous-windows` [受入済み] VTの匿名実機初期画面を取得し終了する（windows x86_64、重み 1/8）
  - 受入条件 — 匿名初期画面を実ホストから取得し、ラベルと秘匿を照合して閉じる。実機での認証・業務入力はこの単位に含めない。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [scripts/native-multiprotocol-live.py](../../scripts/native-multiprotocol-live.py)
  - integration — [.aidev/works/20261120-native-multiprotocol-webview/test-result.md](../../.aidev/works/20261120-native-multiprotocol-webview/test-result.md)
  - review — [.aidev/works/20261120-native-multiprotocol-webview/review.md](../../.aidev/works/20261120-native-multiprotocol-webview/review.md)

### T13 GUI非依存のRustサーバーと全提供形態をnative APIで接続し、認可・秘密・MCP等を検証する

製品入口を14の目的へ均等配分。OS依存のGUI目的はLinux/Windowsへ同じ重みで展開する。

- `T13.access-linux` [受入済み] サインイン・設定選択・接続・ログアウトする（linux x86_64、重み 1/28）
  - 受入条件 — ローカル、管理者、一般利用者が保存先を選び、端末入力後に失効・画面消去・回線終了を確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/server/src/application](../../crates/server/src/application)
  - integration — [.aidev/works/20261120-native-application-authority/test-result.md](../../.aidev/works/20261120-native-application-authority/test-result.md)
  - review — [.aidev/works/20261120-native-application-authority/review.md](../../.aidev/works/20261120-native-application-authority/review.md)
- `T13.access-windows` [受入済み] サインイン・設定選択・接続・ログアウトする（windows x86_64、重み 1/28）
  - 受入条件 — ローカル、管理者、一般利用者が保存先を選び、端末入力後に失効・画面消去・回線終了を確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/server/src/application](../../crates/server/src/application)
  - integration — [.aidev/works/20261120-native-application-authority/test-result.md](../../.aidev/works/20261120-native-application-authority/test-result.md)
  - review — [.aidev/works/20261120-native-application-authority/review.md](../../.aidev/works/20261120-native-application-authority/review.md)
- `T13.terminal-linux` [受入済み] 3種類の保存端末をWebViewから操作する（linux x86_64、重み 1/28）
  - 受入条件 — 5250・3270・VTを保存設定から開き、操作・ホスト応答・切断を同じ所有境界で確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [ui/src/components/ScreenGrid.vue](../../ui/src/components/ScreenGrid.vue)、[ui/src/components/EmulatorPane.vue](../../ui/src/components/EmulatorPane.vue)、[ui/src/session-controller.ts](../../ui/src/session-controller.ts)
  - integration — [.aidev/works/20261120-native-multiprotocol-webview/test-result.md](../../.aidev/works/20261120-native-multiprotocol-webview/test-result.md)、[scripts/vue-webview-smoke.py](../../scripts/vue-webview-smoke.py)、[.aidev/works/20261217-native-vue-unification/task-results.md](../../.aidev/works/20261217-native-vue-unification/task-results.md)
  - review — [.aidev/works/20261120-native-multiprotocol-webview/review.md](../../.aidev/works/20261120-native-multiprotocol-webview/review.md)
- `T13.terminal-windows` [受入済み] 3種類の保存端末をWebViewから操作する（windows x86_64、重み 1/28）
  - 受入条件 — 5250・3270・VTを保存設定から開き、操作・ホスト応答・切断を同じ所有境界で確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [ui/src/components/ScreenGrid.vue](../../ui/src/components/ScreenGrid.vue)、[ui/src/components/EmulatorPane.vue](../../ui/src/components/EmulatorPane.vue)、[ui/src/session-controller.ts](../../ui/src/session-controller.ts)
  - integration — [.aidev/works/20261120-native-multiprotocol-webview/test-result.md](../../.aidev/works/20261120-native-multiprotocol-webview/test-result.md)、[scripts/vue-webview-smoke.py](../../scripts/vue-webview-smoke.py)、[.aidev/works/20261217-native-vue-unification/task-results.md](../../.aidev/works/20261217-native-vue-unification/task-results.md)
  - review — [.aidev/works/20261120-native-multiprotocol-webview/review.md](../../.aidev/works/20261120-native-multiprotocol-webview/review.md)
- `T13.printer-manual-linux` [受入済み] SCS帳票を選びプレビュー・取得・出力判断する（linux x86_64、重み 1/56）
  - 受入条件 — 保存プリンターでSCSプレビュー、HTML取得、明示EOJ判断と失効時の本文消去を確認する。
  - 判定 — 手動の独立経路はT1〜T5の差分点検と両OSの実測で確認。システム印刷取消はT5の別単位。
  - implementation — [ui/src/components/PrinterPane.vue](../../ui/src/components/PrinterPane.vue)、[ui/src/native/printer-client.ts](../../ui/src/native/printer-client.ts)
  - integration — [.aidev/works/20261120-native-printer-application/verification/native-printing.json](../../.aidev/works/20261120-native-printer-application/verification/native-printing.json)、[scripts/vue-webview-smoke.py](../../scripts/vue-webview-smoke.py)、[.aidev/works/20261217-native-vue-unification/task-results.md](../../.aidev/works/20261217-native-vue-unification/task-results.md)
  - review — [.aidev/works/20261120-native-printer-application/review.md](../../.aidev/works/20261120-native-printer-application/review.md)
- `T13.printer-manual-windows` [受入済み] SCS帳票を選びプレビュー・取得・出力判断する（windows x86_64、重み 1/56）
  - 受入条件 — 保存プリンターでSCSプレビュー、HTML取得、明示EOJ判断と失効時の本文消去を確認する。
  - 判定 — 手動の独立経路はT1〜T5の差分点検と両OSの実測で確認。システム印刷取消はT5の別単位。
  - implementation — [ui/src/components/PrinterPane.vue](../../ui/src/components/PrinterPane.vue)、[ui/src/native/printer-client.ts](../../ui/src/native/printer-client.ts)
  - integration — [.aidev/works/20261120-native-printer-application/verification/native-printing.json](../../.aidev/works/20261120-native-printer-application/verification/native-printing.json)、[scripts/vue-webview-smoke.py](../../scripts/vue-webview-smoke.py)、[.aidev/works/20261217-native-vue-unification/task-results.md](../../.aidev/works/20261217-native-vue-unification/task-results.md)
  - review — [.aidev/works/20261120-native-printer-application/review.md](../../.aidev/works/20261120-native-printer-application/review.md)
- `T13.printer-hpt-linux` [受入済み] HPT帳票を選びファイル取得する（linux x86_64、重み 1/56）
  - 受入条件 — 保存プリンターのHPT形式を実WebViewから取得し、本文と明示EOJ・失効時の消去を確認する。
  - 判定 — Linux WebKitGTK実WebViewでHPT（*HP4）の非プレビュー、ts5250-report-1.prn不透明バイト一致、ダウンロード時EOJ未送信、明示written/cancel応答、切断後DOM消去と認証済み/file 404、ログアウト後401を2回連続確認。Windows・実機・自動印刷は未確認。
  - implementation — [ui/src/components/PrinterPane.vue](../../ui/src/components/PrinterPane.vue)、[ui/src/native/printer-client.ts](../../ui/src/native/printer-client.ts)、[crates/server/src/settings/printer.rs](../../crates/server/src/settings/printer.rs)
  - integration — [.aidev/works/20261210-native-vue-webview-hpt/task-results.md](../../.aidev/works/20261210-native-vue-webview-hpt/task-results.md)、[scripts/terminal-webview-smoke.py](../../scripts/terminal-webview-smoke.py)、[scripts/vue-webview-smoke.py](../../scripts/vue-webview-smoke.py)、[.aidev/works/20261217-native-vue-unification/task-results.md](../../.aidev/works/20261217-native-vue-unification/task-results.md)
  - review — [.aidev/works/20261210-native-vue-webview-hpt/review.md](../../.aidev/works/20261210-native-vue-webview-hpt/review.md)
- `T13.printer-hpt-windows` [受入済み] HPT帳票を選びファイル取得する（windows x86_64、重み 1/56）
  - 受入条件 — 保存プリンターのHPT形式を実WebViewから取得し、本文と明示EOJ・失効時の消去を確認する。
  - 判定 — Windows 11 x86_64実WebView2（py -3 -I scripts/terminal-webview-smoke.py --printer --printer-hpt 2回連続・standard/enhanced両プロファイル・Node無しPATH）でHPT(*HP4)非プレビュー・ts5250-report-1.prn不透明バイト一致・ダウンロード時EOJ未送信・明示written/cancel・切断後DOM消去と/file 404・ログアウト後401・独立最終レビューを確認。実機・自動印刷は対象外。
  - implementation — [crates/server/src/settings/printer.rs](../../crates/server/src/settings/printer.rs)、[scripts/terminal-webview-smoke.py](../../scripts/terminal-webview-smoke.py)
  - integration — [.aidev/works/20261212-native-webview2-windows-batch/task-results.md](../../.aidev/works/20261212-native-webview2-windows-batch/task-results.md)、[.aidev/works/20261212-native-webview2-windows-batch/test-result.md](../../.aidev/works/20261212-native-webview2-windows-batch/test-result.md)
  - review — [.aidev/works/20261212-native-webview2-windows-batch/review.md](../../.aidev/works/20261212-native-webview2-windows-batch/review.md)
- `T13.printer-linked-linux` [受入済み] 端末を維持して関連帳票を開き入力へ戻る（linux x86_64、重み 1/28）
  - 受入条件 — 装置名確定後の成功時の表示・関連帳票、入力復帰、同一利用者の別Grantとログアウト時の回線・本文消去を確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/server/src/printer/association.rs](../../crates/server/src/printer/association.rs)
  - integration — [.aidev/works/20261120-native-printer-association/test-result.md](../../.aidev/works/20261120-native-printer-association/test-result.md)
  - review — [.aidev/works/20261120-native-printer-association/review.md](../../.aidev/works/20261120-native-printer-association/review.md)
- `T13.printer-linked-windows` [受入済み] 端末を維持して関連帳票を開き入力へ戻る（windows x86_64、重み 1/28）
  - 受入条件 — 装置名確定後の成功時の表示・関連帳票、入力復帰、同一利用者の別Grantとログアウト時の回線・本文消去を確認する。
  - 判定 — 明示した経路の実装・検証・独立レビューを確認。実機と固定対向の範囲は受入条件に限定する。
  - implementation — [crates/server/src/printer/association.rs](../../crates/server/src/printer/association.rs)
  - integration — [.aidev/works/20261120-native-printer-association/test-result.md](../../.aidev/works/20261120-native-printer-association/test-result.md)
  - review — [.aidev/works/20261120-native-printer-association/review.md](../../.aidev/works/20261120-native-printer-association/review.md)
- `T13.auto-pdf-linux` [受入済み] 帳票を信頼済み保存先へ自動PDF出力する（linux x86_64、重み 1/28）
  - 受入条件 — 製品入口からタイトルの操作を完了し、権限・失敗・取消・保存または終了まで必要な結合検証と独立レビューを揃える。
  - 判定 — 共有スコープ PrinterPolicy（管理者/ローカル限定、一般ユーザー 403）の auto_pdf_directory に対し、純 Rust PDF 1.4 生成・canonicalize 非 symlink 検証・create_new+hard_link 非上書き原子的公開・Confirm EOJ 自動確定/取消を実装。合成 TN5250 プリンター対向結合試験（権限/個人スコープ分離/連番非上書き/読取専用・symlink・不在 fail-closed/HostTransformed 非適用/実パス非露出）と独立最終レビューを確認。Windows・自動印刷・CJK 埋め込みフォント・実機は未検証。
  - implementation — [crates/server/src/printer/pdf.rs](../../crates/server/src/printer/pdf.rs)、[crates/server/src/printer/report.rs](../../crates/server/src/printer/report.rs)、[crates/server/src/printer/decision.rs](../../crates/server/src/printer/decision.rs)、[crates/server/src/printer/mod.rs](../../crates/server/src/printer/mod.rs)、[crates/server/src/application/settings.rs](../../crates/server/src/application/settings.rs)
  - integration — [crates/server/tests/auto_pdf.rs](../../crates/server/tests/auto_pdf.rs)、[.aidev/works/20261212-native-auto-pdf-linux/test-result.md](../../.aidev/works/20261212-native-auto-pdf-linux/test-result.md)
  - review — [.aidev/works/20261212-native-auto-pdf-linux/review.md](../../.aidev/works/20261212-native-auto-pdf-linux/review.md)
- `T13.auto-pdf-windows` [受入済み] 帳票を信頼済み保存先へ自動PDF出力する（windows x86_64、重み 1/28）
  - 受入条件 — 製品入口からタイトルの操作を完了し、権限・失敗・取消・保存または終了まで必要な結合検証と独立レビューを揃える。
  - 判定 — Windows MSVC で auto_pdf 結合試験 2 件（非上書き有効 PDF・EOJ・管理者ポリシー境界・個人スコープ分離）および Linux 回帰・独立最終レビューを通過。
  - implementation — [crates/server/src/printer/pdf.rs](../../crates/server/src/printer/pdf.rs)
  - integration — [crates/server/tests/auto_pdf.rs](../../crates/server/tests/auto_pdf.rs)、[.aidev/works/20261212-native-server-windows-t13/test-result.md](../../.aidev/works/20261212-native-server-windows-t13/test-result.md)
  - review — [.aidev/works/20261212-native-server-windows-t13/review.md](../../.aidev/works/20261212-native-server-windows-t13/review.md)
- `T13.auto-print-linux` [受入済み] 帳票を指定OSプリンターへ自動出力する（linux x86_64、重み 1/28）
  - 受入条件 — 製品入口からタイトルの操作を完了し、権限・失敗・取消・保存または終了まで必要な結合検証と独立レビューを揃える。
  - 判定 — 共有スコープ PrinterPolicy（管理者/ローカル限定、一般ユーザー 403、個人スコープ非継承）へ auto_print_printer と単一真実源 validate_printer_name を追加し、Linux lp による SCS PDF（lp -d <printer> -- <tmp>.pdf）および HPT raw（lp -d <printer> -o raw -- <tmp>.prn）自動出力、0600 一時ファイル RAII、Stdio::null()、タイムアウト/取消の kill+wait 回収、auto_pdf 併用時の短絡と fail-closed（Choice::Cancel / available=false）を実装。合成 TN5250 プリンター対向結合試験と独立最終レビューを確認。Windows 自動印刷・実 CUPS サーバー・物理プリンター・実 IBM i ホストは未検証。
  - implementation — [crates/server/src/settings/shared.rs](../../crates/server/src/settings/shared.rs)、[crates/server/src/application/settings.rs](../../crates/server/src/application/settings.rs)、[crates/server/src/printer/os_print.rs](../../crates/server/src/printer/os_print.rs)、[crates/server/src/printer/report.rs](../../crates/server/src/printer/report.rs)、[crates/server/src/printer/mod.rs](../../crates/server/src/printer/mod.rs)
  - integration — [crates/server/tests/auto_print.rs](../../crates/server/tests/auto_print.rs)、[.aidev/works/20261212-native-auto-print-linux/task-results.md](../../.aidev/works/20261212-native-auto-print-linux/task-results.md)
  - review — [.aidev/works/20261212-native-auto-print-linux/review.md](../../.aidev/works/20261212-native-auto-print-linux/review.md)
- `T13.auto-print-windows` [受入済み] 帳票を指定OSプリンターへ自動出力する（windows x86_64、重み 1/28）
  - 受入条件 — 製品入口からタイトルの操作を完了し、権限・失敗・取消・保存または終了まで必要な結合検証と独立レビューを揃える。
  - 判定 — Windows ネイティブ Win32 winspool.drv 自動印刷（有界チャンク・取消/期限切れ AbortPrinter・RAII ClosePrinter）を実装し、Windows MSVC 単体試験 2 件・結合試験 3 件（管理者境界・不正名拒否・実 OpenPrinterW fail-closed・auto_pdf 失敗短絡）・Linux 回帰・独立最終レビューを通過。実紙出力は対象外。
  - implementation — [crates/server/src/printer/os_print.rs](../../crates/server/src/printer/os_print.rs)
  - integration — [crates/server/tests/auto_print_windows.rs](../../crates/server/tests/auto_print_windows.rs)、[.aidev/works/20261212-native-server-windows-t13/test-result.md](../../.aidev/works/20261212-native-server-windows-t13/test-result.md)
  - review — [.aidev/works/20261212-native-server-windows-t13/review.md](../../.aidev/works/20261212-native-server-windows-t13/review.md)
- `T13.host-api` [受入済み] 認可付き製品APIからホストサービス操作を完了する（HTTP、重み 1/14）
  - 受入条件 — 製品入口からタイトルの操作を完了し、権限・失敗・取消・保存または終了まで必要な結合検証と独立レビューを揃える。
  - 判定 — ts5250-serverへ認可付きネイティブHTTP API（/api/host/*、POST+JSON全14経路: attributes・signon/verify・command・lists/{objects,users,jobs,spools}・sql/query・ifs/{list,read}・spool/read・dtaq/{attributes,send,receive}）をts5250-hostserver clientで実装。SettingsStoreのscope/owner認可・共有資格情報境界・HostTrust TLS必須（平文フォールバックなし）・16並列上限（429）・ログアウト/終了/切断時の即時取消とOperationPermit解放順序・機密非露出をcrates/server 111件（host_api 5結合試験含む）とDISPLAY=:98 aidev smoke（19本）で検証。実IBM i実機は未確認。
  - implementation — [crates/server/src/application/host/mod.rs](../../crates/server/src/application/host/mod.rs)、[crates/server/src/application/host/ops.rs](../../crates/server/src/application/host/ops.rs)、[crates/server/src/application/host/services.rs](../../crates/server/src/application/host/services.rs)、[crates/server/src/application/host/error.rs](../../crates/server/src/application/host/error.rs)、[crates/server/src/application/settings.rs](../../crates/server/src/application/settings.rs)
  - integration — [crates/server/tests/host_api.rs](../../crates/server/tests/host_api.rs)、[.aidev/works/20261212-native-host-api/task-results.md](../../.aidev/works/20261212-native-host-api/task-results.md)
  - review — [.aidev/works/20261212-native-host-api/review.md](../../.aidev/works/20261212-native-host-api/review.md)
- `T13.host-ui-linux` [受入済み] WebViewからホスト一覧・SQL・IFS等の操作を完了する（linux x86_64、重み 1/28）
  - 受入条件 — 製品入口からタイトルの操作を完了し、権限・失敗・取消・保存または終了まで必要な結合検証と独立レビューを揃える。
  - 判定 — 移行元の既存Vue（LauncherPane/HostListPane/SqlPane/IfsPane/SpoolPane/CommandPane）を再利用し、新設のnative/host-api.ts・hostCredentials.ts・HostCredentialBar.vue経由で現行Rust /api/host/*へ直接結線。未結線サブ操作および暗黙の旧URL自動通信を全面抑止。NodeなしPATHでの公式vue-tsc+Viteビルド、Bun試験（19件）、Linux実WebKitGTK 4.1 WebView（Xvfb :98）でのts5250-server --web-root ui/dist＋合成Hostserver全5ペイン描画・422 HOST_REJECTED・TLS fail-closed 409 CONFLICT・ログアウト時の資格情報/タブ消去・旧URL通信0件・aidev smoke（19本）を検証。通常配信先ui/dist 切替・Windows・実IBM i実機・外観ピクセル比較は未確認。
  - implementation — [ui/src/native/host-api.ts](../../ui/src/native/host-api.ts)、[ui/src/stores/hostCredentials.ts](../../ui/src/stores/hostCredentials.ts)、[ui/src/components/HostCredentialBar.vue](../../ui/src/components/HostCredentialBar.vue)、[ui/src/components/LauncherPane.vue](../../ui/src/components/LauncherPane.vue)、[ui/src/components/HostListPane.vue](../../ui/src/components/HostListPane.vue)、[ui/src/components/SqlPane.vue](../../ui/src/components/SqlPane.vue)、[ui/src/components/IfsPane.vue](../../ui/src/components/IfsPane.vue)、[ui/src/components/SpoolPane.vue](../../ui/src/components/SpoolPane.vue)、[ui/src/components/CommandPane.vue](../../ui/src/components/CommandPane.vue)
  - integration — [ui/test/native-host-api.test.ts](../../ui/test/native-host-api.test.ts)、[scripts/host-ui-webview-smoke.py](../../scripts/host-ui-webview-smoke.py)、[.aidev/works/20261212-native-host-ui-linux/task-results.md](../../.aidev/works/20261212-native-host-ui-linux/task-results.md)
  - review — [.aidev/works/20261212-native-host-ui-linux/review.md](../../.aidev/works/20261212-native-host-ui-linux/review.md)
- `T13.host-ui-windows` [受入済み] WebViewからホスト一覧・SQL・IFS等の操作を完了する（windows x86_64、重み 1/28）
  - 受入条件 — 製品入口からタイトルの操作を完了し、権限・失敗・取消・保存または終了まで必要な結合検証と独立レビューを揃える。
  - 判定 — 既存 Vue（ui/dist/）を再利用し、Windows 11 x86_64 MSVC（host_api 5試験全通過）および Node無しPATH＋Microsoft Edge CDP（scripts/host-ui-webview-smoke.py）で合成Hostserver全5ペイン描画・422・TLS fail-closed 409・ログアウト消去・旧URL通信0件、Linux WebKitGTK非回帰、独立最終レビューを確認。実IBM i・通常ui/dist 切替は対象外。
  - implementation — [ui/src/native/host-api.ts](../../ui/src/native/host-api.ts)、[ui/src/stores/hostCredentials.ts](../../ui/src/stores/hostCredentials.ts)、[ui/src/components/HostCredentialBar.vue](../../ui/src/components/HostCredentialBar.vue)、[ui/src/components/LauncherPane.vue](../../ui/src/components/LauncherPane.vue)
  - integration — [crates/server/tests/host_api.rs](../../crates/server/tests/host_api.rs)、[scripts/host-ui-webview-smoke.py](../../scripts/host-ui-webview-smoke.py)、[.aidev/works/20261212-native-vue-windows-ui/test-result.md](../../.aidev/works/20261212-native-vue-windows-ui/test-result.md)
  - review — [.aidev/works/20261212-native-vue-windows-ui/review.md](../../.aidev/works/20261212-native-vue-windows-ui/review.md)
- `T13.cli-tui-linux` [受入済み] CLI/TUIで接続・端末操作・切断する（linux x86_64、重み 1/28）
  - 受入条件 — 製品入口からタイトルの操作を完了し、権限・失敗・取消・保存または終了まで必要な結合検証と独立レビューを揃える。
  - 判定 — ts5250-server tui（HTTP 非待受け・Authority::local()）の Linux Node 非依存サブプロセス試験および実 Linux PTY 結合試験（raw モード遷移・秘匿欄非露出・TN5250 接続/入力/切断・TLS fail-closed・SIGTERM/EOF/BrokenPipe/HostClose・settings.lock と termios 復元）と独立最終レビューを確認。TN3270/VT 実ソケット、Windows、実 IBM i・OS IME は未検証。
  - implementation — [crates/server/src/tui.rs](../../crates/server/src/tui.rs)、[crates/server/src/main.rs](../../crates/server/src/main.rs)
  - integration — [crates/server/tests/tui.rs](../../crates/server/tests/tui.rs)、[.aidev/works/20261212-native-cli-tui-linux/test-result.md](../../.aidev/works/20261212-native-cli-tui-linux/test-result.md)
  - review — [.aidev/works/20261212-native-cli-tui-linux/review.md](../../.aidev/works/20261212-native-cli-tui-linux/review.md)
- `T13.cli-tui-windows` [受入済み] CLI/TUIで接続・端末操作・切断する（windows x86_64、重み 1/28）
  - 受入条件 — 製品入口からタイトルの操作を完了し、権限・失敗・取消・保存または終了まで必要な結合検証と独立レビューを揃える。
  - 判定 — Windows MSVC で ts5250-server tui 結合試験 4 件（TN5250 接続/描画/秘匿/入力/Ctrl-Q・ヘルプ/誤種別/ビジー・TLS fail-closed・CTRL_BREAK_EVENT/EOF/BrokenPipe/ホスト切断）および Linux 回帰・独立最終レビューを通過。
  - implementation — [crates/server/src/tui.rs](../../crates/server/src/tui.rs)
  - integration — [crates/server/tests/tui.rs](../../crates/server/tests/tui.rs)、[.aidev/works/20261212-native-server-windows-t13/test-result.md](../../.aidev/works/20261212-native-server-windows-t13/test-result.md)
  - review — [.aidev/works/20261212-native-server-windows-t13/review.md](../../.aidev/works/20261212-native-server-windows-t13/review.md)
- `T13.mcp-stdio` [受入済み] MCP stdioクライアントから端末・ホスト操作する（stdio、重み 1/14）
  - 受入条件 — 製品入口からタイトルの操作を完了し、権限・失敗・取消・保存または終了まで必要な結合検証と独立レビューを揃える。
  - 判定 — ts5250-serverへネイティブMCP stdioサブコマンド（ts5250-server mcp-stdio [--state-dir] [--host-ca-der]）を実装。HTTP非待受け・stdoutプロトコル専用・stderr診断分離・64KiB有界バイト行読取と超過復帰・逐次JSON-RPC 2.0ディスパッチ・通知無出力・既存application::mcp 13ツール委譲（5250秘匿欄マスク・全7ホストサービス・TLS未設定/未信頼CA fail-closed・機密非露出）・EOF/SIGTERM/BrokenPipe時のソケット切断およびsettings.lock解放をNodeなしサブプロセス結合試験（mcp_stdio 5本含むcrates/server 127件）とaidev smoke（19本）で検証。実IBM i実機・Windowsは未確認。
  - implementation — [crates/server/src/mcp_stdio.rs](../../crates/server/src/mcp_stdio.rs)、[crates/server/src/main.rs](../../crates/server/src/main.rs)、[crates/server/src/lib.rs](../../crates/server/src/lib.rs)、[crates/server/src/application/mod.rs](../../crates/server/src/application/mod.rs)
  - integration — [crates/server/tests/mcp_stdio.rs](../../crates/server/tests/mcp_stdio.rs)、[.aidev/works/20261212-native-mcp-stdio/task-results.md](../../.aidev/works/20261212-native-mcp-stdio/task-results.md)
  - review — [.aidev/works/20261212-native-mcp-stdio/review.md](../../.aidev/works/20261212-native-mcp-stdio/review.md)
- `T13.mcp-http` [受入済み] MCP HTTPクライアントから認可付きで操作する（HTTP、重み 1/14）
  - 受入条件 — 製品入口からタイトルの操作を完了し、権限・失敗・取消・保存または終了まで必要な結合検証と独立レビューを揃える。
  - 判定 — ts5250-serverへ認可付きネイティブMCP HTTPエンドポイント（POST /api/mcp、JSON-RPC 2.0・MCP 2025-03-26ライフサイクルおよび既存settings/terminals/hostへインプロセス委譲する13ツール）を実装。Bearer/Cookie/Origin/Host/Content-Type/64KiB境界・id:nullおよびバッチ拒否・5250秘匿欄マスク・スコープ/ロール隔離・TLS未設定fail-closed・Bearer取消（HTTP 401）およびサーバー終了時の即時取消・機密非露出をcrates/server 116件（mcp_http 4結合試験含む）とaidev smoke（19本）で検証。実IBM i実機は未確認。
  - implementation — [crates/server/src/application/mcp/mod.rs](../../crates/server/src/application/mcp/mod.rs)、[crates/server/src/application/mcp/protocol.rs](../../crates/server/src/application/mcp/protocol.rs)、[crates/server/src/application/mod.rs](../../crates/server/src/application/mod.rs)、[crates/server/src/application/settings.rs](../../crates/server/src/application/settings.rs)、[crates/server/src/application/terminals.rs](../../crates/server/src/application/terminals.rs)
  - integration — [crates/server/tests/mcp_http.rs](../../crates/server/tests/mcp_http.rs)、[.aidev/works/20261212-native-mcp-http/task-results.md](../../.aidev/works/20261212-native-mcp-http/task-results.md)
  - review — [.aidev/works/20261212-native-mcp-http/review.md](../../.aidev/works/20261212-native-mcp-http/review.md)
- `T13.vscode` [受入済み] VS Codeからnative端末・ホスト操作する（VS Code / 方式未確定、重み 1/14）
  - 受入条件 — 製品入口からタイトルの操作を完了し、権限・失敗・取消・保存または終了まで必要な結合検証と独立レビューを揃える。
  - 判定 — vscode-extension/にnative Rust ts5250-server直接起動（Node無しPATH・0700 stateDir）・既存ビルド済みVue ui/distの厳格CSP Webviewホスト・AES-256-GCM秘密保護・.rs5250* v1スキーマ・ServiceManager複数ウィンドウ調停を実装し、実ts5250-server＋合成TN5250対向での接続/取得/切断・Origin 403・設定409競合・exit 0終了の8/8試験（59 expect）合格と独立最終レビューAPPROVEDを確認（VS Code GUI本体上での.vsix導入は未確認範囲として明記）。
  - implementation — [vscode-extension/src/extension.ts](../../vscode-extension/src/extension.ts)、[vscode-extension/src/serviceManager.ts](../../vscode-extension/src/serviceManager.ts)、[vscode-extension/src/nativeClient.ts](../../vscode-extension/src/nativeClient.ts)、[vscode-extension/src/rs5250EditorProvider.ts](../../vscode-extension/src/rs5250EditorProvider.ts)
  - integration — [vscode-extension/test/native-integration.test.ts](../../vscode-extension/test/native-integration.test.ts)、[.aidev/works/20261214-native-vscode-extension/test-result.md](../../.aidev/works/20261214-native-vscode-extension/test-result.md)
  - review — [.aidev/works/20261214-native-vscode-extension/review.md](../../.aidev/works/20261214-native-vscode-extension/review.md)
- `T13.hllapi` [受入済み] HLLAPI利用側から端末取得・入力・終了する（Windows native、重み 1/14）
  - 受入条件 — 製品入口からタイトルの操作を完了し、権限・失敗・取消・保存または終了まで必要な結合検証と独立レビューを揃える。
  - 判定 — 外部依存ゼロの純 Rust C ABI 共有ライブラリ crates/hllapi（ts5250hllapi.dll / libts5250hllapi.so、hllapi/HLLAPI/WinHLLAPI/hllc）とサーバー側 POST /api/hllapi（認証・所有境界、PublicScreen 秘匿マスク、11 中核機能 1/2/3/4/5/7/8/10/21/22/40、保護セル rc=5 と @R 解除、未対応機能 rc=10）を実装。Linux・Windows MSVC ビルド＆ユニット／結合テスト、Windows 11 Node 非依存 PATH 上の実 ts5250hllapi.dll（ctypes.WinDLL）利用側 E2E、全体 aidev smoke 19/19、独立最終レビューを通過。実 IBM i ホスト対向・32-bit x86・拡張機能網羅は対象外。
  - implementation — [crates/hllapi/Cargo.toml](../../crates/hllapi/Cargo.toml)、[crates/hllapi/src/lib.rs](../../crates/hllapi/src/lib.rs)、[crates/hllapi/src/http.rs](../../crates/hllapi/src/http.rs)、[crates/server/src/application/hllapi.rs](../../crates/server/src/application/hllapi.rs)、[crates/server/src/application/mod.rs](../../crates/server/src/application/mod.rs)、[crates/server/src/terminal/mod.rs](../../crates/server/src/terminal/mod.rs)
  - integration — [crates/server/tests/hllapi.rs](../../crates/server/tests/hllapi.rs)、[scripts/hllapi-windows-smoke.py](../../scripts/hllapi-windows-smoke.py)、[.aidev/works/20261212-native-hllapi/test-result.md](../../.aidev/works/20261212-native-hllapi/test-result.md)
  - review — [.aidev/works/20261212-native-hllapi/review.md](../../.aidev/works/20261212-native-hllapi/review.md)
- `T13.customization-linux` [受入済み] 外観・キー割当・マクロを画面から保存・再利用する（linux x86_64、重み 1/28）
  - 受入条件 — 製品入口からタイトルの操作を完了し、権限・失敗・取消・保存または終了まで必要な結合検証と独立レビューを揃える。
  - 判定 — 既存 Vue の DesignMenu / KeybindingsPanel / MacroMenu を再利用し、ネイティブ /api/settings/appearance・/api/macros（AEAD 暗号化保存・鍵なし 409 MISSING_KEY fail-closed）・/api/terminals/{handle}/macro-step（サーバー内復号差し込み）へ結線。Rust 結合試験・Bun 試験・実 Linux WebKitGTK 4.1 結合試験（再起動・リロード永続化、秘密非露出、記録/改名/再生/キー発火/削除）と独立最終レビューを確認。Windows、実 IBM i・OS IME、既存 Vue (`ui/dist`) へ一本化済み。
  - implementation — [crates/server/src/application/macros.rs](../../crates/server/src/application/macros.rs)、[crates/server/src/application/settings.rs](../../crates/server/src/application/settings.rs)、[crates/server/src/application/terminals.rs](../../crates/server/src/application/terminals.rs)、[ui/src/composables/useTheme.ts](../../ui/src/composables/useTheme.ts)、[ui/src/stores/macros.ts](../../ui/src/stores/macros.ts)、[ui/src/session-controller.ts](../../ui/src/session-controller.ts)
  - integration — [crates/server/tests/customization.rs](../../crates/server/tests/customization.rs)、[ui/test/native-customization.test.ts](../../ui/test/native-customization.test.ts)、[scripts/customization-webview-smoke.py](../../scripts/customization-webview-smoke.py)、[.aidev/works/20261212-native-customization-linux/test-result.md](../../.aidev/works/20261212-native-customization-linux/test-result.md)
  - review — [.aidev/works/20261212-native-customization-linux/review.md](../../.aidev/works/20261212-native-customization-linux/review.md)
- `T13.customization-windows` [受入済み] 外観・キー割当・マクロを画面から保存・再利用する（windows x86_64、重み 1/28）
  - 受入条件 — 製品入口からタイトルの操作を完了し、権限・失敗・取消・保存または終了まで必要な結合検証と独立レビューを揃える。
  - 判定 — 既存 Vue（ui/dist/）を再利用し、Windows 11 x86_64 MSVC（customization 3試験全通過）および Node無しPATH＋Microsoft Edge CDP（scripts/customization-webview-smoke.py）でテーマ再起動永続化・キー割当・暗号化マクロ記録/改名/再生/削除、Linux WebKitGTK非回帰、独立最終レビューを確認。実IBM i・OS IME・通常ui/dist 切替は対象外。
  - implementation — [crates/server/src/application/macros.rs](../../crates/server/src/application/macros.rs)、[crates/server/src/application/settings.rs](../../crates/server/src/application/settings.rs)、[ui/src/composables/useTheme.ts](../../ui/src/composables/useTheme.ts)、[ui/src/stores/macros.ts](../../ui/src/stores/macros.ts)
  - integration — [crates/server/tests/customization.rs](../../crates/server/tests/customization.rs)、[scripts/customization-webview-smoke.py](../../scripts/customization-webview-smoke.py)、[.aidev/works/20261212-native-vue-windows-ui/test-result.md](../../.aidev/works/20261212-native-vue-windows-ui/test-result.md)
  - review — [.aidev/works/20261212-native-vue-windows-ui/review.md](../../.aidev/works/20261212-native-vue-windows-ui/review.md)

### T14 OS/CPU別配布・ランタイム・新規インストール・新製品データ保全を検証し、配布の受け入れ結果を記録する

Linux/Windowsの新規導入・更新保全と、macOSの範囲確定を5独立単位へ均等配分。

- `T14.install-linux` [受入済み] 配布物をクリーン環境へ導入しホスト接続する（linux x86_64、重み 1/5）
  - 受入条件 — OS/CPU・ランタイム要件を確定し、配布物からNodeなしで初回起動・ホスト接続・端末入力・削除を確認する。
  - 判定 — Linux x86_64配布要件文書・標準ライブラリ製アーカイブ生成・POSIX sh導入/削除・リポジトリ外クリーン環境でのNodeなし導入/初回起動（ts5250-server + 合成TN5250接続・Enter 0xF1往復、ts5250-desktop on Xvfb :98）/削除（--state-dir保持）を結合検証し独立最終レビュー承認済み。Windows/macOS配布・実IBM iホスト・OS IME・.deb/.rpm署名は対象外。
  - implementation — [docs/reference/linux-distribution.md](../../docs/reference/linux-distribution.md)、[scripts/package-linux.py](../../scripts/package-linux.py)
  - integration — [scripts/linux-distribution-smoke.py](../../scripts/linux-distribution-smoke.py)、[.aidev/works/20261212-native-distribution-linux/task-results.md](../../.aidev/works/20261212-native-distribution-linux/task-results.md)
  - review — [.aidev/works/20261212-native-distribution-linux/review.md](../../.aidev/works/20261212-native-distribution-linux/review.md)
- `T14.install-windows` [受入済み] 配布物をクリーン環境へ導入しホスト接続する（windows x86_64、重み 1/5）
  - 受入条件 — OS/CPU・ランタイム要件を確定し、配布物からNodeなしで初回起動・ホスト接続・端末入力・削除を確認する。
  - 判定 — native Windows x86_64 MSVC 配布物 (.zip + install.ps1/uninstall.ps1) のクリーン導入・Node なし初回起動・TN5250 Enter 往復・明示切断・WebView2 デスクトップ起動・削除と --state-dir 保全・独立最終レビューを通過。
  - implementation — [docs/reference/windows-distribution.md](../../docs/reference/windows-distribution.md)、[scripts/package-windows.py](../../scripts/package-windows.py)
  - integration — [scripts/windows-distribution-smoke.py](../../scripts/windows-distribution-smoke.py)、[.aidev/works/20261212-native-distribution-windows/test-result.md](../../.aidev/works/20261212-native-distribution-windows/test-result.md)
  - review — [.aidev/works/20261212-native-distribution-windows/review.md](../../.aidev/works/20261212-native-distribution-windows/review.md)
- `T14.update-linux` [受入済み] 配布物の更新・終了で新規データを保全する（linux x86_64、重み 1/5）
  - 受入条件 — 新規製品データをインストーラーの更新・終了・再起動後に保持し、失敗時の保全を確認する。
  - 判定 — v0.1.0導入後の新規製品データ（アカウント・システム・セッション・外観・暗号化マクロ）が改ざんアーカイブ(Step 1 fail-closed)・0555導入先(Step 2 fail-closed)・0555 bin切替途中ロールバック(Step 3)でバイト単位保全され、v0.1.1正常更新・再起動後も全件保持されることを結合検証し独立最終レビュー承認済み。Windows/macOS配布・実IBM iホストは対象外。
  - implementation — [docs/reference/linux-distribution.md](../../docs/reference/linux-distribution.md)、[scripts/package-linux.py](../../scripts/package-linux.py)
  - integration — [scripts/linux-distribution-smoke.py](../../scripts/linux-distribution-smoke.py)、[.aidev/works/20261212-native-distribution-linux/task-results.md](../../.aidev/works/20261212-native-distribution-linux/task-results.md)
  - review — [.aidev/works/20261212-native-distribution-linux/review.md](../../.aidev/works/20261212-native-distribution-linux/review.md)
- `T14.update-windows` [受入済み] 配布物の更新・終了で新規データを保全する（windows x86_64、重み 1/5）
  - 受入条件 — 新規製品データをインストーラーの更新・終了・再起動後に保持し、失敗時の保全を確認する。
  - 判定 — v0.1.0→v0.1.1 更新・再起動後の全製品データ保持、3 種の失敗経路（改ざん / ACL 拒否 / ロック済み実行ファイル切替え途中ロールバック）での既存版・データ保全と失敗後再起動・独立最終レビューを通過。
  - implementation — [docs/reference/windows-distribution.md](../../docs/reference/windows-distribution.md)、[scripts/package-windows.py](../../scripts/package-windows.py)
  - integration — [scripts/windows-distribution-smoke.py](../../scripts/windows-distribution-smoke.py)、[.aidev/works/20261212-native-distribution-windows/test-result.md](../../.aidev/works/20261212-native-distribution-windows/test-result.md)
  - review — [.aidev/works/20261212-native-distribution-windows/review.md](../../.aidev/works/20261212-native-distribution-windows/review.md)
- `T14.macos` [受入済み] macOS配布範囲を確定して新規導入を確認する（macOS / CPU未確定、重み 1/5）
  - 受入条件 — 対応対象と環境を確定し、配布・導入・更新とデータ保全を確認する。
  - 判定 — GitHub Actions macos-latest (arm64) 実CI Run 50171263579 (job 154729325631, commit d055e8c) で Vue ビルド・テスト (57 pass)、ts5250-server/desktop ビルド、Vue静的配信・symlink拒否試験、および scripts/macos-ci-smoke.py（v1/v2配布アーカイブ生成・新規導入・Node無し起動・Vue配信・合成5250往復・v2更新データ保全・改ざん拒否・削除データ保全）全通過と独立最終レビュー承認を確認。GUI WebView操作・OS IME・OS印刷・Apple公証/.dmg・x86_64・IBM i実機は対象外。
  - implementation — [docs/reference/macos-distribution.md](../../docs/reference/macos-distribution.md)、[scripts/package-linux.py](../../scripts/package-linux.py)、[.github/workflows/macos-ci.yml](../../.github/workflows/macos-ci.yml)、[crates/server/src/assets.rs](../../crates/server/src/assets.rs)
  - integration — [scripts/macos-ci-smoke.py](../../scripts/macos-ci-smoke.py)、[.aidev/works/20261217-native-macos-ci/task-results.md](../../.aidev/works/20261217-native-macos-ci/task-results.md)
  - review — [.aidev/works/20261217-native-macos-ci/review.md](../../.aidev/works/20261217-native-macos-ci/review.md)

## 残り経路

T5.macos-scope、T10.live-host-linux、T10.live-host-windows

[更新規約](policy.md) / [JSON台帳](progress.json) / [固定重みの基準](progress-basis-v1.json)
