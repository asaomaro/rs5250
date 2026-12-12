# Review — `20261212-native-distribution-linux`

## タスク点検ログ
- T1 round 1 (5 findings, all resolved): `MANIFEST.sha256` の 64 桁 hex と `\`/`.`/`./`/末尾 `/` 拒否、管理対象外パス拒否、導入後 `sha256sum -c` の `$BACKUP` 削除前実行と失敗時 `rollback`、`--version` の `..` 拒否、`web_root.is_symlink()` と `\n`/`\r`/`\` 拒否、未使用 `import stat` 削除。
- T1 round 2 (2 findings, all resolved): `--version` に `\A...\Z` + `fullmatch` を適用して末尾改行を拒否、`uninstall.sh` にも `install.sh` と同一の管理対象パス許可リストを追加。
- cross round 1 (3 findings, all resolved): Failure 1/2/3 で `returncode == 1` と各段階の `stderr` 診断文言（Step 1 `SHA-256 verification failed` / Step 2 `not writable` / Step 3 `rolled back previous version`）を照合、v2 更新直後の導入先 `sha256sum -c MANIFEST.sha256`・`.rs5250-*` 非残留・`--state-dir` 非接触を追加検証、`start_installed_server` を `select.select` 非ブロッキング待機 + 失敗時 `wait`/`kill` に改善し `peer` 初期化を `try:` 内へ移動。

## 独立最終レビュー
- 判定: **APPROVED**（MUST: 0 / SHOULD: 0 / NIT: 2）
- 対象 HEAD: `3748f3673a75749dec5adbc3cd572fb931f5ee26`
- 要約:
  - AC1〜AC5 の全項目（Linux x86_64 OS/CPU・ランタイム要件、Node 非依存境界、`--prefix`/`--state-dir` 分離、クリーン環境導入・初回起動・合成 TN5250 接続・`Enter` `0xF1` 往復・削除、v1→v2 更新と失敗 3 経路のロールバック保全・再起動後データ保全）の実装・結合検証証跡が整合していることを確認。
  - NIT 2 件（`design.md` 5 節の旧エンドポイント表記、`gzip.GzipFile(mtime=0)` での外側 gzip ヘッダ決定論化余地）はいずれも受入阻害なし。
