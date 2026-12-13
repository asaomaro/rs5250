# Design: 20261213-native-ime-windows (`T5.ime-windows`)

## 1. 方針（既存 Vue UI のそのまま再利用）
- 既存 Vue UI（`ui/src/` → `ui/dist/`）および未改造 `ts5250-desktop.exe --web-root ui/dist` をそのまま利用し、別 UI・別編集ロジックは一切作らない。
- 実行時は Node.js 非依存 PATH（`node`/`npm`/`npx`/`bun` 不在検証付き）で `ts5250-desktop.exe` を起動する。
- 入力は Win32 `SendInput` による実 OS の trusted native 打鍵のみを使用し、JS 合成 `CompositionEvent` で代替しない。`document.hasFocus()`（`vue-ui.focused == True`）や `GetForegroundWindow()` が成立しない場合は skip/pass にせず失敗させる。

## 2. 合成 CCSID 939 TN5250 ホストと 3 フィールド定義
- Field 0（行跨ぎ DBCS-Open `FCW 0x82 0x80`）: `SBA(3,75)` 長さ 14 バイト（行 3 桁 76〜80 + 行 4 桁 1〜9）、初期値空、IC=`(3,76)`。
  - 実 OS 日本語 IME ON（`IMC_SETOPENSTATUS=1`, `IMC_SETCONVERSIONMODE=0x19`）で `"aiu"` + `Return` → `"あいう"` 確定（Enter AID 非誤送信）。
  - 続けて `"ka"` + `Escape` → 変換取消（Escape/Reset 非誤送信、`"か"` 非混入）。
- Field 1（単一行 DBCS-Open `FCW 0x82 0x80`）: `SBA(6,10)` 長さ 16 バイト、初期値 `0e 44 81 44 82 44 83 0f`（`"あいう"`）。
  - IME OFF → `Tab`（Field 1 へ）→ `Right`（`あ` 上へ）→ IME ON → `"e"` + `Return`（上書き `"えいう"`、Enter AID 非誤送信）。
  - IME OFF → `Insert`（挿入モード ON）→ IME ON → `"o"` + `Return`（挿入 `"えおいう"`、Enter AID 非誤送信）。
- Field 2（単一行 DBCS-Open `FCW 0x82 0x80`）: `SBA(8,10)` 長さ 16 バイト、初期値 `0e 44 81 44 82 44 83 0f`（`"あいう"`）。
  - IME OFF → `Insert`（挿入モード OFF）→ `Tab`（Field 2 へ）→ `Ctrl+A`（欄内全選択）→ IME ON → `"ka"` + `Return`（選択置換 `"か"`、Enter AID 非誤送信）。
- 最終送信: IME OFF → 素の `Return` → Enter AID (`0xF1`) と以下 3 欄の厳密な CCSID 939 SO/SI 電文を検証する:
  - Field 0: `11 03 4c 0e 44 81 44 82 44 83 0f`（`"あいう"`）
  - Field 1: `11 06 0b 0e 44 84 44 85 44 82 44 83 0f`（`"えおいう"`）
  - Field 2: `11 08 0b 0e 44 86 0f`（`"か"`、`44 86` の総出現回数 == 1）

## 3. 検証・回帰範囲
- `scripts/ime-windows-smoke.py` を新規作成し、`C:\Windows\py.exe -3 -I scripts/ime-windows-smoke.py --rounds 2` で連続 2 ラウンド完走（`CTRL_BREAK_EVENT` 終了コード 0）を検証する。
- Windows WebView2 + Microsoft IME 固有の不具合が `ui/src/components/ScreenGrid.vue` で露呈した場合のみ最小修正し、`bun build.ts` 後に `scripts/ime-linux-smoke.py --rounds 2` および `DISPLAY=:98 aidev smoke` で回帰確認する。
