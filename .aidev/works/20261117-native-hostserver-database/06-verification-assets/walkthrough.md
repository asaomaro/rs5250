# 動作確認手順 — Databaseの検証資産

1. リポジトリのルートで `cargo build -p ts5250-hostserver --features client --examples --offline --locked` を実行します。WindowsではWindowsのMSVCツールチェーンを使います。
2. 同じOSでコンパイル済みの `hostserver_database_probe --self-check` を起動し、`version=1`、`ok=true`、`network=false`、固定4シナリオを確認します。
3. 同じOSのPythonから `-I scripts/tests/test_hostserver_database_live.py` と `-I scripts/tests/test_hostserver_database_probe.py <binary>` を実行します。後者は試験で所有するTCP peerを用い、read-only 2、LOB 2、一時表6、取消2の結果を確認します。
4. Linuxではworkspace、SCS examples、hostserver client examplesをビルドして `aidev smoke` を専用Xvfb環境から実行します。

実ホスト用の環境変数とLinux・Windowsの具体的な起動コマンドは [Native DatabaseとSQL検証](../../../../docs/reference/native-hostserver-database.md) を参照してください。合成試験の観測範囲は [テスト結果](test-result.md) に記録しました。
