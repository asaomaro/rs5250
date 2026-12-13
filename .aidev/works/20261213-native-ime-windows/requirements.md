# Requirements: Windows実OS日本語IMEによるDBCS入力・確定・取消検証（T5.ime-windows）

## 目的
移行進捗 `T5.ime-windows`（「日本語IMEでDBCS欄へ入力し確定・取消する」、Windows x86_64）を受入基準どおりに検証し、必要最小限の既存 Vue UI 修正（再発明なし）と自動検証スクリプト（`scripts/ime-windows-smoke.py`）を整備する。

## スコープ
- 対象: Windows 11 x86_64 上の未改造 `ts5250-desktop.exe --web-root ui/dist`（WebView2 + 既存 Vue `ui/dist/` + Node.js 非依存 PATH）と実 OS 日本語 IME（Microsoft IME / `0x4110411`）、合成 CCSID 939 TN5250 ホスト。
- 既存 Vue UI（`ui/src/` → `ui/dist/`）をそのまま利用する。別 UI や編集ロジックを再発明しない。
- スコープ外: macOS、IBM i 実ホスト、旧 Node.js 互換層。

## 受け入れ基準（AC）
- [ ] AC1: Windows 11 上で実 OS 日本語 IME（`HKL 0x4110411`, `ImmIsIME == 1`）を有効化し、未改造 `ts5250-desktop.exe --web-root ui/dist`（Node.js 非依存 PATH）の行跨ぎ DBCS-Open 欄で日本語変換確定（`"aiu"` + `Return` → `"あいう"`）でき、確定 `Return` が Enter AID を誤送信しないこと。
- [ ] AC2: 同行跨ぎ DBCS 欄で日本語 IME 変換取消（`"ka"` + `Escape`）を行い、Escape/Reset がホストへ誤送信されず、取消した文字が欄へ混入しないこと。
- [ ] AC3: 単一行 DBCS-Open 欄で、実 OS 日本語 IME による上書き（`"e"` + `Return` → `"えいう"`）・挿入（`Insert` + `"o"` + `Return` → `"えおいう"`）・選択置換（`Ctrl+A` + `"ka"` + `Return` → `"か"`）がすべて Enter AID 誤送信なしに成立すること。
- [ ] AC4: IME オフ後の素の `Return` で Enter AID (`0xF1`) と厳密な CCSID 939 SO/SI バイト列（Field 0 `"あいう"`, Field 1 `"えおいう"`, Field 2 `"か"`, 取消 `"か"` 非混入）が合成 TN5250 ホストへ到達し、終了処理で exit 0 となることを連続 2 ラウンド確認すること。
- [ ] AC5: 既存の `DISPLAY=:98 aidev smoke`（19 本）および変更範囲の回帰がないこと。
