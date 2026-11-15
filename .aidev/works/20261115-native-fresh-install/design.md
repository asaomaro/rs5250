# 仕様: 新規利用者向けnative製品

## 概要
本体の旧API・JS値・保存形式の互換を撤去し、Rustの型とIBM wire/印字の意味を直接扱う。初回移行もコンバータも今回は作らない。フル製品の後続実装は本方針に従う。

## 設計方針
履歴資料と製品契約を分離する。旧比較fixtureに含まれる実byteベクトルは使えるが、旧JSON型/文字列/件数/順序への全一致を通常試験の目的にしない。新仕様で変わる結果はnative期待を直接定義する。旧screen未実装資産とserver WS型witnessは撤去する。新規UI/APIの開発は後続workで行う。

## 対象範囲
base/ebcdic/scs/tn5250/server、通常test/examples、SCS共有GUI harness、table生成・provenance、README/参照手順、親requirements/design/architecture/tasks/AGENTSと旧決定の撤回記録。

## 依拠する既存の事実
- `research.md` F1–F9および `base-wire-audit.md`, `scs-audit.md` のsymbolが変更前根拠。serverは未実装機能を返す空応答でstore移行は無い
- `scs/src/decoder.rs::Job::record/flush` はhistoryを常に保持し、通常行ではpaint=Noneを出す。lines/rawと実印字履歴は異なる意味
- `tn5250/src/text.rs` unit low8はACS必要手順、codepoint-headは旧拡張。wireの認証/byte安全はnative機能であり撤去しない
- `ebcdic/src/text.rs` は819をNode数値表、932/943を同じWHATWG表へ結び付ける。ACS819全byte2run/JDK照合、IBM943資料/各UCM定義が置換根拠

## インターフェース / データ構造
### base
- `SqlStatement { sql: String, byte_offset: usize }`。原文のtrim後先頭UTF8byte位置。要約はString、limitはusizeでUnicode scalar数（ellipsis込み）。0空、1は切詰め時ellipsis、未超過は原文正規化結果。空白はRustのUnicode whitespace
- `LogLevel`, immutable `LogContext`（文字列key/valueのBTreeMap）、`LogSink::enabled/log(level, &context, &str)`、`Logger`。baseに一個の共有optional sink、未設定noop。contextの追加は新snapshot。Any/live map/factory/UTF16 messageを公開しない
- socket診断は&str版へ統一。共通例外とCSV/識別子の機能は維持。JS whitespace専用moduleを除く
### charset
- CCSID819は各byteを同じUnicodeへ、encode U0000–00FFのみ（他は置換）。Node由来819表を撤去
- 932/943は各UCMからdecode/encode数値表を生成。decode flags0/3、encode0/1、roundtrip優先。singlebyteを先に判定、未定義/不完全pairはInvalidText。ASCIIを推測補完しない。encodeは未定義scalarをUCM subcharで置換しcountを増す。空文字への黙殺はしない
- 保存用text APIはString/&strとし不正UTF16配列を受ける入口を持たない（coding D7）。UTFbyte decodeは不正をInvalidTextで拒否しlossy補修しない。lower codecのunmappableは一Unicode scalarにつき一置換（不正unitは各一置換）に統一。wire上のUTF16/DBCS状態は維持
- `can_encode_ccsid`は932/943もtrue、旧DecodeOnly errorを削除。encoding_rs依存を除く。生成器は旧Node oracleを必須入力にせず、数値資料とhash/方向/noticeを記録する。既存EBCDIC/OEM/300差分の実mappingは変更理由がないので維持
### TN
- DeviceNameGeneratorからretry_plain引数/状態/next_device_name/helperを除去。固定名は固定名のままでretry=false。失敗しないcan_retry照会はboolで返す（D10）。special token採番とentropyは維持。装置getterは生成成功後のcurrentだけ
- AuthModeはNone/Substitute。LegacyCleartextとhead-low8、retry_device_name optionを除去。closed JSON probeもこれらを拒否。コードページu32は整数10進。startup一覧は集合として定義しJS列挙順を保証しない
- ByteReader::u16は2byte不足ならoffset不変。正常BE/GDS範囲検査を維持
### SCS
- OverGlyph/RowDecor.glyphs、over_glyph_view/GlyphViewの旧公開形、旧glyph renderer/CSSを除去。paint用text helperは必要最小のprivate責務へ
- linesはString、paint textはchar、HTML出力はString、HTML予算はUTF8 byte（D11）。旧UTF16配列/tag/lossy出口を持たずraw byte/物理columnsとは区別する。公開rawは各semantic scalarへのSBCS byte、private grid/rawとpaintは物理columns（D12）。shifts、h/v、通常body+optional paintを保持。historyは後続の重ねに備え常時記録。native gridのrawは現在のSBCS字だけに付与しwide置換時に古いrawを消す。過去印字rawはpaintから失わない
- finite fractional座標を保持。x/scaleの非負要件は既存paint検査に従い、signed罫線は負も許容する。すべての公開描画数値のNaN/InfをHTML生成前に拒否。ryu-jsをnative formatterに替え、負0は0。normal fractionの文字列化を保持
- 不要なRuleLook.pt/GlyphView公開値を除去。nativeのPaintExtent.row_scalesは今回の旧互換削除理由に該当せず維持
- budgetは実history/罫線/shift/semantic text/HTMLに課金、旧glyph課金を除去しても上限検査を弱めない

