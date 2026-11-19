# 調査 — IBM i データ待ち行列

## 調査の問い

- Q1。認証済みData Queueの後に必要な交換と、正常・不在応答の形は何か。
- Q2。属性取得と本体のレコード、キー・送信者情報、空と拒否をどう識別するか。
- Q3。待機、参照、消費、送信、作成、消去、削除はどの要求と応答に対応するか。
- Q4。既存Rustの相関・期限・文字変換と、実機で確認できる範囲は何か。

## 判明した事実

### F1。初期交渉と通常ヘッダー

配布されたACSの `acsbundle.jar` から、同梱 jt400 の該当21クラスをリポジトリ外に抽出し、CFRで展開した。 `BaseDataQueueImplRemote::open` は認証済みサービス3の接続で `DQExchangeAttributesDataStream` を一度使う。 `DQDataStream` は一般20バイトヘッダーとサーバーID `0xe007` を使う。交換要求は `0x0000`、テンプレート6、位置20の4バイトに値1、末尾2バイトは0。ACSは `0x8000` のクラスを通常応答、`0x8002` を拒否として扱い、交換不明時に接続を閉じる。

ACSの高位 `DataQueue::getMaxEntryLength` と直接要求は各2回新規。通常交換応答は `0x8000`、全長30、テンプレート10、同じ相関で、位置20は `0xf000`、位置22からEBCDICの6文字のリリース表示、位置28から2バイトは0、可変パラメータ無し。実機で観測したレベル以外の受理条件は未確認。一般の認証と接続先選択は親T3の実機記録がある。Data Queueローカルcloseは既存Rust `Connection::close` で終了要求を送らないサービスに分類されている。 [実機の投影](verification/acs-dtaq-readonly.json)

### F2。名前、属性と共通応答

`BaseDataQueueImplRemote::setSystemAndPath` はシステムCCSIDの変換器を使い、`DQDataStream::setQueueAndLibrary` は名前とライブラリーを位置20・30に各10バイト置く。初期の埋め値はEBCDICスペース `0x40`。属性要求 `0x0001` はテンプレート20、CP無し。属性応答 `0x8001` は最大長u32を位置22、送信者設定を26、順序コード下位4ビットを27、キー長u16を28、補助記憶への強制を30、説明50バイトを31で取得する。順序0/1/2はFIFO/LIFO/キー付き。 `DQRequestAttributesNormalReplyDataStream` と `BaseDataQueueImplRemote::retrieveAttributes`。この作業の新規実機で属性肯定のテンプレート全長は未確認。

共通応答 `0x8002` は位置20の2バイトRC、位置22から任意診断LL/CP。 `DQCommonReplyDataStream::getMessage` はLLから6を除いた値を参照し、`BaseDataQueueImplRemote::buildException` はその先頭7バイトのCPFをシステムCCSIDで変換する。実機の不在はテンプレート2、RC `0xf001`、CP `0x5000` の診断一件と先頭のオブジェクト不在分類だった。不在属性に続けて同じ接続・異なる相関で待機0の非キーpeekを送り、同じ不在診断を確認した。任意位置の走査を誤判定の根拠にしない。

ACSは `0xf001` の診断でライブラリー不在（CPF9810）、オブジェクト不在（CPF9801/CPF2105）、権限不足（CPF9802/CPF2189、CPF9820/CPF2182）、要求したキー種別不整合（CPF9502/CPF9506）を区別する。キー種別の分類は要求したモードと対応し、`BaseDataQueueImplRemote::buildException` はキー付き要求のCPF9502、非キー要求のCPF9506だけを分類する。作成のCPF9870は既存。 `0xf002` はACSでプロトコルエラー、`0xf003` は構文エラーであり、キー種別不整合扱いは移行元の `dtaq-datastream.ts` と食い違う。 `0xf004` は行列の破棄、`0xf005` は未対応長、`0xf007/8` はレベル・VRM不整合、`0xf009/0a/0b/0d/0e` は終了プログラムの拒否・権限・不在・異常・番号。 `0xf000` は変更の肯定、`0xf006` は参照・消費に対する空。RCや診断を他の操作の成功へ読み替えない。

### F3。参照、消費、キー、待機とデータ

`DQReadDataStream` は `0x0002`、テンプレート28。位置40はキー無し `0xf0`／有り `0xf1`、位置41の2バイトはキー無しなら0、キー有りならEBCDICのEQ/NE/LT/LE/GT/GE、位置43は符号付き32ビット秒、位置47はpeek `0xf1`、消費 `0xf0`。キーはCP `0x5002`。 `DataQueue::{peek,read}` と `KeyedDataQueue::{peek,read}` は待機0（即時）、正の秒、-1（ホストの無期限待ち）を受理する。無期限要求の成立とローカルTCP期限は別であり、移行元の `20260720-dtaq-server/research.md` F3は実機で両者を区別した。

