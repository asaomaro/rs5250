# 調査索引: 原版 TelnetLayer の受信・送信・認証境界

## 調査の問い・証拠の範囲

- 対象は原版 `../ts5250`、HEAD `c4b69ea4dd84aedf6a016b81a8656806d6867157`。以下の `src/`・`test/` はすべて `../ts5250/packages/tn5250/` 相対。
- 問いは feed/send、NVT、option/SB、NEW-ENVIRON、非同期認証、close/error/再入、分割・蓄積・handler 境界。コードと下記テスト本文を直読した索引であり、この調査では実行していない。
- 原版コメントが述べる「ACS と同じ」「過去の実測」は原版側の説明である。本索引で ACS/実機を再確認した事実として扱わない。外部原典と新しい観測の確定は主エージェントの担当。
- 実資格情報・実機識別子は使用しない。oracle 候補の認証値・seed・装置名はすべて新しい合成値にする。

## 判明した事実と実装アンカー

### F1: Transport と handler の公開境界

- `Transport` は同期 `send(Uint8Array):void` / `close():void` と `onData` / `onClose` / `onError`、任意 `start()`。型のコメントは onClose が相手切断と明示 close を合わせて一度だけであることを要求するが、型自体は実装を強制しない（`src/transport/types.ts:5-13`）。
- TelnetLayer constructor は onData だけを即登録する。`start()` は呼ばない。onRecord/onNvtText は単一の保存先を置き換え、handler 未登録時の完成 record/NVT は捨てられる。登録前の完成イベントを保持する queue は無い（`src/telnet/telnet.ts:124-165`）。
- onClose を利用者が登録して初めて Transport の close callback に包みを登録し、closed=true の後で利用者 callback を呼ぶ。onError は直接委譲し closed を変えない（同 `:168-185`）。従って「constructor だけで remote close を追跡済み」ではない。
- flushNvt と EOR は保存 buffer を新しい Uint8Array に写し、buffer を空にしてから callback を呼ぶ。EOR はさらに state=Data にしてから呼ぶ。callback の例外はここで捕捉しない（同 `:161-165,284-288`）。受信 view を後で書き換えても保持する record/SB/stash にそのまま alias する構造ではない（同 `:218-260`）。

### F2: 状態機械と option

- 5 状態 Data/Iac/OptNeg/Sb/SbIac。通常 byte は初期 NVT buffer に、BINARY または EOR に一度応じた後は record buffer に入る。IAC IAC はデータ 0xff 一つとなる（同 `:92-98,157-159,217-283`）。
- 対応 option は BINARY=0、SGA=3、TERMINAL_TYPE=24、EOR=25、NEW_ENVIRON=39（同 `:83-90`、`src/telnet/constants.ts:2-31`）。DO は対応なら WILL/非対応なら WONT、WILL は DO/DONT。WONT/DONT は応答無し。クライアントから先行交渉を開始しない（`telnet.ts:309-323`）。
- DO/WILL BINARY/EOR はそれぞれフラグを true にするが、WONT/DONT で false に戻さない。重複 DO/WILL を抑止する option-state machine も無い。従って「無効化で NVT へ復帰」「一度だけ応答」は原版の実装契約に無い（同 `:310-323`）。
- IAC の後の未対応 command は Data へ戻り無視する。NOP/GA だけを列挙した whitelist ではない。EOR は空でも record event を作る（同 `:270-306`）。
- OptNeg は Data に戻してから send を呼ぶ。SB は buffer を空にして Data に戻してから handler を呼ぶ。これは原版コメントに再入対策と明示されている（同 `:238-257`）。

### F3: NVT と chunk 分割の非同値

- feed の末尾で state が Data または Iac なら NVT を flush。IAC command の byte が届いたときにも、IAC IAC 以外の command の直前で flush する。ただし EOR の時点で残っていた NVT は record に移す（同 `:266-288`）。
- 従って交渉前の `[data,IAC,EOR]` 一括は record。一方 `[data]` を先に feed してから `[IAC,EOR]` を渡すと、先の data は既に NVT event、後ろは空 record になる。`[data,IAC]` と `[EOR]` でも前者の feed 末尾 Iac で NVT が出る。これは分岐から読み取れる挙動で、今回未実行。既存テストは一括の場合を固定しているだけ（`test/nvt-text.test.ts:117`の「IAC EOR で終わる塊」）。
- BINARY/EOR 合意後の record 分割同値と、合意前 NVT の event chunk 同値を分ける必要がある。「任意の chunk 分割で event 列まで同じ」をそのまま原版契約にしてはならない。
- NVT→WTD は別関数で cursor を更新する。ASCII95字の固定表、CR、LF/VT/FF、BS、ENQ、制御・高 byte 無視、Java 方式の負剰余を持つ（`src/telnet/nvt-text.ts:19-83`）。TelnetLayer 自体は NVT byte を変換しない。rows/cols/初期cursor の不正値 validation はこの関数に無い（同 `:37-42`）。

