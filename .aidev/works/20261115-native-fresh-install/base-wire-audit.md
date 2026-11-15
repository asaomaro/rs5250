# base / TN wireのnative APIと依存棚卸し

## 調査範囲と位置付け

2026-11-15、現行Rustのsrc/tests/examplesとCargo manifestだけを読んだ内部調査。旧repo・ACS・外部資料・秘密・実機は読取/実行していない。requirementsの新規利用者向け方針に基づく提案であり、この文書でコードや工程stateは変更しない。ACS由来と書く箇所は現行Rustコメントの位置付けであり、独立に再確認した事実ではない。rootが原典を確認しdesignを決める。

旧Node公開APIや今回の試作Rust APIの互換維持は目的にしない。protocolのbyte配置・認証・特殊装置名・上限/秘匿/失敗原子性は維持する。旧snapshotへの全件一致とnative製品の正常性を同一視しない。

## base: SQL

現状は `crates/base/src/sql.rs:1`〜11、34、91〜115でUTF16へ変換して走査し、offsetをunit数で返す。125〜160は`i64`limit、JS slice相当の負添字、UTF16途中の切詰めを保持する。63の旧lookahead再走査も原版一致を理由にしたコメントである。

native API案:

```rust
pub struct SqlStatement {
    pub sql: String,
    pub byte_offset: usize,
}
pub fn split_sql_statements(text: &str) -> Vec<SqlStatement>;
pub fn summarize_sql(sql: &str) -> String;
pub fn summarize_sql_with_limit(sql: &str, max_chars: usize) -> String;
```

- offsetは原入力のUTF-8 byte位置。`text[byte_offset..]`が必ず文字境界から始まり、trim後の最初の文字を指す
- SQLは原文sliceから構成し、引用/コメント/ブロック内の区切りを誤分割しない。lexerの進行位置はUTF-8 byte indexとし、Unicode文字の途中へ移動しない
- 要約は`chars()`のUnicode scalar数で制限し、結果もString。grapheme/display幅ではないと明記する
- 提案する切詰め規則は、未超過ならそのまま、超過なら末尾のellipsisを含めてmax_chars以内。0は空、1はellipsis、2以上は先頭max_chars-1文字＋ellipsis。負limit入口は存在させない
- 空白圧縮/trimはnativeな`char::is_whitespace`/`str::trim`を候補とする。BOM/NEL等の扱いも新仕様として決め、旧ECMAScript集合を維持する理由にしない
- SQL引用やBEGIN等の意味を削除する提案ではない。lexerの意味は独立したSQL例で検証し、旧例外順/旧走査の実装手順は契約にしない

consumer調査: production RustからSQL APIを呼ぶ箇所は今回の全crate検索では見つからず、直接consumerは `crates/base/tests/contracts.rs:76`〜109のみ。76のsplit旧fixture比較、88のUTF16 summary比較、103/107のi64両極端期待をnative試験へ置換する。独立例は日本語/補助文字のbyte offset、引用中`;`、コメント/複文、空入力、limit0/1/exact/+1、結果の`chars().count()`上限・整形式を含める。

## base: ログと診断文字列

現状 `crates/base/src/log.rs:8`〜49は`Any`値の可変live map、55〜68はText/Utf16の二重入口、81〜125はcallごとにbindingsからbackendを作るfactory、137〜168はraw UTF16の公開メソッドを持つ。これらの旧JS identity/live参照維持を外し、任意opaque値をログcontextへ持ち込まない。

native API案（名称はdesignで確定）:

```rust
pub enum LogLevel { Debug, Info, Warn, Error }
pub struct LogContext { /* private immutable Arc<BTreeMap<String, String>> */ }
pub trait LogSink: Send + Sync {
    fn enabled(&self, level: LogLevel) -> bool;
    fn log(&self, level: LogLevel, context: &LogContext, message: &str);
}
pub struct Logger { /* immutable LogContext */ }
pub fn set_log_sink(sink: Arc<dyn LogSink>);
pub fn reset_log_sink();
pub fn child_log(context: LogContext) -> Logger;
// Logger::debug/info/warn/error(&self, message: &str)
```

context構築/子context追加は新しいsnapshotを作り、元contextを変更しない。`BindingValue`/Any/downcast/insert/remove/live snapshot、`LogMessage::Utf16`/to_utf16、*_utf16メソッド、factory APIを撤去する。通常messageは&strだけである。

