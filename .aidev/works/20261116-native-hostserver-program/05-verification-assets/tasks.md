# タスク: native program検証資産と後続入口

## 実装方針

親tasks T5の凍結scopeを6つの直列taskに分解する。親requirements/design/architecture/researchと、子01〜04の公開native契約・test-resultの留保を継承する。再分割しない。新しいhostserver_program_probeは全consumerを通る閉じた検証scenarioを提供し、任意command/旧JSON値/外部PCML探索/HTTPやMCPの公開入口を作らない。既存native認証probeの有界入力・秘密・設定・出力規則を共通のexample支援moduleで共有し、認証/transport/bootstrap自体は既存Client/CommandClientへ任せる。

読み取り中心のscenarioと、own QTEMP queueを明示的に作るscenarioを分ける。全request型検査/credentials/config/固定schema compile/出力予約をruntime/Client::prepareより前に終える。実capabilityが必要なprepareは認証後、既存CommandClientの送信前検査で閉じる。出力は閉じた分類・数値・boolだけで、raw/本文/識別子/資格情報/digestを持ち帰らない。

## 作業順序と依存関係

下の依存に従う。先に共通admissionを既存blackboxで維持し、readonly consumer→明示scratch consumer→横断失敗→別プロセス実行資産→公開手順の順で閉じる。各taskは適切な両OS検証・独立点検・strict・明示stage/秘密検査/local commit/clean確認後に次へ進む。Windows/LinuxのCargo/OS/変異を同時実行せず、author編集中にはCargo/fmtをしない。

## リスク / 留意点

- rootが原典/ACS/実機/OS/Cargo/変異/工程/state/tasks/commitを所有する。internal Rust author/内部点検だけ委譲し、外部一次照合を委譲しない
- 旧Nodeの移行/互換・汎用credential loader・既存利用者ファイルの自動copyを作らない。共通化するのは既存native検証のowned admissionであって、旧Node公開面ではない
- QUSRJOBIの現在job read、QP2USERの無引数getter、標準command定義と存在検査を使い、実jobやgetter値はRAM内だけで比較する。errno常時0や別job間の同値を契約化しない
- queueはQTEMP内だけ。事前に不在が確定した対象を作り、作成成功を記録できた場合だけ削除/不在確認する。作成未確認/取消/会話破損ではremote結果不明を保ち、別socket/retry/cleanupを勝手に起こさない
- SourceのREMOVE keyは無効であり、元keyへの補完や一致要求をしない。未対応やtyped拒否をhost失敗/transport失敗/cleanup成功へ丸めない
- usual Cargo/blackboxは合成入力とloopbackだけで、Node/Java/ACS/live不要。実機/Source/GUIとpackage合格は別の証拠。全workspace/Windows launcher/安全liveの結合成功は親統合testが所有する

## テスト方針

各差分に応じLinux/Windows pure/clientの必要examples/all-targets/clippy/fmt、Node無しcompiled実行と実main blackboxを使う。入力の末尾/重複/null/数値種別/範囲/未知field/操作数/過大stdin/出力予約をpre-networkで拒否し、対の例に同じ規則が適用されることを検査する。loopbackで認証済み単一会話の相関/要求数、host/typed/Conversation拒否、分割/不足/古い/余分frame、期限/取消/close、rawやsecret非露出を検査する。

rootは意味ある変異を直列に行い、compiler拒否でなく実際の行動失敗と復元後成功を残す。scope/予算/error規則を書き直した場合は独立点検へ戻す。live harnessは合成child processで期限/入出力/不正JSON/秘密混入/証跡の上限を通常検査し、外部環境へ通常試験を依存させない。全task後cross、正式test/reviewは各taskcheckとは別ゲート。

## タスク

- [x] T1: native例の有界config/秘密入力/stdio支援を共通化する。既存hostserver_client_probeの型検査・重複拒否・owned secret・入力/出力上限・runtime前の全admissionを保ち、program probeが同じ責務を使えるexample支援moduleへ抽出する。認証/transportを複製せず、通常blackboxと保持/出力容量の対同期を反証する
      対象: `crates/hostserver/examples/hostserver_client_probe.rs`のConfiguration/Sensitive/Unsigned/read_input/Count/output emission、新規`examples/support/`、`tests/client_probe.rs` — research A1/A2/A3/A10、architecture C9/C10とtasks申し送り、H1 client公開referenceのprobe契約
      依存: なし
      AC: AC1, AC5, AC6
