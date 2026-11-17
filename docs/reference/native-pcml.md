# Native PCML

`ts5250_hostserver::program::pcml` は UTF8 の PCML を bounded な native schema、解決済み graph、入力値、要求 plan、返却値へ変換します。pure 層には socket がなく、既存の認証済み接続から実行する入口は任意 `client` feature の `CommandClient::execute_pcml` です。Node.js、Java、ACS は製品・通常試験の実行に必要ありません。旧 Node API／設定／JS 値の互換層や初回移行はありません。

## 利用の順序

1. 明示した UTF8 bytes を `SecretBytes` に移し、同じ `Budget` で `Document::parse` → `PcmlSchema::parse` → `CompiledSchema::compile` を呼びます。ファイルや classpath、外部 DTD、ネットワークを探索しません
2. 選んだ `CompiledProgram` とその graph の node を使い、`InputValue::scalar`／`structure`／`array`／`from_init` から `InputValues::new` を構築します。別の schema／program の値を流用しません。program view は所有移動するので、必要なら graph から取り直します
3. pure 利用は `pcml::prepare(program, inputs, capabilities, messages, &mut budget)` です。`PreparedPcml::into_parts` は返却 plan と既存の bindable frame を所有移動で分けます。通常 client では `execute_pcml(program, inputs, messages).await` に任せ、手動の相関番号や新しい socket を渡しません
4. client の返却は `PcmlOperationReply` です。会話の `disposition()` と、`reply().value_result()` の型解釈、元の `reply().reply()`／`service_reply()` を別々に扱います

[コンパイル可能な Rust 利用例](../../crates/hostserver/examples/pcml_native.rs) は fictional target の入力を作り、純粋な要求準備だけを実行します。`client` feature では既存接続を受ける `execute_sample` も型検査されますが、main は呼びません。実ホストでの成功や無副作用を示す例ではありません。

```sh
cargo run -p ts5250-hostserver --example pcml_native --offline --locked
cargo build -p ts5250-hostserver --features client --example pcml_native --offline --locked
```

この例は `.aidev/config.yml` の smokeCommands にも含まれます。`aidev smoke` の前に `cargo build -p ts5250-hostserver --example pcml_native --offline --locked` で実行ファイルを生成します。全体の起動確認の事前 build は `AGENTS.md` を参照してください。

main の出力は `prepared`、引数数、frame byte 数、`network:false` だけです。能力値はこの純粋な例の合成値です。実 client は認証 VRM／属性交換の能力を使い、呼出しごとの現在上限で入力の保持 capacity を再検査します。

## 対応範囲

| 項目 | native 契約 |
|---|---|
| 文書 | PCML 1.0／2.0／3.0／4.0、pcml／program／struct／data |
| 値 | char、int、packed、zoned、float、byte、struct。既存 strict codec／Value／Decimal を使う |
| 数値 | int の幅と signed／unsigned、float の IEEE bit 列、PCML decimal 最大31桁。一般 Value の63桁と区別する |
| 構造 | struct 参照、相対数値参照、配列、count／length／CCSID／outputsize、usage 継承、VRM、parseorder |
| 返却配置 | offset／offsetfrom、祖先基準、前進 skip、動的寸法、RLE／logical zero、明示 trim |
| service | entrypoint／returnvalue／epccsid、passby、既存 QZRUCLSP ABI。VRM 除外前の宣言直接子は7まで |
| 明示未対応 | date／time／timestamp／varchar、XPCML／RFML、bidi、OS timezone、threadsafe=true／on-thread、chartype twobyte、未知 version／attribute／namespace |

対応外を黙って捨てません。未対応や入力に必要な未解決寸法は通信前に拒否します。用途が全祖先で省略された場合は inputoutput を補完せず、prepare で Unsupported にします。literal count=0 は scalar、参照結果の count=0 は空配列です。length=0 と、出力／入出力の総容量0は Unsupported です。Source の32byte補完を導入しません。char は宣言幅へ strict に変換し、trim は明示 none／right／left／both の場合だけ適用します。未指定の padding は保持します。

compile は ID／重複／scope／参照先型／struct と数値依存の循環／配列文脈／parseorder 直接子を検査し、実行時の名前探索へ残しません。struct 定義の子を instance 化し、定義 header の属性を alias へ勝手に継承しません。VRM は祖先との積集合です。除外した node の既定出力予約容量への影響と、実際に入力／結果を処理する node は区別します。

## 入力、返却、失敗

入力は exact な native 値です。文字列から数値への JS coercion、暗黙の trim／uppercase／切詰め／丸めを行いません。値の identity、shape、配列文脈、保持 capacity、node／depth／累積作業量を先に検査します。`InputValues` が持つ値は prepare で消費・消去し、応答待機の間に保持しません。返却 plan が借用する immutable schema と、寸法評価に必要な消去所有の整数 snapshot は残ります。

