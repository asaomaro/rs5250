# 保存済みACS数値matrixの内部集計

## 範囲と数え方
`acs-display-observations.json`のcases572件と`acs-save-observations.json`の4件だけを解析した。原典・ACS実行・host・外部資料との新規照合、Rust実装とのparity確認は行っていない。以下は**この有限matrix内**の等式・差分であり、一般的なprotocol判断や実装方針ではない。plane位置はRLE `[count,u16]`を展開した0起点indexで表す。cursor等の保存値をnative座標へ読み替えない。

| display内group | 件数・case ID |
|---|---|
| 初期の個別ケース | 20（clear〜wecext、配列index0..19） |
| WCC1 | 256（wcc1_00〜wcc1_ff、全byteに重複/欠落無し） |
| WCC2 | 256（wcc2_00〜wcc2_ff、全byteに重複/欠落無し） |
| 属性 | 32（attr_20〜attr_3f、連続32値） |
| 複合/追加 | 8（read_then_wtd, wtd_then_read, two_wtd, roll_up_text, roll_down_text, sf_twice, sba_1_0_sf, ea_clear） |

572 IDはすべてunique。全件rows24/cols80/ccsid37、exception=null。non-null各PlaneのRLE count合計はすべて1920。`consumed != input.length`はclearalt_badだけ（0対3）。sense_codeは同caseだけ268632321（0x10030101）、他571件は0。unknownはinput `[4,255,0]`、consumed3/sense0/exception=nullであり、「未知入力は常にerror」とする資料ではない。

## WCC1: 群内で変わるのはHostPlane/TextPlaneだけ
全256件をwcc1_00と比較し、id/input以外の差があるfieldはHostPlane/TextPlaneだけだった。fieldsは全件`[[1,4,16392],[81,84,24576]]`で同じ。

- wcc1_a0〜wcc1_bf、wcc1_e0〜wcc1_ffの64件: HostPlane/TextPlaneのindex1..4だけが0。これはgroup内のbyte bについて`(b & 0xA0)==0xA0`の64値と一致する
- 残り192件: wcc1_00と全保存stateが一致（id/input除外）。HostPlane[1..4]は241/242/243/244、TextPlane[1..4]は49/50/51/52
- 例: wcc1_00とwcc1_a0はcursor1/sba0/keyboardLocked=true/pending_read0/pendingCCbyte2=0が同じ。第2欄側のHostPlane[81..84]=193/194/195/196、TextPlane[81..84]=65/66/67/68は64変更群でも保持される

この入力/初期状態で変化しなかったbitを、他の初期状態でも無効果と結論しない。

## WCC2: cursor/keyboardLocked/pendingCCbyte2だけが群内差
全256件をwcc2_00と比較したvarying fieldは上記3つだけ。各byte bについて全件で次の数値関係を検査した。

| field | 保存値の関係 | 分布 |
|---|---|---|
| cursor | bit40有なら1、無なら163 | 各128件 |
| keyboardLocked | bit08有ならfalse、無ならtrue | 各128件 |
| pendingCCbyte2 | `b & 0x4F` | 00..0Fと40..4Fの32値、各8件 |

例wcc2_00は163/true/0、wcc2_48は1/false/72、wcc2_ffは1/false/79。他の保存field/planes/fieldsは群内一致。WTD_IC_addrは全件163、WTD_MC_addr=-1、WCC2_unlock_pending=false、pending_read0、sba0。ここに無いalarm等の状態はこのJSONでは観測していない。

## 属性32値
全attr_*ケースはfields=[]、HostPlane[0]がIDのbyte値、HostPlane[1..3]=193/194/195、TextPlane[1..3]=65/66/67。各ケースのColorPlane/ColorAttributesPlaneはそれぞれ単一RLE値で1920桁。FieldPlaneのindex0以外は0。次は保存tupleの全分類であり、表示flagの別planeを捏造していない。

| case IDs | ColorPlane | ColorAttributesPlane | FieldPlane[0] |
|---|---:|---:|---:|
| attr_20/21/24/25 | 2 | 0 | 224 |
| attr_22/23/26 | 7 | 1 | 240 |
| attr_27/2f/37/3f | 2 | 0 | 160 |
| attr_28/29/2c/2d | 4 | 2 | 224 |
| attr_2a/2b/2e | 4 | 2 | 240 |
| attr_30/31/34/35 | 3 | 3 | 224 |
| attr_32/33/36 | 6 | 4 | 240 |
| attr_38/39/3c/3d | 5 | 5 | 224 |
| attr_3a/3b/3e | 1 | 6 | 240 |

