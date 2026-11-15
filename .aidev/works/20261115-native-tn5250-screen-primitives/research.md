# 調査: TN5250画面の共有型とpure参照処理

## 調査の問い
- Q1: 共有型と各helperの実際の入力/optional/文字・桁の意味は何か
- Q2: 原版とACSでどの操作を同一視でき、どこが独自の表現/保護層か
- Q3: 保存契約/独立目標/既存Rustの再利用と後続の責務をどう区切れるか

## 判明した事実
- F1: screen/types.tsは20宣言/117member。全type/member/optionalはoriginal-type-inventory.jsonにASTで保存した。Cell.char/Field.value/タイトル等はJS文字列で、raw byte、dead/keep、非表示、DBCS種別/状態、continued、進行、GUI罫線holes、message序数/area、Home/CA/lastWriteを含む。型は24|27行/80|132桁だが既存screen-search.test.ts::snapは40桁等をcastし、helper自体は任意positive geometryを扱う。型と実行入力域を混同しない
- F2: attributes.ts::decodeAttributeは0x20〜3Fの32表、その他はDEFAULT_ATTR参照。通常色/反転/下線/点滅/CS/非表示。実ACS PS5250::setAttributeToPlanesを別JVM2回測るとCSは30〜37/3Fの9値で一致。非表示2F/37/3Fは原版red/yellow/blueに対しactual ACS ColorPlane=2/ColorAttributesPlane=0（greenへ捨てる）だった。raw32行はacs-screen-observations.json。ACSの情報損失例外候補としてhost属性の色を保持するかdesignで明示する。ScreenText.java scratch:2735〜2781は各CS桁右端と必要な左端に点/線を描く。描画pixelは今回測定していない
- F3: attr-sentinel.tsの冒頭には旧PUA説明が残るが実BASEはDC00。rawSentinelはbyte mask、attrSentinelはmaskせずfromCodePoint、判定は先頭codepointで行い有効なsurrogate対のlow unitを誤認しない。splitLeadは100000+BMP、tailはF0000。keepはnarrow F0100/ wide F700にindex低8bit。stripはrawだけspaceへ置換しsplit/keepを残す。これらはACS wireではなくPJの編集用表現。原版udc-sentinel-collision.test.tsも外字E000と補助面2000Bの区別を固定している
- F4: search.tsは1起点。fieldAtはgeometry内のposだけ受理し最初の包含欄、fieldIdは位置由来、next/prevはprotectedだけ除いて位置順/wrap。tab/backtabはcontinued/進行/先頭SOを別に扱い、protected以外のkeyboardInhibited等は除外しない。進行番号はcontinued middle/lastを数えずindex順。rootはactual FFT5250::nextNonByPassInputFieldPos/previousNonByPassInputFieldPos/getStandardFieldListを直読し、合成8table×1920位置×2方向を別JVM2回観測。通常昇順layout0〜6の13440位置は明示投影後に原版と一致（うち8位置のnextはactual range_exceptionをpure helperの元位置へ投影しており、全件がactual APIの数値応答だったという意味ではない）。故意にtableを逆順にしたlayout7では1919位置に差（original-navigation-comparison.json）。このtableはconstructor/vectorへ直接投入しhostの作成可否を証明していない
- F5: 原版search.ts::screenTextはcells不足/empty charをspaceへ埋めるが、cell.charを1unitへ切らずそのまま結合する。補助面/複数unitなら長さはrows*colsとは限らず、findAllTextの位置はUTF16 index+1。重なり一致も返し、空queryは空。fieldAfterLabelはlabelのUTF16 length後/同じ行の最寄り入力欄を座標IDで重複除去し、複数欄ならAmbiguousMatchError。fieldInRowWithは一致開始位置の行だけを採りcolで絞る。query範囲が改行境界を跨いでも文字結合検索は止めない。describeはline JS trim後60unit。helpers自体はnonDisplay/hiddenの秘匿を再実施せず、snapshot producerの公開表現へ依存する
- F6: field-validate.ts::validateFieldContentはInternalFieldからffw/dbcsTypeだけを参照し、可変bufferそのものは不要。valueのcodepointからraw/tail/NULを外しsplit前半を元文字へ復元→current由来の文字をshift検査だけ免除→numeric/digitsのchecked.trimやalpha regex→DBCS-only→全typed codec.encodeのsubstitutedを検査する。currentはDBCS/codecを免除しない。IO/長さ/keyboard/mandatoryはこのhelperの責務ではない。例外は位置/CCSIDだけを含み値を含まない。根拠: 同file本体とfield-validate-current.test.ts
- F7: selfCheckDigitOkはJS trim後のUTF16 unit下位nibbleを使い、mod10/11/全0/長さ1以下を判定する。rootはactual Field5250::checkModulusField/modulusCheckを直読し2種1400合成raw fieldを別JVM2回測定。原版へ同rawを入力した比較は1399一致/1差。差の先頭8194はJS trimされるがACS raw fieldには残る（original-selfcheck-comparison.json）。raw field検算とtrim済み公開値のwrapperを混同しない。符号欄末尾除外はACS field wrapperの別責務で今回selfCheck引数には無い
- F8: actual Field5250のcheckAlphaOnlyChar/checkNumericOnlyChar/checkDigitsOnlyCharへ全65536 charを別JVM2回入力。許容数は2812/375/371（alpha109range/numeric39/digits38）。ACSはUnicodeのupper/lower/digitを判定し、原版のASCII regexより広い。digitsはNULも許容、numericはspace/comma/minus/period/plusを許容する。原版server側のホスト文字免除・sentinel除去・trimとACS打鍵char判定は異なる層だが、同じFFW文字分類をASCIIと断定してはならない。根拠: Field5250.java scratch:676〜702、本work数値観測。全keypress/ホスト受理を測定したものではない
- F9: column-separator.tsはrowごとにbooleanの連続runを1起点で返し、行末を閉じ、DBCS/hidden/kindを自分では除外しない。空/短い/不揃いの行もそのまま走査。style dot/line/offは描画側の分類でrun抽出を変えない
- F10: 既存RustのUtf16とcode_pointsはtn5250/src/model.rs:7・text.rs:6にあり孤立unitを保持。java_trimはunit<=20でJS trimとは違う。base/whitespace.rs:5にJS whitespace単一char判定あり。ebcdic Codecのencode_dbcs_char/encodeはcodec.rs:192/253、encodeは予算を持たないのでcaller先行検査が必要。通常依存base/ebcdic/ryu-js、screen型は未実装でterminal_type::ScreenSizeとの同名に注意。詳細はrootの実体確認と補助inventory
- F11: 移行元HEADはc4b69ea4dd84aedf6a016b81a8656806d6867157で対象source/distは未変更。20fileのbyte/SHAをoriginal-source-fingerprints.jsonへ保存。ACS全screen原典/自作harness/class/jarはscratchに留め、事実だけを保存。実機固有識別子は.env.verifyで未解決のまま。今回は純粋model/合成ACSで確定できる範囲で、hostへ資産を作る試験は不要。過去原版commentにあるhost実測を本workが新たに確認したとはしない

