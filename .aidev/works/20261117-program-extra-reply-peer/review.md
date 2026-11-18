# レビュー: Program余剰返信peer

## 上流文書点検

- design R1 should1: 全観測deadline/合成clockの入力先がI/Fから辿れなかった。before_read(&mut R) closureとremaining_time(deadline,now)の共有を明示し、TCP/合成両経路の入口を揃えた — 根拠: design.md「インターフェース / データ構造」「AC2」[conv:-]

## タスク点検ログ

- T1 R1: CHECK ok / FINDINGS 0。private observer/adapter、全prefixと不正入力/clock oracle、Extra枝だけの差替えを独立点検した。rootが8意味変異のruntime失敗と完全復元を別に確認した
- T1 R2: CHECK ok / FINDINGS 0。test module末尾移動を含む全差分を再点検。root lint検出をR1独立点検の指摘へ遡及せず、8意味変異と復元後の検証を別記録とした
- cross R1: CHECK ok / FINDINGS 0。実装1taskの局所指摘を再掲せず、Extra caller/通常peer/閉鎖分類/typed receipt/listener観測の協調に取り残しが無いことを点検した

## ラウンド 1（2026-11-18T00:08:40Z）

- must0 / should0 / nit0。対象はa7edc1d..2c21a62の単一test helper差分と最終工程記録。上流design should1やcoding中lint検出を当roundへ再計上しない
- root要件適合: AC1全prefix/fragment/閉鎖種別、AC2誤byte/長さ/余剰/期限と有限読取、AC3両OSactual compiled契約/Node無しを確認。coverageはdesign/tasks各3/3、gap0。通常peerとtyped failure/no retry assertionを保つ
- root価値適合: 正しい部分送信後の閉鎖を完全受信仮定で誤失敗させず、余分な要求/未閉鎖/誤correlationの回帰を検出する。T2失敗をskipや単なる再試行で消していない
- root規約適合: test-only/single-module、依存/製品src/旧Node互換を追加せず、固定bufferと全観測deadline、入力非表示を維持。原典/実ホスト変更は対象外であり成功を主張しない。両OS検証/意味変異/独立点検/strict/秘密scan/taskcommitとclean確認を終えた
- 独立した正確性/保守性の併用点検はCHECK ok/FINDINGS0。prefix4byte→宣言+1、既知byte逐次検査、full後の閉鎖、deadline、Extra以外の不変とreceipt整合を確認した。要件/価値/規約のroot判断や原典/実機の代替ではない
- walkthroughは必要。EOF/resetとpartial/full、閉鎖読取前deadlineという非自明な流れがあるため、確定snapshotに対する短い補助を作る。Windows GUI/SQL T2は未完了のまま引き継ぐ
