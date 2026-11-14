# 調査: TN5250のwire・端末申告・起動応答

## 調査の問い
- Q1: 原版の公開/内部入口、受信状態と分割、非同期/close/再入の契約は何か
- Q2: ACSと原版が一致する意味、矛盾する古い判断、情報損失の例外は何か
- Q3: 原版契約/独立目標を何から採り、実機で安全に何を確定できるか
- Q4: Rustの出力先/共有語彙/依存と、size/Unicode/秘密/所有の境界は何か

## 判明した事実

### F1: 原版の表面と対象seam
起点は移行元commit c4b69ea4dd84aedf6a016b81a8656806d6867157の `packages/tn5250/src/index.ts`。TelnetLayer/options、GDS parse/build、terminalType/isDbcs/printerType、AIDがroot公開で、device/NVT/startup/bytesとprinterDeclaration/answerEnvSendは各moduleのexport。browser.tsはstartup一覧とisDbcsを別入口から出す。完全Session/画面/traceは別の責務である。rootが該当src全体を直読し、[内部索引](research-support.md)と[Telnet索引](research-telnet.md)のアンカーも照合した。

### F2: 原版の受信・終了・再入は理想化できない
`telnet/telnet.ts::feed/handleIac` は5状態、初期NVT、DOまたはWILLのBINARY/EORに一度応じると永久にrecord側へ移る。WONT/DONTでは解除せず、重複への応答も抑制しない。交渉前の同chunk A+IAC EORはrecord A、別feed A→IAC EORはNVT A+空recordとなった。rootの新しい合成実行を[保存](original-boundary-observations.json)した。交渉後のrecord分割同値と、NVTのcallback chunk境界は別契約である。

`close` は交渉送信を止めるだけ。実測で認証待ち→close→resolve後にstashからrecord Aが通知された。認証callbackの同期throw後はpausedが残り、後続Aをfeedしてもevent無し。NVT handlerから同時にBを再feedすると、Iac状態のままでBが通知されなかった。いずれも `telnet.ts::resume/feed/flushNvt/sendDuringNegotiation` の直読と一致。これらを正常な終了/所有の規則としてそのまま採用しない。Rustのcallback/asyncの表現と安全な差はdesignで定める。

### F3: ACSのoption交渉は両方向の合意と解除を持つ
rootがjarの `Telnet::reset/receive/negotiate` と `NVT5250::process_outbound` をCFR生テキストで読んだ。ACS表示用はBINARY0/ECHO1/SGA3/TT24/EOR25/NEWENV39を扱う。原版に無いECHOも対応する。重複DO/WILLを抑制し、成立済み側のDONT/WONTへWONT/DONTを返し、その側を解除する。BINARY/EORのいずれかが**両方向成立**した場合にだけNVTから生データへ移る。

実ACS receiveで256 option×4commandと、対応6 optionの長さ0〜4全command列を観測した。[3070観測行・3046固有入力](acs-option-observations.json)は別JVM2回で全一致し、package=falseのコアとも一致した。例DO0/DO0/DONT0/DO0はWILL0/WONT0/WILL0で、2度目DOへの応答は無い。

別のDataStream sink経路でも、初期ABCは合成WTD、DO BINARYだけの後のABCも合成WTD、続いてWILL BINARYが来て初めてraw414243となった（[手順/自作source](acs-probe.md)::WireRouteProbe）。原版の片方向で成立・sticky flags/重複応答はACSと矛盾し、過去の判断を根拠に残せない。

### F4: ACSのIAC/SBの差と情報を捨てる例外
`Telnet::receive` はSB中のIAC NOP/EOR/SBを消費してSBを続け、option交渉が挟まれば処理後SBへ戻る。原版はIAC SE/IAC IAC以外でSBを全破棄する。実ACSの[265 frame観測](acs-frame-observations.json)は別JVM2回で一致し、SB TT SENDの途中にNOPが入っても正しいTT ISを返した。

