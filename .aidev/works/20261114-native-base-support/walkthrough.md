# レビューガイド: base共有機能

## 変更概要 / 目的
後続libraryが使う装置属性・TCP値検証・socket説明・証跡フォント・ログ出口をRust baseへ追加した。runtime依存0とNodeなし試験を維持する。

## 重要ポイント
`log.rs:83` のfactoryは一つだけ。child生成時には保持せず、`with_logger`が各callでArcを一度snapshotする。callbackと旧値Dropはguard外で、再入してsinkを切替えても進行中callは旧backendで完了する。bindingsのcloneはmap共有、snapshotはArc対応の固定で深い値の凍結ではない。messageはstr/raw UTF16の借用で孤立unitを壊さない。背景はdecisions D2/D4/D5。

## 処理フロー
```mermaid
sequenceDiagram
  participant C as ChildLogger
  participant F as 単一factory cell
  participant S as 注入factory/backend
  C->>F: guard内でArc clone
  F-->>C: guard解放・snapshot
  C->>S: factory(bindings)を1回
  Note over S: set/resetや別logへ再入可能
  S-->>C: backend Arc
  C->>S: level/queryを1回
```

## 主要な変更箇所
- `crates/base/src/log.rs:18` — 任意型mapのguard外旧値返却とlive共有
- `crates/base/src/log.rs:118` — snapshotからcallbackまでの寿命
- `crates/base/src/errors.rs:131` — str/rawが同じsocket表を使う
- `crates/base/src/tcp_keepalive.rs:63` — 有限値/範囲/秒単位と拒否優先
- `crates/base/tests/log_contracts.rs:165` — 原版52操作/70events比較
- `crates/base/tests/log_contracts.rs:313` — 期限付きchildと終了時回収

## リスク / 確認したい点
JS identity/FFI、アプリ監査、実socket設定/端末結線、全Node排除、legacy ACS UI/macOSは後続。両OS100件の合格はfixture行数・子probeの水増しを含めない。全体T9はSCSが残る。
