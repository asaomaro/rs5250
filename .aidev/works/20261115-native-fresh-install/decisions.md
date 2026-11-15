# 決定記録

## D1: 旧Node互換を本体要件から撤回し、削除を先行する

- 背景: ユーザーは「本体コードに初回の移行や互換性に関するコードを持つのは無意味」「完全に新規の利用ユーザー向けで構わない」と明示した
- 決定: 新規ユーザー向けを正典とし、旧API/旧保存形式/JSの癖の維持を要件から外す。必要時のコンバータは別program。screen-primitives workは旧型全member互換を前提とするためCLIでabandonし、T1保存値だけの984a657を履歴として残す
- 理由 / 代替案: 旧設計を維持したまま将来の処理だけ禁止すると、現在のJS数値/旧glyph表現等が本体へ残る。既存codeを棚卸しして削除/置換し、必要な通信・印字・安全機能だけを根拠付きで残す
- 影響: 親AC4/T7/TS API互換方針も更新する。親の全機能Rust化/Tauri採用/Node排除/Windows必須/ACS正典は継続。各taskでlocal commit後次へ進む指示も継続する。full採用は共有model/API/通常試験を変更するため

## D2: nativeの意味を保持し、旧表現だけを撤去する
- 背景: research F2–F9と二つの内部監査で削除対象とprotocol上必要な表現を分離した
- 決定: SQLはString/byte offset、loggerはimmutable文字列contextと単一sink、CCSID819はISO8859_1、932/943は各IBM UCM数値表、SCSは通常body+optional paintを採る。raw UTF16全廃や全行paint化はしない
- 理由 / 代替案: UTF16全廃は実CCSID/ACS ENVを壊し、全行paint化は不要な出力量を増す。WHATWG ShiftJISの継続は実IBM943と異なる。ICUが空出力にする未定義文字も明示置換し情報欠落を数える
- 影響: source互換は要求しない。通常試験はnative仕様へ置換し、過去の全member/snapshot一致は廃止。UCM932の実ホスト一致は未確認で記録を維持

## D3: 直列6taskで新規native仕様へ整理する
- 背景: 複数crateだが今回の単一方針変更を一体で検証する。producer/consumer/API試験は各taskで同時変更が必要
- 決定: subtaskは作らず単一tasks.mdの段階commitとする。各task完了の検証/点検/strict/local commit成功後に次へ。T6は全体検証と記録をcoding内で行い、その後のtest工程でもACを照合する
- 理由 / 代替案: base/charset/TN/SCSの各切替を緑のcommitで確認でき、subtask階層追加は状態管理を増やす。ユーザー指定に従い独立taskの並行実装もしない
- 影響: T1–T6の完了後も全体rewriteの未完了へ続く。旧screen workを再開せず新native screen workを起こす

## D4: T1の空白module撤去にSCSの直接consumerを同時同期する
- 背景: T1実物読解でscs text.rs/decoder.rsにもis_js_whitespaceの参照があり、内部監査の「testのみ」という切分けが不完全だった
- 決定: T1でこの二callsite/importだけをchar::is_whitespaceへ替えてbase旧moduleを完全に除去する。glyph等T4は先行しない
- 理由 / 代替案: 旧symbolの一時adapterを残すよりproducer/consumerを同時に変更し、緑のtask commitにする。原版結果に合わせるための空白集合は新規製品要件で不要
- 影響: T1対象アンカー補足。探索追加1件として記録し、baseに加えSCS試験を行う

