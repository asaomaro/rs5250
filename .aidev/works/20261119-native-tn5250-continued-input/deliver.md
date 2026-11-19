# 着地 — TN5250継続欄の操作

ローカルブランチ `feature/native-server-foundation` に6タスクを個別にコミットし、移行台帳のT10-15-2を完了しました。対象は `9097807..2c77fdc` で、製品と利用文書の変更は13ファイル、追加2531行、削除95行です。

FCW 0x86で登録された継続欄を同じ公開入力APIで編集します。SBCSとDBCS Open・Only・Pure・Eitherの区間移動、入力、挿入・削除・消去、Field Exit、Dup、Field Markを実装し、AIDと保存・復帰後のREADを検証しました。語送りと複合UnicodeはT10-15-3で追跡します。

LinuxとWindowsネイティブで正式検証延べ6,848件が通過し、失敗とignoredは0件でした。Linuxの起動確認12本と両OSの公開TCP・Node.jsなし再生を確認しました。現在のPUB400での専用DSMの発行、macOS実機は未確認です。正式レビューの未解消指摘は0件でした。

移行全体の最後に履歴をpushする方針で、現在はリモート未設定です。