一方、ACSは通常データ中のIAC GA(249)や未知command123の後ろのBをoption byteとして捨てる。A/IAC GA/B/EORとA/IAC123/B/EORの両方でdata41のみ、NOPを挟んだ対照ではdata41とdata42が届いた。これらの情報損失は独立した例外判断が要る。ACSの固定SB buffer64byteの境界外参照や無効受信を、Rustの無制限蓄積/メモリ安全の仕様へ混ぜない。 対抗レビュー後の追加ModeBoundaryProbeは実NVT/DS/PSへNOOP headerを0/5/10byte与えてBINARYを解除しNVT Bを送った。別JVM2回とも、空/完全headerではBが1字だが5byte途中ではBが0字で例外無しだった（acs-mode-boundary-observations）。この混在境界も黙った情報損失として残さない。

### F5: NVTのWTD合成は原版とACSが一致
rootが `NVT::NVT_process_outbound/address` と `NVT5250::NVT_initialize_outbound/NVT_terminate_outbound/flush` を直読。ASCII95byteの表、CR/BS/ENQ、LF/VT/FFの次行全空白、負の剰余、初期pos0の空白と置き直し、終端ICが該当する。

実ACSで80×24/132×27の2寸法×6signed cursor×全256byte＝[3072入力](acs-nvt-observations.json)を別JVM2回観測し、原版nvtTextToWtdの全byteと最終cursorが一致した。これはWTD生成の証拠であり、最終画面の全適用結果や全geometryの検証ではない。大きなLF反復の出力量はinput×colsで増えるため独立予算が必要。

### F6: 装置名はUTF16と状態を持つ
`device-name.ts` はsession先頭2unit/小文字1unitの0prefix、記号とampersandの位置、uppercase後非切詰め、乱数の初回使用と低位桁先行、canRetryとnextの別責務を持つ。rootが `AutoDeviceName5250::getAutoDeviceName/getClientID` と `NVT5250::insertVariable(DEVNAME)` を直読した。

実ACSで合成computer/userを明示供給し、乱数開始1294/46654、session名aの[12pattern×40要求](acs-device-observations.json)を別JVM2回観測。原版の対応する全結果とも一致した。ß/İ/補助文字/10unit境界も含む。実OS user/machine名やhostは採らない。 design中の追加確認では負roomになる2patternを別JVM2回ともStringIndexOutOfBoundsExceptionとして確認した（acs-probe::DeviceEdgeProbe）。記号無しの5回retryは原版独自拡張である。envのlive共有、JS宣言外start/random、負room、Unicode全域のuppercase/version差はこの12系列で網羅したとはしない。

### F7: NEW-ENVIRONと認証は別の所有を持つ
`telnet.ts::answerEnvSend/serverSeedOf/javaTrim/envValue` をroot直読。要求順と表順、値なしVALUE印、raw優先、DEVNAME providerの評価回数が意味を持つ。userはJava trim/uppercase、passwordは末尾ASCII space除去と長さ判定が異なる。通常文字列はcodepointの先頭unit、associatedPrinterは全UTF16 unitの低8bitで、UTF8へ統一すると原版wireが変わる。

rootが `NVT5250::Process_SB_NEW_ENVIRONMENT_SEND/insertUser/insertVariable/getHostDeviceOptions` を直読。実ACSのSBCS/DBCS×HPT有無の[4 printer宣言](acs-env-observations.json)は、原版printerDeclaration→TelnetLayerの全wireと一致した。表示はCP37/USB/charset697の表を新しい実機wireでも確認した。

