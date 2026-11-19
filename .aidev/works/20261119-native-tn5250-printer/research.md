# 調査 — TN5250プリンターセッション

## 調査の問い

- Q1: ACSが選ぶ装置申告、開始成功・失敗、および接続終了の境界はどこか。
- Q2: プリンターレコード、成功応答、ジョブ終端、CLEARと取消の因果をどこで識別するか。
- Q3: 既存Rustの表示通信路、SCS、認証用providerで何を再利用できるか。
- Q4: どの挙動を合成入力で確定でき、どの実機操作に別の前提があるか。

## 判明した事実

- F1: 同梱ACSの `DS5250P::initializeTelnet` と `NVT5250::getHostDeviceOptions` では、DBCSかつ変換なしが5553-B01、その他は3812-1。プリンターでは `IBMSENDCONFREC` と表示のKBDTYPE/CODEPAGE/CHARSETを送らない。`crates/tn5250/src/terminal_type.rs::printer_declaration` にSBCS/CJK種別、HPT、値の無い項目とraw値を区別する順序付き申告があり、既存wireテストにACSとの比較がある。`TelnetOptions` ではプリンター名展開の指定、明示 `user_vars`、`send_conf_rec` の変更が可能。
- F2: `DS5250P::processPassthru` はGDSの固定側misc1で終了0x40／開始0x80・0x90を先に分ける。開始前に他のレコードが来ると通信を止める。開始後の通常プリンターopcodeは1（データ）と2（CLEAR）。0x40と未知opcodeはSCSに追加しない。表示側は同じ固定側のフラグ開始・失敗を解釈するが、0x40で会話を終端する。プリンターのレコードレベルではその動作を流用できない。
- F3: 同梱 `DS5250P::processScs` は変動ヘッダー長から本文位置を出し、raw flag1が正確に0x08で、かつ本文なし又は0x00一つをEOJとする。0x18はジョブ終了扱いにならない。本文が同じ0x00一つの場合も二つの合成経路からデータとして待機することを確認した。`DS5250P::processClear` は応答をCLEAR_PROCESSEDへ切り替えてジョブを閉じ、`PSNVT5250P::sendEOJ` は処理中のジョブがなければ帳票を作らない。
- F4: `DS5250P::endOfRecord` で返る通常結果は、予約バイト0x01/0x02、末尾opcode 1のNO_ERRORかopcode 2のCLEAR_PROCESSED。初期は応答なし。最後に確定した通常結果は消されないため、直後の通常応答なしレコードでも返る。ACSを別JVMで2回、直接 `processPassthru` と実GDSの `tokenizeData` から呼び、応答とジョブ状態が全項目で一致した。出力成功初期値は合成で設定し、OSの印刷先を開かなかった。`verification/acs-printer-control.json`。
- F5: `PSNVT5250P::endOfRecord` は `sendPrintData(true)` を呼び、印字先を開き、書き、成功してから応答する。失敗で `processPrinterError` に入ると応答待ち。再試行で同じデータをやり直し、取消は `cancelPrintJob` でジョブを捨てて通常応答を選ぶ。一方 `closePrinterIfRequired` のIOExceptionは出力待ちを発生させない。移行元はSCSをジョブ単位に集め、EOJのサイト出力待ちを別途持つため、ACSがデータレコード単位で印字した事実と同一ではない。出典 `20260921-printer-hold-response` と `20260927-printer-hold-cancel`。
- F6: 移行元の複数の実機観測では、5553のEOJは本文なし、HPTのEOJは0x00だけの形式。応答保留中のジョブはWTR、接続を閉じて応答しない場合は別の観測でRDYに戻った。ホスト側からの即時取消はその検証では権限がなかった。プリンター本来の装置登録と出力には接続先の装置利用条件がある。現在のRust作業の `.env.verify` にプリンター装置名と専用ライブラリーの設定はない。現時点でこのworkから実機の装置作成、出力、待ち行列の操作は行っていない。移行元 `20260921-printer-acs-declaration` F2〜F4と `20260921-printer-hold-response` F3/F6。
- F7: Rust `ScsDecoder::decode` は結合した1ジョブを入力に取り、同じインスタンスを使う複数ジョブの間でSPCCのみを保持する。入力と解釈の予算は `ScsLimits` に存在する。ホスト変換後のデータにSCSの意味はなく、型で別に扱う必要がある。新しいプリンター処理が所有するのは到着順の結合とジョブ境界。描画は既存SCSのまま。`crates/scs/src/decoder.rs` と `model.rs`。
- F8: `session/transport.rs::Transport` は直接TCP・検証つきTLSと送信途中の型、`session/auth.rs::Authentication` は外部providerとseedを所有する。`TelnetEngine` は表示と独立のwire所有者で、受信ありの協調時計用にclean境界を数えられる。 `DS5250P` と表示で共有できる設備があるが、起動終了と返信はプリンター固有。既存表示側の純粋ownerをプリンターに入れない。従来のプリンター設定のkeepalive初期値はオフで、ACS `SESSION_KEEPALIVE` に合わせて移行元でも既定を変えた記録がある。明示的keepaliveのOS別適用は追加検証が必要（移行元 `20260930-printer-keepalive-off`）。

