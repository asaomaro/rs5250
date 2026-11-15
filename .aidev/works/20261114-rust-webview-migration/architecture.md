# 構造設計: nativeコアと各提供形態

## 現行方針
2026-11-15ユーザー指示とdecisions D34に従う新規製品の構造。旧Node sidecar/Vue/TS API互換/設定移行は本体に持たない。比較時設計はGit履歴とreferenceに留める。

## アーキテクチャ概要
```mermaid
flowchart TB
  desktop[Tauri / OS WebView] --> server[Rust server library]
  cli[独立HTTP起動] --> server
  web[repo内web / 新native UI] --> server
  future[CLI / MCP / VS Code / 端末frontend 後続] --> server
  server --> protocols[TN5250 / hostserver / TN3270 / VT]
  protocols --> shared[base / ebcdic / scs]
```

図の全機能を実装済みとはしない。現在は起動基盤とbase/ebcdic/scs/TN pure wire。完全screen/Session、transport、hostserver、他端末、各frontendの結線はtasksの未完了項目。

## 所有と境界
- baseは共通語彙/共有ログsink、ebcdicは変換、scsは印字意味/HTMLを所有する。hostserver/tn5250/tn3270/vtは同位で相互依存しない
- serverは設定・認可・秘密・各sessionとI/Oを所有する。pure protocolにGUI/Nodeを持ち込まない
- desktopはWebView/windowと同一processのserverの寿命を所有する。UIには任意shellや秘密を公開しない
- web/は製品自身の静的資産。旧repoのdistを参照せず、通常build/testはNodeを起動しない
- 新規データ保存はnative schemaのみ。旧形式adapter/初回移行は設けず、必要なconverterは別プログラム

## 起動フロー
資産snapshot検証→loopback bind→所有URLの画面を表示→window終了→server停止。独立HTTPも同じRunningServerを使う。取消/失敗時の資産/HTTP/window寿命とsafe errorを検証し、別の稼働processへfallbackしない。

## 後続への申し送り
pure wire→新native screen/datastream→Session/transport/trace/printer→serverと各frontendを検証可能なworkへ分解する。設定/hostserver/他端末/配布の未完了も親tasksへ保持する。各workで原典・実機・native testを使い、旧TS型や旧APIの再現を完了条件にしない。macOSや未実施のOS操作は未確認と記録する。
