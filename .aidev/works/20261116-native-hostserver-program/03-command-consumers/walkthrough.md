# レビューガイド: 定義・型付きCL・非program message queue

## 変更概要 / 目的

認証済みCommandClientの同じprogram ownerへ、bounded XML/CDML、定義の二段取得、型付きCL構築とsnapshot、QMHRCVM/RCVM0200を接続する。本子はparent T3。旧Node/JS/設定の互換入口、PCML、業務probe、HTTP/MCP/UI結線を追加しない。複数owner/consumerとguard/予算の交差があるため、このレビュー補助を作る。

## 重要ポイント

- rawの所有とtyped結果、host拒否/API拒否、再利用可否を分ける。typed失敗から要求をやり直さない
- XMLのrawとsemantic ownerを消費してCDML metadataを保持する。未知構造を保存できることとCL構築対応を分ける。構築で未知検証条件を黙って無視しない
- 取得のsize/fullは同じguard/絶対期限/累積Budget。capacity不足が確定した場合だけChangedDefinitionで、第三要求を自動作成しない。二段取得はatomic snapshotではなく、CHOICEPGMの無副作用も保証しない
- 接続内snapshotはRefresh既定/ReuseSnapshot明示。全business sendの共通factoryでinvalidateし、正常取得の最後だけ格納する。通常は最後の1件だけで、最大16件という上限を常時16件保持する機能へ読み替えない
- queueは全action一要求、Foreverでもlocal期限を維持する。partial/Data/Text/Help、CCSID、Remove keyの無効型を保持し、本文fallback/未返却availableの合成をしない。合法zeroが論理suffixへ跨ぐ場合だけreturned分を先課金して消去imageへ実体化する
- 元CL入力とcached元targetは応答待機前に解放する。Decimalも移譲元Vec capacityを同じ保持Budgetへ入れ、lenと保持容量を混同しない

## 処理フロー

```mermaid
flowchart TD
  A[明示native入力] --> B[能力・文字・構造・予算の事前検査]
  B --> C[単一OperationGuardと絶対期限]
  C --> D[共通factoryでcache無効化・counter bind・送信]
  D --> E[一つのterminalとraw decode]
  E --> F[typed解釈 / 同じBudget / 後置deadline]
  F --> G[raw + typed結果 + delivery + disposition]
  G --> H[Ready条件と最後の期限を満たす場合だけowner返却]
  C --> I[取消・期限・wire失敗はsocket drop / 自動再送無し]
```

定義のfresh取得だけはCの中でD/Eを2回行い、その後parse/build/任意CLを同じguardで扱う。cache hitだけの取得は送信せずNotSent。service/queueの単一typed完了判断は同じfinish_typed核を使う。

## 主要な変更箇所

| 所有元 | 読む理由 |
|---|---|
| `crates/hostserver/src/program/xml.rs:54` | raw/semantic ownerとcount-before-emit、XML禁止構造と予算 |
| `crates/hostserver/src/program/definition.rs:88` | CDML grammar、既知/未知metadataとtyped arena |
| `crates/hostserver/src/program/cl.rs:188` | 全体検査・count・emit、型/quote/括弧/strict textと未知条件拒否 |
| `crates/hostserver/src/program/definition_retrieval.rs:166` | 6引数/二段plan、両raw/returned領域とChangedDefinition |
| `crates/hostserver/src/program/message_queue.rs:546` | 9/10引数・固定37/target job CCSID・元output index0/8 |
| `crates/hostserver/src/client/command/definition.rs:298` | cache key/取得/parse/build/実行と元target寿命 |
| `crates/hostserver/src/client/command/queue.rs:44` | local期限と一要求のqueue consumer |
| `crates/hostserver/src/client/command.rs:559` | service/queue共通のtyped最終deadlineとguard返却 |
| `crates/hostserver/src/program/values.rs:112`、`crates/hostserver/src/secret.rs:24` | 元Decimal/Vecの保持容量を同じownerから参照するcrate-private経路 |

## リスク / 確認したい点

正式review R1の容量should1はT9で修正し、R2は解消と差分に絞って新規指摘0。taskcheckで直したT5元入力の1件と、rootがT8で見つけたcached元targetの寿命を正式reviewへ再計上しない。通算reviewはshould1、未解決0。

最終証拠はcapacity-t9.jsonとformal-r2-source-snapshot.json、test-result末尾R2。Linux/Windows pure179/client275、同30 compiled Node無し275、実文書例2本の外部checkが成功。formal testはその同一source結果を採用し、新workspace/SCS buildとLinux専用X11 smokeを実行した。再実行/OS/featureの件数を合算しない。

Sourceの実ACS/複数実機観測、pure/peer、native実機業務実行を区別する。native安全live/PCML/新probe/全workspace・Windows起動の親統合、OS IME/clipboard/実印刷/PDF/長時間運転、TLS/macOS、remote取消ackは未確認。本子の成功を親全体/製品完成へ昇格させない。詳細対応はverification/t8-boundaries.md、各判断はdecisions D1..D38。
