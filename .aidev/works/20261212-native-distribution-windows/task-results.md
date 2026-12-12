# Task Results — `20261212-native-distribution-windows`

- 対象 HEAD（分岐元）: `e8fdd09`
- 実行環境: native Windows x86_64 MSVC (`cargo 1.100.0`), native Windows Python (`C:\Windows\py.exe -3`, Python 3.14.0), Windows PowerShell 5.1+, Microsoft Edge WebView2 Runtime
- Windows MSVC ビルド対象バイナリ SHA-256:
  - `ts5250-server.exe`: `9bebf2b2d7aba7e11694dbc44a7873c38554e13abe5ed19381b77df43f72b4bd`
  - `ts5250-desktop.exe`: `a396c46e3c528afdbd029d27555fd85df839f2519b91b582c1e61119c5f2da90`

## T1: 配布要件文書・Windows パッケージャ（AC1, AC2）
- `docs/reference/windows-distribution.md` を作成し、Windows 10/11 x86_64 MSVC の対象 OS/CPU、ランタイム要件（`ts5250-server.exe` の Win32/UCRT のみ、`ts5250-desktop.exe` の WebView2 Runtime 要件、Node.js 非依存境界、PowerShell 標準コマンドレットのみの `install.ps1` / `uninstall.ps1`）、および `-Prefix` と `--state-dir` の配置分離境界を明記。
- `scripts/package-windows.py` を作成（Python 3 標準ライブラリのみ、Node.js 不使用）。`install.ps1`（3 段階 fail-closed: Step 1 マニフェスト/SHA-256 検証 → Step 2 ステージング → Step 3 バックアップ・切替え・ロールバック・事後検証）および `uninstall.ps1`（許可リスト検証後にマニフェスト記載ファイルと空ディレクトリのみ除去、`--state-dir` 不触）を同梱する `.zip` を原子的に生成。

## T2: native Windows 結合検証（AC3, AC4, AC5）
1. Windows MSVC ビルド:
   `cargo.exe build -j 4 -p ts5250-server -p ts5250-desktop --offline --locked --target-dir "%TEMP%\rs5250-win-target"`
   - 終了コード: `0`（2m 15s）
2. native Windows 配布結合検証:
   `C:\Windows\py.exe -3 -I scripts\windows-distribution-smoke.py`
   - 終了コード: `0`（26s）
   - 結果:
     - `v0.1.0` zip SHA-256: `91ad75a9791a6905dce0f9e1c8bd7a65d8b6653293f76b9a1872d780b4a8971b`
     - `v0.1.1` zip SHA-256: `d35c61f03581d094335fef0c7d8f9960af1b2b01a4b58bb9fc79966df9322e54`
     - クリーン導入（Node なし PATH `C:\Windows\System32;C:\Windows`）: `account-init`, `--accounts` ログイン, 設定保存, 合成 TN5250 接続 + Enter (`0xF1`) 往復 + 明示切断 (`DELETE /api/terminals/{handle}`), 導入済み `ts5250-desktop.exe` WebView2 起動 (`window_ready: true`, `vue_ready: true`), `uninstall.ps1` による `-Prefix` 完全除去と `--state-dir` バイト単位保全を確認。
     - 更新・失敗時保全: `v0.1.0` でアカウント/システム/セッション/外観/暗号化マクロを保存後、(1) Step 1 改ざん fail-closed、(2) Step 2 `icacls` 書込み拒否 fail-closed、(3) Step 3 ロック済み `ts5250-server.exe` による切替え途中ロールバックの 3 経路すべてで `-Prefix` / `--state-dir` がバイト単位で復元され、残骸なし。直後の `v0.1.0` 再起動で全データが利用可能であることを確認。その後 `v0.1.1` へ正常更新し、再起動後も全データが保持されていることを確認。
