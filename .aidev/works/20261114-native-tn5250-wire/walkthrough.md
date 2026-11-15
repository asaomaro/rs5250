# レビューガイド: TN5250 pure wire

## 変更概要 / 目的
Nodeなしでtelnet受信断片からordered送信・NVT・完全recordを得る境界を作る。表示/プリンターの完全Sessionは後続で同じengineを利用する。

## 重要ポイント
- [decisions.md](decisions.md) D2/D6: ACS由来のduplexとSB、record下降時の完全GDS全体検査。情報欠落の例外は別の実測根拠を持つ
- D3/D5/D26: event所有をcallerへ渡す。close後に既存batchを取り消せないのでcallerはdispatchを止める
- D4/D22/D25: 認証crypto/seed生成はcaller所有。UTF16の低byte化とENV escapeと最終IAC escapeを区別し、FailedはVALUE付き空値
- D28/D29: 検証JSONを製品APIと切り離し、入力/操作/全出力を制限。typed errorとschema拒否も別結果
- D32/D33: native検証の測定基準とWindows初期入力を修正。製品位置や既存focus/trusted条件は変えない

## 処理フロー
```mermaid
flowchart TD
  A[caller: 受信断片] --> B[feed: call予算と受信状態]
  B --> C[所有Send / Record / NvtText]
  B --> D[AuthRequest: opaque token]
  D --> E[caller: seedと秘密計算]
  E --> F[complete_auth: identityとgeneration検査]
  F --> G[IS応答の後stash再生]
  G --> C
  B --> H[致命的失敗: 閉鎖と保持解放]
  C --> I[caller: 順番にdispatch]
  I --> J[送信失敗/切断: 残batch破棄とclose]
```

## 主要な変更箇所
- `crates/tn5250/src/telnet/engine.rs:185` — 失敗callの部分eventを返さないfeed/complete境界
- `crates/tn5250/src/telnet/options.rs:195` — 設定予算と認証入力の正規化/保持
- `crates/tn5250/src/telnet/environment.rs:273` — ordered ENVとproviderの遅延評価
- `crates/tn5250/examples/wire_probe.rs:808` — bounded jobs dispatch、全結果成功後だけstdout
- `scripts/scs-html-native-probe.js:64` — 丸め済み1ch乗算を避ける直接Nch測定
- `scripts/scs-html-native.ps1:482` — 所有guard付き初期native入力とcursor lease

## リスク / 確認したい点
[test-result.md](test-result.md)に302項目と過去失敗の生出力を保存。実機比較は同一受信のpure replayで、Rust直接TCP/ログインではない。macOS実機/完全session/UI/OS印刷/IME等は未検証。Windows入力では利用者の介入時にcursorを復元しない。外部adapterは閉鎖後のbatch破棄を実装する必要がある。