## D5: 旧Vue起動のための空APIと通常smoke依存も撤去する
- 背景: rootの入口監査でserver::handleの/api/me・systems・sessions-config・versionは旧Vueを起動するための空互換応答で、native-smokeとREADMEも元repoのVue distを通常起動に要求していた。初回移行コードは無いというF1とは別に、稼働する旧API互換が存在する
- 決定: T5でこれら旧bootstrap handlerを削除し、新規の小さな製品foundation資産をrepo内へ置く。healthz/静的配信と未実装境界だけでNodeなし起動を検査する。新機能UI/APIは後続。designの「暫定で旧bootstrapを残す」は撤回する
- 理由 / 代替案: 名前だけ新UI用と読み替えて旧API応答を残すのはユーザーの不要互換削除指示に反する。元repo未buildでも新規利用者が起動できる構造が必要
- 影響: T5対象にserver::handle、desktop起動probe、Linux/Windows launcher smoke/helper、fresh assetsを追加。旧WSwitness撤去と同taskでpaired変更。設計の補正を独立点検へ出す。T1の実装範囲は変わらない

## D6: native変換の不正入力と置換を明示する
- 背景: T2読解でlower Codec::decodeも旧版に合わせて不完全DBCSの末尾byteを黙って捨てていた。943 UCMの|2はroundtrip/fallbackではなくsubchar1用で、正常な変換表へ混ぜられない
- 決定: lower便利decodeは不完全pairをFFFDで可視化する。~~text保存encodeは不正UTF16をInvalidText~~（保存入口の旧unit型はD7で撤回）。正常scalarのunmappableは一scalar一置換。932/943の未定義encodeはUCM既定subchar FCFCで置換/count1に統一し、|2を正常mappingへ採用しない。元の空出力やサロゲート単位の二重置換へ合わせない
- 理由 / 代替案: 不正な末尾を黙殺すると情報を失う。低層codecの既存返却型Vecは維持し可視置換、textのResult境界では構文不正をerrorにする。subchar1も明示資料へ記録するが、正常decode/encode表の事実と置換policyを区別する
- 影響: T2 native testsとcodec docへ反映。正常SO/SI/pair mappingは変えない。上位stream parserのchunk維持とは別の、一callで完結する便利decodeの仕様である

## D7: 保存用text APIはStringにし、旧unit配列の入口を残さない
- 背景: T2全consumer再確認でCcsidText/encode_ccsid_textはnormal tests以外に利用者が無い。保存用textのVecu16/&[u16]型は旧TS shape由来で、必要なraw wire型とは別だった
- 決定: CcsidText.textはString、encode_ccsid_textは&strを受ける。D6の保存encodeで不正unitを検査する案を撤回し、型で不可能にする。decodeの不正UTFbyte検査とlower CodecのrawUTF16は維持。旧array adapter/overloadは作らない
- 理由 / 代替案: 旧型を残して毎回Stringへ検査/変換するより、新規Rust製品の文字列を直接受ける方が小さく、無意味な旧互換入口も持たない。未定義scalarの置換countは維持し、文字情報を黙殺しない
- 影響: T2 src/normal tests/capability consumerとscratch probeを新APIへ揃え、taskcheck第二roundで新API全体を再点検。旧lossy-unit変異は最終APIで入力自体が表現不能となるので最終mutation合格数に混ぜず、byte変換/末尾保持/置換の変異を最終形へ再実行する

## D8: 旧Legacy拡張の撤去を、ACSの機能不存在と混同しない
- 背景: rootはACS NVT5250.getHostDeviceOptions/insertVariable/insertUserとAutoDeviceName5250原典を再読した。ACSに明示ssoType3（cleartext）自体は存在する。以前wire D4もこの事実を記録済で、削除対象のLegacyCleartextはpasswordのcodepoint先頭unit等を保持した旧TS拡張だった
- 決定: 新規native製品のこのwire APIはNone/Substituteとし、旧Legacy/head-low8の互換受付は撤去する。ACSがcleartext機能を持たないとは主張しない。認証無しからの通常5250 signonと代替認証の機能は維持する
- 理由 / 代替案: 旧拡張を実ACSと同じ機能と呼んで残す理由は新規ユーザー方針で無くなった。将来明示cleartextが必要になればACSの実wireに基づく独立機能として設計し、旧API互換adapterは作らない。現在の実ホスト要件でそのmodeが必要とは確認されていない
- 影響: T3説明/試験から「ACSに平文が無い」という誤断定を排除。TLS無しという接続条件と、password substitute方式の有無は別軸であり混同しない。原典の式/コードは写さない

