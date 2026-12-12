# Decisions — `20261212-native-auto-pdf-linux`

- **D1（純 Rust PDF 1.4 レンダラ）**: 新規外部 crate やブラウザー／Node 依存を追加せず、`LogicalPage` から標準 Type1 `/Courier` の純 Rust PDF 1.4（正確な `xref` と `%%EOF`、4 MiB 上限）を直接生成する。
- **D2（非上書き原子的公開）**: POSIX `rename` の上書きを回避するため、`create_new(true)` 一時ファイル＋`sync_all()`＋`hard_link`（`AlreadyExists` で連番回避）＋一時名削除および `Drop` RAII ガードを採用する。
- **D3（信頼済みディレクトリの出力時再検証）**: `canonicalize(dir) == dir` かつ非 symlink ディレクトリであることを毎回検証し、symlink や `..` 経路を fail-closed で拒否する。
- **D4（`Confirm` EOJ との整合）**: 自動 PDF 出力成功時は `Choice::Written`、失敗時は `Choice::Cancel` を自動送信し、ホストへ誤った成功応答を返さない。`HostTransformed` および `Cleared` には適用しない。
