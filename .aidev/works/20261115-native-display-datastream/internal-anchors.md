# 現在のRust実体: 表示datastreamへの接点

## 読取範囲
本work requirementsと現在のRustだけを確認した。原版repo、ACS、外部資料、host、GUI、Windowsは未参照・未実行。以下は実装の索引であり、5250命令の仕様や今後の設計選択ではない。primary確認はrootが別途行う。コード・state・taskは変更していない。

## F1: 入口と現consumer
- `crates/tn5250/src/lib.rs:3`以降はaid_keys/limits/model/protocol/screen/telnet/terminal_type/textを公開。`protocol/mod.rs:2`はbytes/constants/gdsを公開し、`screen/mod.rs`は画面基礎・参照/検索・静的validationを公開する
- `crates/tn5250/Cargo.toml:8`のruntime依存はbaseとebcdic、serde_jsonはdev。現在datastream適用module、Session、screen更新consumerは無い。Rust全crateの`WireEvent::Record`/`parse_record`/`Screen::new`参照を走査したところ、製品の表示命令→Screen結線は無く、試験/exampleが主な呼出先
- 新しい公開領域を追加する編集接点は`tn5250/src/lib.rs`、protocol配下なら`protocol/mod.rs`、screen配下なら`screen/mod.rs`にある。どこへ置くか・所有状態を何にするかは本索引で選択しない

## F2: wire eventの所有と適用caller
- `telnet/engine.rs:33 WireEvent`: Send/Record/NvtTextはowned `Bytes`、AuthRequestはopaque tokenと任意seed。Debugはbyte値を伏せる。`model.rs:11 Bytes`はVecを所有し、as_slice/into_vecが明示アクセスする
- `telnet/engine.rs:185 feed`/`:202 complete_auth`は処理後にowned event batchを返す。fatal failureはcloseし、そのcallの部分batchを返さない。`:145 close`/`:157 send_failed`後はcallerが既に受け取った残batchも破棄する必要がある（module冒頭）
- `:273 record_event`は蓄積recordをEOR境界で移すだけでGDSをparseしない。`:403 release_record_prefix`はrecord-mode下降時の保持columnをGDS長で分け、全prefix検証後にRecordを出す。したがってRecord enumだけをもって、通常EOR内のGDS/表示命令がすべて意味検証済みとは言えない
- `:161 send_record`はcallerのrecordへIAC escaping/EORを付ける。GDS生成や表示READの内容は作らず、RecordBytes/OutgoingBytesを検査する

## F3: GDSとbyte処理
| Anchor | 現実装の責務 |
|---|---|
| `protocol/gds.rs:43 ParsedRecord` / `:63 parse_record` | 完全入力のLL一致、type12A0、可変header長を検査。opcode/flags/raw flag1/flag2とborrowed reserved/extension/dataを保持。Debugはpayload無し |
| `gds.rs:107 build_record` | data+10をchecked、全長65535以下にしてからBE headerとdataを所有出力。generic flag2既定0、CLIENT_FLAG2=80は明示caller policy |
| `gds.rs:129 build_negative_response` | 固定err flagとsense BE4を生成するが、命令ごとのsense選択は行わない |
| `protocol/bytes.rs:14 ByteReader` | borrowed slice、offset/remaining、peek/peek_at/peek_up_to、u8/BEu16/bytes/skip。幅不足/overflowは拒否しoffset不変 |
| `bytes.rs:113 ByteWriter` | default65535または明示byte上限。u8/BEu16/bytesは全増分を確保前検査し部分書込しない。into_bytesで所有移転 |

ByteReader/GDSの失敗はWireError::Base(ProtocolError)で、不完全/不正/未対応commandの独立enumを持たない。readerは入力追加待機のstreaming stateを持たない。GDSのflags/opcodeは保存するが表示命令へdispatchしない。

`telnet/startup.rs:34 parse_startup_response(record)`はOptionのstartup専用入口。`telnet/nvt_text.rs`はNVT cursorとWTD生成を所有するが、任意の受信WTDを画面へ適用するdecoderではない。

## F4: 定数が示すものと示さないもの
- `protocol/constants.rs:114 command`: clear/read/roll/save/restore/write等のbyte vocabulary。`:295 opcode`はGDSの別語彙。`:334 order`はSBA/SF/RA/IC/TD/EA/WEA/WDSF等。これらは値であり、対応command/orderの適用実装や全拡張の完成を意味しない
- `constants.rs:200 ffw`のraw mask/flagを`screen/field.rs:21 Ffw`が所有解釈する。新しいconsumerが別のbit分類を持つ必要があるかはprimary/designで確認する
- `constants.rs:449 is_control_data`は05..0D/16..1B、`:453 is_attribute`は20..3F。`:457 control_data_text`は07をDEL、それ以外をspaceにする。Screenは1C/1Eを追加のtyped controlとして受理する