shared sinkはbase内で一つとし、defaultは無出力/debug無効。既存loggerも同じ現sinkへ送る設計は単一sinkとして保てるが、bindingsからbackendをcallごとに再構築しない。sinkのArc取得・差替えは内部lock下、利用者callback/旧ArcのDropはlock解放後とする。sink実行/Dropの再入・並行呼出し・秘密非露出はnative側でも必要な安全要件である。既存handleへhot-swapを反映するかはこの提案では「共有sink」を採用する案であり、旧Promise/callback順の再現は契約にしない。

影響consumer/test:

| ファイル | 現在の役割 / 変更 |
|---|---|
| `crates/base/src/log.rs:199`以降 | 内部unitのlive binding/切替型を新APIへ変更 |
| `crates/base/tests/log_contracts.rs:7`、43、64、143、165、267、340 | 旧snapshot/UTF16/factory/呼出順再生をnative sink/context試験へ置換 |
| `crates/base/tests/support/log_probe.rs:6`、43、81、125 | mutable opaque bindingを使うlifetime helperを置換。再入/Drop/parallelの安全観点は新APIで残す |
| `crates/base/src/errors.rs:139`〜163 | raw UTF16 socket code/message helperを削除し、既存&str版（132〜153）に集約 |
| `crates/base/tests/support_contracts.rs:108`〜153 | 孤立unitと旧message全一致試験をnative &strの既知/未知code・cause・診断秘匿の試験へ置換 |

この調査でproduction Rustのbase logger/SQL/raw UTF16 socket helper consumerは見つからなかった。将来server/hostserverが使う新APIは後続で結線する。base共通ErrorCode/As400Errorそのものや単一sink所有を旧API名だけで削除する提案ではない。

## TN wire: plain retryとryu-js

削除対象は `crates/tn5250/src/telnet/device_name.rs:38`〜74のnext_device_name、82のplain_tries、93/113/122のretry_plain、225〜235のplain可否、283〜290の末尾数字/2追加retry。二桁以上の`=`等の特殊装置名展開と、uppercase/I-dot、明示entropy、採番/予算の原子性は別機能として残す。

native API案:

```rust
DeviceNameGenerator::new(pattern: Utf16, env: DeviceNameEnv, limits: WireLimits)
    -> Result<Self, WireError>;
DeviceNameGenerator::current(&self) -> Option<&[u16]>;
DeviceNameGenerator::next(&mut self) -> Result<Utf16, WireError>;
DeviceNameGenerator::can_retry(&self) -> Result<bool, WireError>;
```

固定名は展開した固定名を返し、can_retry=false。名前末尾へ2を足したり数字をf64で進めたりしない。特殊patternの既存採番/枯渇だけをretryとして扱う。引数と`TelnetOptions.retry_device_name`（options.rs:39付近）は削除し、constructor/private with_reserved_unitsのconsumerも合わせる。特殊名で使うcollision_randomの型/範囲はJS suffixと別の論点であり、rootのACS確認前に変更しない。

`crates/tn5250/src/telnet/environment.rs:409`〜410のu32 code page/charset文字列化は整数10進表記に置換する。二つのryu consumerがなくなれば `crates/tn5250/Cargo.toml:11`からryu-jsを削除できる。SCSは `crates/scs/src/text.rs:54`に独立consumerがあるため、workspace lockからryu-js全体を削除できると推測しない。

直接consumer/test:

- `crates/tn5250/src/telnet/options.rs`のgenerator構築/retry設定、`engine.rs:126`のcan_retry委譲
- `crates/tn5250/examples/wire_probe.rs:314`〜327のretry_device_name受付、443〜457のdevice retry受付を削除。unknown field拒否を新仕様として検証する
- `crates/tn5250/tests/device_contracts.rs:7`、67、205、266、297、371、386。旧plain suffix/改行/長桁/f64 digest部分を外し、特殊名・明示entropy・予算・原子性・固定名no retryを直接検証
- `crates/tn5250/tests/telnet_contracts.rs:61`、`environment_contracts.rs:123`の旧options/snapshot adapterを新APIへ置換。保存原版traceの集合を新APIへ無理に押し込まない

## TN wire: 認証・文字

`options.rs:20/80/85/117/160`〜175のLegacyCleartext公開/内部variant、password保持分岐を削除。`environment.rs:164`〜172のlegacy引数とcodepoint-head反復、421〜422のLegacy分岐、`text.rs:97`〜106のlow8_codepoint_headsを削除する。`text.rs:6`のcode_pointsも現在のproduction TN内で使うのは上記Legacy経路と同helperだけなので、撤去後に残consumerを再検索し、なければ削除できる。

