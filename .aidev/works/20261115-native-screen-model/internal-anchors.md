# Native screen: 現在のRust実体と設計への接点

## 読取範囲・区分
本work requirements/D1、先行workの`native-screen-handoff.md`、現在のRust実装を読んだ。原版repo/ACS/外部資料/host/GUI/Windowsは未参照・未実行。以下のFは現実装の事実、Pはrootのprimary調査後に選択する提案であり、既存の画面仕様として断定しない。旧TS型/member、JS sentinel/offset/保存形式の再現を入力条件にしない。

## F1: crate入口と未実装範囲
- `crates/tn5250/src/lib.rs:3–12`: 現公開moduleはaid_keys/limits/model/protocol/telnet/terminal_type/text。画面model・欄・検索・入力検証のmoduleは無い
- `crates/tn5250/Cargo.toml:8–13`: runtime依存はbase/ebcdicだけ、serde_jsonはdev。base/ebcdicをTNから再輸出していない
- `crates/server/src/lib.rs:178`のHTTPは静的foundation/healthと未実装経路。`crates/desktop/src/main.rs`はlauncherで、TN画面consumerはまだ無い。新screen型へ既存WS/旧snapshot shapeを合わせる必要は無い

## F2: 受信/送信と所有境界
| Anchor | 現在の責務 |
|---|---|
| `telnet/engine.rs::WireEvent` (:33) | Send/Record/NvtTextはowned Bytes、AuthRequestはopaque token/seed。Debugは値を出さない |
| `telnet/engine.rs::TelnetEngine` (:70) | record/SB/stash/option/auth状態をconnection-localに所有。画面/欄状態を所有しない |
| `telnet/engine.rs::feed/complete_auth` (:185/:202) | 一回の処理を完了してowned batchを返す。callbackによる命令適用や編集を内部実行しない |
| `protocol/gds.rs::ParsedRecord` (:43)、`parse_record` (:63) | payload/予約/extensionを元recordから借用し、headerを検証。画面命令の意味は未適用 |
| `model.rs::Bytes` (:11) | Debugはlenのみ。`as_slice/into_vec`は値へ明示アクセスするので、これだけで公開画面の秘密をmaskしたことにはならない |

callerはeventを順に処理し、close/send failure後は残batchを捨てる。新screen modelの検索/検証自体がwire buffer/auth/tokenの寿命を変更する必要は無い。完全datastream/Session/transportは本workの対象外。

## F3: 文字と単位
| 既存型/API | 単位と制約 |
|---|---|
| `tn5250/model.rs:7` Utf16 | 必要なwire文字のVec<u16>。孤立unitも表現できる。新native画面の意味文字をこの型へ広げる根拠ではない |
| `tn5250/text.rs:6/17` java_trim / trim_end_ascii_spaces | raw unit<=0020の両端除去 / 末尾ASCII spaceのみ。汎用String trimや画面入力規則とは別 |
| `tn5250/text.rs:53/79` uppercase / uppercase_length | WireLimitsのConfigTextUnitsでinput/展開後unitを検査。装置専用I-dot boolがある。画面の単位/予算へそのまま使う関数ではない |
| `base/sql.rs::SqlStatement` (:6) | StringとUTF8 byte_offset。これはSQL原文slice用であり、画面column/検索位置ではない |
| `base/width.rs:185/190` is_full_width / is_certain_wide_glyph | &str先頭scalarの二つの別表。物理DBCS幅やcodec mappingを判定しない |
| `telnet/nvt_text.rs::NvtCursor` (:25) | signed i32線形cursor。NVT専用の負位置/剰余規則があり、新native画面の公開位置型とは未統合 |
| `terminal_type.rs::ScreenSize` (:8) | 24x80/27x132の申告語彙。checked geometry/view型や全モデルvalidatorではない |

現在のbaseにJS whitespace moduleは無く、SCS/SQL等のnative文字列はRustのUnicode whitespaceを使う。tn5250の公開code_points/旧head-low8 helperも撤去済み。char/strを使う新入力に不正UTF16/tag受付を追加する必要は無い。

参考となる実consumer上の制約: `crates/scs/src/model.rs::LogicalPage` (:7)はString本文とscalar順raw、`PaintGlyph` (:91)はcharと物理columnsを別保持。`report_line.rs::characters` (:51)はUTF8 offsetでなくscalar ordinalでrawを読む。これはSCSの実装事実であり、画面へSCS依存/同型modelを導入する指示ではない。

## F4: codecと入力可否の接点
- `crates/ebcdic/src/lib.rs`: lower Codecと保存用String APIはebcdicが所有。TN内にtable/codec型をコピー・再輸出しない
- `codec.rs::codec_for_ccsid` (:78)はSBCS/mixed、`pure_dbcs_codec_for_ccsid` (:101)は16684/300の別factory。CodecはClone+Copyでprivate table参照を保持する（:62）。無制限の外部table注入は無い
- `Codec::decode_byte` (:159)はu32、`decode_dbcs_pair` (:167)はSBCSならNone/不明pairならSome(FFFD)。scalar値と物理1/2column、invalid pairの意味を混同しない
- `Codec::encode_dbcs_char(cp:u32)->Option<u16>` (:188)はDBCS方向の表だけを見る。`is_dbcs()` (:154)はmixedとpureの両方にtrueなので、欄のDBCS-only/open等の属性を表すboolではない
- `Codec::encode(&[u16])->Encoded` (:253)は全familyでcodepointごとのsubstitutedを数える。SBCSは3F、pureはFEFE、mixedはSBCS優先/DBCS SO+pair+SIを選ぶ。結果byte列を返すがlimits引数は持たない
- charをstack上の[0u16;2]へencode_utf16し、1scalar sliceだけCodec.encodeしてsubstitutedを見ることは可能。temporary byte列はSBCS1/pure2/mixed最大4byteで、全入力encodedを蓄積する必要は無い。画面側input/work予算の所有は別途必要
- `katakana.rs:6/11/16/21`にSBCS2表の読替え、CCSID判定、290の拒否文字集合がある。一般のFFW文字分類/必須/長さ/進行を実装するものではない
- 保存用`decode_ccsid_text/encode_ccsid_text`はStringとline-ending正規化のAPI（`ebcdic/src/text.rs:49/121`）。raw画面command/pair処理へ便利text decodeを差し込む根拠にはならない

