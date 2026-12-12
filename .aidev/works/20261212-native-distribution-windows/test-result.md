# Test Result — `20261212-native-distribution-windows`

- 対象 HEAD（分岐元）: `e8fdd09`
- Windows 配布バイナリ SHA-256:
  - `ts5250-server.exe`: `9bebf2b2d7aba7e11694dbc44a7873c38554e13abe5ed19381b77df43f72b4bd`
  - `ts5250-desktop.exe`: `a396c46e3c528afdbd029d27555fd85df839f2519b91b582c1e61119c5f2da90`

## 受け入れ基準（AC）検証結果

| AC | 検証内容 | コマンド | 結果 |
|---|---|---|---|
| AC1 | Windows OS/CPU・ランタイム要件・配置境界の明文化 | `docs/reference/windows-distribution.md` 目視確認 + 配布アーカイブ同梱 | PASS |
| AC2 | Python 標準ライブラリ `.zip` パッケージャ + fail-closed `install.ps1` / `uninstall.ps1` | `scripts/package-windows.py`（`windows-distribution-smoke.py` 内で Node なし PATH 実行） | PASS (`exit 0`, v0.1.0/v0.1.1 zip 生成・整合検証・ロールバック・削除すべて通過) |
| AC3 | クリーン導入・Node なし初回起動・TN5250 接続/入力/切断・WebView2 デスクトップ・削除 | `C:\Windows\py.exe -3 -I scripts\windows-distribution-smoke.py` | PASS (`exit 0`, `server_tn5250_enter_roundtrip: true`, `explicit_disconnect: true`, `desktop_first_run: {window_ready: true, vue_ready: true}`, `uninstall_clean_prefix_removed: true`, `uninstall_state_preserved: true`) |
| AC4 | v0.1.0→v0.1.1 更新・3 種失敗保全（Step 1/2/3）・失敗後 v0.1.0 再起動・更新後 v0.1.1 再起動 | `C:\Windows\py.exe -3 -I scripts\windows-distribution-smoke.py` | PASS (`exit 0`, `step1_tampered_fail_closed: true`, `step2_acl_denied_fail_closed: true`, `step3_locked_exe_rollback: true`, `post_failure_v1_restart_usable: true`, `v1_to_v2_upgrade_ok: true`, `post_upgrade_v2_restart_data_intact: true`) |
| AC5 | 証跡・独立最終レビュー・台帳更新 | 本ファイル + `task-results.md` + 独立最終レビュー + `progress.json` 更新 | PASS（独立最終レビュー承認後に台帳更新） |

## 境界・未確認範囲
- 本検証は native Windows x86_64 環境における合成 TN5250 対向およびローカル WebView2 起動確認であり、実 IBM i ホスト接続・OS IME 入力・MSIX/MSI コード署名・macOS 配布範囲（`T14.macos`）の確認とは区別する。
- 秘密・資格情報・実機本文は一切記録していない。
