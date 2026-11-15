# レビューガイド: 新規利用者向けnative仕様

## 変更概要 / 目的
旧Node API・JS値・保存互換・初回移行を本体から外し、Rust型とIBMのwire/印字の意味を直接扱う。旧設定のコンバータは別programとし今回は作らない。全体rewriteの完了ではない。

## 重要ポイント
- `crates/base/src/sql.rs:6` と `log.rs:16`: offsetはUTF8 byte、要約はscalar数。不変contextと共有sinkで再入/旧sink Dropをlock外へ出す
- `crates/ebcdic/src/text.rs:6`: 保存はString、wire codecはraw unitを維持。819 identity、932/943は別のhash固定UCM数値表。最終APIで有効BMP63488scalarを2run検証し、表現不能surrogateを呼出件数に混ぜない
- `crates/scs/src/model.rs:7`, `decoder.rs:242`, `decoder.rs:377`: 意味本文と印字historyは別責務。公開rawはsemantic scalar、private grid/paintは物理column。旧glyphを消しても、後の重ねに必要な全historyは保持する。D11/D12参照
- `crates/server/src/lib.rs:178`, `crates/desktop/src/main.rs:63`, `web/index.html`: 旧空APIとVue markerを撤去し、所有URLのhealthと新画面を起動検証する。未知API/静的path/所有権/終了境界は維持

## 処理フロー
```mermaid
flowchart LR
  bytes[実wire / 印字byte] --> codec[変換 / 生unit]
  codec --> native[native String / char と物理metadata]
  native --> render[単一可視paint / semantic copy]
  web[repo所有web] --> health[同一process Rust server]
  health --> gui[Tauri / OS WebView]
```

## 検証と制限
Linux125/Windows124試験、各26compiled binaryのNodeなし再実行、両OS起動5/SCS4case85stepとWindows helper2を確認。crossと各task独立点検、最終aidev smokeも成功。Linux GUIは専用Xvfb、Windowsは実WebView2。詳細はtest-result.mdと各evidence。

実socket/完全Session/host認証/設定保存/hostserver/他端末/各frontend/配布は親計画で未完了。Mac実機/人のIME/OS clipboard/実紙PDF/長時間運転は未確認。旧source比較件数や空画面の成功を、これらの合格へ拡張しない。次はnative-screen-handoff.mdに従い、新規の画面設計から継続する。
