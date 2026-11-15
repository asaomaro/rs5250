# タスク: TN5250 wireをRustへ移す

## 実装方針
保存契約/独立目標を先に確定し、共通modelと予算、pure helper、environment、engine、検証入口の順に接続する。単一crateの同じ型/状態/fixtureを段階検証する不可分のsliceでありsubtaskへ割らない。各taskを必要試験・独立taskcheck・strict verify・local commit成功後に次へ進める。

## 作業順序と依存関係
下記依存が正典。共有lib/model/fixturesが重なるため直列とする。同一task内の独立ファイルの実装/点検は委譲可能だが、tasksのチェック/state/approve/commitはrootが行う。T10は自前製品差分を持たないtest工程の確認なので、coding承認時は未チェックで残す。

## リスク / 留意点
- 原版のold mode/無上限/close後eventやACSの情報損失を無条件goldenにしない。original/correction/JS-onlyと独立安全目標を区別する
- option/SB/record所属、pending auth/token/entropy、caller dispatchとpure stateの責務を分割時に失わない
- configのtext/raw/件数、retained bufferとpercall event/send、NVT展開を別に確保前検査。secret-bearing型のDebugをテストで確認する
- ACS原典/一次資料の確認はrootが行い、source/class/jar・実機本文/識別子・実資格情報を追跡しない
- 別taskへ予定外に触るなら直列へ戻し探索を記録。上流sourceの具体アンカーはresearch A1〜A8とarchitectureにある

## テスト方針
原版pure/ordered logを2回新規採取しroot別採取・指紋・tagged復元・CLI拒否・無副作用を検査。全byte/option/flags/AIDと全cut/EOF、3070 ACS option観測/265frame/NVT3072/device12系列/宣言4組と独立差、GDS長さ/失敗offset、startup名前境界、auth順/失敗/seed不足/close/別engine/stale、provider回数、各budget/atomicity/秘密Debugを検査する。変異で重要assertを破壊しsource復旧。両OSworkspaceと既存native smoke、compiled tests/JSON probeをNodeなしで実行。凍結後の実機は既存表示交渉を認証無しで2回採り、memory/pipeの原版/ACS/Rust比較を匿名数値だけ保存する。

## タスク
- [x] T1: 原版wireとpure helperの合成契約・独立目標を保存する
      対象: 新規 `reference/tn5250-wire-oracle/{generate,values}.mjs` と必要なcase記述、`contracts/tn5250-wire/{fixtures,corrections}.json`、本workのACS/原版境界/実機数値。参照: research A1〜A6/F1〜F9、既存reference採取器、design契約保存/D2〜D7
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5
- [x] T2: crate・公開model・raw UTF16・共通予算を作る
      対象: root Cargo.toml/Cargo.lock、新規 `crates/tn5250/{Cargo.toml,src/lib.rs,src/model.rs,src/limits.rs,src/text.rs}` と基礎tests。参照: research A7、design文字/byte/エラー/予算、architecture owner表
      依存: T1
      AC: AC4, AC5
- [x] T3: byte/GDS・定数とAID語彙を実装する
      対象: 新規 `src/protocol/{mod,bytes,gds,constants}.rs`、`src/aid_keys.rs`、既存src/lib.rs/model.rs/limits.rs/text.rs、`tests/protocol_contracts.rs` と必要tests/support。参照: research A4/A5/F8、design bytes/GDS/語彙、ACS sendAll/sendAid/negative事実
      依存: T2
      AC: AC3, AC4, AC5
- [x] T4: 装置名の状態・端末型番とプリンター申告を実装する
      対象: root `Cargo.lock` と `crates/tn5250/Cargo.toml`、新規 `src/telnet/{mod,device_name}.rs`、`src/terminal_type.rs`、既存src/model.rs/limits.rs/text.rs/lib.rs、`tests/device_contracts.rs` と必要tests/support。参照: research A2/A5/F6/F7、design装置名/申告/entropy、独立ACS device12系列/宣言4組
      依存: T3
      AC: AC2, AC4, AC5