## 振る舞いの詳細
- 通常testはnative API、IBM数値変換、実命令、escape/安全/失敗原子性を検査する。旧fixtureから有用な命令を再利用する際はnative結果を明記し、旧投影shapeや全memberの存在は要求しない
- SCS mainから旧glyph行を除きnative重ね/読み取りのケースへ置換。raw-legacyケースを削除しraw-paint/width-mismatchを維持。共有manifest/probeと両wrapper/helperの期待を同期する。trusted入力/focus/座標/Selection/print CSS判定を省略しない
- 稼働serverの旧Vue向け空bootstrap APIを削除し、healthz/静的配信のfoundationにする。repo内の新規静的assetsで起動し、通常起動/launcher smokeの元repo Vue dist依存を撤去する。desktopの起動probeと両OS launcher/helperも同時同期する。旧WS型witnessは削除。HTTP安全試験は維持。新機能UI結線時に新APIを設計する
- 旧screen契約/oracleと旧通常adapterは未使用となった時点で削除。過去.aidev履歴は維持、過去決定に撤回と本work参照を付記。参照用Node toolはreference内に限定、通常build/testから呼ばない

## ドメイン固有の考慮
ACSと実機が正典。userの新規ユーザー方針が過去TS互換要件に優先する。正常なCCSID alias、DBCS、substitute auth、特殊装置名、SCS物理幅/重ね/罫線/読みは維持。認可/秘密境界・stderr/noNode・原典表現を写さない規約を守る。

## エラー処理 / 異常系
不正なUTF/未定義MBCS byteは明確なInvalidText、unmappable encodeは置換count。NaN/Infはmodel/HTML error。旧入力は本体で変換せず新schemaで拒否。失敗時cursor/token/device/history/出力の既存原子性とbudgetを維持。秘密は診断/fixtureへ入れない。

## 受け入れ基準との対応
- AC1: ユーザー指示を入力に親計画/規約の旧移行/API維持を撤回し、別converter方針へ統一
- AC2: 内部監査の実consumerとresearch原典を入力にbase/charset/TN/SCSのJS-only処理・依存を削除
- AC3: decoder実命令/paint履歴を入力に旧glyphを除去し、native印字/読み/罫線を直接試験
- AC4: ACS819全byte/UCM/IBM943資料/既存wire実測と内部監査から削除境界を明記。932実ホスト等は未確認のまま明記
- AC5: tests/examples/GUIの入力をnative schemaへ移し旧JSON/type replayを目的とする試験を撤去。必要bytevectorのみ意味と出所を示す
- AC6: 両OScargo build/test/clippy/fmt、compiled binaryのNodeなし実行、直列native GUIとlauncher回帰を実行。後続screenは新native設計で再開
