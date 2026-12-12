# Requirements: Windows実OS印刷ダイアログ取消（T5.print-windows）

## 目的

Windows 11 native 版 `ts5250-desktop.exe`（WebView2）において、合成 TN5250 プリンターセッションの帳票プレビューから実 OS 印刷プレビューダイアログ（`edge://print/`）を開き、印刷を実行せずに取消したとき、入力フォーカスが元の操作要素および後続のキーボード操作へ復帰し、ホストへ EOJ（印刷完了応答）が誤送信されず、その後の明示的な出力判定操作まで保留されることを結合検証により確認し、`T5.print-windows`（`1/15`）を受入可能にする。

## スコープ

- 対象経路: `T5.print-windows`（`windows x86_64 / WebView2`, 重み `1/15`）
- 対象ファイル:
  - `scripts/terminal-webview-smoke.py`: `WebView2` へ `debug_port` 保持を追加し、`cancel_windows_print` を Windows 11 WebView2 の実印刷プレビュー（`edge://print/` CDP ターゲットへの `Escape` 取消＋ターゲット消滅確認）に対応させ（従来の独立 Win32 印刷ウィンドウ検出はフォールバックとして温存）、取消後のフォーカス復帰（`#printer-print` 保持および `Tab` による `#printer-written` 遷移）と EOJ 非送信・後続の明示的出力判定を検証する。
- 非対象（本 work では変更・主張しない）:
  - 実物理プリンターへの紙出力（`T13.auto-print-windows` は別途受入済み）
  - Linux WebKitGTK 印刷ダイアログ（`T5.print-linux` 受入済み。非退行は維持）
  - macOS（`T5.macos-scope`）・OS IME（`T5.ime-windows`）・実 IBM i ホスト接続
  - 既存 Vue UI（`ui/src/`・`ui/dist/`）の再発明や旧版互換層の追加

## 受け入れ基準

- [x] AC1: Windows 11 native 版 `ts5250-desktop.exe`（Node.js 非依存 PATH）上で合成 TN5250 プリンターセッションを開き、帳票 HTML プレビューの印刷ボタン（`#printer-print`）を操作すると、WebView2 の実印刷プレビュー（`edge://print/`）が開くことを確認できる。
- [x] AC2: 実印刷プレビュー（`edge://print/`）へ `Escape` を送出して印刷を取消すと、印刷プレビューが閉じて `iframe.contentWindow.print()` のブロックが解除され、印刷出力は行われない。
- [x] AC3: 印刷取消後、フォーカスが `#printer-print` へ復帰し、続くキーボード操作（`Tab`）で `#printer-written` へ遷移できる。
- [x] AC4: 印刷の起動および取消の間、合成 TN5250 プリンターホストへ EOJ（出力判定電文）が一切送信されない（`host_events.empty()`）。取消後に利用者が明示的に出力判定を実行した時点で初めてホストへ判定電文が届く。
- [x] AC5: Windows 11 上で `scripts/terminal-webview-smoke.py --printer --printer-io` が連続 2 ラウンド合格し（Node.js 非依存 PATH）、既存 Vue UI（`ui/src/components/PrinterPane.vue`）の印刷呼出し経路（`nativeFrameEl.value?.contentWindow?.print()`）との整合性を確認し、Linux 側で `DISPLAY=:98 aidev smoke` が通過する。
