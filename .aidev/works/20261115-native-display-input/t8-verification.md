# T8 検証記録

## 対象と境界

- 基準: T7完了 `4277889`。公開typed input、単一transaction、37AidKey分類、完全field返信、queue、error/Help/Reset、private ErrorText、SOH processed footerを対象とする。SysReqはT9まで明示Unsupported
- rootがACS現物を読み、F95–F100を確定。独立reviewer/authorへ外部一次照合を委譲していない。自作probeは通信を開始せず合成入力だけを扱った
- 新規Source観測はF96 160＋F97 72＋F98 48＋F100 16＋F101 40＝336行、2fresh JVMのJSON完全一致。F101のcurrent AIDもpublic/direct処理を照合。F96/F98のfooterはpublic/direct primitive+footerも照合。F97/F100は同一dispatcherの反復であって二入口と記録しない
- 既存aid96/entry12/sequence14case(65steps)はcrateの単一fixture所有へ移動し、work側は条件/hashのみを保持した。新規10fixtureのpath/hash/件数を最終機械確認する。Source行・steps・crateテスト件数を混ぜない
- native契約が直接消費するSource目標はaid96/gates72/footer128/gap48/Help返信10/processed16/current AID40＝410行。先頭ESCの旧ErrorText維持1件はBusy前の中間metadata比較で、完全Help返信とは別。start0のSource情報損失補正と境界外Source配列例外/command盲読は完全一致へ数えない。entry/sequenceはこのタスクではmetadata移動であり全step parityの合格を主張しない
- 実機・ソケット・Session・GUI・OS IMEの合格を意味しない。native save v2やNode互換入口を追加していない

## 初回診断と訂正

- fmt、workspace build、tn5250/SCS examples buildは成功。初回workspace testはtn5250 lib178件中175pass/3failで停止、後続integrationは未実行
- 2つのfooter試験失敗は既存T7 narrow左右hintの過剰一般化を検出した。F99/D44で原典bytecodeと既存Source値へ寄せ、期待値を弱めずnativeを修正した
- D35試験失敗は同一欄へのwrapだけのsetupで離脱が発生していなかった。実受信の2欄・部分値・末尾入力へ修正して、受理文字を保持したoperator20を検査した
- rootの原典再読で拒否操作のprocessed過剰一般化も発見。F100/D44で16行を取得し、operation stage metadataを修正、回帰2件＋数値契約1件を追加した
- 2回目workspace全体は42 binaries/392pass/0fail/0ignored/warning0。以後rootが追加した16行Source契約はtargeted1pass、先頭ESC保持assertもtargetedで確認する。最終workspace試験は全修正後に再実行する
- clippy初回はcollapsible_if 1件で失敗。最小のlet-chainへ修正し、workspace all-target `-D warnings`再実行は成功。テストの警告抑制や広いallowは追加していない

## 独立点検・変異・最終チェック

実施後に記録する。現在の記録はtaskcheckや変異の合格を先取りしない。タスク完了チェックとローカルコミットは全必須確認後に行う。


## R1・変異からの補強

- taskcheck R1: CHECK ok / FINDINGS0をCLIへ記録済み。元の14変異はruntime検出10、survivor4、compile failure0、全byte復帰。初回JSONを`t8-mutation-first-run.json`へ保存した
- 3つは実coverage穴だった。PA current検査はSource40行の独立契約、既存非zeroからの短WECは実測と同じ全case seed、受理後projection failureは公開入力のErr/値/cursor/MDT rollbackで補強した。先頭ESC変異1つは命令parser後にowned空へなるため変えたfirst==4分岐自体が到達不能で、実際の空owned保持を壊す変異へ差し替えた。この無効変異を検出できたと偽っていない
- F101のSource新規契約は修正前に赤、AID ownerの過剰32条件を最小修正後に緑。共通Ffwの編集意味は変えていない。R1後の実装規則変更なので、全修正後のT8 R2で再点検する
- 現時点input internal18件が成功。最終14変異・全workspace回帰・clippy/buildは実行後に追記する


## 最終チェック（R2提示前）

- workspace build、tn5250/SCS examples build、workspace全target test、workspace全target clippy `-D warnings`、fmt check、diff checkはすべてexit0。testは42 binaries/394pass/0fail/0ignored/warning0（`/tmp/ts5250-input-t8-final-*.log`）。T8追加はinternal18＋public integration2＝20試験で、従前tn5250-only316件とworkspace全体件数を混同しない
- 最終14変異は全runtime検出・compile failure0・source byte完全復帰、ケースごとの基準SHA256も現在sourceと一致。`t8-mutation-results.json`が最終、first-runは診断履歴として保持
- numeric metadata10fixtureのpath/行数/SHA256を全件再確認し一致。`t8-numeric-map.json`へ記録した。新規Source336行、旧観測122container行（sequenceは14case/65step）、native direct parity410目標と中間ErrorText1目標を区別した
- R2はこの全差分へ提示する。taskcheck上限2を超える再依頼は行わず、正式test/reviewはT10完了後に別工程で実施する


## 最終判定

- T8 taskcheck R1/R2ともCHECK ok / FINDINGS0をCLI記録済み。最終R2はF101 AID条件訂正と全変異coverage補強後の差分を点検した。上限2roundを使い切った
- T8を完了チェック。正式work test/review/deliverはT10後、Sysreq実装と横断寿命は次T9へ進む。ユーザーの継続指示に従い、このタスクのローカルコミット成功とcleanを確認してからT9へ着手する