### F4: SB と送信

- SB 内 IAC IAC は 0xff。一方 IAC SE 以外かつ IAC IAC 以外の終端は SB 全体を捨て Data に復帰し、その異常 byte 自身を別 command として再処理しない（`telnet.ts:245-262`）。
- TERMINAL_TYPE SEND は端末名を IS で返す。NEW_ENVIRON SEND 以外の SB は無視（同 `:325-330,418`）。TT の後ろの追加 byte を拒否する検査は無い。
- `sendRecord` は全 0xff を二重化して末尾 IAC EOR、空入力でも EOR を送る。closed を見ず transport.send の例外をそのまま呼出側へ返す（同 `:187-200`）。
- 交渉送信だけは closed 時に捨て、send が投げれば握り closed=true にする。その場合 onError/onClose を独自通知しない。SB payload の IAC 二重化は比較時点で値が厳密に255の要素だけに掛かり、最終 Uint8Array.from で byte 化する（同 `:433-454`）。
- 端末名・通常 ascii helper は JS の code-point iteration の各要素の最初の UTF-16 code unit、関連プリンターだけは明示的 UTF-16 全 code unit の下位8bit。Unicode→UTF-8へ置き換えると wire が変わる（同 `:328,389-393,458-460`）。名前/raw入力の範囲 validation は TelnetOptions の型以外に無い（同 `:17-81,356`）。

### F5: NEW-ENVIRON の表と要求順

- 表の順は DEVNAME（無指定でも値なし）→指定された KBDTYPE/CODEPAGE/CHARSET→userVars 指定順→認証時 IBMSUBSPW/IBMRSEED→既定有効の IBMSENDCONFREC→有効時 IBMASSOCPRT。userVars の raw は value より優先し、値省略でも VALUE 印は付く（同 `:346-395`）。
- `answerEnvSend` は OPT/SEND の後ろから VAR/USERVAR の要求順に回答。VAR の空名/USER は認証時 USER 値、それ以外は名前だけ。空 USERVAR は全表、名付き USERVAR は一致する最初の表要素、未知は名前だけ。空 SEND は空 IS を送る（同 `:493-526`）。
- 名前 scan の停止は EOF/VAR/VALUE/USERVAR/0xff。ENV_ESC(2) は通常の名前 byte として扱い、RFC 全般の escape parser ではない。既知 IBMRSEED は prefix を認め、name の開始から16byteまで（不足は末尾まで）飛ばす。ほかの表名は完全一致。表の重複名は許され、全表応答と単名 lookup で扱いが異なる（同 `:495-524`）。
- seed 抽出は NEW_ENVIRON 本文の各位置から USERVAR+IBMRSEED+後続8byte の最初の一致を slice する。VALUE 印を期待しない。seed の長さ不足は未発見扱い（同 `:466-473`）。
- username は Java trim 相当 U+0020以下の端だけ除去し uppercase。user/password の両方があり拒否条件に該当しない時だけ認証変数を出す。拒否は空user、末尾ASCII space除去後空password、trim済user>10 UTF-16 unit、Java trim済password>128 UTF-16 unit。passwordの送出は末尾ASCII spaceだけを落とす（同 `:334-337,360-381,529-549`）。
- envValue escaping は認証 USER/seed/substitute/password に適用する。通常 userVars/raw・装置名・関連プリンターへ一律適用する構造ではない（同 `:351-393,543-549`）。

### F6: 非同期認証と close/例外

