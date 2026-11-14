# base共有機能の互換範囲

`20261114-native-base-support` は既存pure baseに残っていた装置属性・keepalive値検証・socket説明・証跡フォント・共有ログを追加します。I/Oを持たず、runtime dependencyは0です。保存契約の再採取と範囲は [contracts/base-support](../../contracts/base-support/README.md)、設計判断は [work decisions](../../.aidev/works/20261114-native-base-support/decisions.md) にあります。

## Rust API

- `device_env::device_env_for` は8CCSIDと930の変種を値で返し、未知はNone。codec aliasへ統合せず、5035/931のJEBと939のJPBを区別します
- `tcp_keepalive::tcp_keep_alive_args` はOption<f64>を受け、未指定を既定60000/1000/10にし、時間1000〜32767000msの1000倍数、count1〜127を検証します。NaN/Inf/負0/小数も丸めず拒否し、時間を先に検証します。結果の整数値はgetter経由です。実socketへの適用はtransportの後続作業です
- `errors::describe_socket_error` / `with_socket_hint` と各`_utf16`版は同じ8code表を完全一致で照合します。未知へ説明を足さず、既知時も元messageを保持します。UTF16版は孤立unitを置換しません
- `evidence_fonts` は7候補のid/label/stackと未知選択のindex0を提供します。実フォント検出やUIを変更しません
- `log::child_log` / `LOG` は一つのfactory cellを共有します。`set_log_sink` / `reset_log_sink` は取得済みhandleにも次callから反映され、各level/queryでfactoryを一度だけ呼びます。既定は無出力/debug=falseで、debug自身にenable判定を追加しません

`LogBindings` はArc/RwLock内のmapを共有するhandleです。typed insert/get/removeとsnapshotを提供し、値はArc<dyn Any+Send+Sync>で保持します。非Clone型やnested/shared型も文字列化せずに格納できます。insert/removeは旧Arcを返し、利用側が保持すればDropも遅れます。snapshotはmapとArcの組だけを固定し、opaque値内部を深く凍結しません。keyはRust Stringです。

`CoreLogger` のmessageは借用`LogMessage::Text`または`Utf16`で、`to_utf16`は全unitを返します。raw sliceはCow::Borrowedです。sinkが保存する場合は所有値へ変換してください。inherentのstr/UTF16 methodも同じtrait経路を使います。

factoryとbackendのcallback、旧factory/旧bindingのDropは内部guard外で実行します。開始済みcallはsnapshotした旧factoryで完了し、次callは新factoryを観測します。callback panicは伝播し、private lockのpoisonは回復します。利用側sinkのI/O・flush・監査寿命は利用側の責務です。アプリ自身の監査ログはbaseのno-opに依存させません。

## 原版との差と未完了

Rustの値型はJSの共有object identityや動的containerの挙動を表しません。device identity14、keepalive宣言外25、socket null code7、JS例外identityは原版観測として保存し、Rust実行互換と数えません。JSプロパティ・任意型・非整形式key等の外部提供形態/FFIは親T13で扱います。原版同期再入とRust thread/Drop/panic保証も区別します。

ACSの装置値はCodePageとECLSession/NVT5250の合成2経路で確認しました。legacy5026/5035/931を有効ACS UI設定として照合した結果ではありません。実host接続や全端末属性、SCS/端末/hostserverへの結線、アプリ監査、フロントエンドbuild/testのNode排除、macOS実機は未確認・未完了です。両OSの最終結果は [test-result](../../.aidev/works/20261114-native-base-support/test-result.md) に記録します。
