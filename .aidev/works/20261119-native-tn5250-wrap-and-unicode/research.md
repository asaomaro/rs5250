# 調査 — TN5250の語送りと複合Unicode継続欄

## 原典と観測

IBM ACSの acshod2.jar からField5250、FFT5250、PS5250、DS5250とENPTUI5250の該当箇所を直読した。ACSコアをネット接続せずWTD、キー、READ、保存・復帰で駆動した。37・939の24×80／第5行と27×132／第7行で実行し、前者はキー分配、後者は操作メソッドを用いた。両経路の計408件の語送りと520件の混合定義・操作を記録した。別プロセスに分けた複合語送りの計8試行は、応答がなければ各5秒で終了した。入力は合成データ。現在のPUB400の専用DSMは未確認。原典コードは持ち込まず、測定値と手順を記録する。

- 語送り、FFW、DBCS、登録順、画面とREADの観測は verification/acs-word-wrap.json。
- Unicodeの各区間の表示とASCII・UTF-16返送、保存と複合語送りの期限は verification/acs-unicode-continued.json。
- 旧TypeScript作業の20260930-word-wrapは、物理欄(5,70)を社内IBM iのDSMで2回駆動したACS測定を記録している。語送りのNULとREAD MDT／ALTによる空白変換を今回の別入口の観測と照合した。

## 観測事実

- F1. Field5250の0x8680は独立したWrapフラグ。単独欄で宣言幅が物理行をまたがなければフラグが落ちる。継続欄では頭のフラグを子へ継承し、両FCWの順は問わない。子だけに指定しても頭がオフなら子もオフ。単独欄に必須埋め・自己点検・符号付き・右寄せ・I/O・DigitsOnly・NumericOnly・Dupを組み合わせると0x10050125。継続欄は先に継続欄の定義規則を用いるので、後者4種は受理した。短い単独欄でフラグが落ちる判定はこの拒否より後。FFWだけ更新する同位置SFでは通常の再利用規則を保つ。
- F2. PS5250.processWordWrapは編集点から空白またはNULの次へ戻り、後ろの末尾NUL、空白に接するNUL、連続NULを整理する。単独欄の境界は物理行末、継続欄は登録された区間末。境界で語が切れそうなとき直前の空白・NULの後ろへ欄内のNULを足す。区間全幅を占める空白なしの語は送らない。最後の区間にはその先へ送らない。挿入されたNULがカーソルより前なら補正する。書き込み候補が収まらない場合、語送りだけ適用せず、受理済みの入力は維持する。通常入力・挿入・Delete・Backspaceの例は空白とNULを区別し、独立欄を変更しなかった。
- F3. PS5250.processCharKeyStrokeは標準の文字処理・カーソル検査後、次欄進行や自動AIDで抜けていないときに語送りする。Deleteは削除成立時に語送りする。Backspaceは削除へ委譲する。Erase EOFは消去を行う。ENPTUI5250.processWriteDataはD9/54のEBCDICを配置した後で語送りし、元のカーソルとSBAを維持する。合成の連続17バイトを書いた例では、幅11の第一区間の最後にNUL2個を足した。先頭に対する書き込みで未編集だった欄は、語送り後もMDTが立たなかった。WTD・端末入力の両方に接続が要る。
- F4. 939のOnly/Pure/Eitherでは宣言にフラグがあっても語送りの入口ですぐ戻る。Openと通常欄はSO/SIとその内側の境界を語送りの判断から除外する。Open編集が完全な全角を次区間へ渡してから語送りに進む。939のOnly/Pureへの半角とEitherへの混在入力の3例では、直接メソッドとキー分配で受付済みの字が異なった。語送り入口はいずれも処理を行わなかった。逆SBAの3区間は配置に成功し、語の区切りは登録順だった。カーソルの補正と編集点の位置変換には物理順が混じる。頭より前に末尾を置いた別ケースでは完全な並びが登録されなかった。
- F5. ネット保存・全復帰でWord Wrap、継続印、MDTを復元した。UnicodeのFCW90/91と最大返送長FCW92/93は各区間固有で、FFW/DBCS/Wrapと違って頭から継承しない。Unicodeの有効な欄長は、宣言幅8でも初期値は狭いUTF-16コード単位4個に相当し、全角を置くと物理上の末尾が移動した。最大返送長4／12の指定は返信の単位数とD9/54 EBCDICの区間割付に影響した。既存実装が管理する宣言長と有効幅を分けて扱う。
- F6. ENPTUI5250.processCCSIDbasedWriteDataはUTF-16を一度に一つの物理区間へ書く。継続欄の頭へ12単位・欄の宣言8では0x10050141。区間先頭を指した場合は対象から後ろを消去し、今回のUnicode書き込みは対象区間へだけ届く。末尾→中間→先頭の書き込みで後ろの値が消えた。区間途中からは消去せず前の文字を保った。長いUnicode書き込みで有効幅を越えた例は、一部の値だけを書いた。D9/54 EBCDICは別の処理で、子を指しても登録順の頭から割り付ける。独立欄への書き込みは観測しなかった。
- F7. DS5250のREADは頭のUnicode属性で本文形式を選ぶ。通常READのUnicodeはUTF-16、変更READのUnicodeはSBAとTD・長さ・UTF-16。Unicode頭のACS返信は中間・末尾を送らず、各区間にあるひらがな、補助平面、末尾の値を欠いた。EBCDIC頭は子のHost planeを連結する。37ではUnicode由来の未表現の文字が0x40になり、939でも代替バイトになった例がある。元の文字へ戻せる場合は生の規則を再利用できる。画面にある文字を失う場合の返送契約を設計で決める。
- F8. ASCII／全角の上書き・挿入・Deleteは複合Unicodeでも通った。子からのDeleteはその有効範囲と次区間の値を使って詰め、末尾の文字が中間に移った。挿入では子の先頭がNULに動くなど区間をまたぐ変化があった。既存の文字単位と保存対象を保持する要件を適用し、区間の最大長と全体の入力資源から計画する。末尾のEnd、WCC消去、全体・部分復帰の画面情報も両寸法で確認した。
- F9. Unicode頭＋語送りのテストは、CCSID 37、全区間Unicodeと混合それぞれで両画面寸法・2入口とも5秒で戻らなかった。EBCDIC頭＋Unicode子と、全てEBCDICの比較4件は返った。原典のカーソル補正の無制限な後退は採用しない。Unicodeのフォールバック空白を実空白と同一視すると欄の内容を落とすため、境界と文字の役割を保持できる範囲で計画する。