入力 layout は逐次で、返却 offset は適用しません。返却は指定 parseorder の順序・重複・subset を保持し、解析済み整数だけを更新して後続の寸法に使います。未来の返却整数を先読みしません。offset は current を巻き戻さず、scalar array は各要素、container は自身の配列 index を加える前に一度評価します。負の参照 offset は scalar で拒否し、container では skip 無しです。signed32 外を切り詰めません。明示 ancestor の active entry が無ければ拒否し、default 直親の entry が無ければ absolute0 とします。

全出力の検査に成功した後だけ `OutputValues` を公開します。`roots()` は実際に解析した直接出力、`get(&node, indices)` は同じ schema／program の node と配列文脈を指定する明示 borrow です。parseorder で省略した出力は absent のままです。`node_count()` は synthetic program root を含み、出力引数数ではありません。raw の要求容量／宣言長／実展開長と typed scalar 幅は別です。使わなかった末尾も元 raw に残ります。

| 結果 | 意味 |
|---|---|
| `OperationError::Input` | 送信前の能力／値／予算等の拒否。期限超過は別の Conversation となる |
| `OperationError::Conversation` | I/O／frame／相関／期限等の失敗。phase は Pcml、delivery は実際の境界を保持し、接続を閉じる |
| `value_result() == Ok(None)` | host RC／service API の拒否により typed 出力がない。元の raw／service 状態を確認する |
| `value_result() == Err(..)` | 受信後の typed 解釈の拒否。元 raw は残り、送信前 Input へ戻さない |
| `value_result() == Ok(Some(..))` | 全 typed 出力の解釈成功。host の業務成功や副作用の全完了とは別 |

service API の拒否、business integer／errno、通常 program RC、接続再利用可否を一つの bool にまとめません。`ReplyReceived` でも disposition が Closed の場合があります。型の拒否だけなら既知の健全な会話を再利用できます。自動再送・別 socket・後片付け要求を作りません。

## 予算、期限、消去の境界

`ProgramLimits`／`Budget` は[一般の native 値](native-program-values.md)と共通です。PCML init の反復走査には `PcmlInitBytes`、配列・参照・展開の作業量には共通の累積上限を使います。client は一つの操作 Budget を入力再 admission → prepare → raw decode → typed decode まで継続し、解放後の返金や段階ごとの reset をしません。pure caller も raw decoder から同じ Budget を引き継ぎます。既に所有した raw を別の fresh Budget で typed decode した場合、その新予算が制限するのは追加 typed 処理であり、過去の raw 保持量を遡って保証しません。

client は prepare 前から最終 Ready 復帰まで一つの絶対期限を使います。同期 CPU 処理を即時中断する保証はありませんが、遅れて完成した結果を期限後に Ready へ戻しません。未 poll future の破棄は入力を消去し、まだ開始していない会話は維持します。送信開始後の取消／timeout は guard と socket を落とし、remote の実行完了は不明のままです。定義 cache は実 business send 直前に共通経路で無効化し、送信しない preflight 拒否では消去しません。

可変長の schema／値／frame／snapshot は所有範囲で消去し、Debug／Display／error は本文や名前を出しません。明示 borrow で取り出した内容の公開は caller の責任です。caller／依存内部／allocator／OS／register の全コピー消去、OOM abort の回復、上位 HTTP／MCP／設定／UI の認可はこの API の保証ではありません。

## 原典、検証、後続

根拠は work `20261116-native-hostserver-program` の research と子 `04-pcml` の decisions／verification です。root が ACS／Source を直読し、vendor のコード・コメント・XML／DTD は取り込みません。Source の lazy getter は後の寸法更新で以前の値を失い、同じ count の再返却でも既知の配列整数を消すことを独自入力・複数 JVM で観測しました（子 D36）。native は情報損失の例外として各解析時点の値／寸法を検査・固定し、既知入力と実際に返った最新整数を現在の count 境界で保持します。Java の可変 getter／cache の互換層を作りません。

Linux／Windows の pure／合成 peer と compiled Node なし実行、数値 Source 条件、退行反証はそれぞれ範囲を分けて記録します。これらを native 実ホスト、GUI、実 OS send-stall、macOS の合格へ広げません。閉じたcompiled業務probeとNode不要harnessは[programの検証手順](native-hostserver-program.md)にあります。安全なnative実機と全consumerの結合は親統合、HTTP／MCP／UI／設定への公開は後続です。既存 `hostserver_client_probe` は Phase::Pcml の固定分類を扱いますが、任意 PCML／値を受ける stdin operation はまだありません。一般 Rust API の副作用を上位の認可と混同しないでください。
