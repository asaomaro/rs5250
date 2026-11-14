# 着地: Rustサーバー基盤

- ローカル作業ブランチ: `feature/native-server-foundation`
- remote未設定のためPRは作成していない。人間によるレビューは未実施
- 初回コミットのメッセージ: `feat: Node不要のRustサーバー基盤とTauri起動を追加`
- Rust12テスト、fmt/clippy、Node無しPATHでのnative smoke5シナリオ、独立した文書／タスク／横断点検を完了
- ACS配布物はacs/へ移動後のfingerprintを更新し、フォルダ全体をignoreした。IBM配布物・原典・CFR成果物をコミットしない
- 既存Vueの生成済みdistは一時入力。プロトコル・設定・認証・MCP等の移植、frontendビルドのNode排除、他OS・IME・印刷・保存・長時間運転は未完了
- 全移行は親work `20261114-rust-webview-migration` の残作業として継続する。参照用の旧Node試作は製品workspaceに含まれない
