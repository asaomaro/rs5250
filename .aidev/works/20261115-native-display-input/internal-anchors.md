# Internal Rust anchors: native field input / full READ

調査対象はrequirementsと現在のRustだけ。source baseは `9ba7c0c0ef31f221862254c166fa4b8b5ae623f8`、2026-11-15。原版・ACS・外部・実機・GUIを開かず、Cargo/試験も実行していない。以下の行番号はこのbaseの索引であり、ACS仕様の確認を代替しない。表中で省略した `datastream/`・`screen/`・`protocol/`・`telnet/`・`aid_keys.rs`・`model.rs` は `crates/tn5250/src/` を基準とする。

## 1. 現在の所有と公開入口（事実）

| owner / anchor | 現在の実体・制約 |
|---|---|
| `crates/tn5250/src/datastream/mod.rs:31::DisplayConfig`, `:36::DisplayState` | config/limits/private Frame/message/Pendingを単一ownerが保持。公開はnew `:83`、screen `:99`、apply/ackのみ。外部からprivate field text/host/controlsを読み書きするsetter/getterは無い |
| `datastream/apply.rs:312::apply_record` | 完全GDSを検査し、Frame/message scratch・Ledger・Effectsで試行、投影成功後commit。Pending中の新recordはBusy |
| `datastream/apply.rs:454::acknowledge_message`, `:467::acknowledge_inner` | message復元＋残record再開を一試行にまとめる。PendingのLedgerをcloneして累積し、失敗は呼出前へ戻す。ContinuationFailedはcallerが破棄/終了すべきfatal disposition |
| `datastream/apply.rs:551::publish` | WCC footer、actual dirty翻訳、属性同期、bounded projection、EOR unlock、Frame/message/Pendingのcommitを協調。部分受理は正常message待ちprefixのみ |
| `datastream/frame.rs:48::PhysicalCell` | host u8、NLS、DBCS role、Unicode role、現在の `Translated::{Scalar(char),WireUnit(u16)}`、physical MDT、field delimiter flag、rendering marker、effective属性を別保持。Unicode roleから現在Textを再推測しない |
| `datastream/frame.rs:61::FrameField` | FieldSpec＋独立 `either_active`。現在host先頭がSOかどうかだけでは復元できないstate |
| `datastream/frame.rs:95::Frame` | active cellsとinactive tail、dirty半開区間、ext_nls_active、global fields/navigation、row1default、controls。activeのみ公開、inactiveも実owned費用へ計上 |
| `datastream/frame.rs:110::physical_len`, `:114::physical`, `:125::physical_mut`, `:136::resize_flat` | CU縮小後もflat tailを保持し、pending翻訳はtailへ到達可能。通常編集/カーソル境界と実storage capacityを混同しない |
| `datastream/frame.rs:183::scratch`, `:283::retained_bytes` | active/inactive/fieldsの実lenと固定DisplayState headerをclone前にreserve。Frameはpublicへ再輸出されない |

`Controls` (`datastream/frame.rs:68`) は write_address/cursor/IC/MC/home、message row/PF mask、cursor_move_input、lock/keyboard_changed/unlock_pending、pending_cc2/preprocessed、insert_mode、pending_read/read_pending/read_imm、last_cc1/2、aid/message_waiting/error_mode/opcodeを保持する。現在は入力完了/キーdispatch APIではなく、受信表示命令から更新されるprivate stateである。

## 2. 欄・参照・静的検査（事実）