- callback型は `passwordSubstitute(serverSeed)->Promise<{clientSeed,substitute}>`。crypto計算は外部。callbackを使う条件は callback設定+user/passwordあり+拒否なし（同 `:30-34,400-413`）。
- seed 有りでは paused=true として callback 呼出、成功ならfinish(auth)、Promise rejectならfinish(null)、finallyでresume。paused中は同chunk残りと別feedの全byteをstashへ蓄積し、resume時にコピー・clearして再feedする（同 `:202-227,407-413`）。
- seed無しはcallbackを呼ばず同期finish(null)。null分岐は新規ランダム8byte seedと値なしIBMSUBSPW、plaintextへfallbackしない。乱数があるため失敗wire全文を固定値と比較するoracleには制御された乱数源または構造期待値が必要（同 `:372-375,402-405`）。
- callbackがPromiseを返す前に同期throwした場合のcatchは無い。pausedはtrueのまま。返値のshape/seed長/substitute長の検査も無い。成功finishがthrowした場合はfinallyはあるが、このPromise chainの末尾catchは無い（同 `:367-375,407-413`）。これらはコード読解による危険箇所で、今回未実行。
- closeはclosedフラグ設定/Transport.closeだけ。feedの開始、NVT/record callback、resume/stashへclosed guardは無い。認証待ち中close後にresolve/rejectすると、交渉出力は抑止されてもstashの再処理まで止める契約はない（同 `:182-185,210-227,288,413,433-440`）。
- onNvtText callback は buffer clear 後だが、IAC command処理時にはまだ state=Iac のまま呼ばれる。callbackからfeedが再入する全パターンの安全性は、OptNeg/SB/EOR の state先行復帰コメントからは保証できない（同 `:161-165,270-288`）。
- 同期finishのsendから再入する受信は、元feedの未処理tailより先に処理され得る。非同期finish時はpausedのためsend再入がstashへ追加される。これらのイベント順は同期/非同期を分けて合成測定する候補（同 `:217-243,395,407-413`）。

### F7: 蓄積上限と終端

- record/sb/nvtBuf/stash は number[]、pushに上限が無い。未完了record・未終了SB・認証待ち中の受信はbyte数上限/期限を持たない。明示closeでもこれらをclearしない（同 `:109-119,182-185,207-227,245-260`）。
- 大きいNVTのEOR移送・大きい名前/変数値送出は spread を使用する。資源限界・JS引数個数限界の存在と、Rustへ安全な上限を導入する判断は分ける。具体的限界byte数は未測定（同 `:275,328-329,395,451-454,502-524`）。
- EOF専用finish/flush APIは無い。Iac/OptNeg/Sb/SbIacでcloseしたときに不完全入力をerrorにする経路も無い（同 `:168-185,217-268`）。上限/error/close後停止をRustで追加するなら原版の完全一致ではなく明示差分としてdesignする。

## 既存テストの固定範囲

| 原版ファイル・入口 | 固定する内容 | このテストだけでは固定しない内容 |
|---|---|---|
| `test/telnet.test.ts:25,33,41` | DO/WILL対応・未対応例、TT SEND全文 | 全256option、WONT/DONT、重複/disable、TT分割・Unicode |
| 同 `:53,66,79,93,99` | 要求順、空DEVNAME、制御seed、VAR未知、空SEND/未知USERVAR | 全要求permutation、ESC名、不足seed、重複変数、単名DEVNAME複数要求 |
| 同 `:114,130,139,146,243,253` | plaintext全文、trim/uppercase、空/長さ10・128境界、password内VALUE escape、userのみ認証無し | U+3000保持はtest名にあるが139の本文入力には無い、補助面/uppercaseで長さ変化、全escape byte |
| 同 `:182,200,222` | seedをcallbackへ渡す、成功substitute/seedのescape、同chunk後続TTをISまで待つ、seed無し/Promise reject時plaintext不使用 | 別chunk stash、複数認証連鎖、sync throw、send/crypto/handler throw、close中resolve/reject、timeout/量上限。成功/失敗assertは部分文字列で、全文一致ではない |
| 同 `:268,277,290,296` | 同chunk複数record、交渉後の分割IAC IACと途中option、送信IAC二重、未知SB中IAC IAC後の復帰 | 全cut分割、空record、欠損EOF、不正SB終端、send失敗、handler再入・例外、サイズ |
| 同 `:310,334` | KBDTYPE/CODEPAGE/CHARSETの順と未指定時不在の全文 | 数値範囲/NaN/負値、Unicode文字列 |
| `test/nvt-text.test.ts:81-130` のTelnetLayer群 | 受信終端NVT、commandで分離、escaped IAC、EOR/単独BINARY後record、一括未交渉EOR、TTではNVT維持 | 未交渉EORの分割非同値、無効化、NVT callback再入、close |
| 同 `:19-67` nvtTextToWtd群 | 先頭/再開、CR/LF、最下行LF、ENQ、HT等無視、BS/負SBA、画面端cursor wrap | ASCII全表、VT/FF、空入力、不正geometry、大量入力、最終画面の全挙動。`:132`以降はSessionへの結線で別scope |
| `test/telnet-printer.test.ts:27,43` | userVars指定順/表示汚染無し | 冒頭27のassertは順と不在中心でraw全文までは固定しない |
| 同 `:74,86,99,116,123` | DBCS/SBCS/HPT申告、値なし/raw ESC+NUL、既定CONF、DBCS/SBCSの主要全文 | HPT-SBCS116はASCII899の相対順のみ。Telnet汎用raw範囲/重複は別 |
| `test/associated-printer.test.ts:26-74` | 表末尾/auth後ろ、加工なし、小文字空白、下位8bit/IAC、補助面UTF-16、空白/制御のみ除外 | 通常ascii helperと同じUnicode処理とは主張できない。`:75`以降はSession結線 |
| `test/trace.test.ts:49` | Replayのsend→次rxという同期再入を伴うDO TT後record | SB応答再入、NVT callback/record callback再入、元feedにtailがある時の順。`:66`はReplay単体close |
| `test/startup-reject.test.ts:216` | Session登録後remoteclose→遅延DO NEW_ENVIRONで投げずSESSION_CLOSED | send自体がthrowするcatch経路、onClose未登録、sendRecord、認証中close/受信停止。fixtureはclosedの後にonClose通知済み |
| `test/katakana-variant-charset.test.ts:43-51` | Session設定がCHARSET申告へ届く | Telnet parser自体の追加境界ではない |

