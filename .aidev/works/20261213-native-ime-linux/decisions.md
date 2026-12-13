# Decisions: 20261213-native-ime-linux

## D1: 独立 `dbus-run-session` 上の `fcitx5` + `mozc` と既存 Vue UI（`ui/dist/`）で実 OS IME を検証する
- **判断**: `scripts/ime-linux-smoke.py` は利用者の通常デスクトップ（`:0`）へ干渉しないよう `Xvfb :98` 上の独立 `dbus-run-session` で `fcitx5`（`mozc`）を起動し、未改造の `target/debug/ts5250-desktop --web-root ui/dist` に対して X11/Xtst 実打鍵を行う。
- **理由**: 疑似的な JS `CompositionEvent` 合成ではなく、実 OS の GTK3 IM モジュール（`GTK_IM_MODULE=fcitx`）＋`mozc` 変換エンジン＋既存 Vue `ScreenGrid.vue`＋Rust `ts5250-server`/`ts5250-tn5250` の全経路を CCSID 939 バイナリ到達まで一気通貫で検証するため。

## D2: Linux WebKitGTK 4.1 (`wry`) + `fcitx5-mozc` で判明した既存 Vue `ScreenGrid.vue` の 4 件の IME 欠陥を最小修正する
- **判断**: 既存 Vue UI（`ui/src/components/ScreenGrid.vue`）をそのまま維持しつつ、実 OS IME 検証で露呈した以下 4 箇所のみ最小修正し `ui/dist/` を `bun build.ts`（`vue-tsc` 型検査含む）で再生成した。
  1. 行跨ぎスライスの狭い `:maxlength`（例: 5 桁）が未確定ローマ字・確定文字列を切り捨てる問題 → `onCompositionStart` で一時的に `maxlength` 属性を外し `onCompositionEnd` で復元する（バイト容量・行跨ぎは `commitInto` が一元管理）。
  2. WebKitGTK + `fcitx5` で `compositionstart` 時の `el.value` 書換後に元のパディング空白が `el.value` に残る問題 → `onCompositionEnd` で W3C `CompositionEvent.data` を優先取得する。
  3. `wry`/WebKitGTK + `fcitx5` で単文節確定時に `compositionstart` を経由せず `compositionend` のみ届く経路があり、前回の `composeStart`（既定 `0`）を引きずってカーソル先頭へ誤挿入・誤上書きされる問題 → `composeStarted` フラグで検出し未経由時は現在の `edit.cursor` と選択削除を起点にする。
  4. `compositionstart` 欠落経路では `compositionend` 時点で WebKit が既にネイティブ選択を畳んでいる問題 → `onSelectionChange` でアクティブ入力欄の論理選択範囲を読み取り専用で退避（`pendingComposeRange`）し、`compositionend` で確定文字がある場合のみ置換削除する。
- **理由**: 再発明を一切行わず既存 Vue 編集規則（`oFieldCells`/`commitInto`/`deleteSelection`）をそのまま活かし、Linux 実機 WebKitGTK + `fcitx5` 環境でも仕様通りに動作させるため。