## D9: 旧TS named-export照合のためだけの公開反射mapも撤去する
- 背景: T3でnormal旧inventory比較を外した結果、protocol/constants.rsのNumericExportと二つのEXPORTS map、sha2 test依存のconsumerが無くなった。rootのcrate内検索でも同map以外の参照は無い
- 決定: 比較専用enum/mapと不要dev-depをT3で除去する。実protocolのnamed constants、必要なdomain listと変換関数は保持
- 理由 / 代替案: 旧TSの全export名を列挙するためだけのAPIを、新規Rust製品に残す用途は無い。定数そのものの意味・値を削ることとは分ける
- 影響: T3対象にconstants.rsを補足。taskcheckでは実定数の値/公開関数を誤って巻き込んでいないか点検する。追加探索1件（本work累計2）として記録

## D10: 失敗しなくなった再試行判定をboolにする
- 背景: plain suffix retry撤去後のcan_retry/can_retry_device_nameはexhaustedと特殊'='の有無しか調べず、旧budget error経路が無くなった
- 決定: Generator/PreparedOptions/Engineの判定をboolへ直接変更し、example/testsも同期。旧Result<bool, WireError>を保持するadapterは置かない
- 理由 / 代替案: 失敗しない照会をfallibleな旧形で残す目的は、新規Rust製品には無い。next生成の実budget/validation errorと照会を分ける
- 影響: wire/採番/stateは不変。新native型として独立taskcheckで点検する。研究snapshotの旧候補signatureより現在のdesign/決定を優先する

## D11: SCSの意味文字とHTMLもnative型にする
- 背景: D7と同じくSCSのsemantic lines/paint text/HTMLは旧JS文字列のためのUTF16配列と孤立unit保持helperを持つ。decoderが実byteから得る値は検証済Unicode scalarであり、raw byte/DBCS状態は別に保持できる
- 決定: LogicalPageの意味本文はString、1glyphのtextはchar、HTML出力はStringとし、旧unit配列の公開入口/復元tag/lossy出口を作らない。raw byte/物理columns/履歴/罫線は維持し、必要なrawUTF16 codecの境界からだけ明示変換する。HTML予算はUTF8 byteにする。OverGlyph/decor.glyphs/旧fallbackは撤去
- 理由 / 代替案: raw wire型を根拠に、意味本文とHTMLまで旧JS形で保持する必要はない。型で1scalar/整形式を保証して不要な不正unit検査・JS-tag受付を減らす。通常body+optional paintという機能上の二形は維持する
- 影響: T4のcore/tests/examples/projection/共有GUIを同taskで更新する。raw metadataの並びは物理columnを保ち、文字列のUTF8 byte位置と混同しない。paintは印字順、本文はcopy値という別責務を失わせない。実機/独立ACS数値目標は変更しない。GUI実測はrootが両OS直列で行う

