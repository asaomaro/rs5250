# Windows x86_64 配布要件と導入・更新手順

## 1. 対象 OS / CPU
- **OS**: Windows 10 / Windows 11（`x86_64-pc-windows-msvc`）
- **CPU**: x86_64

## 2. 実行時ランタイム要件と Node.js 非依存境界
- **Node.js 実行依存なし**: 製品バイナリの起動、配布物の導入・更新・削除のいずれにも Node.js は不要である。フロントエンド（既存 Vue 再利用資産 `ui/dist/`）のビルド時ツールチェーンは製品実行環境から分離されている。
- **`ts5250-server.exe`**（HTTP サーバーおよび内蔵サブコマンド `account-init` / `mcp-stdio` / `tui`）:
  - Windows 標準の Win32 DLL と MSVC ランタイム（UCRT）のみで動作する。
  - Microsoft Edge WebView2 Runtime、OpenSSL、Node.js は不要（TLS は `rustls`）。
- **`ts5250-desktop.exe`**（Tauri v2 / WebView2 埋め込みデスクトップアプリ）:
  - 上記に加え、Microsoft Edge WebView2 Runtime（Evergreen）および Windows デスクトップ環境が必要。
  - Node.js は不要。
- **導入・更新・削除スクリプト（`install.ps1` / `uninstall.ps1`）**:
  - Windows 標準の Windows PowerShell（`powershell.exe` 5.1+）組み込みコマンドレット（`Get-FileHash`, `New-Item`, `Copy-Item`, `Move-Item`, `Remove-Item`, `Test-Path`, `Get-Content`, `Split-Path`）のみで動作する。Python や Node.js、外部モジュールは不要。

## 3. 配置境界（`-Prefix` と `--state-dir` の分離）
- **導入先（`-Prefix <abs-dir>`）**:
  - `bin\ts5250-server.exe`, `bin\ts5250-desktop.exe`, `share\web\`, `VERSION`, `MANIFEST.sha256`, `RUNTIME-REQUIREMENTS.md`, `uninstall.ps1` を配置する。
  - `install.ps1` / `uninstall.ps1` が管理するのは `-Prefix` 配下の配布物のみである。
- **保存データ領域（`--state-dir <dir>`）**:
  - 認証アカウント、システム定義、セッション定義、外観設定、暗号化マクロ、設定暗号鍵などの利用者データは `--state-dir` に保存される。
  - `install.ps1` および `uninstall.ps1` は `--state-dir` を一切参照・変更・削除しない。

## 4. 配布アーカイブの生成（開発側）
開発環境では Python 3 標準ライブラリのみを用いる `scripts/package-windows.py` で再配置可能な `.zip` を生成する（Node.js 不使用）。

```powershell
py -3 -I scripts\package-windows.py `
  --version 0.1.0 `
  --server-bin "$env:TEMP\rs5250-win-target\debug\ts5250-server.exe" `
  --desktop-bin "$env:TEMP\rs5250-win-target\debug\ts5250-desktop.exe" `
  --web-root ui\dist `
  --output "$env:TEMP\rs5250-0.1.0-windows-x86_64.zip"
```

アーカイブ内の `MANIFEST.sha256` は `-Prefix` へ導入される全ペイロードファイル（`bin/*`, `share/web/*`, `VERSION`, `RUNTIME-REQUIREMENTS.md`, `uninstall.ps1`）の SHA-256 を POSIX 相対パスで記録しており、展開ディレクトリでも導入先 `-Prefix` でも全ファイルの整合性を検証できる。

## 5. 導入・起動・更新・削除手順
### 新規導入・更新
```powershell
Expand-Archive -Path rs5250-0.1.0-windows-x86_64.zip -DestinationPath .\unpacked
powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass `
  -File .\unpacked\rs5250-0.1.0-windows-x86_64\install.ps1 `
  -Prefix "C:\Program Files\rs5250"
```
- `install.ps1` は `-Prefix` へ触れる前に `MANIFEST.sha256` の全ファイル整合性を検証し、改ざん・破損・欠落がある場合は非ゼロ終了する（fail-closed）。
- 更新時は一時ステージングと既存バックアップを用いて切替え、途中失敗時（実行中バイナリのロックや権限エラー等）は直前の動作版へロールバックして非ゼロ終了する。

### 起動（サーバー / デスクトップ）
```powershell
& "C:\Program Files\rs5250\bin\ts5250-server.exe" --web-root "C:\Program Files\rs5250\share\web" --state-dir "$env:LOCALAPPDATA\rs5250"
& "C:\Program Files\rs5250\bin\ts5250-desktop.exe" --web-root "C:\Program Files\rs5250\share\web" --state-dir "$env:LOCALAPPDATA\rs5250"
```

### 削除
```powershell
powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass `
  -File "C:\Program Files\rs5250\uninstall.ps1" `
  -Prefix "C:\Program Files\rs5250"
```
- `uninstall.ps1` は `$Prefix\MANIFEST.sha256` に記録された導入ファイルとマニフェスト本体のみを削除し、空になったディレクトリだけを除去する。`--state-dir` や無関係ファイルは保持される。

## 6. 結合検証手順（native Windows）
```powershell
py -3 -I scripts\windows-distribution-smoke.py
```

## 7. 対象外・未検証範囲
- macOS 配布範囲（`T14.macos`）
- MSI / MSIX インストーラーの生成・コード署名・SmartScreen 配布署名
- 実 IBM i ホスト接続・OS IME 入力
