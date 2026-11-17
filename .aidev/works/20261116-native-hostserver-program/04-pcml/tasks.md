# タスク: bounded PCMLのcompile・値・呼出し

## 実装方針

親tasks T4の凍結scopeを7つの直列taskへ落とす。親requirements/design/architecture/researchを継承し再分割しない。既存program::xml、values/strict codec、通常program/service plan、CommandClientのOperationGuard/絶対期限/累積Budgetを使う。SourceのJavaオブジェクト/旧NodeのJSON値やAPIを再現するwrapperは作らない。

## 作業順序と依存関係

下の依存に従う。grammar→静的参照→native値→入力layout→返却layout→接続consumerを順に検証する。入力/出力で共通の寸法評価と値変換を共有し、offset/parseorderの方向差を明示する。各taskは検証/独立点検/strict/local commitとclean確認後に次へ進む。

## リスク / 留意点

- rootが一次資料/ACS/実機/OS/Cargo/fmt/変異/工程/台帳/tasksチェック/commitを所有し、internal Rust author/内部点検だけを委譲する。author編集中のCargo/fmtと、Cargo/OS/変異の同時実行をしない
- 純粋XMLの成功とPCMLのgrammar/compile/prepare/返却解釈を混同しない。dataのoptional name、相対scope/ancestor参照、struct定義とinstance、literal count0とref count0、入力と返却のlayoutを別々に検査する
- 対応version1/2/3/4とchar/int/packed/zoned/float/byte/structに限定。date/time/timestamp/varchar、XPCML/RFML/bidi変換、threadsafe=true/on-thread、未知attribute/version/namespace、chartype twobyteは明示Unsupportedで通信しない。対応外を黙って無視しない
- 0長はSourceの32byte補完を入れずUnsupported、ref count0は空配列だがoutput/inputoutput総容量0はParameterの非zero契約により通信前拒否する。PCML decimalは31桁、service子は7までで、一般値63桁/service248と混ぜない
- 元inputはprepare消費で応答待機に保持しない。共有immutable schemaの保持と、不要な元入力の保持を区別する。String/Vec/Decimal等の移譲ownerの保持capacityとmetadataを先課金し、getter/format/errorから本文/名前を漏らさない。caller/依存/allocator/OS/register全copyの消去を保証しない
- raw CallReply/service結果とtyped treeを分離し、返却依存の失敗をInputへ戻さない。全出力成功前に部分値を公開せず、自動再送/別socket/cleanup要求を作らない

## テスト方針

各taskで差分に応じLinux/Windowsのpure/client all-targets、必要examplesの事前build、clippy/fmt、pure依存境界、compiled Node無しを検証する。通常fixtureは独自合成値だけ。Source数値を独立oracleへ移し、vendor XML/DTD/コード/実payload/secret/識別子を入れない。rootが意味あるmutationを直列で行い、compile失敗ではなく行動失敗と復元後成功を記録する。

XXE/禁止構造は共通XMLを使う境界でも確認し、深さ/node/edge/配列/展開/CL共通予算を反証する。未知型/精度/VRM/passby、参照scope/型/循環、欠落/余分/shape、capacity/offset/parseorder、RLE/logical zero、typed全-or-nothing/取消/late CPUを扱う。実機なしのpure/peerとSource既存L1/L6をnative安全実機へ読み替えず、子05/親統合へ引き継ぐ。

## タスク

- [x] T1: 共通XML ownerを消費するtyped PCML schema/parseを実装する。pcml/program/struct/data、version1/2/3/4、名前/用途/型/数値literal又はref/VRM/parseorder/passby/init/trim/chartype等の存在を保持し、grammar/required属性/未知機能/版制約を検査する。rawとmetadataを分け、optional data nameを捏造せずnode identityとsecret非露出/先行予算を検証する
      対象: 新規`crates/hostserver/src/program/pcml/{mod,parse}.rs`、既存`program::{xml,limits,error,mod}`、新規PCML parse tests — research F12/F13/F14/N4/P1/A10、architecture C6/C8、子D1/D2
      依存: なし
      AC: AC1, AC4, AC6