通常ACS GUIのbypassはencryptedで、計算はこの層の外である。ssoType3を合成注入したlegacy cleartext5例も観測したが、非ASCIIではPasswordCipher復号長/Charset buffer容量由来のpadding、孤立unitの?化、USER内制御の生挿入が見えた。String/char[]のCipher経路でも同じだった。これはASCII認証の一般化や正常Unicode passwordの根拠ではなく、実host認証では未確認。原版cleartextの拡張契約・入力表現・安全なfail/乱数/closeをdesignで明示する。実資格情報をこのprobeへ渡していない。 追加EnvironmentEdgesの制御byte入りseed2例と名前prefix2例も別JVM2回で一致。ACSはseedを別VARとして再読し、DEVNAME_EXTRA/KBDTYPE_EXTRAはsuffixを捨て既知prefixで回答した。原版の8byte skip/完全名照合という情報保持策には実測根拠がある（acs-env-edge-observations）。

### F8: 起動/GDS/語彙とcall policyを分ける
`startup-record.ts` はCP037固定、code形で候補化し、names全域が揃った時だけsystem/deviceの両方を読む。末尾raw00/40のみ削る。`startup-codes.ts` は29codes/成功3、Object.keys順、prototype名のJS観測がある。rootは `DS5250::processStartUpConfirmation/extractNameFromStartUpConfirmationRecord` のCP037とbyte trimを直読。unknownやI906の採用/装置名更新はdisplay/printer Sessionのpolicyでありpure parserへ移さない。I906の実機見え方は未確認。

`bytes.ts` のu16は残1byteで失敗時に1byte進み、bytes/peekUpToは共有view。GDS parseはLL→type→可変headerの順、dataは借用view。buildはpayload65525を超えてもu16へ巻く。Rustの安全な拒否とborrow/owned表現はdesign事項である。CLIENT_FLAG2=80はgeneric builderの既定ではない。ACS `DS5250::sendAll` はflag2=80、sendAidのSRQ/TestRequest/Attention枝は0を生テキストで確認した。否定応答/flag recordまで一律80へ変えない。AIDは34直接codeとheader専用3キー。定数exportは未実装の画面機能が完成した意味ではない。

### F9: 実機交渉は2回とも原版/ACSの送出が一致
.env.verifyを読み、ignore済みlocal環境を `node --env-file` で渡した。ユーザー指定hostへ表示交渉だけを2回行い、各回1017受信byte/5chunk/2record、原版8応答/122byteだった。受信chunkをmemory/pipeで実ACS NVT5250へ再生すると、全8応答/122byteが一致した。[匿名数値](live-evidence.json)。USER/passwordを送らずログインせず、装置名/資産の明示作成をせず、接続終了で閉じた。hostの本文/識別子/seedを保存しない。

この経路はACSの実socket/fullSessionやRustの実装を検証したものではない。Rustが凍結した後に同じ安全な経路で再確認する。

### F10: Rust側の出力先と通常試験
既存workspaceはbase/ebcdic/scs/server/desktop、base::As400Error/ErrorCodeと共通logger、raw UTF16/socket/font/幅、ebcdicのnormal factoryが存在する（各crateのlib/型）。Node比較資産はreferenceへ隔離され、contractsはtagged UTF16/IEEE bits/undefined/optionalを保存する。新TN5250領域は未作成。共通baseを再実装・再輸出せず、wireだけの段階でhostserver/画面を引き込まない。

通常Cargo試験は保存済み合成値のみで動く。原版oracleは他のreference採取器と同じ明示実行/環境限定/原版外未作成先/出所指紋/2回採取を採る。JSのprototype・不正number・任意containerとRustのtyped入力を区別する。全close/error/非同期成功失敗とサイズの目標は原版値から作った正解にせず、意図した差を別保存する。

## 影響範囲
新 `crates/tn5250` と `contracts/tn5250-wire` / `reference/tn5250-wire-oracle` を候補とする。公開model/エラー・receive→event/認証完了の境界はdesignで確定する。既存base/ebcdicと両OSのserver/desktop回帰、SCS HTML smokeを維持する。親T10全体/transport/画面/Session/trace/全serverは未完了へ残す。

