# Review — `20261212-native-distribution-linux`

## タスク点検ログ
- T1 round 1 (5 findings, all resolved): `MANIFEST.sha256` の 64 桁 hex と `\`/`.`/`./`/末尾 `/` 拒否、管理対象外パス拒否、導入後 `sha256sum -c` の `$BACKUP` 削除前実行と失敗時 `rollback`、`--version` の `..` 拒否、`web_root.is_symlink()` と `\n`/`\r`/`\` 拒否、未使用 `import stat` 削除。
- T1 round 2 (2 findings, all resolved): `--version` に `\A...\Z` + `fullmatch` を適用して末尾改行を拒否、`uninstall.sh` にも `install.sh` と同一の管理対象パス許可リストを追加。
- cross round 1 (3 findings, all resolved): Failure 1/2/3 で `returncode == 1` と各段階の `stderr` 診断文言（Step 1 `SHA-256 verification failed` / Step 2 `not writable` / Step 3 `rolled back previous version`）を照合、v2 更新直後の導入先 `sha256sum -c MANIFEST.sha256`・`.rs5250-*` 非残留・`--state-dir` 非接触を追加検証、`start_installed_server` を `select.select` 非ブロッキング待機 + 失敗時 `wait`/`kill` に改善し `peer` 初期化を `try:` 内へ移動。
