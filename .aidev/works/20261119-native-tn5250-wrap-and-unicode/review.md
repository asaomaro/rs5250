# レビュー — TN5250の語送りと複合Unicode継続欄

## タスク点検ログ

### T1 R1・R2

CHECK: ok
FINDINGS: 0

単独欄・継続欄の受付の順、再SF、保存ビットと子の継承、異常値の確定前拒否を独立確認した。従来の破損時ロールバック試験で使用するビットを、機能追加後も未割当のbit 3に更新した。

### T2 R1

CHECK: ok
FINDINGS: 0

単独欄の語送りを公開入力経路、物理行とNUL・実空白、DBCS境界、カーソル、同一Ledgerでの候補処理に沿って独立確認した。

### T3 R1

CHECK: ok
FINDINGS: 0

区間の登録順と物理位置、実際のガード、候補の拒否・保存、ホスト入口とカーソル・MDT維持を独立確認した。

### T4 R1

CHECK: findings
FINDINGS: 1

- [must] EBCDIC頭のフォールバック検査が区間ごとにSO状態を初期化すると、未閉鎖SOに続くUnicode子のSBCSを承認してしまう。実際に送るSI/SOの結合を含む連結ストリームで状態を共有する [conv:-]

### T4 R2

CHECK: ok
FINDINGS: 0

R1の反例で拒否を回帰試験にし、SI/SOの結合前後、明示NULと端末の空き、空のTD、D9/54と保存の既存契約を独立確認した。

### T5 R1・R2

CHECK: ok
FINDINGS: 0

局所上書きと制御キー、ガード・返送単位、意味あるNULと語送りの容量・所有を独立確認した。R1後のF10でUnicode指定区間の局所完了が判明し、通常移動、自動EnterとField Exit待ちの修正をR2で再確認した。