## 実現性 / リスク
- 実ACSのoption合意・SB規則が原版と矛盾した。最初のoracleを無条件のRust期待値にしない。情報損失の例外は入力/独立観測/理由を対応させる
- 非同期処理・秘密・entropy・close/期限と、JS callback再入/live参照をRust所有モデルへどう写すかは重要な設計判断。未知の結果を同じはずで埋めない
- raw UTF16、Java/JS trimとuppercase、通常asciiとassociatedPrinterの反復差、prototypeと整数型外を混ぜない
- resourceはpending record/SB/認証stashだけでなく、受信/返信/イベント/変数/文字とNVT展開を確保前に検査する。GDS16bitを黙って巻かない
- ACS表現は写さずfactsだけを使い、source/class/jarはscratchに留める。合成probeは自作であり秘密・host contentsなし

## 実装アンカー
- A1: 原版 `src/telnet/telnet.ts::TelnetOptions/TelnetLayer/feed/handleIac/handleOptNeg/handleSubnegotiation/answerEnvSend` と `transport/types.ts` — 主状態・認証・応答。新候補 `crates/tn5250/src/telnet/{mod,environment}.rs`
- A2: 原版 `telnet/device-name.ts` 全体 — UTF16 pattern/状態/再試行。新候補 `src/telnet/device_name.rs`
- A3: 原版 `telnet/{nvt-text,startup-record,startup-codes}.ts` — WTD/CP037/語彙。新候補 `src/telnet/{nvt_text,startup}.rs`
- A4: 原版 `protocol/{bytes,gds,constants}.ts` — byte借用/エラー/16bit/全定数。新候補 `src/protocol/{bytes,gds,constants}.rs`
- A5: 原版 `session/{terminal-type,aid-keys}.ts` — 申告4組/DBCS集合/34+3キー。新候補 `src/{terminal_type,aid_keys}.rs`
- A6: 既存 `contracts/scs` と `reference/scs-oracle/{generate,values}.mjs` / base-support採取器、F3〜F9と本workのacs/境界数値 — 新採取器/保存契約/独立目標。F1のsrc/dist指紋も採る
- A7: 既存base::errors/log/whitespace/device_envとebcdic::codec、Cargo.toml/lock — 所有元と既存語彙。新crate lib/model/resourceはdesignで位置を確定
- A8: 既存 `scripts/native-smoke.py/windows-smoke*.ps1/scs-html-native*`、本work live経路と自作WireReplay — 両OS回帰/Nodeなし/凍結後実機比較。新pure probeの公開方法はdesignで確定

## 実装時の注意
- 上記は変更前snapshot。line詳細/既存testの範囲は内部索引にあるが、原版コメントの未確認を新しいACS事実としない
- USER/provider/DEVNAMEの評価順はwireと採番回数を変える。生成を先に全評価してから要求に合わせて並べ替えない
- close後の遅延認証完了や誤tokenが別接続へ作用しない境界、ログ/Debugに資格情報や実機recordを出さない型をdesignへ含める
- 新規ホスト資産・printer session・パスワード誤入力実験は行わない。未確認の実機境界は親へ残す

## designへの申し送り
1. F3の矛盾を明示して原版のsticky/片方向合意/重複応答を撤回し、独立ACS目標を持つ。F4の実測情報損失には独立した例外判断を残す
2. callback-driven Transportを単に直訳せず、イベント/認証要求と完了/close/失敗・entropy・所有とメモリ予算を具体化する。原版/typed Rust/FFIの違いを明示する
3. raw UTF16のview/upper/Java trim/低8bit、GDS失敗offset/借用と最大長、NVT有効geometryとsigned位置/出力予算、start code一覧順/prototypeを定める
4. 根拠付き設計を対抗レビューへ渡し、tasksにoracle→基礎model/bytes→device/declaration→startup/NVT→environment→telnet state→最終検証の具体的アンカーとACを置く