- [x] T5: NVT WTDとCP037起動応答・コード表を実装する
      対象: root `Cargo.lock` と `crates/tn5250/Cargo.toml`、新規 `src/telnet/{nvt_text,startup}.rs`、既存src/telnet/mod.rs/model.rs/limits.rs/text.rs/lib.rs、`tests/startup_nvt_contracts.rs` と必要tests/support。参照: research A3/F5/F8、design NVT/startup、独立ACS NVT3072
      依存: T4
      AC: AC3, AC4, AC5
- [x] T6: ENV要求/値評価と認証optionsの準備を実装する
      対象: `contracts/tn5250-wire/{corrections,scope-overrides,environment-targets}.json` の明示補正と本workの追加実測、新規 `src/telnet/{environment,options}.rs`、既存src/model.rs/limits.rs/text.rs/telnet/device_name.rs/telnet/mod.rs/lib.rs、`tests/environment_contracts.rs` と必要tests/support。参照: research A1/A2/F7、design ordered ENV/AuthMode/UTF16/D4/D7、architecture EnvPlan/VarDescriptor/PreparedOptions
      依存: T5
      AC: AC1, AC2, AC4, AC5
- [x] T7: duplex telnetと認証待機・close・mode境界のengineを実装する
      対象: 新規 `src/telnet/engine.rs`、既存 `src/telnet/{mod,environment,options,device_name}.rs`、`src/{model,limits,text,lib}.rs`、`src/protocol/gds.rs`、`tests/telnet_contracts.rs` と必要tests/support。参照: research A1/F2〜F4、design feed/complete/events/token、D2/D3/D5/D6と独立目標
      依存: T6
      AC: AC1, AC2, AC4, AC5
- [x] T8: bounded Rust検証入口とNodeなし・実機比較経路を接続する
      対象: 新規 `examples/wire_probe.rs` と必要probe試験、本workの匿名live-evidence/検証記録、既存outside-repository実機比較script/自作WireReplay、必要なtests/support。参照: research A8/F9、architecture probe上限/schema/dispatch、design契約検証
      依存: T7
      AC: AC1, AC2, AC3, AC4, AC5, AC6
- [x] T9: 公開範囲・意図した差・再採取と親T10の進捗を同期する
      対象: 新規 `contracts/tn5250-wire/README.md`、`docs/reference/tn5250-wire-compatibility.md`、README.md、親 `20261114-rust-webview-migration/{tasks,decisions}.md`、必要なAGENTS検証前提文書。参照: design/architecture全体とresearch A6/A8、全test記録
      依存: T8
      AC: AC1, AC2, AC3, AC4, AC5, AC6
- [x] T9-1: native帳票検証のch基準測定を量子化誤差から分離する
      対象: `scripts/scs-html-native-probe.js`、本workの数値観測/検証記録。参照: research A8、Windows raw-paintの240ch実座標と独立CSS/Canvas測定
      依存: T9
      AC: AC4, AC6
- [x] T9-2: Windows検証windowの実入力による初期前面化と所有guardを追加する
      対象: `scripts/scs-html-native.ps1` / `scripts/scs-html-native-checks.ps1` と本workの検証記録。参照: research A8、D33、Win32 SendInput/WindowFromPoint/ClientToScreenのroot確認
      依存: T9-1
      AC: AC4, AC6
- [x] T10: test工程で凍結後の両OS・全Nodeなし・実機比較を行う
      対象: workspace fmt/clippy/test/buildと全examples、全compiled契約/JSONprobe、既存両OS native smoke/SCS HTML probe、認証無し表示交渉比較2回、本work test-result.mdと親検証進捗
      依存: T9-2
      AC: AC1, AC2, AC3, AC4, AC5, AC6
