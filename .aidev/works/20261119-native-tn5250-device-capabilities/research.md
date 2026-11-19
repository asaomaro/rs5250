# 調査 — TN5250拡張書き込みと能力申告

同梱されているACSの acshod2.jar からDS5250、PS5250、FFT5250、Field5250、ENPTUI5250を展開し、該当箇所を読んだ。別JVMの合成GDSを使い、素のACSが初期化した画面サイズとCCSIDを保持して処理した。D9/54はSBAを移した2経路で各112件、D9/70〜72は独立2回の各96件と直接WSFの比較を記録した。実測の入力と出力はverification配下に保存した。

## 判明した事実

- F1. ENPTUI5250::processWriteDataは0x40を0x80より先に選ぶ。後者の主部はフラグ1、予約1、EBCDICデータ。入力欄の先頭の一致を求める。SBAが欄内でも先頭外、欄なし、フラグ解釈不可は0x10050140。欄の容量超過は0x10050141。否定応答の後ろの文字は描かなかった。37/939と2寸法の各起点で反復した。
- F2. PS5250::eraseField_Workの非バイパス欄は消去してから書く。EBCDICのNEWの後に同一WTDでZを載せるとNEWZになり、SBAは新しいデータの末尾以降に進んだ。MDTが0x0800の欄はそのまま、MDTなしもそのまま。バイパス欄は上書きした先頭に続く既存セルを保持した。空データは消去してSBAを維持する。
- F3. EBCDIC本文中の00・01・04・11・15・1Dなどは別のコマンドに分けず物理バイトとして書いた。939では0E 45 41 0FにSO・二桁・SIの役割が付き、37ではDBCSロールが存在しなかった。PS5250::writeStringの通常進行は画面全体の長さで丸める。両寸法の最終4セルをちょうど埋めると、後続文字は先頭セルへ書かれた。
- F4. 継続欄の容量は鎖全体で、途中セグメントのSBAがそのセグメント先頭なら書き込み全体は鎖頭から始まり、後続オーダーは指定SBAを使った。4+4+4に10文字を書いたときはABCD、EFGH、IJと分割した。939でSOが区間末尾に入る例と複数DBCS組が区間をまたぐ例で、次の区間にSO、前区間の末尾にSIを再構成した。37は区間の物理容量で単純に区切った。継続欄のSFはRustのFCW 0x86入口で未実装で、READと編集も現在は明示拒否する。
- F5. 0x8680の単一欄に横幅の端を越えて語を書いた。端に掛かる最後の語を次行頭へ移し、前行末尾に3セルのNULを残した。SBAは書き込んだ物理長で進み、語送りではユーザーカーソルを復元する。継続と語送りは別処理で、既存RustのSFに語送りの宣言と編集がない。
- F6. 0x40側はCCSID 13488・17584・1200を選び、他値は0x10050155。C0もUnicodeを選択する。欄先頭では収まるときだけ消してMDTを保持し、欄内部は消去無しで上書きした。測定したACS環境では10セル欄に6コード単位を受け、11は0x10050141。processCCSIDbasedWriteDataの環境依存長分岐と、Field5250の欄表示長を区別する。奇数本文の最後のバイトが物理面に現れない観測は既存D24と一致した。プロジェクト既定の情報保持を優先し、現行Rustの奇数拒否を維持する。
- F7. ACSのD9/70はrecord長81・field長68。field先頭から数えるオフセット5・27〜33はDBCS有無、43・49はUnicode設定、47は画面サイズ0x11/0x31。50/51はENPTUI有効で0F/C8、無効は0/0。58/59の01/01はENPTUI・DBCSの両方が有効な場合だけ。65のHTML DDSは独立。候補16構成の独立GDS 2回が完全一致し、直接比較の異常を除く80件とも一致した。D9/71、D9/70のmode 1、D9/72の形は既存F8と同じだった。
- F8. IBMのQsnQry5250 Device capabilities定義でfieldの50/51はそれぞれdevice capability byte 4/5。byte 4の0x02はウィンドウ、選択欄、バー、部分保存・復帰に加えて画面印刷、継続、カーソル進行などを一括で示す。byte 5の0x80はD9/54、D9/55、語送り、DBCS継続の一括申告。0x40は全点アドレス指定のGUIを示す。ACSは有効時に各値をまとめて返すため、未実装の構成要件の調査が能力申告の前提になる。 [IBM Query 5250 API](https://www.ibm.com/docs/en/i/7.5.0?topic=q-query-5250-qsnqry5250)
- F9. ACS ENPTUI5250::processWSFOrderのD9既知型は50〜55・58・59・5B・5F・60・61。D9/55は定義・解除・ジェスチャー中の状態とマーカーを持ち、公開された選択・スクロール入力と別系統。Rustは55以外に主処理の入口があるが、54のEBCDIC、関連FCW、D9/70の一括申告は現時点で未実装。未知D9/5Aの0x10050111は合成両CCSID・サイズで確認した。
- F10. 移行元の既存DSM WRITEDATAでは、通常欄へのNEWZ、先頭外と長過ぎのCPFA304、継続欄のABCD/EFGH/IJをACS Coreとホストの双方で確認した記録がある。今回はそのD1〜D4を種に別SBAへ広げた。現PUB400にその専用オブジェクトがある状態は未確認。D9/70〜72を標準運用のホストが要求する機会は未確認であり、標準接続の既存記録と合成照合を区別する。

- F11. EBCDICはField5250::getLengthの最大返送長を使った。宣言6、最大返送12の欄に8バイトを書け、直後のZはその8バイトの後ろに現れた。明示Unicode欄の長さ10では、狭い文字6個は全部反映されたが、幅2の文字6個で既存の終端属性に達すると最後の1個が消えた。奇数本文と同じ情報損失の扱いを設計で明示する。両CCSID・両寸法・別SBAで反復した。

- F12. 最大返送長0x800CはField5250::getLengthのsigned short変換で負値になる。空・8バイトの両方で0x10050141を返し、後ろの文字を適用しなかった。CCSID 37・939、両寸法、別SBAの16件を記録した（acs-signed-capacity.json）。

- F13. F3のUnicode Data Stream無効のEBCDIC観測と別に、Rustの既定物理モデルと同じFull Unicode有効で、埋め込み制御とSO/SIを各8件照合した。37でも939と同じSO/Lead/Trail/SIになった（acs-full-unicode-ebcdic.json）。EBCDICの書き込みは既存Full Unicode共通経路を使う。

## 実装と調査の入口

- 受信は datastream/structured.rs::apply、既存書き込みは datastream/text.rs::write_unicode、共通物理面とSBAは datastream/write.rs、欄の消去は datastream/control.rs::erase_one。
- 能力返信は datastream/query_reply.rs::device_field と session/config.rs::DisplayOptions::prepare。D9/72とGDS・EORの長さは既存 session_query.rs の資産を使う。
- 継続・語送りは datastream/field.rs::start_field、screen/field.rs、保存・入力・返信が関わる。D9/55のマウス操作と画面印刷の入口は、機能を受けるホストと利用者の経路を別に測る。
