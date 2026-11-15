# 構造設計: private frameと協調的な表示適用

## アーキテクチャ概要
命令を解釈する私有状態と、公開画面の文字/物理spanを分ける。IO/HTTP/UI/認証を呼ばない。wireとScreenのownerを中継する旧型adapterは置かない。

```mermaid
flowchart TB
  record[完全GDS bytes] --> apply[DisplayState apply_record]
  apply --> budget[固定DisplayLimits / shared Screen Budget]
  apply --> gds[既存GDS parser / opcode prelude]
  gds --> exec[command executor]
  exec --> wtd[WTD / SF / DBCS / Unicode]
  exec --> save[native saved-frame codec]
  exec --> effects[owned effects / READ request]
  wtd --> scratch[private scratch Frame + Controls]
  save --> scratch
  scratch --> project[count → emit ProjectionWalker]
  project --> screen[checked immutable Screen]
  screen --> public[既存masked snapshot / text / search]
  scratch --> commit[正常commit]
  commit --> live[DisplayState private frame]
  commit --> pending[AwaitingMessageAck / one immutable tape]
  pending --> ack[acknowledge_message]
  ack --> scratch
```

## コンポーネント / モジュール
- screen/model.rs: One/Two/Four span/Trail形、全spanのhidden closure、同一Budgetを受けるcrate内構築core。public newはfresh Budgetを作って同じcoreへ委譲する。raw/cellsのpublic getterやunchecked constructorを追加しない
- screen/field.rs: 保持shapeと新規作成規則を分ける。screen/reference.rsの未解決progress先の安全な失敗、search.rs/validation.rsのcount/幅を同taskで合わせる
- datastream/mod.rs: 公開state/config/outcome/effect/error/limitsの入口。依存owner型を何でも再輸出せず、領域のAPIだけを定義する
- datastream/error.rs: 固定種別と安全offset/sense/resource metadata。continuation失敗のfatal dispositionを表せる型にし、Busy/NotAwaitingMessage等を区別する
- datastream/limits.rs: retained/working/input/commands/FCW/effects/savedのledger。Screen BudgetのWorkを唯一の処理量counterとして持つ。projectionは同じcounterをborrowし、helperごとにfresh counterへ戻さない
- datastream/frame.rs: private PhysicalCell/UnicodeOverlay/NlsMarker、FrameField、Frame/Controls、正常状態とgeometry/shape、preflightしたclone/resize/reuse。可変arrayは明示長のowned sliceとする
- datastream/projection.rs: physical stateからCellSpecをstackで一つずつ生成する共通walker。countでraw/text/fields/shape/Workを確認しemit予約後にcollect、同じBudgetでScreen構築coreへ渡す。常駐Screen cacheは作らない
- datastream/commands.rs: checked operand読取りとcommand/order境界、認識済みunsupported featureの判定。raw data/UTF16をerrorへ入れない。既存ByteReaderは幅不足を固定DisplayErrorへ変換する
- datastream/field.rs: SF/FCW、既存欄reuse/FFW更新と新規作成、attribute reset/metadata。対応外resequence/continued/GUI関連は明示する
- datastream/write.rs: SOH/RA/EA/TD/SBA/IC/MC/WEAとWTD/WCC更新。未知orderをASCII文字へfallbackしないが、TD内の通常data/attribute/制御byteは原典の区別に従う
- datastream/unicode_width.rs: F20の118 numeric rangesによるprivate wire u16-unit幅。全65536unit/54089 wideを検査し、model/baseへ逆依存させない。SBCS GUIの任意font metricsモードは後続
- datastream/text.rs: EBCDIC owner codec、SOSI/NLS/Unicode overlayの物理更新・投影補助、WDSF D954のCCSID-based text。wire u16 unitはprivateで、public charへ孤立surrogateを出さない
- datastream/text_tables.rs/data: 5 canonical CCSIDのdisplay pair/fallbackの数値lookup。generic codecのfallbackを表示へ流用せず、静的表とbounded lookupで動的変換bufferを作らない（F38/F39/D21）
- datastream/saved.rs: NativeSavedFrame v1一形式（header48/cell12/field17）、snapshot専用cloneのactual dirty解決後count→emit、strict bounded読取り/復元、GDS save responseの生成。選択subsetと復元SBAを原典/数値目標で固定する
- datastream/apply.rs: opcode prelude、区間transaction、WEC/ack/roll/clear/read state/effects、EOR確定、private continuation。parser/helperから外部callbackを呼ばない

## インターフェース / データモデル
DisplayStateは固定config/limits、Frame/Controls、任意のsaved message領域、任意のPendingを所有する。Frame/controlの可変状態はこのownerだけが持つ。Frameのactiveはgeometryと同長、既存の外側はinactive owned sliceへ保持し、初期未訪問領域だけ暗黙Nullとする。dirty/翻訳は両方のflat capacity内、projectionはactiveだけに制限する。外部NLS segmentのactiveはFrame、Either欄のactiveは各FrameFieldへ保持し、現在のhost byteから推測しない（D27）。FrameFieldはFieldSpecの保持metadataと、今回実際に必要なprotocol状態に限定し、将来用の任意word袋や旧TS field cloneを作らない。

