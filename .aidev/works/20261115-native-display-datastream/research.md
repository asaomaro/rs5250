# 調査: native表示datastream（進行中）

## 調査の問い
- Q1: 標準command/orderの入力境界、適用順、byte消費/状態/応答は何か
- Q2: PSのhost/text/属性/欄/DBCS/Unicode面へ各orderが何を保存し、既存native modelへどう渡せるか
- Q3: WCC/input待ち/clear/roll/save/restoreの状態寿命と複合commandの効果、ENPTUI等の拡張境界は何か
- Q4: 切断/不正/巨大入力/失敗原子性/秘匿と予算をどう定義できるか
- Q5: 匿名実機で受けた実際の初期表示を、秘密/実画面を保存せず複数経路確認できるか

## 判明した事実
- F1: rootがinstalled jarのDS5250.processCommand/processWriteToDisplay/processClearUnit/processClearFMT/processRoll/processWriteErrorCode/processWCC1/preprocessWCC2/processWCC2/initKeyboardを直読した。commandはESC04の後のIDで分岐し、WTD11はWCC1/2を持つ。WTD中orderは01/02/03/10/11/12/13/14/15/1D、command側は24種のcase値。入力不足/状態の正確な全境界は未確定。源泉はacsbundle内plugins/emulator/acshod2.jar、クラス名com.ibm.eNetwork.ECL.tn5250.DS5250。vendor sourceはscratchのみ
- F2: actual coreの未接続ECLSession/PS/DSにbaseline ClearUnit後の合成20caseを二JVMで渡し、各消費長・固定sense・cursor/SBA・全7plane・fieldとread/WCC内部stateを数値観測。両run完全一致。hash/条件はmeasurement-evidence。正常WTDはSBAを0から開始し、ClearUnitはSBA/cursor1で初期属性を書き込む。read42/52/82はpending_readへそれぞれ値を保持。これはコードページ37の合成値で、完全DS/実機の合格ではない
- F3: 既存CFR sourceのprocessWriteErrorCodeはisWriteErrorCode=true/falseの間のwrite呼出を落とし、extended側にしかwriteが無いように見える。しかしactual coreは通常/extended両caseを消費する。rootがjavap -c -pで当該methodを直読し、bytecode offset275..284に通常のprocessWriteToDisplay呼出と返値格納があることを確認。以降の設計ではdecompile表現を確定事実にせずbytecode/実観測を優先する。プロトコルの不具合とは断定しない
- F4: WCC2は各WTDで前処理してpendingCCbyte2へ集約し、command列末尾に適用される。入力待ちread42/52/82と即時read72/83、screenread62/64/66/68/6A/6Cは別の分岐。initKeyboardはpending_read/aid/readPendをclearする。完全なlock/contention/READ返却規則は未確定

- F5: PS5250.endOfRecordはprocessTranslate（DBCS/Unicode翻訳と属性伝播）を実行する。初回20caseはcommand適用直後の中間phaseだったため、actual endOfRecord後の20caseを二JVM再採取。差分はmeasurement-evidenceのphase比較に残し、公開画面の最終目標にはfinalized側を使う。根拠PS5250.writeString/addChar/processTranslate/propagateAttributeとECLPS.endOfRecordをroot直読

- F6: Telnet.process_EORのbytecodeを直読し、PS.endOfRecord→DataStream.endOfRecordの順を確認。DS5250.endOfRecordはWCC2 unlock_pendingがある場合にPSのlockを解除しpendingをclearする。PSだけのphaseを最終lock結果として扱わず、WCC1全256/WCC2全256/32属性等の572caseを両EOR後に二JVM再採取した。hash/中間phase訂正はmeasurement-evidence。単一命令でなくread前後と複数WTDも観測したが、複合列全体の網羅を主張しない

- F7（実機/Q5）: live RAM proxyで実際のGDS受信を確認し、実ACSのFFT入力欄が出現し接続が維持されるまで待った二runは24×80・FFT入力2欄・HACL表示欄57・入力欄bounds/全1920座標往復が正常。各runでGDS73byte/opcode0/header11と891byte/opcode3/header10（body881）を受信。raw payload/実画面/host識別子/資格情報は保存せず形だけをevidenceへ残した。ESC隣接6は単純byte数えでcommand parserの結果ではない。自動signon/host入力/host object操作は無し
- F8（過去観測の訂正）: 前work F13の待ち条件HACL表示欄count>0はlocal既定bufferの1欄でも成立し、今回の短待ち試行では実際の受信GDS0だった。したがって以前のfield1/24×80を「host初期画面に到達」の証拠として使わない。HACL表示欄とFFT入力欄も区別する。新しいF7は受信GDSと実FFTを合わせて確かめた。旧research/evidence/公開手順とdecisionを同期し、過去の数値自体は履歴として残す

- F9: DS5250.processSaveScreen/RestoreScreen/readNetSavedScreenとSave5250Net.saveInformation/writeNetSavedScreen/restoreNetNulls/restoreNetPlanesをroot直読。ACSの保存積荷はJava serializationをdeflateしたもので、host/文字/NLS/DBCS/Unicode/FFT/進行・pending read/aid/lock/cursor等を含む。これはwireの標準文字列ではない。RustでACSのserializationを読み書きすべきとは未確定で、新規製品の保存形式とhost側の返却契約を設計前に分ける。ACSのinflateにはサイズを増やすwhileがあり、任意の壊れた圧縮列を実コアへfuzzしない。正常な自身の保存/復元のみ測る。nativeは入力/展開/保持を必ず有界にする
- 記録訂正の内部レビュー: 別コンテキストがD2/F7/F8と過去research/evidence/検証/公開文書の同期を点検しCHECK ok/FINDINGS0。一次資料/host照合はrootのみ、coding taskcheckの件数には入れない

## 影響範囲
既存wire ownedイベントとscreen private model/field/limits、ebcdicのraw codec。実物の内部アンカーは別担当が調査中。元Node API/JSON形は維持対象ではない

## 実現性 / リスク
CFRが呼出そのものを欠落させる実例が見つかったため、非自明な経路はbytecodeと実コア観測を重ねる。画面に未知値を空白/既定へ埋めない。切断時のACS例外を安全なRust失敗へ写す方針と、正常命令の意味を混同しない

## 実装アンカー
既存Rustは[internal-anchors.md](internal-anchors.md)にF1–F8として索引化。新規command適用/save状態/専用error/予算の追加箇所はdesignで確定するまで未特定とする

## 実装時の注意
外部/ACS/実機はroot専管。秘密envを読まず、実画面/資格情報を追跡へ持ち帰らない。合成測定は未接続placeholderで、sendはcapture subclassで遮断。通常試験へJava/ACS依存を持ち込まない

## design への申し送り
調査継続中。Q2/Q3の全状態とQ4/Q5が未解決でありdesignをまだ確定しない
