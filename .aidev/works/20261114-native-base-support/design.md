# 仕様: baseの共有ログ・設定・診断

## 概要
既存ts5250-baseにlog/device_env/tcp_keepalive/evidence_fontsとsocketヒントを追加する。純粋な設定処理と、I/Oを選ばない共有loggerの差込みを分ける。runtime dependencyは追加しない。loggerのcallback/Drop/共有状態の寿命は次のarchitecture工程で具体化する。

## 設計方針
原版の遅延factory、live bindings、数値・既定と拒否を保持する。アプリの監査loggerをbaseへ移さない。Rustの値型・thread安全・panicは新しく定める境界であり、JS object identity/任意containerを全面再現したとはしない。

## 対象範囲
crates/baseの既存lib/errorsと新規module/tests、contracts/base-support、reference/base-support-oracle、README/親T9/工程記録。元のbase fixtureと既存純粋処理、ebcdic、server/desktopの提供面を変更しない。

## 依拠する既存の事実
- research F1/F2/A2: device-env8種、930だけの変種、939と5035/931のKBD差、未知と原版参照特性
- F3: CodePageとNVTの2経路、1399 raw65535→32000、acs-evidenceの設定と未確認
- F4/A3: keepaliveの数値/既定/優先/messageとJS宣言外container、非finiteのtag要件
- F5/F6/A4,A5: socket8コード/6説明、7フォントと既定
- F7〜F9/A1: 呼出しごとfactory1回/live bindings/no-op/例外とアプリlogger独立。実利用が文字列でも公開Recordは広い
- F10/F11/A6: RwLock/Any公式APIとscratchでの共有/再入/旧Dropの実現性。callback寿命の構造設計が必要

## インターフェース / データ構造
### Pure設定と説明
- `device_env::DeviceEnv { kbd_type: &'static str, code_page: u32, char_set: u32 }` とKatakanaVariant enum。`device_env_for(u32,Option<KatakanaVariant>)->Option<DeviceEnv>` は値を返す。原版の共有objectを外から改変する特性は提供しない。8種の値と930だけの差替えを保持し、codec aliasへ統合しない
- `tcp_keepalive::TcpKeepAliveOptions` は3 fieldのOption<f64>。Noneを既定とし、NaN/Inf/負0/小数を数値として検証できる。`tcp_keep_alive_args(options)->Result<TcpKeepAliveArgs,KeepAliveError>`。結果はprivateなbool/u32/u32/u8とgetter（enabled/initial_delay_ms/interval_ms/count）、TCP_KEEPALIVE_DEFAULTSを持つ。時間は1000〜32767000msの1000倍数、count1〜127。時間を先に検証してから安全な整数型へ変換し、丸めない。Time/CountエラーのDisplayは原版の完全な日本語messageを保持。実socketへ適用しない
- `errors::describe_socket_error(Option<&str>)->Option<&'static str>` と `with_socket_hint(&str,Option<&str>)->String`。加えて `describe_socket_error_utf16(Option<&[u16]>)->Option<&'static str>` と `with_socket_hint_utf16(&[u16],Option<&[u16]>)->Vec<u16>` を提供する。コード/説明は同じ静的表を参照し完全一致だけを使う。既知なら元message + " — " + hint、未知は元message。UTF16入口は孤立unitもそのまま保持し、Stringへのlossy化をしない。既存ErrorCode/As400Errorの型と既存契約は変更しない
- `evidence_fonts::EvidenceFont { id,label,stack: &'static str }`、STD_MONO_STACK、EVIDENCE_FONTS7件、`evidence_font_index(Option<&str>)->usize`。候補順/文字列を原版と比較し、未知は0。検出/ネット参照をしない

