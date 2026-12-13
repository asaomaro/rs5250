# Research: Linux実OS日本語IMEによるDBCS入力・確定・取消検証（T5.ime-linux）

## 実測・既存資産の確認

1. **Linux 実 OS IME 環境（`fcitx5` + `mozc`）**:
   - `fcitx5 5.1.7`・`fcitx5-mozc 2.28.4715`・`fcitx5-frontend-gtk3` が導入済み。
   - `DISPLAY=:98 GDK_BACKEND=x11 GTK_IM_MODULE=fcitx XMODIFIERS=@im=fcitx dbus-run-session -- ...` で独立した D-Bus セッション上に `fcitx5 -d --disable=wayland,waylandim` を起動し、`XSetInputFocus` 後に `fcitx5-remote -o` で `mozc` を有効化（`fcitx5-remote -n == "mozc"`）した状態で X11/Xtst から `"ai"` + `Return` を打鍵したところ、WebKitGTK 4.1 内で実際に `compositionstart` → `compositionupdate("あ")` → `compositionupdate("あい")`（`isComposing: true, keyCode: 229`）→ `compositionend("あい")` が発火し、`<input>` の値が `"あい"` になることを実測済み。
2. **既存 Vue UI（`ui/dist/`・`ui/src/components/ScreenGrid.vue`）**:
   - `ScreenGrid.vue` は DBCS-Open（`O`）欄（`FCW 0x82 0x80`）・行跨ぎ DBCS 欄・`onCompositionStart` / `onCompositionEnd`・`composeReplacedSelection`（選択置換）・`insertMode`（挿入／上書き切替）および `useKeymap.ts` の `isComposing || keyCode === 229`（変換中の Enter / Esc 非誤送信）を既に実装しており、`ui/dist/` としてビルド済み。
   - `ts5250-desktop --web-root ui/dist --state-dir <tmp>`（`--accounts` なし・ローカル単独モード）は Node.js 非依存 PATH で起動し、`GET/PUT /api/settings` で CCSID 939 の保存済み表示セッション（合成ループバックホスト向け）を登録して既存 Vue の接続操作から画面を表示できる。
3. **合成 CCSID 939 TN5250 ホストの電文仕様**:
   - `crates/tn5250/src/datastream/field.rs:49-56` より、CCSID 939 で `SF (0x1D)` + `FFW (0x40 0x00)` + `FCW (0x82 0x80)` + `Attr (0x20)` + `Len (2B)` を送ると `DbcsType::Open`（`O` 欄）として解釈される。
   - 行跨ぎ DBCS 欄は `SBA (row=3, col=75)` に `SF`（長さ 14 バイト）を置くと、行 3 の桁 76〜80（5 桁）と行 4 の桁 1〜9（9 桁）を跨ぐ 1 つの DBCS-Open 欄となる。
   - CCSID 939（IBM Host DBCS）ではひらがなは `SO (0x0E)` と `SI (0x0F)` に挟まれた 2 バイトコード（例: `あ=0x4481`, `い=0x4482`, `う=0x4483`, `え=0x4484`, `お=0x4485`, `か=0x4486`）としてホストへ送信される。
