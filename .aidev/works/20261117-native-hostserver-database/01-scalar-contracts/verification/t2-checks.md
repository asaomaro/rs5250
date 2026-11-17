# T2 coding検証記録

対象はpure limits/error/retention/workだけ。SQL consumer、全package/workspace、実機/GUIや子正式50 testの合格ではない。

- Linux/Windows各: lib11＋database_limits9の20 passed/0 failed/0 ignored、2 binaries
- 同2成果物をNode/npm/npxが無いPATHで再実行し、各OS20件成功。同じcaseであり追加のcoverageへ合算しない
- 両OS client all-targets clippy -D warningsで全targetの型/lintを確認。全client runtimeの再実行へは読み替えない
- 非Clone/非抽出compile-fail docは両OS4件（既存numeric1を含む）が成功。Linux fmt --check成功
- 独立点検R1 must1: 長期session借用の実行予算は台帳に同居できなかった。owned ExecutionWork＋同identity検査＋operation中だけの短期borrowへ修正し、R2のT2全差分点検は0件
- 初稿の通常19件passはinitial receiptへ分離。修正後のowned registry/複数execution交互操作/誤session/rebind拒否を追加し20件になった。初期passを構造合格へしない
- root変異4件: 入力spare capacity未課金、actual capacity追課金欠落、session累積欠落、別session照合欠落。全てruntime test failureで検出、compile errorは数えず、完全byte復元後に同20件を再成功
- 保持量は実capacity/要素領域＋固定costの課金モデルであり、allocator/Arc/OS全物理RSSの測定ではない。primitive leaseのcaller責務と、同寿命sealed bytes/text ownerの保証を区別する

進捗commentaryの最初の「関連12件」は集計前の誤りで、実logのlib11＋target9＝20へ訂正した。追跡JSONは実logから算出し、12を結果として保存していない。
