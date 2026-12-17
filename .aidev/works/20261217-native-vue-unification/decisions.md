# 決定記録: 20261217-native-vue-unification

## D1: 既存 Vue (`ui/dist`) への一本化と `web/` 削除の承認境界
- 根拠: 2026-12-17 の利用者発言（「自前で開発するより素直にVueを使う方が良いのでは？」「vueへの一本かも行ってください」）。
- 決定: 手順 1〜4（既定/smoke 切替 → ギャップ結線と両 OS Vue 再取得 → 進捗証拠差替え → `web/` 削除）を単一 work (`full × autonomous`) で実施する。
- 制約: 受入取消が残らないこと（AC1〜AC4 充足）を確認してから `web/` を削除する。埋まらない欠落・再取得不可があれば `web/` 削除前に停止して利用者へ報告する。

## D2: Rust 結合試験の静的資産境界と `.gitignore`
- 背景: `ui/dist` は `.gitignore` 対象のビルド生成物。`crates/server/tests/server.rs` がリポジトリ内静的資産へ直接依存すると、フロントエンド未ビルドの環境で `cargo test --workspace` が失敗する。
- 決定: `server.rs` の契約試験は一時ディレクトリ上に Vue 構成（`<div id="app"></div>` + `/assets/main.{js,css}`）を生成して HTTP 配信・`/healthz` を検証する。実 `ui/dist` の配信と描画は Node 無し Bun ビルド後の `native-smoke.py` / `windows-smoke.ps1` / `aidev smoke` および実 WebView 試験で検証する。
