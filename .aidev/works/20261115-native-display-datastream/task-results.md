# タスク検証記録

## T1: 4桁spanと全consumer（2026-11-15）
- Columns One/Two/Fourとcount、残Trail数のforward形検査、wide全spanのhidden和集合、Workの2×wide桁合計を追加。検索endとUnicode form fit/OnlyPureを同期。reference本文は既存共通semanticの全Trailskipを使い新規paired試験で確認した
- Linux/Windows TN5250 all-targets各104試験、fail0。Windows examples事前build/test/clippy成功、Linux fmt/clippy成功。既存101に新model/reference/validation各1試験を追加し、作者scoped39試験。Windows driver display-t1、rootログ /tmp/ts5250-display-t1-windows-summary.log
- Fourの3Trail/plane末端拒否/row跨ぎ/第4桁hidden/重なりfield/Debug/physical match end/row_text/Unicode form幅を直接試験。4変異（closure2桁切断、Trail不検査、searchend2固定、Fourfit2）をassertが検出しsource byte完全復旧後に再pass
- 独立taskcheck T1 round1 CHECK ok/FINDINGS0。rootがcross-workコメント参照を修飾し公開screen文書を同期。新datastream/Unicode producer幅table/欄creation/progressは未実装のままT2以降へ残す
