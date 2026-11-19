# 調査 — TN5250継続欄の定義とホスト入出力

ACSの acshod2.jar からField5250、FFT5250、DS5250、PS5250、Save5250Net、ENPTUI5250の該当箇所を直読した。CCSID 37・939、24×80・27×132、Full UnicodeとENPTUIのGDSを測定した。別SBA・別JVMで各192ケース・480レコードを反復し、verification/acs-continued-observations.jsonへ記録した。

## 判明した事実

- F1. 0x8601は先頭、0x8603は中間、0x8602は末尾。先頭だけでも読める。定義は複数レコードにまたがり、間に独立標準欄を追加しても閉じない。独立欄は鎖へ入らない。
- F2. 先頭なしの中間・末尾、途中の別の先頭、0x8604、行またぎ、右詰めの新規継続区間は0x10050125。手前の登録は保持した。既存SBAと一致するSFはFFWを更新し、長さと区間種を保持した。より前のSBAを指定する例で既存欄を使い、新規登録しなかった。FFT5250::checkNewField、isValidContField、Field5250::checkFieldValidityに対応する。
- F3. CFT・SOH・CUは登録済み区間を消す。FFTの未完種別は残り、続く新しい先頭を0x10050125で拒否した。開いた鎖を保存して消去・復帰すると未完種別と鎖が戻り、末尾を追加できた。
- F4. Field5250::set1stContFieldは初期FFW、DBCS種、カーソル進行を頭から継承する。頭だけのMDTは全区間のMDTとなり、中間や末尾の初期MDTは無視された。中間SBAへの再SFではその区間だけのFFWが更新され、そのMDTはREAD対象にならなかった。
- F5. 0x72の全件READは鎖を先に連結し、途中の標準欄をその後に返した。C140C340 C5C6C7C8 C9D14040 E9404040を確認した。0x83の変更READは先頭SBAを1回付け、途中のNULを保存し、最後のNULだけ省いた。中間と末尾のSBAは送らない。開いた鎖でも存在する区間を返す。0x72直後の0x83は抑止されたため、0x83単独の行を根拠にした。
- F6. FFT5250::getFieldContentsは次の区間がOpen/Onlyで、直前SIと次のSOが隣接する場合にその2バイトを除く。939の0E45410Fと0E45420FC100の変更READは0E454145420FC1。全件READは0E454145420FC1404040で、最後の区間で結合した場合はその区間の確保長に2セル分のNULが残る。FFT5250::getFieldContentsが中間連結に使う短縮配列と最後に返す配列が異なることに対応する。37ではOpenのFCWがDBCS種を作らない。WCC1 0x60で鎖のMDTが外れ、0x80で鎖のセルを消してMDTを保持した。
- F7. D9/54は任意の区間先頭を受け、鎖全体の容量を検査し、頭から割り付ける。SBAを指定区間へ戻す。中間からの要求では消去が中間以降だけのため、先行区間を上書きした部分以外が残る。1バイトで中間から要求した変更READは先頭SBAとE7 00 C3 00 E9。長過ぎる本文は0x10050141。
- F8. 939のD9/54は区間末尾でSO/SIを閉じ直す。5+5+5の区間にC1 0E 4541 4542 4543 0F C2を送り、末尾と次区間に代替のSI/SOを観測した。T10-14 F4の4セル区間も参照した。区間容量へ入り切らない後続本文の一部をACSが元SBAの次の通常データとして適用した例もある。Rustの閉じたWDSF境界を維持し、全内容を保持できない場合の扱いは設計で定める。
- F9. 全件ネット復帰は標準・継続区間とMDT、セル、寸法、全件READを戻した。行20だけの部分復帰でも形式とMDTは戻り、領域外の物理セルは空のままで全件READは空白。開いた鎖の復帰に続いて末尾を追加し、変更READで先頭と末尾を確認した。初回は観測器が復帰の合図を16進データに誤変換したため、合図を直して両経路で再測定した。
- F10. 0x8680は短い1行欄では語送りを作らず、行をまたぐと作る。継続と語送りのFCWは両順序で共存し、頭から子へ継承される。語送りと混合FCWは親T10-15の次work。
- F11. 移行元の実機DSM記録は20260921-continued-field-exit、20260928-wdsf-write-data、20260930-cont-o-edge・cont-o-nul等にある。今回はACSの合成受信を使った。現PUB400の専用DSMの配置と利用可否は未確認。

