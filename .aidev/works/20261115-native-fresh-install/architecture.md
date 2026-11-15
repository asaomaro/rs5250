# 設計: native表現と互換層撤去の境界

## アーキテクチャ概要
既存crate分離を保ち、runtime互換adapterを置かずproducer/consumerを同じtaskで変更する。複数crateの公開型・data生成・検証GUIを横断するためarchitecture工程を実施する。

```mermaid
flowchart LR
  UCM[公開数値資料] --> GEN[明示Python生成器]
  GEN --> TABLE[組込みnative変換表]
  TABLE --> E[ebcdic]
  B[base native共通処理] --> S[SCS decoder]
  E --> S
  S --> M[本文とoptional paint]
  M --> H[HTML renderer]
  H --> GUI[共通probeと両OS native検証]
  B --> W[TN pure wire]
  E --> W
  H --> APP[後続serverとTauri]
  W --> APP
```
reference旧比較資産は通常build/test/runtimeの入力にしない。初回移行・dual schema受付への矢印は存在させない。

## コンポーネント / モジュール
- base: SQL/CSV/識別子/error/widthと単一logger sink。特定UI/Node/ACS loaderへ依存しない
- ebcdic: 既存EBCDIC stateと各CCSID数値table。生成Pythonは開発者の明示操作でありbuild.rsや製品起動から呼ばない。source hash/Unicode noticeを同梱data provenanceに記録
- tn5250: pure bytesとACS wire、None/Substitute。旧APIオプションをPreparedOptionsへ投影するadapterは置かない
- scs decoder/model/report/HTML: decoderがsemantic本文と必要時の全paint順序を生成。rendererはこのnative modelだけを受け取る。旧glyph→paint converterは不要
- server/desktop: foundationと所有child/loopback/静的配信の安全境界を維持。新たな設定store/API/UIは後続work。旧WS型fixtureをruntime実装と扱わない
- GUI harness: exampleはnative model入力、manifestとJSは両OSで一つ。wrapperは各OSのowned window/入力/後始末だけを担当

## インターフェース / データモデル
- SQL byte_offset/要約String/usizeとlogger immutable contextはdesignの新API。利用者callbackとold sink Dropをlock外に置く
- UTF16はwire/dataの必要箇所に限定して保持。保存用textはString/&strで正規Unicodeを型保証、UTFbyte decodeの不正を拒否し旧unit配列adapterは持たない（D7）
- 819は直接identity、932/943は別table。decode不正はerror、encode未定義は一scalar一置換。既存EBCDIC lower codecもこのcount単位に整理
- SCS意味本文/HTMLはString、paint文字はchar、HTML予算はUTF8 byte（D11）。公開rawはsemantic scalar対応、private grid/rawとpaint.columnsは物理配置でありUTF8 byte offsetではない（D12）。通常flowとpaintの二形は機能上必要。semantic lines/rawはコピーの真実、paintは印字履歴の真実。RowDecorはh/vだけ。historyは後のpaint有効化に備え保持する
- 描画入力の有限値をpreflightで検査する。罫線signed座標をpaintの非負x検査と混同しない

## 処理フロー / シーケンス
1. table生成時に明示data inputのhash/方向/範囲/重複を検査して数値だけを出力する。製品はcompile済dataを使用
2. SCS入力は予算検査→history記録→semantic grid更新→必要行paint有効→flush。旧stash/glyph生成は無い
3. rendererは全model preflight→通常bodyまたはpaint+semantic→h/v/shift。失敗時に部分HTMLを返さない
4. TNはexisting engineのphase/token/budget検査→native optionsで処理。失敗時stateを保ち、初期current deviceはNone
5. native検証はexamplesをbuild→GUI直列実行→厳格なmanifest/step結果照合→owned child終了。Nodeなしcompiled検査は各領域に限った合格として記録

## 設計判断
D2を採用。全行paint化・raw UTF16全廃・WHATWG ShiftJIS継続・旧入力adapter追加は不採用。単一sinkはshared状態の重複事故を防ぐ。table生成をruntimeから外しNode/ネットワーク/一次資料が通常利用の依存にならない構造にする。

## tasksへの申し送り
単一workで段階commitとする。base→charset→TN→SCS（coreと全consumer/harnessを一task）→旧資産/文書→全体検証。taskごとproducer/consumer/試験を一緒に変更して緑のcommitを残す。shared Cargo.lockはrootが順に更新、GUIはrootが直列実行。通常testから外した旧観測資料は履歴として保持可能だが本体fallbackは作らない。最後にタスク横断の独立点検を行い、旧fixture必須経路や未同期paired資産を確認する。