- F10. D4の実装中、Dup・Field Mark・Field Exitと、末尾打鍵の通常／自動Enter／Field Exit指定を両寸法・別入口で36件ずつ測定した。Dupは実効窓を各区間の0x1Cで埋め、Field Markは現在区間の一桁に0x1E、Field Exitは後続も消した。Unicodeの有効末尾はPS5250.processCharKeyStrokeが局所で再計算する。先頭にUnicode属性がある場合、通常の末尾打鍵は次の独立欄へ進み、自動Enterはその区間の末尾でAID、Field Exit指定はその桁に留まった。Unicode属性のない先頭は、同じ鎖にUnicode子があっても後続区間へ進んだ（verification/acs-unicode-local-completion.json）。

- F11. PS5250.reserveRoomForContField、deleteCharInContField、processBackspaceを確認した。継続の満杯挿入、補助平面文字へのDelete、物理アドレスが逆順の挿入を両寸法・別入口で18件ずつ再測定した。Unicode三連区間の満杯挿入はエラー18で内容を維持した。逆順では後続の2区間にそれぞれ一桁を送り、先頭のカーソルは挿入した文字の次へ進んだ。補助平面の削除では両入口・両CCSIDのUnicode三連区間で低位サロゲートだけが残り、末尾の文字も欠けた。削除候補は完全なサロゲート単位で扱う。Backspaceの前区間への移動は現在区間の登録開始位置で行い、前区間には有効末尾を使う（verification/acs-unicode-shifts.json）。

- F12. 正式レビューR1の反例をACSの両寸法・両CCSIDで6件ずつ確認した。D9/54を受理し、U+FFFFの物理2桁を両方ともText planeに残した。Unicode頭の変更READはその値を除外し、頭の通常の文字だけ送った。EBCDIC頭では0x4040又は0xFEFEの代替を送った。明示U+FFFFを、内部で使う65535の埋めと同じ値として扱う実装は画面と返信の対応を失うため、受信時に意味のある値を区別する（verification/acs-unicode-reserved-values.json）。

## Rustの入口

- datastream/field.rsのFCW、FrameField、datastream/saved.rsの固定長欄レコード。通常の画面・ホスト台帳・保存の所有関係を使う。
- datastream/input/navigation.rsの文字完了、input/edit.rsの削除、continued/write.rsとstructured.rsのD9/54 EBCDIC。text.rsのUnicode入出力、既存edit Bufferの文字幅と完全ペアの扱いを使う。
- datastream/reply.rsのUnitsと一度目の容量計算・二度目の出力、continued_plainの登録順・SO/SI。公開DisplaySession、合成TCP、Node.js無しの既存再生プローブ。