補助fixture `test/helpers/fake-transport.ts:4-55` は送信時closedを検査せず、feed後closeの受信も止めず、emitCloseもone-shotを強制しない。通常FakeTransportだけでは「本物Transportはclose後throw」を検証できない。`src/trace/replay.ts:29-35,60-69` はsendから同期advanceするので、再入oracleの起点として使えるがsend内容との厳密一致は自動で検証しない。

## 合成 oracle 候補・設計への申し送り

以下は提案であり採取済み契約ではない。原版実行の観測値をfixturesへ入れる前に、入力/操作順と出力/event順を明示する。

1. **交渉 matrix**: DO/WILL/WONT/DONT × 対応5種+未対応の両端、重複、disable後data、IAC未定義command。送信chunkとNVT/recordを同じordered logへ保存。
2. **分割**: 合意後record/TT/SB/NEW_ENVIRONを全single-cutとbyte-by-byte。NVTは「結合byte列」と「callback chunk」を分け、未交渉EOR一括/分割を独立fixtureにする。
3. **SB異常**: 空SB/1byteSB、未知option/subcommand、IAC末尾、SB内IAC+不正byte、その直後の正常SB/record。EOFは各5状態でcloseし、原版が無通知なのか観測する。
4. **NEWENVIRON**: empty/VAR名前なし/USER/未知、USERVAR全表/単名/未知/重複、seed8byteに00/01/02/03/ff、seed不足0..7、seed無しの後続要求、table重複名、rawに全制御/IAC。env escapeとTelnet escapeを別層で確認。
5. **認証**: 合成Promiseをresolve/rejectする時点を制御し、同chunktail/別chunk/認証2連続/空feedを区別。失敗乱数は注入可能なoracle環境または限定構造assertで扱い、毎回異なるseedをgoldenへ直書きしない。
6. **close/error/send**: 明示close/remote通知（登録あり・なし）/error単独/交渉send throw/sendRecord throw、close前後のNVT/recordの有無。認証中close→成功/失敗、同期throw、finish内throwを独立に隔離して未処理Promise rejectionを見落とさない。
7. **再入**: option/SB送信→直ちにfeed、onRecord→feed/close/throw、onNvtText→feed/close/throw、元feedにtailがあるケース。状態復帰だけでなくイベント順・消費漏れ/二重処理を比較。
8. **資源**: Rustではrecord/SB/stash/送信長と出力event量の上限、checked算術、認証期限/取消、close後所有buffer解放をdesignで明示する。原版には上限が無いため「原版と同じ」を理由に無制限確保を採用しない。

## scope 漏れ防止

- このsliceの正規化境界にTransportの実socket/TLS、password計算実体、完全SessionやWTD適用を混ぜない。一方、外部認証要求/完了/失敗、送信失敗/remotecloseの入力契約を落とすと現TelnetLayerの状態を表現できない（F1/F6）。
- onClose登録でのみclose認識する構造、WONT/DONT後のsticky flag、初期NVTのchunk依存、unknown/invalidSBの捨て方は互換差を明記する候補。ACS直読/合成観測前に「正しいはず」で修正しない。
- `answerEnvSend` はexportされるpure入口であり、TelnetLayer全体の回答fixtureだけでは単名/空/不足seed・table provider呼出回数を取りこぼす。DEVNAMEはvalue provider評価回数が採番回数になるため、全表+単名の複数要求を含める（`telnet.ts:351,493-526`）。
- 装置名展開・起動record・GDS・AID・プリンター申告の個別索引は本書の外。参照testは結線境界だけを挙げた。外部ACS確認と安全な実機観測、RustAPI/資源上限の数値は未確定。