- F9: `DS5250::processStartUpConfirmation` と `processDiagnosticInformation` を直読し、`DS5250P` の直接処理とGDSの二つの合成経路でプリンター開始可否を一致確認した。診断なし0x80、診断付きI901/I902で開始、I906と8902では開始しない。移行元 `PrinterSession::handleStartup` が使う共通成功リストにはI906もあり、プリンターの判断へそのまま使えない。診断はGDSの固定位置16から読む。変動ヘッダー長4・5・6・10でも位置16なら判定は同じだった。既存 `parse_startup_response` の基準は変動ヘッダーに依存するため、プリンターでは固定位置を渡す必要がある。`verification/acs-printer-control.json`。

- F10: 移行元 `20260927-printer-hold-cancel` F1〜F5は別の実機で、最終応答を保留中にもCLEARとflags1=0x18のFFデータが届くことを複数回観測した。保留を解いた後の応答はNO_ERROR、CLEAR_PROCESSED、NO_ERROR、追加CLEARへのCLEAR_PROCESSED。FFだけの物理印刷は今回の計測に含まない。

- F11: 既存 `ScsDecoder::decode` は合成図形命令やDBCSペアの末尾が途中でも、その前までのページを返せる。後続のジョブ境界が明示されても復号が全部終わったかは戻り値から分からない。`crates/scs/src/decoder.rs::Job::run` の途中離脱と `decode` を確認した。復号入口の結果を拡張して、従来の帳票利用側の挙動を維持できる。

## 影響範囲と実現性

プリンターは表示とは別のセッションを所有する。プリンター申告・GDS・通信路・認証の境界が既にあり、表示画面を変更せずに使える。SCSが必要になる時点で明示依存を追加し、通常の画面利用者へ印刷の依存を強制しない。ホストに返した結果と実際の印字・結果公開は区別する。保持するデータ量と期限をアプリに任せるだけでは、レコード量や待ち時間の制約を検証できない。

## 実装アンカー

- A1: `crates/tn5250/src/terminal_type.rs::{printer_terminal_type_for,printer_declaration}`、`telnet/options.rs::TelnetOptions`。装置宣言と既存予算。
- A2: `crates/tn5250/src/protocol/gds.rs::parse_record`、`telnet/engine.rs::TelnetEngine`、`telnet/startup.rs::parse_startup_response`。予約領域・ヘッダー・本文とTelnet終端。
- A3: `crates/tn5250/src/session/{transport,auth}.rs`。ソケットと認証providerの公開境界、終了と送信結果。
- A4: `crates/scs/src/decoder.rs::ScsDecoder`、`model.rs::ScsLimits`。全ジョブ復号と保留状態の寿命。
- A5: `packages/tn5250/src/session/printer-session.ts::{connect,handleRecord,finishJob}`。元版の公開範囲、ジョブ格納、EOJとCLEARの出力判断を確認する参照。

## 設計への申し送り

- ACSの合成結果で、予約2バイトと粘着応答、exact flag、空ジョブ、CLEAR部分帳票の経路を区別する。各AIDのように、プリンターの応答flushもホストが印刷済みと判断したことまでは示さない。
- 出力を待つ場合の取消、終端理由と再接続、紙・PDF側の所有は分けて設計する。合成対向で検証可能な境界と、実機の装置・出力が必要な観測を同じ成功に数えない。
