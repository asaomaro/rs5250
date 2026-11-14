# 旧Nodeサイドカー比較試作（参照専用）

Tauri採用前の比較で使ったNodeサイドカー方式を保存しています。製品の起動・ビルド・テストはこのworkspaceへ依存しません。新しい起動はリポジトリルートのREADMEを参照してください。

この参照試作だけはNode.js 26.4以降、ビルド済みの移行元、Tauri開発環境を必要とします。旧desktopは新しいRustサーバーへ接続しません。新規window・印刷・IME等の製品互換は未検証です。

過去の起動を再確認する場合だけ、このディレクトリで実行します。

```sh
cargo build --workspace
cargo run -p ts5250-desktop -- --source-root /workspaces/ts5250 --data-dir /tmp/ts5250-reference-new-directory
```

`--data-dir` は未存在の専用パスを指定します。旧比較スクリプトもこのディレクトリのtargetを参照します。実環境に合わせ `--source-root` を明示してください。ここへの隔離後、旧比較試験は再実行していません。隔離前の実測条件・結果はルートの `docs/reference/` と親workの記録が出所です。