- [x] T2: 新規bounded hostserver_program_probeのreadonly scenarioを実装する。閉じたrequest/receiptと全事前admission、同じCommandClientで通常command/型付き定義CL/通常program/service/PCML programとserviceを実行し、現在job/getterの別経路をRAM内比較する。固定schemaをnetwork前にcompileし、元入力を保持せず、raw/typed/RC/API/errno/disposition/deliveryとcloseを分け、純粋self-check入口と合成peer blackboxを備える
      対象: 新規`crates/hostserver/examples/hostserver_program_probe.rs`とprivate child modules/`tests/program_probe.rs`、`examples/support`、Cargo example feature宣言 — research L1/L6/L7/F11/F18、architecture C8/C9/C10、子01〜04公開reference/実API
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5, AC6
- [x] T3: 明示own-QTEMP queue scenarioを加える。事前不在→作成成功→own本文送信→Same/Old/First/Remove/emptyとlocal wait→削除/不在確認を同じ会話で検査し、途中失敗/取消/cleanup失敗を区別する。job同一性はRAM内だけ、REMOVE key無効を維持し、作成未確認や会話不健全なら自動再送/別接続cleanupを行わない
      対象: `examples/hostserver_program_probe`の新規queue child、`tests/program_probe`のqueue peer、既存`program::message_queue`/`client::command`公開入口（必要な内部回帰だけ） — research L2/L3/L4/L5/F17、architecture C7/C9、子03のqueue/CL/definition契約
      依存: T2
      AC: AC1, AC2, AC3, AC5, AC6
- [x] T4: 新probeと既存native例をまたぐblackbox/横断失敗回帰を補強する。late invalid入力の全admission、secret/rawの非露出、容量上限、host拒否/typed拒否後の会話、古い/余分/分割/不足frame、期限と途中失敗、cleanup未完の表示、相関/要求数/再送無しを他の拒否に隠れないfixtureで反証する。必要な補正は同じownerへ最小変更し共有規則を独立点検する
      対象: `crates/hostserver/tests/{client_probe,program_probe}.rs`と新規private fixture modules、`examples/support`/program probeの該当owner — architecture 検証方針/C9、子02〜04 test-resultのconsumer/compiled probe留保、research L8/L9/L10
      依存: T3
      AC: AC2, AC3, AC4, AC5, AC6
- [x] T5: 両OS compiled probeを別プロセスから安全に実行・検査するNode不要の検証harnessを用意する。資格情報は明示したlocal入力からプロセス内だけで使い、引数/ログ/receiptへ出さない。実行期限、終了code/完全JSON/出力量/秘密非露出/閉じたreceipt schemaを検査し、複数fresh反復と安全scenario/cleanupの結果だけを記録する。通常試験は合成childで検査し、安全live/Source対比/全OS GUIの実行と最終判定は親統合testへ引き渡す
      対象: 新規`scripts/hostserver-program-live.py`と合成harness tests、program probeの固定receipt契約 — research L1..L10、親design検証方針/architecture tasks申し送り、既存H1 compiled probe手順
      依存: T4
      AC: AC2, AC5, AC6, AC7
- [x] T6: 新規native-hostserver-program reference、README/AGENTS、Node無しsmokeと公開値/client/PCML referenceを同期する。実Rust API/閉じたprobe schema/実行手順/事前build/副作用/cleanup/保証限界、QGY/SQL workflow/spoolと親T4への具体的入口を示す。各子の留保を親統合の確認表へ渡し、全task後crossと正式test/reviewを別実施する
      対象: 新規`docs/reference/native-hostserver-program.md`、`README.md`/`AGENTS.md`/`.aidev/config.yml`、既存`docs/reference/native-{program-values,hostserver-client,pcml}.md`、当子verification/reviewと親test申し送り — 親tasks T5/AC7、architecture tasks申し送り、子01〜04 test-resultの未検証の穴
      依存: T5
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7

- [x] T7: 親統合の実機差戻しを修正する。通常CHKOBJの成功検査を維持し、定義取得/ReuseSnapshotのtyped実行は、実metadataがnative build可能なRTVJOBA無引数へ替える。非CL実行環境での既知CPD0031拒否を明示的negative controlとして検証し、最終同job/closeを必須にする。未知Depを無視せず、builderの対応境界を変えない。probe/peer/closed Python receipt/最大出力/public手順を同期し、型付きCLの業務成功は未確認として保持する
      対象: `examples/hostserver_program_probe/scenario.rs`、`tests/program_probe`、`scripts/hostserver_program/contract.py`とtests、公開reference/親引渡し — 親test-resultのLinux live失敗、子03 D3/D18、当子D19、actual ACS Command.getXML/direct CMDD0100のRTVJOBA2fresh native build、およびSource CommandCall/QCMDEXCの2fresh CPD0031/同job実測
      依存: T6
      AC: AC1, AC2, AC3, AC5, AC6, AC7