hidden属性のcaseでもTextPlaneに65/66/67が残る、という**内部planeの数値事実**である。公開画面の秘匿可否や描画pixelをこの資料から判定しない。

## 複合列・READ・欄

| case ID | consumed | cursor / sba | keyboardLocked | pending_read | lastReadCCbyte2 / pendingCCbyte2 | WTD_IC_addr |
|---|---:|---|---|---:|---|---:|
| read_then_wtd | 9 | 0 / 1 | true | 66 | 8 / 0 | -1 |
| wtd_then_read | 11 | 82 / 0 | false | 66 | 8 / 8 | 82 |
| two_wtd | 12 | 82 / 1 | false | 0 | 0 / 8 | 82 |

read_then_wtd/two_wtdのHostPlane[0]=193、TextPlane[0]=65。wtd_then_readの先頭はそれぞれ32。3caseは異なるinputなので単なる交換則として扱わない。個別read42/read52/read82はpending_readが66/82/130で、cursor1/sba1/keyboardLocked=true。wtd_icはWTD_IC_addr82/WTD_MC_addr-1、wtd_mcは逆に-1/82で、両cursor82。

sfのfieldsは`[[1,4,16384]]`、sf_twiceは`[[1,4,16384],[6,8,16384]]`、sba_1_0_sfは`[[0,3,16384]]`。保存tupleの第2値をこの集計ではlenと命名していない。sf_twiceのHostPlane[1..4]=193..196、[6..8]=197..199。sba_1_0_sfのHostPlane[0..3]=193..196、cursor0/sba4。ea_clearはHostPlane/TextPlaneが1920個すべて0、cursor0/sba4。

## roll: 同じ入力領域に対する保存planeの差
roll_up_textとroll_down_textはconsumed27/cursor0/sba163、fields=[]で同じ。inputは最後のroll byteが1対129。先頭3桁ずつの行head（index0..2 /80..82 /160..162）は次の通り。

| case ID | HostPlane行head | TextPlane行head |
|---|---|---|
| roll_up_text | 196..198 /199..201 /199..201 | 68..70 /71..73 /71..73 |
| roll_down_text | 193..195 /193..195 /196..198 | 65..67 /65..67 /68..70 |

末尾対象行が自動で0に埋まる、という観測ではない。単独roll（input `[4,35,1,1,2]`）はHostPlane/TextPlaneが全0。

## save/restore 4件
IDの代わりに`(partial,tailRead)`で一意に識別する。各caseの`consumed`はrestoreInputBytesと等しい。

| partial / tailRead | saveRecordBytes | restoreInputBytes | before→afterで変化するfield |
|---|---:|---:|---|
| 0 / 0 | 1476 | 1466 | TextPlaneのみ |
| 0 / 1 | 1476 | 1470 | TextPlaneのみ |
| 1 / 0 | 1413 | 1403 | TextPlaneのみ |
| 1 / 1 | 1413 | 1407 | TextPlaneとpendingRead66→82 |

- partial0の両case: TextPlane[1840..1919]の80桁が0→32。他indexは一致
- partial1の両case: TextPlane[80]と[87..90]の計5桁が0→32。他indexは一致
- 全4件でHostPlane/FieldPlane/ColorPlane/ColorAttributesPlane/DBCSPlane/UnicodePlaneはbefore/after一致。cursor82/locked=false/ic82/fields1も一致
- tailRead有無のrestoreInputBytes差は両partialとも4。saveRecordBytesはtailReadで変わらず、partial0の方がpartial1より63大きい

したがってこの保存資料を「全plane/全stateの完全roundtrip一致」と要約してはいけない。TextPlaneの変化の理由や保存形式/復元方針はrootのprimary確認事項として残す。

## 集計時の入力fingerprint

- `acs-display-observations.json` SHA256 `216da964eebfa63ea229a934ac1a5651fd3b003371ee601c28c067a4a77342fa`
- `acs-save-observations.json` SHA256 `eda55b3cba2e36bb70bec2d44b37623b29442e533971702b9e641a162c296990`