| anchor | 再利用可能な責務 / 限界 |
|---|---|
| `screen/field.rs:139::FieldSpec` | start、宣言len、現在input_len、raw FFW、effective属性、DBCS mode、continued segment、Progression、Unicode CCSID、独立max_return_bytes、SelfCheck。欄textの複製無し |
| `screen/field.rs:157::validate_shape`, `:182::validate_for_creation` | 保持shapeと新規作成規則を分離。保持signed len1や未解決progress targetも存在可能。全既存欄へ新規作成制約を再適用する入口ではない |
| `screen/field.rs:21::Ffw` | raw/8 shift/bypass/MDT/dup/auto_enter/explicit exit/requires_exit/mandatory_fill/right zero・blank/monocase/mandatory_enter/adjustのgetter。これらは宣言metadataで、操作・変換・完了検査を実行しない |
| `datastream/field.rs:248::effective_input_len` | Unicodeの現在翻訳値とcanonical u16幅から有界に算出。宣言len・返却byte上限と別。`:287::projected_field` は公開copyへinput_lenを反映 |
| `datastream/field.rs:325::initialize_dbcs`, `:356::restore_fields` | SF/restore用Only/Pure初期化、kind marker、global format復元。受信SF/restoreの実操作であり、一般的な編集時normalize APIではない |
| `screen/reference.rs:47::field_at`, `:58::field` | input_lenを用いる定義順の所属参照。範囲外positionは固定Err、存在しないfield IDはNone |
| `screen/reference.rs:62::next_input_start`, `:110::previous_input_start` | Progression/独立NavigationState、bypass/continued/SOを考慮するpure参照。カーソル自体を変更しない。外部query入口はcall-local Budgetを作る |
| `screen/reference.rs:161::text`, `:165::row_text`, `screen/search.rs:17::find_text` | 共通masked walkerから生成。fieldの秘匿済み値しか取得できず、これをREAD返信の元データにはできない |
| `screen/validation.rs:30::check_character_rules` | 1 scalar・relative_slot・CharacterForm・session CCSID・SignPolicyの静的判定。bypass/I-O、文字種、signed末尾、物理fit、符号化/置換を検査。trim/uppercase/edit/DBCS mode切替/mandatory/欄全体max_returnを実行しない |
| `screen/validation.rs:127::self_check_host` | nonempty host bytesのM10/M11 bool判定。RawBytes/Workをcall-local検査、length1はtrue。検査桁の生成・欄完了・符号変換・送信を実行しない |
| `screen/model.rs:16::Columns`, `:34::RawGlyph`, `:201::Screen` | One/Two/Fourは物理占有、Glyphはscalar。RawGlyphは1..4byte。Screenはimmutableでpublic raw getter無し。受理済みmodelを編集するsetterも無い |
| `screen/model.rs:332::snapshot` | hidden欄は宣言len全域、Two/Four全spanへ閉じてBlank。公開field metadataは残るがcontent/rawは伏せる。input_lenへ秘匿範囲を縮めない |

`FieldSpec.max_return_bytes` はSome(0)をshape拒否するだけで、完全欄の返却byte数を制限するconsumerはまだ無い。`check_character_rules`のUnicode encoding検査はstack UTF8から一文字をowner codecへ渡すもので、欄全体の返信符号化/長さ確定ではない。

## 3. 既存の書込・MDT・keyboard接点（事実）

- `datastream/write.rs:35::put` / `text.rs:13::put_unicode_unit` は受信側byte/unit書込。private host/translated/role/dirty/physical flagsを更新する。編集時の挿入/シフト・拒否条件を備えたAPIではない
- `datastream/text.rs:75::track`, `:134::byte_text`, `:256::finish_run` はdirtyの実区間と翻訳timingのowner。FullUnicode SBCSではEORまで保留され、DBCS runは直後翻訳し得る。`unicode_width.rs:124::count` はcanonical wire-u16幅で、一般Unicode幅ではない
- `datastream/control.rs:94::erase_one` はbypassをskipし、実input_len、Only/Either-activeのSOSI、Pure/Unicode/NLS roleを考慮する。modified=true時はFFW MDTを立てる。physical MDTは旧FFW未modified・start>0時だけ立つため、FFWとphysical bitは同一ではない
- `datastream/write.rs:383::init_keyboard` はlock/error_mode・pending read/AID・insert・unlock_pendingを一括更新する。単なるlock setterとして再利用すると別stateも消す
- `datastream/write.rs:343::preprocess`、`control.rs:175::finish`、`:204::end_of_record` はIC/MC/default cursor、pending WCC2、通知/解除の呼出順を分担。入力操作の「完了」時にどのsubsetを使うかは現APIからは未確定
- `control.rs:211::clear_format` とFrameのnavigation/extNLS/inactive stateは異なる寿命。fieldsを消しただけで全stateを推測resetする構造ではない

## 4. READ/AID/送信owner（事実）

| anchor | 現在の内容 |
|---|---|
| `datastream/effects.rs:10::ReadKind`, `:31::Effect` | READ intent、Query intent、SendRecord(Bytes)、Alarm、MessageWaiting、ErrorMessage。ReadRequestはkindだけで本文/field snapshot/カーソルを保持しない |
| `datastream/control.rs:378::command` | 42/52/82はCC1/CC2＋pending_read/read_pendingを保持。72/83は`:353::immediate` のlatchとintent。62/64/66/68/6A/6Cもintentのみ |
| `datastream/apply.rs:312::apply_record` | GDS6/7はcommandsより前に即時READ intentを作る。受信stream途中のREADと最終Applied.screenの時点は同一とは限らない |
| `aid_keys.rs:6::aid_keys!`, `:24` invocation, `:64::aid_code_of`, `:68::aid_key_for_code` | typed AidKeyとexact名/byte対応は既存。SysReq/Attn/TestRequestはbyte無し。keyの解決がkeyboard操作/完了検査/AID送信を実装済みとは意味しない |
| `protocol/constants.rs:6::aid`, `:121`付近READ constants | AIDとcommand/GDS opcodeの語彙は既存。返信bodyの構造は定数だけでは確定しない |
| `protocol/gds.rs:168::build_record`, `:190::build_negative_response` | GDSのLL/type/header構築owner。通常recordは10byte header込み65535上限。READ field body serializerは無い |
| `protocol/bytes.rs:92::ByteWriter`, `:107::with_limit` | 各append前のchecked出力長検査。default65535、使用側は適切なpayload限界・Working予約を別途与える |
| `model.rs:11::Bytes` | owned Vecの明示wire用容器。Debugはlenのみ。as_slice/into_vecはcallerの明示利用 |
| `telnet/engine.rs:161::send_record` | 呼出recordのサイズと最終escape長を検査し、IAC二重化＋EORを一度付与。READ内容やAIDを生成しない。transport失敗は`:157::send_failed` で明示close |
| `telnet/engine.rs:33::WireEvent`, `:185::feed` | wire receiveのowned Record等の入口。DisplayStateとの自動dispatch/Session実体は無い |