PhysicalCellはhost byte/attribute marker/NLS/DBCS role/Unicode roleと現在のTranslated値を型で表す。pending pairが古い翻訳値を一時保持するため、hostからの単純な再計算だけでは足りない。消去では現在値をゼロ化し、不要な履歴を別に持たない。Frameはdirty半開区間を所有し、実際の更新時点でだけ翻訳する（D20/D23）。Unicode wire単位とfallbackのphysical bytesが同時に必要な場合も、public/privateの真実を混同しない。projectionはsemantic scalarと明示spanにまとめ、RawGlyphは対応するphysical host bytesを保持する。受信Unicodeのwire unitsはprivate overlayに残し、保存/将来READで失わない。復元後はglobal fieldの明示的なformat初期化も行い、partial領域内copyだけで完了としない（F61/D35）。

ControlsはRuntimeControlsとSavedControlsの責務を分ける。NativeSavedFrameが保存するのはgeometry/物理領域/欄/navとcursor/home/insert/lock/pendingRead/AID/SOH/IC等のsubsetであり、MC/lastReadCC/readImmediateLatch/msgWaiting/continuationを全コピーしない。restoreのSBAはfull0/partial領域書込末尾。詳細はdesignとF19へ戻る。

Appliedはborrowを持たないScreenとeffects、正常progressを返す。public projectionは既存の秘匿規則に従うので、各frontendが独自のmaskを作る必要は無い。raw sendは明示wire effectとしてだけ保持し、Debugは件数/型/byte長のみ。

## 処理フロー / シーケンス
1. 初期化はmodel2/5のalternateを保持してnormal24×80のprivate Frameを作る。未知CCSID/不可能limitsは固定error
2. 新record開始時だけworkingをR(original)で開始し、input上限/GDSを検査する。snapshot queryは別の有界readでdecoderのcounterを消費しない
3. clone/command/展開を同じledgerで課金し、scratchへ適用する。Screen projectionはnew配列の上限とcount/emitを先に予約し、raw/bodyをpublicへ出さない
4. 通常完了はWCC2確定→投影→DS相当unlockを原典順に確定してcommitし、owned Appliedを返す。projectionに関係するstate差はcommit前に整合させる
5. WTDがerror messageに衝突すると正常suspendとなる。現在prefixとeffectsをcommitし、残record/context/offsetと使用済みcounterをPendingへ保持する。テープはprivate immutable shared所有で一つだけ
6. ackはmessage復元と残りの実行を一つのscratch区間にする。再開時にR(original)でcounterをrebaseせず、保持した単調counterへ新scratch等だけを加算する。新しいsuspendも累積上限を引き継ぐ
7. ack/resumeのerrorは呼出前のFrame/message/flags/tape/offset/context/counterへすべてrollbackする。errorをfatal continuationとして返し、自動retryしない。callerはstateを破棄してSessionを閉じる。最後の正常prefix commitを巻き戻したとは言わない

## 費用と原子性
retainedの固定header/array/tape式、projection/Applied予約、effects/temporary/resizeとshared tapeの重複除外はdesignの定義を共通helperへ実装する。logical owned量でありRSSやallocator余白の測定値ではない。workingは当該recordの全割当予約の単調和、正常suspend後も返さず引き継ぐ。

callerの元inputはborrow、continuationを作るときだけinput長以内をownedにする。保存payloadとGDS wrappingで両方のbufferが同時に有る場合は両方を予約する。返却へのmove/Arc cloneだけで同じbyte列を二重に数えない。各resourceのexact/one-less/overflowと失敗後不変、共有tapeを含む同時所有を直接試験する。

## 設計判断
semantic Screenだけを更新の真実にしないのはpartial wire overwrite/Unicode fallbackが逆変換できないため。private physical状態と派生Screenは異なる責務であり、旧JS平面配列の公開や移行形式を維持するための複製ではない。

同一record内でsuspendを通常errorへすると、WEC表示もrollbackしてack出来ない。normal progressとerrorを別にする。message待ちをthread waitへ移植せず、明示的なowner/APIで表す。保存もJava object形式に依存せず、現在native version一形式を有限に検査する。

## tasks への申し送り
根拠はresearch/internal-anchorsと既存screenの実symbol。span/shapeのpaired変更→limits/error/private frame/projection→WTDと欄→control/message/continuation→DBCS/Unicode→native saved/GDS effects→両OS/compiled/native/live RAM/docsのseamを直列に分ける。T1のmodel変更時点で全既存呼出側を更新し、public互換wrapperを残さない。

各taskでscoped検証/独立点検/local commit成功後に次へ。全体のcrossでbudget ownershipとsuspend再開、private/public projection、全consumerのspanを確認する。現native UIに新端末画面は足さず、既存GUI regressionを新編集/IME/印刷の合格へ読み替えない。完全READ/Session/未対応FCW/ENPTUI/HTML DDS/実保存echo等は具体的な後続項目として親T10へ残す。
