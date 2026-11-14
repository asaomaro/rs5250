# テスト結果: Node.js不要のRustサーバー基盤

## 実行したもの
- `cargo fmt --all --check` — pass
- `cargo clippy --workspace --all-targets -- -D warnings` — pass（警告0）
- `cargo test --workspace` — 12 passed / 0 failed / 0 skipped（server unit 1、server integration 10、desktop policy 1）
- `cargo build --workspace` — pass
- `cargo metadata --no-deps --format-version 1` — 製品はserver/desktopの2 package。reference workspaceのmetadataも解決、旧Node比較は通常build/testから除外
- `python3 scripts/native-smoke.py` および `aidev smoke` — 各5シナリオpass。子のPATHを `/no-node-runtime` に限定して、既存distを実際に読み込んだ

fmt/clippy/Rust試験はcoding末尾の最終変更後に実行済みの結果を引き継ぐ。test工程では同じ成果物へaidev smokeを実行し、下記の実出力を確認した。

## 受け入れ基準ごとの判定
- AC1: pass — Rust standaloneをNode無しPATHで起動し、初期APIと既存VueのHTML・参照JS/CSSを実HTTP検証。SIGTERM正常終了後にlistenerへ再接続できない
- AC2: pass — 同じPATHでnative WebKitの空状態と3API成功をDOMから観測。SIGTERMとwindow.closeの両方でexit0、listener閉鎖
- AC3: pass — 不足root・占有portはRust試験で固定エラー。不足rootのGUIはstatus-visible、操作可能なままSIGTERMで正常終了
- AC4: pass — 初期APIの独立した期待JSON、HEAD/MIME、未知API/static、POST501、WS501、encoded traversal、symlink/special file/上限をRustと実HTTPで検証。snapshot後のファイル変更は応答に反映しない
- AC5: pass — READMEの新しい起動・検証経路へ変更。製品workspaceのCargo metadataと参照分離を確認し、fmt/clippy/test/native smokeが通過
- AC-I1: pass — 起動状況→既存空ランチャー、missing-root→status-visible、window.close→exit0
- AC-I2: pass — read途中の取消を決定的なReader試験で確認。事前取消で非待受け、shutdown冪等／Drop／未完HTTPの停止を実ソケット検証。GUIはwindow-ready直後の終了もexit0
- AC-I3: pass（変更範囲の読解）— 新しいキーhandlerを加えずOS標準close経路を継続。native window.closeとSIGTERMは実行。OSキーを実際に押す操作互換は親workへ残す
- AC-I4: pass（変更範囲の読解）— focusの追加コードなし。既存WebView/Vueへ継続委譲
- AC-I5: pass（変更範囲の読解）— キー／ホイールhandlerの追加なし。既存Vueを変更していない

## 失敗の証跡
このtestラウンドでは失敗が発生していない。coding中の独立点検で見つけた取消伝播の指摘と修正はreview.mdのタスク点検ログへ記録した。

## 起動確認（smoke）
```text
smoke: 20261114-native-server-foundation
$ python3 scripts/native-smoke.py
{"scenario": "standalone", "no_node_path": true, "http_contracts": true}
{"scenario": "signal-exit", "native_gui": true, "no_node_path": true}
{"scenario": "window-close", "native_gui": true, "no_node_path": true}
{"scenario": "early-exit", "native_gui": true, "no_node_path": true}
{"scenario": "missing-assets", "native_gui": true, "no_node_path": true}
smoke: pass (exit 0)
```

## 未検証の穴（skip / 環境不足）
- Linux x86_64のローカルdistだけを検証。Windows/macOS・他CPU・OSキー／IME・印刷／保存・長時間運転は未検証
- プロトコル・ホスト接続・設定保存／移行・認証・MCP等は未移植。既存APIの全互換を示すものではない
- Vueのソースからのビルド／フロントエンド試験までのNode排除は未完了。今回のRustビルドと生成済みdistによる起動はNode不要
- OSのfilesystem syscallそのものは強制取消できず、停止したネットワークfilesystem等での取消時間上限は保証しない
- 参照用Node workspaceの移動後は旧比較試験を再実行していない。過去の測定値は移動前の独立した実測であり、新Rustサーバーの性能値ではない
