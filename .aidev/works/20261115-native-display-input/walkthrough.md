# レビューガイド: native欄入力と完全READ返信

## 変更概要 / 目的
ACSの数値事実を根拠に、native表示stateに標準文字/欄操作・完了検査・完全READ/AID返信・Sysreqを統合した。新規利用者向けのpure Rust契約で、Sessionや端末UIが文字処理と返信を複製しなくて済む。旧Node API/設定/値表現や移行readerを持たない。

## 処理フロー
```mermaid
flowchart LR
  In[受信record / typed input] --> Trial[private Frame + Aux / shared Ledger]
  Trial --> Edit[欄操作 / 完了検査 / Sysreq]
  Edit --> Reply[READ count → emit / logical SendRecord]
  Reply --> Pub[masked Screen + status + effects]
  Pub --> Commit[候補を一括commit]
```

## 重要ポイント
- `input/dispatch.rs::DisplayState::input`: expected gate・Operator拒否・資源Errを分ける。Rejectedでも先行受理文字が残るためcallerは必ず返されたAppliedを使う。Errは元状態を保持、継続失敗はfatal分類
- `reply.rs`: 全field/screen/queued/AIDが同じimmutable visitorとcount/emitを使う。命令地点の状態を反映する完全logical GDSを返し、Telnet escapeはwire ownerへ一度だけ委ねる
- `transaction.rs`/`input/sysreq.rs`: current/Snapshot/Detachedの実owner、共有累積予算、geometryとvisited inactiveの保持、非表示範囲union。D46–D51が初期判断より優先する
- `input/edit.rs`/`edit/dbcs.rs`: 全欄消去はactual physical、現欄Buffer/caretはactive限定。D54/D55がformal reviewの修正。全plan/費用検査後に適用し、whole glyph/NLS/予約slotを保つ
- `saved.rs`: current-only v2を受理し、復元先の実physicalを要するpayloadをportable設定形式と見なさない。旧reader/移行adapter無し

## 検証 / リスク
最終実装8e295f3。workspace Linux477/Windows476各49binary、Node無し49本、96返信目標各OS、actualACS/replay/両OSの実機2接続RAM比較/gate後0。追加T11は3試験関数/4modeと7意味変異、T10の13意味変異や他taskの結果とは分ける。source/数値fixture行数やstep数はtest関数数でない。

実返信はホストへ送らず、host受理/サインオンやSession/新UI/実IME/clipboard/実印刷/mac実機の成功ではない。未対応拡張と完全capability応答等は親T10へ引継ぐ。公開手順はdocs/reference/native-display-input.md、詳細はtest-result/t11-verification/D54–D55。
