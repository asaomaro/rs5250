# 確認手順 — 新規利用者向けの設定・秘密・状態保存

1. LinuxまたはWindowsでworkspaceをビルドし、`cargo test -p ts5250-server -p ts5250-desktop --all-targets --locked` を実行します。
2. `configured_state_lock_lives_until_server_shutdown` で起動中のロックと終了後の再オープンを確認します。`injected_failures_follow_the_publication_boundary` は部分書き込みと置換前失敗の後も旧値を保ち、置換後の同期失敗では新値を読み戻せることを確認します。
3. `shared_credentials_are_tied_to_the_key_and_the_system` と `personal_appearance_and_macros_persist_without_leaking_payloads` で鍵、公開メタデータ、境界内での復号と改変拒否を確認します。
4. Linuxの `aidev smoke` とWindowsネイティブの `scripts/windows-smoke.ps1` の結果から、`settings_opened` が成功経路でtrueとなることを確認します。

実行コマンド、鍵を渡す方法、データの位置は [設定・秘密・状態保存](../../../docs/reference/native-settings-state.md) を参照してください。実行時の認証サーバー、HTTP/MCP、端末画面との接続は親T13で扱います。
