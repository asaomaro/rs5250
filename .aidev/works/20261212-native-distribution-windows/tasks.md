# Tasks — `20261212-native-distribution-windows`

- [x] T1: `docs/reference/windows-distribution.md` と Python 標準ライブラリのみの `scripts/package-windows.py`（`install.ps1` / `uninstall.ps1` 埋込）を実装する
      AC: AC1, AC2
- [x] T2: native Windows Python 結合検証スクリプト `scripts/windows-distribution-smoke.py` を実装し、Windows MSVC ビルド済みバイナリに対してクリーン導入・Node なし初回起動/TN5250/デスクトップ/削除・v0.1.0→v0.1.1 更新・3 種失敗保全・再起動後データ検証を実行する
      AC: AC3, AC4, AC5