## D12: rawをsemantic charへ対応させ、幅推測による読み替えずれを修正する
- 背景: agentの幅不一致境界の指摘をrootが実Rust関数で再現した。ScsDecoder37 [B5,81,82]の本文§abをKanaへ読むと実値[167,65394,98]、byteごとの正しい読替え[118,65393,65394]と食い違う。旧charactersはwideなら読替えずcolumnを2進め、phys rawを誤って次文字へ結び付けていた。scratch fresh-scs-reading-proofが根拠、hostからの観測ではなくlocal実装の再現である
- 決定: private grid/rawは物理colのまま、公開LogicalPage.rawは意味文字列の各Unicode scalarに対応するSBCS rawへflush時に正規化する。continuationは出力文字を持たず、末尾trim分もrawへ出さない。public rawを旧物理形式から自動変換する入口は設けない。walkerはchar ordinalで読む。rawSomeの文字をUnicode幅だけでDBCS扱いしない
- 理由 / 代替案: 新しい意味Stringの読み替えにはcharへの対応が必要で、旧物理raw配列を公開型の互換のために残す理由はない。paint historyは物理x/columns/rawを別に保持するため印字情報は失わない。さらにLatin/Kanaいずれかの幅がSBCS1と違う場合もpaint化し、読替え時だけの幅差を物理幅へ固定する
- 影響: D11の「rawを物理columnとして公開し続ける」解釈を撤回（privateは維持）。新native rawのrow/char整合をpreflight検査、混在/重ね/補助文字の直接目標を追加。旧corpusの物理raw形を新API期待へ推測変換せず、実命令/本文/印字/rules期待を保ち、rawの新仕様は直接試験で確かめる。GUIへreading-widthケースを追加し、表示とsemantic copyの両読みに実測を加える

## D13: GUI測定条件を分離し、device pixel丸めだけを許容する
- 背景: Linux共有WSLgでdocument focusが維持されず失敗。Windows実WebView2 DPR1.5ではauthored 3px doubleがcomputed 2.66667pxとなった（横2px dottedは2px）
- 決定: Linuxは専用userspace Xvfbで同じtrusted入力/focus検査を行う。罫線はauthored幅を厳密に検査し、computed幅は正値かつ1device pixel未満の丸めだけを許容する。線種/位置/selection検査は維持
- 理由 / 代替案: focus失敗をskip/passへ変えない。CSS pixelの値をdevice pixel丸めと混同して完全一致させない。Windowsの安全なassertion IDと固定数値診断も保持し、ページ本文やstackは出さない
- 影響: 両engineを最終共有JSで4case/85step再実行してpass。共有WSLgや実印刷の未確認範囲はtask-resultsへ明記

## D14: 旧Vueの資産識別とWindows SCS追加markerもT5で除去する
- 背景: T5コード読解でserverの資産検査がdiv#appに依存し、Windows SCS wrapperも受理させるため同markerをHTMLへ追記していた（Linuxは直接WebKitへ読み込み、追記無し）。旧空APIだけでなく資産の受付にも旧Vue専用処理があった
- 決定: 資産入口はUTF8かつHTML doctypeを持つ入口として検証し、旧Vue markerは要求しない。製品自身のweb/画面とdesktop smokeの専用markerを使い、Windows SCS wrapperの旧追記とその説明を同時除去する。healthzはstatusだけを返し、存在しないsession数を捏造しない
- 理由 / 代替案: 旧bootstrap受付を残して新画面だけ重ねる構造は不要。汎用静的snapshotの安全と、特定画面の描画完了の検証は別責務にする。path/上限/秘密/owned childの境界は維持
- 影響: T5アンカーにassets.rsとWindows SCS wrapperの当該二行を補足する。追加探索1件（累計3）。fresh screen/terminalの機能実装を先取りしない

## D15: cleanupをlocal deliverし、新native screenの設計へ続ける
- 背景: 全6taskをlocal commitし、Linux125/Windows124とcompiled各26本、native回帰、aidev smoke、最終review0を確認した
- 決定: 工程記録を同branchへlocal commitしてdeliverする。ユーザーの継続指示を優先し、work区切りで停止せず新native screenのrequirements/researchへ進む。中間push/PRを行わない
- 理由 / 代替案: remote無し・branchはfeature/native-server-foundationのみで、default比較は取得不能として省く。tracker:none、backlog無し。task commitは同workの実装で、別workの既着地を重複計上する事後モードではない。規模は開始基点984a657から全task commit累積（.aidev除外）で数える
- 影響: 親T10/全体rewriteは未完了。旧screen workの再開と旧型契約は不要。人間PRレビュー未実施、Mac/IME/OS印刷等の未確認を保持する。ユーザー確認を要する未解決事項は現在無し