- [x] T2: typed schemaを解決済みcompile graphへ変換する。全ID/重複/相対scope/struct参照・展開/ancestor offsetfromとint値参照の型/別種のcycle/依存edge/parseorder直接子/usage継承/VRM区間を検査する。path/entrypoint/returnvalue/epccsid/passbyと用途付きtarget、service子7の契約を保持し、未知又は曖昧な参照を実行時文字列探索へ残さない
      対象: 新規`program/pcml/compile.rs`とtests、`pcml::parse`、既存`program::{names,limits,service}` — research F14/F19/F20/N4、architecture C8/graph、子D2
      依存: T1
      AC: AC1, AC3, AC4, AC6
- [x] T3: bounded native InputValues/値treeとscalar変換を実装する。既存Value/ValueType/Decimal/strict codecを使い、入力shape/識別子/型/欠落・余分/配列/struct/保持量/深さを検査する。initの対応型とexact文字/数値/byte解釈、char paddingと明示trim、signed/unsigned/float bits/31桁を扱い、旧JS coercionを入れず全可変長を消去所有する
      対象: 新規`program/pcml/value.rs`とtests、既存`program::{values,limits}`/`secret::SecretBytes`/`ebcdic::strict`の共有入口 — research F14/F20/N6、architecture C4/C8、子D1/D2、前子D37のcapacity規則
      依存: T2
      AC: AC1, AC3, AC4, AC6
- [x] T4: pure入力prepareを実装する。HostCapabilitiesでVRM外nodeを除き、入力に必要なcount/length/ccsid/outputsizeとinit/typed値を解決し、逐次layout/checked寸法/引数usage/passbyと全予算を検査して既存program又はservice planを一つ生成する。ref count0/非zero出力容量/length0未対応を明示し、外部探索/新socket/入力offset適用/未解決出力依存の通信をしない
      対象: 新規`program/pcml/layout.rs`の共通evaluator/入力側、`pcml::{compile,value}`、既存`program::{wire,service,values,limits}`、新規prepare tests — research F14/F19/F20/N7、architecture C8/C9、design PCML consumer
      依存: T3
      AC: AC1, AC2, AC3, AC4, AC6
- [x] T5: pure返却layout/一括typed結果を実装する。rawのfamily/RCとservice API/returnを分け、parseorderと返却intを使う依存評価、offset/ancestor base/前進skip、outputsize/actual/RLE/zero/trim/動的配列・structをchecked範囲で解釈する。全出力の検査成功後だけ値treeを公開し、cycle/未解決/不正な負寸法・scalar offset/overflow/領域外/値失敗でも元rawを保持して再送しない（container参照offsetの負値は原典どおりskip無し、D31）
      対象: `program/pcml/layout.rs`の共通evaluator/返却側と`pcml::value`の結果owner、既存`program::{wire::CallReply,wire::Output,service,values}`、新規reply tests/独立数値oracle — research F19/F20/N5/N6/N7/L1/L6、architecture C8/DecodedCall
      依存: T4
      AC: AC1, AC2, AC3, AC4, AC6
- [ ] T6: CommandClientのexecute_pcmlを同じguard/絶対期限/Budgetへ結線する。純粋prepareの全検査を送信前に終え、原inputを保持せず通常counterで一要求、共通cache invalidate、返却typed decodeと最終deadlineを扱う。Input/Conversation/raw付きtyped拒否/dispositionを分け、program/service双方の取消/分割frame/host拒否/late CPU/再送無しをpeerで反証する
      対象: `crates/hostserver/src/client/command.rs`と同owner新規private pcml child、client export/Phaseと既存probe phase名の対同期、`program::pcml`、新規client PCML tests — architecture C8/C9/C10、既存finish_typed/OperationGuard、design PCML consumer
      依存: T5
      AC: AC1, AC2, AC3, AC4, AC5, AC6
- [ ] T7: PCMLと既存program/service/XML/値/guard/cacheの交差不変条件を点検・必要な境界回帰で補強し、native公開referenceと実Rust例/対応範囲/保証限界/後続probe入口を同期する。全task後crossと正式test/reviewを別に行い、Source/pure/peer/native実機の証拠範囲を混同しない
      対象: PCML pure/client testsと該当private tests、`docs/reference/native-{program-values,hostserver-client}.md`/新規`native-pcml.md`、本子verification/review — architecture C8/C9/検証方針、parent tasks T4、子D1/D2
      依存: T6
      AC: AC1, AC2, AC3, AC4, AC5, AC6