現在のSendRecord生成はSave/Cancel等の既存箇所であり、完全READ body・入力AID返信を構築する関数はsrc内に無い。完全返信を最終public Screenや後付けUI textから再構成するためのraw出口も無い。

## 5. Codecと診断（事実）

- ownerは `ts5250_ebcdic`。`codec.rs:78::codec_for_ccsid`, `:101::pure_dbcs_codec_for_ccsid`, `:159::decode_byte`, `:167::decode_dbcs_pair`, `:188::encode_dbcs_char`, `:253::encode(&[u16])->Encoded`
- `text.rs:112::encode_ccsid_text(ccsid,&str,LineEnding)->Result<Encoded,CodecError>` はUnicode欄等の既存符号化入口。Encodedはbytesとsubstitutedを別に返す。caller上限を受け取るAPIではない
- `datastream/text_tables.rs:9::fallback` はdisplay専用のwire-u16 host fallbackで、汎用Codecのencodeと同一ではない。display fallbackを入力/READ符号化へ流用してよいかは未確認
- `tn5250/model.rs:7::Utf16` はVec<u16> alias、`ebcdic/codec.rs:10::Encoded` はDebugがbyte Vecを含む。これらを秘密を持つ新操作/診断型へ自動deriveで載せると値が露出する。安全なwire出力容器Bytesやpayload-free errorとは異なる
- `screen/error.rs:33::ScreenError` はProtected/KeyboardInput/CharacterClass/Encoding/DbcsRequired等の静的失敗語彙。`datastream/error.rs` は固定DisplayError/ContinuationFailure/resource metadata。入力完了エラーの通知/部分受理/Session閉鎖への対応は未定義

## 6. 費用・試行境界（事実）

`datastream/limits.rs:7::DisplayLimits`、`:86::Ledger` がdisplay owner。input/commands/effectsとScreen Work、Working、retained aux(message/deferred partial/tape)は既存transactionへ結び付く。`:169::reserve` は単調加算、dropで返さない。`:114::add_aux` と`:138::check_retained` はactive+inactive/fieldsとauxの同時所有を検査する。

`screen/limits.rs:96::Budget::begin_projection` は出力Cells/Fields/RawBytes/TextBytesだけを区切り、Workをresetしない。`screen/model.rs:231::with_budget` とdatastream projectionが同一Budgetを共有する。一方public Screen query/静的checksumは独立call-local検査なので、editorの一操作全体へそのまま呼び重ねても累積Workが自動共有されるわけではない。

現limitsに編集入力長/編集steps/READ payload専用資源は無い。Codecの可変Vec出力、ByteWriter、Effects置換配列、Telnet escapeはそれぞれ実割当ownerが異なる。新操作の費用と失敗時所有はdesignで明示する必要がある。

## 7. 再利用できる回帰資産（実行無し・索引のみ）

| file:symbol/line | 現在固定している境界 |
|---|---|
| `tests/screen_validation.rs:71::saved_signed_and_keyboard_gates_match_static_rules`, `:164`, `:306`, `:334`, `:471` | signed/static gate、encoding/form、checksum、Raw/Work、input_len fit。編集や全READの試験ではない |
| `tests/screen_reference.rs:103`, `:152`, `:293`, `:503`, `:603` | FFT順/進行、explicit navigation、text/search/span秘匿、宣言lenとinput_len |
| `src/datastream/control_tests.rs:100`, `:196`, `:218` | MDT lifecycle、pending/即時READ latch、message復元subset |
| `src/datastream/control_tests.rs:281`, `:320`, `:541`, `:588` | Busy、ack rollback、共有tape、累積Work/commands/effects/Working、GDS prelude非再実行 |
| `tests/display_write.rs:149`, `:203`, `:275` | 不正入力・限界・後段失敗での試行不変 |
| `tests/display_short_message.rs:111` | message ackのFour span復元 |
| `tests/display_allocation.rs:48`, `:80` | noalloc拒否とbounded scratchだけの確保を実allocatorで検査 |
| `tests/display_saved.rs:293`, `:344`, `:400` | 継続effect費用、inactive geometry、snapshotとlive dirty分離 |

