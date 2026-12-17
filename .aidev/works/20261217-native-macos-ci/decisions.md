# 決定記録: 20261217-native-macos-ci

## D1: Public リポジトリ化と GitHub Actions `macos-latest`（arm64）CI 範囲の確定
- 背景: 2026-12-17 の利用者指示（「Bで。」「公開リポジトリに変更して続行」）に基づき、追跡対象および履歴に秘密・実機データ・ACS 配布物が含まれないことを確認したうえで `asaomaro/rs5250` を Public へ変更した。
- 決定: 移行元 `../ts5250` と同等の CI 検証範囲（GitHub Actions `macos-latest` arm64 上での Vue ビルド・Rust ビルド・Node 無しサーバー起動・画面配信・合成 5250 接続/入力・配布アーカイブ導入/更新/改ざん拒否/削除）を自動検証する。
- 境界: 実機 macOS が存在しないため、GUI WebView 操作・OS IME・OS 印刷・Apple 公証/`.dmg` 署名・`x86_64`・実 IBM i ホスト接続は対象外とし、`T14.macos`（配布・導入・更新・データ保全）と `T5.macos-scope`（GUI 操作を含むため未検証のまま記録）を区別する。
