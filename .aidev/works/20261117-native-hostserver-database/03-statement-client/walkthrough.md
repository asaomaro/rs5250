# Native SQLクライアントのレビューガイド

## 範囲

認証済みのDatabase接続を消費して属性を交渉し、SQLの準備、Query／Change／Callの実行、行取得、複数結果と資源の明示解放を扱う。リモートの状態、応答の到着、SQLの完了、接続の閉鎖を個別に記録する。親設計と実装上の判定は [design.md](../design.md) と [decisions.md](decisions.md) を参照。

## 共有する所有と制約

- 操作が始まる前に入力・要求の長さ・資源の予約を検査する。貸し出す実行カウンターと操作の累積量は、短い借用を繰り返しても同じものを使う。送信を試みた後に状態が不明なら、会話を閉じて未確認の資源を再利用しない
- 診断と属性・列定義・行は同じ受信データを借りる。圧縮返信の展開は一度で、追加の所有者にも保持量を課金する。解析済みの診断は後段の上限・期限で失敗してもFailureに残る
- 行がある最終返信を保ち、通常EOFとカーソル閉鎖を区別する。先行結果の閉鎖と申告済み残数を確認してから次結果を開く
- 明示解放はカーソル、作成済みdescriptor、RPB、保存済み結果を順に処理し、確認済みの解放と未確認の資源を分ける。接続を消費するEndJobはローカル終了を報告する

```mermaid
flowchart TD
    A["認証済みDatabase接続"] --> B["属性交渉・台帳"]
    B --> C["RPB作成とprepare"]
    C --> D["入力検査と同一操作予算の予約"]
    D --> E["必要なdescriptor作成とSQL実行"]
    E --> F{"結果がある"}
    F -->|はい| G["有界fetch・終了状態"]
    G --> H["カーソル閉鎖"]
    H -->|申告残数あり| N["次結果を開く"]
    N --> G
    F -->|終了| I["statementと関連資源を明示解放"]
    H -->|終了| I
    I --> J["ローカル接続終了"]
    B -->|応答後の検証失敗| K["診断を保持して閉鎖"]
    E -->|応答後の検証失敗| K
    G -->|応答後の検証失敗| K
```

## コードの起点

| コード | 確認点 |
|---|---|
| `crates/hostserver/src/client/database/mod.rs:96` | 認証済み接続の消費、属性、作業・保持予算 |
| `crates/hostserver/src/client/database/exchange.rs:290` | 最後の期限検査と診断所有 |
| `crates/hostserver/src/client/database/statement.rs:54` | 作成応答からprepare、列とmarkerの所有 |
| `crates/hostserver/src/client/database/registry.rs:611` | 同一操作カウンター、未送信予約の回収境界 |
| `crates/hostserver/src/client/database/execute.rs:223` | 入力から全要求を事前に検査する入口 |
| `crates/hostserver/src/client/database/fetch.rs:129` | 行の予算、終端、次結果への遷移 |
| `crates/hostserver/src/client/database/cleanup.rs:157` | callerで破棄済みのtokenも含む明示解放 |
| `crates/hostserver/src/database/wire.rs:673` | 検証済み索引と受信データの共有 |

## 後続へ残る確認

04でLOCの登録・寿命・逐次変換、05でtransactionと取消、06と親で実ホスト照合を扱う。F2のカーソル閉鎖とdescriptor／保存結果削除への実機明示応答は未確認。GUIの入力とフォーカスの結果は [test-result.md](test-result.md) に記録した。