- F12. CCSID FCWを持つ先頭と末尾に別のUnicode文字を書いた。先頭がUnicodeの変更READは末尾を含めず、先頭が通常欄の場合は末尾のUnicodeがホスト面のEBCDICで返った。37・939と2寸法の両起点で反復した。この混合ケースは入出力で情報が消え得るため、後続で閉じた扱いを設計する。
- F13. D9/54の区間補完をENPTUI5250::processWriteDataのbytecode 312〜762とF8のワイヤで照合した。最初に区間の書き込み幅と本文消費の上限を同じ値にし、前区間から継続があればSO用に消費を1下げるか書き込み幅を1足す。SOの後ろに組と閉じるセルが入らなければ次へ回す。終端近くで完全な組を置き、次がSIでない場合はSIと必要なNULを添える。区間の書き込み幅と本文消費は独立する。

- F14. FFT5250::getFieldContentsは各区間を最大返送長があればその長さで確保し、宣言長の物理バイトを先頭へ写す。宣言4・最大8の先頭に続く通常末尾では4個の埋めが連結の中間に残った。最大8を最後に置くと、全件READは0x40で埋め、変更READは末尾のNULとして省いた。最大2はACSの応答生成が不成立、最大0x8004は負の長さで不成立。先頭と末尾、全件と変更、CCSID・寸法・別SBAの各48ケースを反復した。verification/acs-continued-return-length.jsonを参照。

- F15. 頭の後に独立バー、次に標準欄、末尾を登録した。全件READは鎖の8バイト、バーの4ゼロ、標準欄の順。変更READは鎖先頭と標準欄のSBAだけだった。末尾へ再SFしてMDTを下げた直後にWCC1 0x80を送ると、頭のMDTで全区間を消去して末尾のMDTも再設定した。両CCSID・寸法と別SBAの24ケースをverification/acs-continued-mixed-reads.jsonへ保存した。

- F16. CFT後の空の未完を保存し、新規ACSセッションへ復帰すると未完種別が戻り、新規先頭は0x10050125。先頭がある未完も新規セッションで末尾を追加できた。この別セッション観測では旧先頭の文字をREADで確認できず、F9の同一セッションを物理面の根拠とした。SysReqでは元の開いたPS表が局所入力表から退避され、通常解除で戻った。SysReq中に閉じた別表をネット復帰し解除すると、PSは古い開いた表、DSは復帰した閉じた表を保持した。READはDS側のSBAで、セルは退避から戻ったPSのものだった。両CCSID・寸法・別SBAの32ケースを記録した（acs-continued-snapshots.json）。

- F17. 正式レビューR1の再測定で、頭と末尾の途中にD9/54 Unicodeの幅広文字または透過データのSO・DBCS・SIを置いた。WCC 0x80と頭への短いD9/54 EBCDICの両方で、後続のHost・Textは消えた。CCSID 37のFull Unicodeは後続のDBCSPlaneを保ち、939は消した。37の頭ではWCCで消え、短いD9/54の翻訳ではUnicodeマーカーが残る場合だけDBCSロールが戻った。両画面寸法の64点を記録した（verification/acs-continued-erase-planes.json）。

## Rustの入口

- SFのFCWと定義はdatastream/field.rs::start_field、静的形はscreen/field.rs::FieldSpec。現役のFormatTableはdatastream/frame.rs、SysReqの所有はdatastream/transaction.rsとinput/sysreq.rs。
- 混成READはdatastream/reply.rs::walkとreply/selection.rs。現在のfield READは継続を拒否する。WCCと物理消去はdatastream/control.rs。
- D9/54はdatastream/structured.rs::write_ebcdicとwrite.rs::host_bytes。saved.rsは区間種を保持する。現在は有効な鎖の検証と未完種別の表現がない。
