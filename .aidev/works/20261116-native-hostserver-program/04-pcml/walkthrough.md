# レビューガイド: native PCML

## 変更概要 / 目的

旧 Node／Java の値や可変オブジェクトを再現せず、新しい native 値で PCML を検査・準備・実行・解釈できるようにした。親の5分割のうち本子は PCML の単独 slice であり、安全な native 実機と最終の上位公開は子05／親統合へ残す。

## 処理フロー

```mermaid
flowchart TD
  XML[所有UTF8と共通XML予算] --> Schema[typed PCML schema]
  Schema --> Graph[identityと参照を解決したgraph]
  Graph --> Inputs[同じprogramのnative InputValues]
  Inputs --> Prepare[能力と現在予算でprepare]
  Prepare --> Frame[既存program又はservice要求]
  Prepare --> Plan[借用schemaと必要な整数snapshot]
  Frame --> Guard[同じ認証済み会話のguard]
  Guard --> Raw[元のraw terminalを所有]
  Raw --> Typed[parseorderで検査し全出力を一括公開]
  Plan --> Typed
  Typed --> Deadline[最後の絶対期限検査]
  Deadline --> Result[rawとtyped結果とdispositionを分離]
```

## 重要ポイント

- parse／compile は入力の所有元を一つに保ち、optional な名前・usage を捏造しない。compile が静的 scope／型／struct と数値・配列文脈の循環を閉じ、実行時の名前探索へ残さない
- 値は同じ graph／program の identity に属する。保持 capacity と新しい領域は先課金し、client が caller の構築 Budget を信用せず再 admission する。未 poll と送信開始後の future 破棄を区別する
- 入力は逐次 layout、返却は parseorder／offset／祖先基準。共通 numeric kernel を使うが方向の違いを消さない。返却整数は解析順に更新し、未来値を先読みしない
- 全出力成功前に部分 typed tree を公開しない。raw、要求容量、宣言長、実展開長は独立に残す。typed 拒否は raw を失わず、送信前 Input や自動再送へ戻さない
- 同じ guard／絶対期限／累積 Budget を raw→typed→Ready 復帰まで継続する。単独 typed pure decode に fresh Budget を与えた場合、過去の raw 保持量まで制限したとは扱わない
- Source が count timestamp 更新で既知値を捨てる挙動は、複数の独自観測に基づく情報損失例外 D36。native は解析時点の値を固定し、現在 count の境界検査を保持する。Java の getter／cache 互換層は作らない

## 主な入口

- `crates/hostserver/src/program/pcml/parse.rs:112` — bounded grammar と元 UTF8 owner
- `crates/hostserver/src/program/pcml/compile.rs:145` — 解決済み identity／参照／依存 graph
- `crates/hostserver/src/program/pcml/value.rs:37` — native 入力／原子的な出力と strict scalar codec
- `crates/hostserver/src/program/pcml/layout.rs:140` — prepare、共通寸法核、返却解釈
- `crates/hostserver/src/client/command/pcml.rs:41` — 同じ会話への execute_pcml
- `crates/hostserver/examples/pcml_native.rs:18`、`docs/reference/native-pcml.md:1` — 実行できる純粋例と公開契約

## 確認済みと留保

T1〜7の個別検証・独立点検・ローカルコミット、coding cross、正式testを区別して記録した。最終固定コードの両OS pure305／client415／同compiled Node無し415、両featureの例main、空target build、Linux専用X11 smoke3本が成功した。各taskのSource数値と意味ある変異はverificationへ残し、互いに重なる試験数を合算しない。

実機、Windows GUI、macOS、実 OS send-stall、上位認可、OS IME／clipboard／実印刷／PDF、remote取消ack、同期CPU即時中断、caller／依存／OS等の全コピー消去、OOM回復はこの子の成功へ含めない。正式reviewの結果はreview.md、次の検証責務はtest-result.mdの未検証の穴を参照する。