- F12: rootはECLPS::IsSOCharのactual bytecodeも直読しHostPlaneの指定位置%Sizeが14かを見る事実を確認。PS5250::processBacktabはDBCSsessionのとき手前SOならさらに戻す。ShiftNavigationFactsの4DBCS種別×1920位置を別JVM2回、actual PS processTabEx/processBacktabExで測定し、原版helperと7676位置で一致。各種別のposition0だけactual PSはrange_exception（手前-1のJava添字）、原版helperはwrapを返す。これはcontrolled table/DBCS flagでありcodepage37・no hostの合成状態。actual host/GUI/keyboard dispatcherの例外扱いは未確認。helperだけで完全ACSキー動作を再現したとはしない。データはacs-shift-navigation-observationsとoriginal-shift-navigation-comparison、再実行はacs-probe参照
- F13: 原版buffer.ts::snapshot（1720〜1836）を直読。nonDisplayまたはso/siのCell.charをspace、nonDisplayのrawByteは省略し、hidden Field.valueはempty、元内容の有無はkeepで示す。4hidden属性へsynthetic SBCS/DBCSを配置した直接snapshot観測でも全4属性でmasked/rawAbsent/valueEmpty/hidden=true、keepはtrue,true,false,false。secretを画面へ出さないのはこのproducerの責務であり、search helperにmask処理は無い。将来bufferは同じ公開化を実装し、本sliceで入力snapshotの検証/秘匿境界を定める

- F14（design中の追加確認）: JS trim済み同1400値をactual ACSのraw fieldへ渡すPreparedModulusFactsを別JVM2回実行。2unit未満は公開wrapperどおり先行成功とし、全1400件が原版selfCheckDigitOkと一致。acs-prepared-modulus-observations.json。これによりF7の1差はraw/公開値の段階差として独立に確認した

