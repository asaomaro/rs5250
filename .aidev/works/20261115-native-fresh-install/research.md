# 調査: 新規利用者向けnative仕様への整理

## 調査の問い
- Q1: 本体に初回移行は存在するか。旧JS/API一致だけの処理は何か
- Q2: 文字コード・SCS・wireで実機仕様として残す境界は何か
- Q3: 通常試験・examples・両OS GUIへ何が波及するか

## 判明した事実
- F1: 現在のserverは静的配信と空bootstrapのfoundationで、設定store/import/upgrade処理は無い。`crates/server/src/lib.rs::handle` と `crates/server/tests/support/ws_contract.rs` の旧WS型検査は、稼働中WS実装ではない。API互換性を完成済機能と扱わない
- F2: baseのSQL要約は負limitと生UTF16、loggerはAny/live map/UTF16 message/factoryを持ち、現在の他product crateにconsumerが無い。`base/src/{sql,log,errors,whitespace,identifier}.rs`。内部詳細は `base-wire-audit.md` を参照
- F3: TNのplain-name suffix再試行とryu_js、LegacyCleartext/codepoint-head-low8は旧TSの拡張。前wire work decisions D4と `telnet/{device_name,environment,options}.rs`。ACS AutoDeviceName5250原典をrootが再読し、special token無しは同じ名前を返すことを確認。special token衝突回避・10字制限・seed倍率1295/46655は実ACS手順である
- F4: ACS ByteToChar8859_1.convertの6引数overloadはunsigned byteを同値Unicodeへ対応させる。rootが原典を直読し、実ACS converterとJDK ISO8859_1を全256byteで2回照合、差0。scratch `/tmp/ts5250-native-fresh-reference/LatinFacts.java`, `latin-{a,b}.txt`。現819表の80→20AC/85→2026はNode TextDecoder由来であり採用根拠を失った (`ebcdic/src/text.rs`, `scripts/generate-ebcdic-tables.py::validate_oracle`)
- F5: 932/943は同一WHATWG Shift_JISではない。IBM CCSID943資料は8160→301CなどMicrosoftとの差を列挙する。一次資料 https://www.ibm.com/docs/en/db2/11.5.x?topic=tables-alternative-unicode-conversion-table-ccsid-943 。Unicode ICUの数値UCMをrootが読んだ: ibm-932_P120-1999とibm-943_P130-1999。両方の制御1A/1C/7Fの交換はUCMにも存在するためNodeの癖と判断して消せない。932の5C→00A5/FE→005Cと943の5C→00A5も区別する
- F6: ICU74.2の正確な943 converter名でsingle256+pair65536=65792列を2回実行し、独立Python UCM解析とdecode差0、有効46276列。BMP65536encode比較の差66はすべてICUの空出力対UCM未定義で、非空出力は一致。新製品は未定義文字を無言削除せず明示的置換に数える。scratch `charset_matrix.cpp`, `charset-matrix-{a,b}.bin`, `matrix-summary.json`。932の正確なconverterはinstalled ICUに無く、別converterへ置換して一致したことにしない。932は公開UCM定義の数値検証とsynthetic roundtripで検査し、ACS/実ホスト上の932実測は未確認
- F7: UCM一次資料: https://raw.githubusercontent.com/unicode-org/icu-data/main/charset/data/ucm/ibm-932_P120-1999.ucm (sha256 97ebd47dc1e2d61ed563ce7f1739ffb20ad5737618d5726aff859b9aafa69d6c), https://raw.githubusercontent.com/unicode-org/icu-data/main/charset/data/ucm/ibm-943_P130-1999.ucm (sha256 14773a8df800465dbc98249b1e6cc91377b40ee849dcb978e937937515e4ac61)。数値dataはUnicode License V3、2016–2024 noticeを保存する。vendor実装コードは取り込まない
- F8: SCS `RowDecor.glyphs/OverGlyph` とnative `PaintGlyph` は二重表現でHTMLに旧glyph fallbackがある。通常bodyのpaint=Noneはdecoder自身も生成するので、それを旧入力と誤認して削除しない。lines/rawは読み取り用、h/vは実DGL罫線、paintは重ね順・物理幅を持つ。内部詳細は `scs-audit.md`。fractional座標/scaleは実機意味を持つがNaN/InfとJS exponent書式は不要
- F9: UTF16は全面的にJS互換とは言えない。CCSID1200系のwire、EBCDIC変換、ACS ENVのUTF16-unit低8bitは必要。公開text入口で不正surrogateを拒否し、低層の物理unit列とは区別する

- F10（T3追調査）: ACS NVT5250.getHostDeviceOptionsはssoType3の明示cleartextも持つ。F3の旧Legacy拡張とACSのmode自体は別物。rootが原典を再読しD8に採否を記録した。TLSを使わない条件と認証方式を混同しない

- F11（T3追実測）: 実ACS AutoDeviceName直接呼出とNVT5250 DEVNAME生成の二経路で、合成固定名TERM/DEV9/DEV99を各5回、別JVM2run観測。全て名前不変、各NVT frameは繰返し/二run同一。実socket/実host認証はしない。root scratch PlainDeviceFacts.javaとwire-cleanup-evidence.jsonが根拠

## 影響範囲
base/ebcdic/scs/tn5250/serverのnormal tests・examples、SCS共有JS probe/cases/Linux+Windows wrappers、Cargo依存とtable provenance、親workのAC4/T7/T13およびAGENTS。screen旧契約資産は未使用で旧公開型117memberの維持を目的にしており撤退対象。wire corpus等の実byte例はACS検証済のdomain vectorとして使えるが旧API/JS結果の一致だけを合格理由にしない

## 実現性 / リスク
nativeのString/usize/immutable logging・数値table・既存paintで置換可能。文字コードのcanonical選択と実印字情報を落とすことが主リスク。mac実機/932実ホスト/実紙印刷/OSclipboard/IMEは未確認を維持。既存read-only wire/GUI検証をこれらの合格へ読み替えない

## 実装アンカー
- A1: base/src/sql.rs, log.rs, errors.rs, identifier.rs, whitespace.rs — JS表現とadapter
- A2: ebcdic/src/text.rs, tables.rs, codec.rs; scripts/generate-ebcdic-tables.py —819とShiftJIS/Unicode入口と生成出所
- A3: tn5250/src/telnet/device_name.rs, environment.rs, options.rs, text.rs; bytes.rs; startup.rs —旧拡張と実wireを分離
- A4: scs/src/model.rs, decoder.rs, report_line.rs, html.rs, text.rs —旧glyph生成/受付/描画。examples/tests/support/scriptsの対資産も更新
- A5: server/tests/support/ws_contract.rs; contracts/tn5250-screen; reference/tn5250-screen-oracle —旧API契約専用資産

## 実装時の注意
ACS・秘密・原版はroot専管。正常なEBCDIC alias、ACS special-device collision、password substitute、有限SCS物理座標、lines/raw/罫線、byte境界・budget・認可を消さない。生成UCMはinput hash確認して事実dataだけ出力。過去決定は上書きせず撤回履歴を残す

## designへの申し送り
新規製品APIを明記し、互換不要な試作型も直接変更する。旧oracle-only試験を機能/安全試験に差替え、必要なprotocol数値vectorは出所と範囲を再定義する。新UIは後続workで設計し、空bootstrapを稼働featureと主張しない