AuthModeはNone/Substituteを残す。USERのJava trim→uppercase→unit数検査、全unit低8bit→ENV escape→SB FF二重化、FailedのVALUE付き空IBMSUBSPWと明示seed、opaque token/close/stash/dispatchは維持する。`trim_end_ascii_spaces`は現状Substituteのpassword有効性判定にも使われる（options.rs:124）ため、Legacy削除と一緒に消してはいけない。raw UTF16型自体も通常ACS field low8・codec・今後のscreenの内部表現に使うので、JS入口を削除する理由だけでStringへ一括変換しない。

直接consumer/test:

| ファイル | 影響 |
|---|---|
| `examples/wire_probe.rs:283`〜300 | legacy_cleartext受付を削除、None/Substituteのみ |
| `tests/environment_contracts.rs:71/416/500/756/1012` | Legacy専用期待と5 alias観測比較を撤去。通常USER/unitlow8/ENV escape/認証失敗試験は残す |
| `tests/telnet_contracts.rs:96/105` | 旧auth shape/Legacy adapterを撤去。token/lifetimeのnative直接試験へ |
| `tests/foundation.rs:5/183/213` | codepoint headsやそのbyte上限特例を撤去。全unit低8bit/Java trim/uppercaseと予算を残す |
| `tests/wire_probe_contracts.rs` | closed JSON schemaのLegacy/retry入力があれば拒否期待へ整理。全体予算/partial stdout無し/token/dispatchの安全性は維持 |

## TN wire: getter / reader / startup

### current-only装置名

`options.rs:283`〜289のengine_device_name fallback、`device_name.rs:210`のconfigured_patternを撤去し、engine.rs:122はPreparedOptions.device_nameへ委譲。生成前はNone、成功したDEVNAME評価後だけSome。拒否時は前のcurrentを保つ。`tests/telnet_contracts.rs:136`、`environment_contracts.rs:123`の旧snapshot期待を新意味へ変える。初期configured patternをgetterへ混ぜるためだけの旧trace補正/観測点維持は通常試験に残さない。

### atomic ByteReader::u16

`protocol/bytes.rs:60`〜64は高byteだけ消費して失敗する。native仕様は不足時offset不変とする。実装は先にborrowする2byteを検査し、成功時だけoffsetを2進める（例: bytes(2)→from_be_bytes）。wireのBE/EOF境界は維持し、旧(u8) error文字列/消費順一致は要求しない。

影響: `tests/protocol_contracts.rs:59`の原版reader再生、217付近のpartial EOF直接assert、同ファイルの原版operation件数固定。独立試験は0byte/1byte不足でoffset不変、2byteexact/連続成功、bytes/skipも拒否不変、overflowに分ける。正常GDS/codec/engine byte契約を削除しない。

### startupの列挙順

`telnet/startup.rs:64`〜109のKNOWNはJS numeric-first orderを保存している。code集合とlookup/成功集合は残し、順序を契約にしない。入力codeは既存ASCII4文字として比較可能で、全コードの列挙自体が必要ならunorderedな集合内容だけを保証するAPIへする。codesの型をstrへ変えるかは生wire/CP037との境界をdesignで選ぶ。

`tests/startup_nvt_contracts.rs:99`の順序一致を集合内容/重複無し/成功集合/未知codeに変更する。parseのCP037/byte位置/raw trailing00/40 trim、NVT signed cursor/geometry/table/失敗原子性は旧列挙順と別なので維持する。

## 通常試験と保存比較の分離

旧fixturesやsource分類の件数、JS tag roundtrip、旧message完全一致は新native仕様の合格条件にしない。歴史資料として保存する場合もreference内の明示作業に限定する。通常tests/supportのtagged reader/旧shape adapter/Promise観測点再現はconsumer撤去後に削除できる範囲を再確認する。

旧fixtureに同時に含まれている正常wire/ACS byteの意味は捨てず、新APIへ明示した独立期待値で移す。特にengine_safety.rsの閉鎖/foreign stale token/二連auth/所有byte/各予算/dispatchとNVT/GDSの境界試験を、literal original replay廃止と一緒に失わない。

変更時の検証は新API unit＋meaningful mutation後byte復旧、explicit examples build後all-targets test、clippy/fmt、通常依存tree、compiled Nodeなし、両OS/native既存smokeを対象にする。本調査ではコード変更・試験実行・原典比較は行っていない。