### 共有logger
- `log::LogMessage<'a>` はText(&'a str)/Utf16(&'a [u16])の借用enumで、`to_utf16()->Cow<[u16]>` は完全なunit列を返す。暗黙のlossy文字列化やDisplayは提供しない。`CoreLogger: Send+Sync` traitのdebug/info/warn/errorはLogMessageを受け、is_debug_enabled()->boolを持つ。`ChildLogger`はbindingsだけを所有し、inherentには各level(&str)と各level_utf16(&[u16])、is_debug_enabledを持つ。いずれも同じtrait経路へ渡し、現在factoryを一度だけsnapshot、factoryを一度呼んで返されたloggerの当該methodを呼ぶ。debug method自身でenable判定を追加しない。文字表現はcall期間だけ借用し、sinkが保存するときはunit等を所有する
- `LoggerFactory` はFn(&LogBindings)->Arc<dyn CoreLogger> + Send+Sync+'static。`set_log_sink(Arc<LoggerFactory>)` とreset_log_sink()。base moduleにprivateなRwLock<Option<Arc<LoggerFactory>>>を一つ置く。Noneは無出力/debug=false。`LOG` はLazyLock<ChildLogger>の空bindingsで、同じcellを参照する
- `child_log(LogBindings)->ChildLogger` は生成時factoryを呼ばない。取り出したChildLogger/cloneはsinkを保持せず、以後の切替/resetを各呼出し時点で観測する
- `LogBindings` はclone可能なlive共有handle。内部はArc<RwLock<BTreeMap<String,BindingValue>>>、BindingValue=Arc<dyn Any+Send+Sync>。typed insert/get、remove、snapshotを提供する。getは安全なArc downcastで型不一致ならNone。snapshotはArc値のmapを返す。cloneは同じmapを共有し、値を文字列/JSONに強制しない。利用側はString/nested型/共有オブジェクト等を明示したRust型で保持できる。fixtureのJSON値はtestのdev serde_json型として挿入する
- callback、型付きvalueのDrop、交換済みfactoryのDropを内部lock保持中に実行しない。get/snapshotはArcをcloneしてguardを解放し、insert/remove/交換はold値をguard外へ持ち出す。キー変換/新Arcの作成もlock前に行う
- factory/メソッドのpanicを黙って捕捉しない。callbackをlock外で実行するのでそのpanicは内部lockをpoisonしない。内部guard取得はpoison時に中身を回復し、診断の無言消失へ倒さない。unsafeを使わない
- thread安全はfactory snapshotの時点を基準にする。開始済みcallは古いfactory/loggerで完了しうる。複数fieldを同時に読む必要がある利用側はbindings.snapshotを使う。注入sinkのI/O先/flushとアプリ監査は利用側の責務で、baseはstdout/stderrへ自動出力しない

## 契約の採取
`node reference/base-support-oracle/generate.mjs <source-root> <NEW output-dir>` を旧版参照環境で明示実行する。原版外の新規先限定、親は既存、既存先への上書き拒否。対象src/dist/declaration/packageの相対path/SHAと原版commit/Node版を記録し、環境の秘密を原版へ継承しない。pure moduleだけを使い、アプリやホスト接続を起動しない。成功したsnapshotを2回比較して `contracts/base-support/fixtures.json` へ反映する。

fixtureはdevice全既知/未知×変種、font全候補/選択、socket既知未知×message、keepalive既定/全境界/NaN/Inf/負0/小数を含む。数値/undefined/null/string/bool/containerはtag付き入力を復元して原版へ渡し、JSON.stringifyで非finiteをnullへ変えない。Rust typed APIで扱うnumber-field/既定と、JS宣言外container/fieldをscopeで分けて保存する。後者はFFI/公開TS提供形態の親T13へ残し、Rust関数の実行成功として数えない。

文字列入力/出力（message、code、bindings内string）はUTF16 unit配列またはtagged値で保存し、非整形式unitをJSON文字列へ埋めない。logは合成bindingsとcreate/set/emit/query/mutate/resetの操作列とfactory/method event・結果を保存する。生成時0回、呼出し毎1回、取得済みchild/全level、live変更、空bindings、resetを原版で観測する。孤立上位/下位・補助対・混合messageも全level/各hint経路で比較する。例外/同期再入も原版事実として保持する。Rustでは同じ操作をdev serde_json値で再生し、任意Rust値のArc identity/共有変更も別試験で確かめる。

## 振る舞いの詳細 / 異常系
logger callbackの再入/旧Drop/複数thread/panic後の利用はRust専用の受け入れ試験で検証する。deadlockのprobeはcompiled試験を子プロセスとして起動し、有限deadlineで失敗・回収できるようにする。helperだけの偽のpassed/skipを増やさず、同じtestのchild modeで検証する。factoryを初回取得へ固定する変異やDrop位置の変異を検出する。

数値の不正値は結果を丸めず、socket未知には推測説明を付けない。deviceのJS参照identityや宣言外container、RustのSend/Sync制約はREADMEに境界として明記する。秘密・実host識別子・ACSの表現をfixtureへ含めない。

## ドメイン固有の考慮
共有loggerはライブラリ診断の出口で、アプリ監査をno-opへ依存させない。装置属性はACSの有効な設定と原版legacy aliasの範囲を区別する。フォント候補を環境判定で塞がない原版UI方針を維持し、このworkではUIを変更しない。

## 受け入れ基準との対応
- AC1: F2/F3/A2の値/変種/未知fixtureとACS2経路を照合、参照identityとlegacy未確認を記録
- AC2: F4/F5/A3,A4のtagged数値・既定/拒否/優先/message、socket全文と孤立UTF16 unitを比較
- AC3: F7〜F11/A1の原版操作列/全levelのraw-unit保持＋Rust専用共有/再入/Drop/thread/panicと有限probe、単一baseの2利用箇所からの切替を検証
- AC4: F6/A5の全候補/stack/既定を比較
- AC5: A6の保存済み契約と旧base7をRust-onlyで検証、再採取byte一致・NodeなしPATHで実行
- AC6: Linux/Windows workspace fmt/clippy/test/buildと必要なnative smoke、親T9のbase達成とSCS残りを同期