- F15（design中の追加確認）: 既存Rust ebcdic/codec.rs:253〜315をrootが再読。SBCSはunitごと、Pure/Mixedはcodepointごとのmap失敗にsubstitutedを加算し、SO/SI状態はsubstitution判定を変えない。全textのsubstituted有無はcodepoint借用sliceごとの結果集計でも同じ。各pointの出力は最大4byte。これを入力検証に使えば巨大encoded Vecそのものを作る必要がない

- F16（design補足）: D3で採るactualACS BMP分類＋原版のNUL/trim/codec段階を135合成入力（3CCSID×3shift×15文字）で比較。原版結果は別Node2processで一致し、20件が旧拒否→新許可の意図差。validation-class-comparison.jsonに各unit/FFW/CCSID/旧値/class可否/codec可否/新targetを保存。実キー/hostへ新入力は送っていない

## 影響範囲
新screen moduleをtn5250 crateへ追加し、既存wire API/fixtureは不変にする。buffer/datastream/編集/Sessionが後続consumer。原版browser/public rootのJS提供形態は親T13。serverとweb-uiで同じ編集語彙を使う要件は維持し、Rust/JS並行実装の結線は本sliceの完了へ含めない。

## 実現性 / リスク
raw UTF16ならsentinel/補助面/JS indexを保てる。Stringへのlossy変換は不可。snapshot全体に対するcells/fields/GUI/text/outputの上限と、producerの秘匿責務をdesignで明示する。属性の参照同一性、任意number/property/prototype等のJSだけの観測は別扱い。ACS Unicode文字分類とhidden色、raw self-checkとtrim wrapper、descending表の差を単にgolden一致へ正規化して消さない。

## 実装アンカー
- A1: 原版screen/types.ts全体20宣言/117member、original-type-inventory.json。移行先tn5250/src/model.rs/lib.rs/terminal_type.rs、追加screen/types
- A2: 原版screen/attributes.ts::ATTR_TABLE/DEFAULT_ATTR/decodeAttribute、protocol/constants.ts既存is_attribute、actual PS5250::setAttributeToPlanesと数値観測
- A3: 原版screen/attr-sentinel.ts全exports、tn5250/src/text.rs::code_points、base::whitespace、ebcdic文字表。追加screen/sentinel
- A4: 原版screen/search.ts全exports/内部helpers、actual FFT5250::next/previous/getStandardFieldList、acs-navigation-observations。追加screen/search
- A5: 原版screen/field-validate.ts全exports、buffer.ts::InternalFieldのffw/dbcsType、ebcdic/src/codec.rs::Codec、既存FFW定数。追加screen/validation
- A6: 原版screen/column-separator.ts全体、追加screen/column_separator
- A7: 既存reference/tn5250-wire-oracleの採取CLI/values、contracts/tn5250-wireのscopeと指紋。新reference/tn5250-screen-oracle、contracts/tn5250-screen、tests/公開model対応表
- A8: 既存crates/tn5250/tests/supportとexamples/wire_probe、scripts/native-smoke.py/windows-smoke.ps1/scs-html-native共有manifest、docs/reference/tn5250-wire-compatibility.md。両OSのcompiled成果物と直列native回帰、親tasks/D33

## 実装時の注意
- 本researchは実装前snapshot。ACS資料の表現を写さず、数値/メソッド名/手順だけで独自実装する
- wrapper/prepared文字の段階を分け、Java trimとJS trim、codepointとunit、screen座標と文字offsetを混ぜない
- 非表示の値をraw snapshotへ保持する後続bufferと公開snapshotを混ぜない。screenText自体が秘匿を保証するという事実はない
- 先行wireの既定limits/ABIをscreen用途で勝手に変更しない。通常libraryへJSON/Node/ACS/GUIを導入しない

## design への申し送り
- screen用limits/errorと公開modelを独立に足すか、既存WireLimitsへ拡張するかを依存/利用側から選ぶ
- ACSが捨てるhidden色は2run測定の情報保持例外を明示し、raw属性の意味を保つ。Unicode分類はACSとの意図差を明示したtargetへするか、別policy/APIにするかを根拠付きで決める
- self-check trimは公開文字値wrapperとしてACS raw kernelと比較できる目標を追加する。raw末尾spaceやsignedの扱いをscope外なのに同一視しない
- 通常定義順と故意の逆順tableを区別し、後者のhost送出は未確認とする。SO前後のactual ACSと非表示producerはF12/F13を参照し、actual dispatcher/hostの未確認をこのsliceへ暗黙に埋めない
