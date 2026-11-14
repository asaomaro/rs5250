# レビューガイド: Node.js不要のRustサーバー基盤

## 変更概要 / 目的
Nodeサイドカーを製品の起動・ビルド・テスト経路から外し、単独CLIとTauriがRustサーバーlibraryを共有する。既存Vueのビルド済みdistを一時的な入力とし、初期画面と空設定の読取APIを提供する。

## 重要ポイント
- Tauriは同一プロセスのserverを所有する。stopとready公開をmutexで直列化し、起動中の取消は走査・64KiBごとのreadへ伝播する
- snapshotは許可staticだけを上限付きで読み、HTTPではfilesystemへ戻らない。API・WS・未知assetをHTML成功へfallbackさせない
- Nodeの比較履歴は独立reference workspaceである。製品workspaceはserver/desktopの2つだけ
- Tauri採用はユーザー指示で確定。旧比較のメモリ値は維持するが採用停止条件にしない

## 処理フロー
```mermaid
flowchart LR
  CLI[単独CLI] --> S[server library]
  GUI[Tauri worker] --> S
  S --> A[bounded static snapshot]
  S --> L[127.0.0.1 listener]
  L --> V[既存Vue / 初期read API]
  GUI --> C[取消フラグ / oneshot stop]
  C --> S
```

## 主要な変更箇所
- `crates/server/src/lib.rs::RunningServer` — listener/runtime/taskの所有と停止、API/static分類
- `crates/server/src/assets.rs::Snapshot` / `read_bounded` — 資産境界と協調取消
- `crates/server/src/arguments.rs::parse` — 入口共通の引数検証
- `crates/desktop/src/main.rs::{Session::stop,start_worker}` — GUI寿命との結線とorigin制限
- `scripts/native-smoke.py` — Node無しPATHで実HTTPとnative空状態・終了を検証

## リスク / 確認したい点
全機能の移植ではない。プロトコル・設定・認証・各フロント・配布とfrontendビルドのNode排除は残る。OSキー／IME・印刷／保存・他OS・長時間運転は未確認。filesystemの単一syscallは強制中断できない。新サーバーのメモリ削減率は測っていない。