## F5: protocol数値と既存error
- `protocol/constants.rs::ffw` (:200)はSHIFT_MASK/各SHIFT、BYPASS、MDT、MONOCASE、mandatory/adjust等のu16 wire定数を持つ。名前/数値は有るが、欄のpolicy・分類・validator実装は無い
- 同 `is_control_data/is_attribute/control_data_text` (:449/:453/:457)はbyte範囲と表示用space/DELを返すだけ。色/反転/非表示/区切りのdecode表、native Cell/Field型は無い
- `base/errors.rs:26–53`にFieldProtected/FieldOverflow/FieldType/FieldNotFound/KeyboardLocked/ReadOnlySession等の語彙。As400Errorは`new/with_cause/code/message` (:63/:71/:76/:80)を持ち、Debugはmessage/causeを含む
- `tn5250/model.rs::WireError` (:86)はBase/limit/config/closed/stale-auth専用。BaseのDebugではcodeだけに抑える（:112）。screenのmodel破綻・入力失敗・曖昧検索等の分類はまだ無い

## F6: 現在の予算とpure安全パターン
- `WireLimits` (:limits.rs:7)の10資源はinput/record/SB/stash/outgoing/events/config text/raw/variables/NVT output。field/cell/GUI/query/match/work資源は無い
- `check/checked_add/checked_product` (:52/:63/:77)はconfigured limit付きtyped errorを返す。`Budget::charge_all` (:117)は一時counterを全検査してから更新し、失敗で部分課金しない
- `charge_user_variables` (:153)は全変数のname/value/rawを増分合計する。これはwire configのunit/寿命を持ち、画面modelのcell数へ転用できない
- `nvt_text.rs::nvt_text_to_wtd`は同じwalkerのcount→emit、成功後だけcursor更新。画面検索/入力判定で純粋処理と確保前検査を組む際の既存patternである

## P1: primary確認後に選ぶnative型と単位
- 意味文字はchar/String、物理cell位置/row/column/field範囲は整数型に分ける候補。geometryの正値・上限・checked積、cell数・長さとの整合を一つのconstructor/viewで検査する。既存申告ScreenSizeの名前/用途と分ける
- scalarが補助面だから2物理cell、とUnicodeだけから決めない。DBCS lead/trail、shift/属性桁、blank/controlをtyped metadataで表すかはACSで確定する。文字へJS sentinelを混ぜない
- 検索結果の物理位置とString byte index/scalar ordinalを分離する。queryの比較単位・空/重なり/跨行・field wrap・範囲選択の意味は未決定で、旧helperのoffsetを自動採用しない
- nativeで必要なFFW/欄属性だけを保持し、必須booleanやoptional/enumを用途から設計する。旧20型117member/同一JSON shapeを埋める計画にはしない

## P2: 秘密・borrow・error
- internal host stateと外部公開view/projectionを分離する候補。hidden文字/rawを失わない内部処理と、公開文字/rawをmaskする責務を明確にし、opaque BytesやDebug伏せだけを公開maskの代用にしない
- field content、query、近傍候補、host messageをDebug/Display/errorへ混ぜない。As400Errorへ任意messageを渡せる現構造を踏まえ、screen専用error wrapperの診断を安全にする
- pure参照はimmutable borrowを基本にすれば、検査中/返却中のmodel変更を型で防げる。内部画面を直に再輸出するか、安全なowned公開snapshotを別に作るかはdesignで選ぶ。mask前に大量text cloneをしない

## P3: screen予算とconsumer
- WireLimits/WireErrorの通信資源へscreen資源を足すより、screen専用limits/resource/errorで寿命と単位を分ける候補。checked算術の再利用が必要でも他crate型の袋や未使用の共通utilityを作らない
- model検査input量、物理cells/fields、query bytes/scalars、生成text/候補/matches、走査/比較/整列workを個別に制限し、whole-text/検索索引/encoded bufferを作る前に拒否する。既存のcallback外実行/失敗非変更patternを維持する
- 将来datastream・編集・Session・各frontendが同一screen語彙を使うが、今回はそのconsumerを実装しない。server foundationを旧Vue/WS bootstrap APIへ戻さず、新UIへの公開時に認可/所有/秘密境界を設計する

## 未確認としてrootへ返す項目
geometry/位置のnative範囲、ACSのchar/DBCS/属性planeと欄範囲の意味、hidden公開規則、FFW文字分類/検算/入力許可と完全dispatcherの差、必要な検索/移動のpure仕様はprimaryで未確認。既存width表やCodecのsupported判定だけから、この画面仕様を確定できない。