## F5: Screenの所有・単位・現在の拡張境界
- `screen/model.rs:15 Columns`はOne/Two、`:22 RawGlyph`はprivate固定4byte+長さでnewは1..4byte。`:57 CellContent`はNull/Glyph{char,columns,raw}/Trail/Attribute/SO/SI/Control。charはUnicode scalar、rawはhost byte、columnsは物理占有で別の単位
- `model.rs:207 Screen::new(geometry,cells,fields,navigation,&limits)`は入力を検査して所有する。Two/Trailは行跨ぎ可・plane端wrap不可。shape/field/global progress/raw/text/workを検査してからhidden cacheを作る
- `model.rs:189 Screen`のcells/fields/hidden/navigationはprivate。public setter、Cloneによる無予算の複製、raw getter、命令cursor/write address、保存stackは無い。`geometry/navigation/fields`は安全metadataだけを返す
- `model.rs:362 public_range`/`:386 PublicWalker`周辺はscreen内のmasked走査。cell/全重なりhidden欄をORし、Twoの両側へ閉じる。snapshot、referenceのtext、searchは同じ経路を使う。`layout`/`is_shift_out`はscreen内layout用途だけのbool/attribute情報でraw borrowではない
- 外部moduleは現APIからprivate raw/cellsを再取得・更新できない。命令適用・save/restoreに必要な内部ownership seamは現在無い。公開snapshotからprivate host状態を復元するAPIも無い。新workの構造設計で取り扱う接点であり、ここではpublic raw getter追加を提案しない

## F6: 属性・欄・状態
- `screen/geometry.rs:16 Geometry::new`は正寸法/checked積。position/row_colは0起点、forward/backwardだけ明示wrap。`terminal_type::ScreenSize`の24x80/27x132申告とは別
- `screen/attributes.rs:20 DisplayAttribute`は20..3F、unknown拒否、default20。hidden2F/37/3Fは色情報保持例外。文字/欄の秘匿と色は独立
- `screen/field.rs:140 FieldSpec`はstart/len/FFW/属性/DbcsType/continued/Progression/UnicodeField/SelfCheck。`:154 validate`は局所geometry/長さ/metadataのみ。Screenがstandard-listを使いToの全体参照を検査する
- `field.rs:132 Progression`はNone/Sequential/To、`model.rs:148 NavigationState`は独立cursor_progress bool。両者を自動導出しない。Screenは明示navigationを保持・snapshotにもコピーするが、clear/restoreによる寿命更新はまだ無い
- `UnicodeField.max_return_bytes:Option<u16>`は欄全体制約として保存。`validation.rs:30 check_character_rules`は1scalarと明示form/位置/encodingを検査するだけで、この最大返却量や編集・READ結果は検査しない

## F7: codecの入口
- `crates/ebcdic/src/lib.rs`がCodec/text変換を所有。TNから再輸出しない。`codec.rs:78 codec_for_ccsid`はSBCS/mixed、`:101 pure_dbcs_codec_for_ccsid`は300/16684の純DBCS。CodecはCopyで表へのprivate参照を保持
- `codec.rs:159 decode_byte(u8)->u32`、`:167 decode_dbcs_pair(u8,u8)->Option<u32>`は1byte/pairの数値。unknown pairはSome(FFFD)、SBCS codecのpairはNone。pure codecのdecode_byteはFFFD。physical幅は返さない
- `codec.rs:205 decode(&[u8])->Vec<u16>`はraw UTF16 unit出力で、末尾不完全pairをFFFDへする一call API。元rawを返さないため、Screenへrawを残す所有はconsumer側の別責務。stream中のDBCS stateやcommand境界はこのAPIだけでは保持されない
- `codec.rs:188 encode_dbcs_char(u32)`/`:253 encode(&[u16])->Encoded`は表現可能性/置換数とowned bytes。`text.rs:49 decode_ccsid_text`/`:112 encode_ccsid_text`は保存用String/改行処理の入口で、画面の物理配置を返さない
- これらcodecはlimits引数無し。現在の静的入力検査はstack1scalarだけを渡して最大数byteのtemporaryを使う。任意host入力全体の展開/予算を自動保証する層ではない

## F8: 費用と診断
- `limits.rs:7 WireLimits`は通信input/record/SB/stash/output/events/config/NVTの10資源。`screen/limits.rs:6 ScreenLimits`はCells16384/Fields1024/RawBytes65536/TextBytes65536/QueryBytes16384/Matches16384/Work8388608の別資源。双方zero可、checked add/product、Budgetは複合課金を原子的に行う
- screen constructor Workは3n+3f+hidden範囲長合計+2Two、snapshotは2n+f。既存Screenの費用は[公開文書](../../../docs/reference/native-screen-model.md)と実コードにある。save数/command数/命令中間表現/複数screen保持の専用予算は未定義
- `screen/error.rs:31 ScreenError`はpayload-free固定分類。`model.rs:91 WireError`はbase/通信limit/config/closed/stale。WireErrorのDebugはbase codeのみだがDisplay/sourceはbase原因を保持する。`base/errors.rs:56 As400Error`は動的message/causeを持つので、機密値無しを型だけから保証するものではない

## Rootへ返す未確認
標準command/orderの実際の全境界、WCC、複数command適用単位、位置のwire起点と座標符号化、DBCS/Unicode状態寿命、field/tableの更新条件、clear/roll/save/restoreとnavigation/read要求の所有、未対応拡張の応答、failure原子性・命令/保存費用は現在Rustに実装が無い。定数や既存Screenの制約からACSの動作を逆算せず、primary調査とdesignで確定する必要がある。