`DQReadNormalReplyDataStream` の `0x8003` は位置22から送信者情報36バイト、位置58からCP `0x5001` の生本文と、キーが付く場合にCP `0x5002`。 `BaseDataQueueImplRemote::read` は送信者欄の先頭がEBCDICスペースの場合に情報無しと扱う。移行元 `20260720-dtaq-server/research.md` F2は、正のFIFO応答で実際にテンプレート38、位置20の非キー印 `0xf0`、位置58のCPを観測した。同F4・F5で `0xf006` の空、FIFOと非消費のpeekを観測した。これらは今回の新規実機の正の本文を意味しない。現行ACSの高位Java APIでは本文はバイト列で、明示的な文字変換とは別である。

`KeyedDataQueue` の生キー上限は256バイト。文字キーの便宜入口は変換後に宣言キー長へゼロ埋めする一方、生キーの入口は呼び出しバイトのまま渡す。作成のキー長は1〜256、既定の非キーでは0。 `DataQueue::write` と `KeyedDataQueue::write` は本文の上限64,512バイトを検査する。正の受信応答では、要求と同じ意味のキーの形とLL/CPの整合が必要。空応答と空バイトのエントリーを区別する。

### F4。明示する変更

`DQWriteDataStream` は `0x0005`、テンプレート22、位置40にキー有無、位置41に応答要求 `0xf1`、CP `0x5001` の本文、オプションのキーCP `0x5002` の順。 `DQCreateDataStream` は `0x0003`、テンプレート80、位置40に最大行長、44に権限（ALL/CHANGE/EXCLUDE/USE/LIBCRTAUTを `0xf0..0xf4`）、45に送信者情報の保存、46にFIFO/LIFO/キー付き、47にキー長、49に強制保存、50に説明50バイト。 `DataQueue::create` の最大行長は1〜64,512バイト。

`DQDeleteDataStream` は `0x0004`、テンプレート20。 `DQClearDataStream` は `0x0006`、テンプレート21、位置40にキー有無、任意のCP `0x5002`。キー無し消去と指定キーの消去を明確に呼び分けられる。 `BaseDataQueueImplRemote::{write,create,clear,delete}` は共通応答RC `0xf000` を肯定としている。応答を得ずに消費や送信を送った場合は、通信断から効果の有無を確定できない。

### F5。Rustの既存境界と実機範囲

`crates/hostserver/src/handshake/mod.rs::Service::DataQueue` は `0xe007`。 `client/connection.rs::FramedConnection::{begin_exchange,close}` と `Exchange::{next_bounded_frame,finish}` は相関、物理ヘッダーの受信前上限、絶対期限と取消を所有する。期限や再利用の不明は退役から独立する。 `WireLimits` と `FrameView::parameters` はLL/CPを有界に走査する。既存 `program/names.rs::ObjectName` は明示借用のASCII名、`SecretBytes` は表示の秘匿と消去、`StrictCodec` は厳密なCCSID変換を提供する。Data Queueの認証済み `Connection` はVRMを保持するがシステム名用CCSIDは保持しない。別のserviceの成功から本サービスの変換設定を補わない。

`.env.verify` に検証専用の行列識別子は無い。新規実機は認証済みの一時ライブラリーにおける不在属性と参照に限定した。ACSの高位経路と直接経路の結果、両経路の後続要求は現在の記録に残す。行列への書込、肯定された消費、消去、作成、削除とTLSは新規実機で未確認。

## 実装アンカー

- `crates/hostserver/src/client/connection.rs::{Connection,FramedConnection,Exchange}`。Data Queue受け渡し、I/Oと相関の境界。FileやPrintの上限定義は作業依存にしない。
- `crates/hostserver/src/{wire.rs,limits.rs,secret.rs,program/names.rs}`。20バイトヘッダー、LL/CP、明示借用と名前。
- `crates/ebcdic/src/{strict.rs,lib.rs}`。名前・検索条件等の厳密なEBCDIC変換。本文バイトと別の層に置く。
- `crates/hostserver/examples/hostserver_program_probe.rs` と `scripts/hostserver-program-live.py`。Node.jsを含まないOSネイティブprocess、閉じたstdout、実機範囲の制御の既存入口。
- 移行元 `packages/hostserver/src/dtaq/{dtaq-datastream,dtaq-connection}.ts` と `20260720-dtaq-server/research.md` は元製品の機能と過去観測の索引。競合時はインストール済みACSを開く。

## designへの申し送り

属性、非消費と消費、単発の変更、完了不明と閉鎖を独立に設計する。ホストの待機値に別のローカル期限を持たせる。返信は相関と段階、長さ、CPを確認してから扱う。実機の証跡は固定的な長さ・応答分類に限定し、本文、鍵、送信者、診断テキストは記録しない。