## 8. 設計へ返す事項（推奨/未確定、現仕様ではない）

- 編集と完全READは、未秘匿の既存Frame/FrameField/controlsを持つowner内へ接続する検討が必要。public Screenをmutable化したりraw getterを足す設計は、現在の秘匿と単一ownerを崩す
- READ intent発生時点のowner stateと、返却Applied.screenの時点の差を原典で確認する必要がある。kindだけの後処理へ完全READを任せるかは現コードだけでは決定できない
- 挿入/上書き/削除/field exit/右寄せ/monocase/dup/mandatory/auto-enter/完了self-checkとAID dispatch API、caret/keyboard status結果、完了通知、返却長count→emit APIはいずれも未実装。FFW getterやstatic checkを完成操作と扱わない
- private raw/translated/Unicode role/dirty、physical MDTとFFW MDT、Either/extNLS、active/inactive、deferred WCC/read/messageを保つ必要がある。操作の拒否が全rollbackか一部通知を残すかはrequirementsの未確定事項で、ここでは決めない
- Current AID vocabulary/codec/table helpersは内部索引であり、ACS準拠の操作対象・入力unit・返却形式・文字変換方針の証明ではない。rootのprimary研究後に採用範囲を確定する

## 9. Root追加調査stateとの接点（現在の有無のみ）

rootから追加されたstate候補を現Rustへ照合した。以下はRust側の所在・欠落の記録であり、ACSの初期値/寿命をこちらで決めたものではない。

| 調査state | 現Rustの有無と接点 |
|---|---|
| masterMDT | Controls/Frame/FrameFieldに独立state無し。現在は `control.rs:64::reset_mdt` がphysical bit条件で各FFWをclearし、`:94::erase_one` はFFW/physical MDTを条件付き更新するだけ。FFW集合からglobal masterを算出するAPIも無い。`clear_format :211` にmaster変数は無く、今後のmasterをFFW modified集合へ無条件同一化できる根拠は無い |
| fieldExited | Controls/FrameField/FieldSpecのいずれにもstate無し。`FieldSpec::continued` やProgressionは別metadata。初期化・native保存・継続への対象項目は現時点では存在しない |
| fieldExitReqFlag（欄単位runtime） | FrameFieldはspec/either_activeだけ (`frame.rs:61`)。FFW `field_exit_required` / `requires_exit` (`screen/field.rs:62,66`) は宣言bit＋signed/right-adjust由来の計算であり、独立runtime flagではない。新runtimeが必要ならmetadata getterとの区別を定める必要がある |
| error_help_mode | 現Controlsは `error_mode` (`frame.rs:90`) のみ。WECは `control.rs:444::write_error` 内でerror_mode=true、ack `:232` はfalse＋保存領域/home/pending42を復元する。error_helpの独立初期化/clear/save項目は無い |
| pending_aid | 独立名のstate無し。現在の `Controls.aid:u8` は `frame.rs:88`、初期0 `:273`。`write.rs:383::init_keyboard`、WCC1のlock群 (`control.rs:147`)、pending42復帰ack (`:232`) がaidを0へ戻す。`saved.rs:120::Selected` のaidはwriter `:615` /restore `:665` で保存される。ただしこの既存aidをsource pending_aidと同じ意味と断定する材料は現Rustには無く、新入力AIDのproducerも無い |

継続は `apply.rs:53::Pending` にtape/offset/WCC/Ledger/partial slotを置き、state本体のFrame/Controlsは正常prefixとして保持する。ack試行の `Frame::scratch` (`frame.rs:183`) はControlsを丸ごとcopyし、trial成功時にのみcommitする。将来runtime stateを足す場合、同じFrameへ置くならclone/rollbackに自然に含まれるが、native保存subsetは `saved.rs::Selected/field_write/field_read/restore` の明示形式なので自動では増えない。保存対象かruntime保持かの判断はrootのsource研究待ちとする。

NVT条件も区別する。現在のDisplayState/Frame/ControlsにはNVTmode boolが無く、通常native試験は直接DisplayStateを構築する。一方 `telnet/engine.rs:142::record_mode` はTelnet BINARY/EORの両方向成立、`:185::feed` はwire/NVT receive処理のownerで、表示入力のmode setterではない。rootが合成ACS比較で指定した `setNVTmode(false)` はその計測器側の条件であり、通常Rust試験へJava前処理を要求したり、未確認のnative mode stubを追加する理由にはしない。
