# 検証記録

## T1。強いスプールIDとQGY一覧

`cargo test -p ts5250-hostserver --features client --all-targets --offline --locked` はLinuxとWindowsネイティブで各900件、各63バイナリ、失敗・無視0件。追加5件は完全修飾IDの暦・時計と先頭のゼロ、既定の所有者、92バイトの絞り込み、136バイトの行、2ページと上限、拒否した行の非採用、閉鎖、特殊値の受付前拒否を確認した。LinuxのClippy全ターゲットと独立点検は指摘0件。

## T2。NetPrintの初期交渉

LinuxとWindowsネイティブのhostserver回帰試験が各907件通過し、各63バイナリ、失敗・無視0件。追加7件に初期3往復、CP/属性の不正範囲と重複、異なる相関とアクション、後続フラグ、未知CCSID、言語28、誤サービス、取消と期限が含まれる。LinuxのClippy全ターゲットと独立点検は指摘0件。LinuxのNode.js無しPATHでPrint初期交渉を実機の新規接続2回で実行し、双方でCCSID 273の選択とローカル終了を確認した。 `verification/native-print-bootstrap.json`
