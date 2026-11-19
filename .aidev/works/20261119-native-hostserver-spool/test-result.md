# 検証記録

## T1。強いスプールIDとQGY一覧

`cargo test -p ts5250-hostserver --features client --all-targets --offline --locked` はLinuxとWindowsネイティブで各900件、各63バイナリ、失敗・無視0件。追加5件は完全修飾IDの暦・時計と先頭のゼロ、既定の所有者、92バイトの絞り込み、136バイトの行、2ページと上限、拒否した行の非採用、閉鎖、特殊値の受付前拒否を確認した。LinuxのClippy全ターゲットと独立点検は指摘0件。
