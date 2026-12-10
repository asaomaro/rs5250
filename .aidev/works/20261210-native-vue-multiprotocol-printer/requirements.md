# 要件: 既存VueからTN3270・VT・5250プリンターをnative経路で操作する

## 背景 / 課題
先行 work `20261208-native-vue-terminal` で、元 Vue の認証・基本設定 CRUD・5250 表示端末を現行 Rust API へ結線し、`ui/dist` 配信による Linux 実 WebView 検証まで完了した。一方、既存 `web/` が既に提供している TN3270・VT・5250 プリンター（SCS プレビュー・ファイル取得・明示 EOJ 判断）は元 Vue 側では未結線（`MSG_NATIVE_UNAVAILABLE` / `ConfigCard` の `disabled`）のまま残っている。通常配信先 `web/` を元 Vue へ一本化するための前提として、これらの端末・プリンター経路を元 Vue の既存コンポーネント（`EmulatorPane` / `VtPane` / `PrinterPane` / `ConfigCard`）のまま現行 Rust API へ結線する。charter は未設置。

## 目的 / ゴール
利用者が元の Vue の画面・設定フォーム・タブ操作を保ったまま、TN3270 端末・VT 端末・5250 プリンターの設定を作成・編集・削除・選択し、接続・表示・入力・帳票プレビュー/取得/EOJ判断・切断・ログアウトまで現行 Rust API で完結できる状態にする。元 Vue のコンポーネントを作り直さず、旧 WS/REST 互換層や Node.js 依存を追加しない。

## ユーザーストーリー
- US1: 既存 UI に慣れた利用者として、5250 と同じランチャー・設定カード・タブから TN3270 や VT 端末を作成・接続・操作・切断したい。（AC1〜AC3, AC-I1〜AC-I4）
- US2: 5250 プリンター利用者として、元の `PrinterPane` から保存プリンターを接続し、受信した SCS 帳票のプレビュー表示・ファイル取得・明示 EOJ 判断・切断を行いたい。（AC1, AC2, AC4, AC-I1, AC-I2, AC-I4）
- US3: 新規利用者として、Node.js を実行せず現行の認可・所有・秘匿・版管理契約のまま安全に利用したい。（AC1〜AC5）

## スコープ
### 対象
- 元 Vue の `ConfigCard.vue` / `systems.ts` / `native/settings.ts` における TN3270・VT・5250 プリンター設定の作成・編集・削除・一覧表示の `/api/settings` への結線
- 元 Vue の `openConfigured.ts` / `session-controller.ts` / `EmulatorPane.vue` / `VtPane.vue` / `PrinterPane.vue` / `sessions.ts` / `vt.ts` における native `/api/terminals`（TN3270・VT）および `/api/printers`（5250 プリンター）への結線
- Rust サーバー側の不足 metadata があれば最小限の安全な公開拡張（秘密・生バイト非露出）
- Bun 単体テスト・公式 Vue 型検査（`ui/typecheck.ts`）・Vite ビルド（出力先 `ui/dist`、Node なし PATH）・実 HTTP / 合成対向および Linux 実 WebView 結合検証

### 対象外
- ホストサービス（SQL/IFS/Spool/Command/Program/PCML/Dtaq/Message）・監視・マクロ・管理画面の結線
- プリンターの HPT（ホスト変換）WebView 結合・自動 PDF / 自動 OS 印刷・表示端末との関連付け自動起動の新規追加（既存の未結線設定は引き続き明示抑止）
- 通常配信先 `web/` の切替と既存 `web/` の削除（Windows・実機・OS IME 受入までは維持）
- 旧 Node.js API・旧保存形式・初回移行処理の追加、および未検証 OS（Windows / macOS）や実機の受入加点

## 機能要件
- 元 Vue の `EmulatorPane`（3270）・`VtPane`（VT）・`PrinterPane`（5250 プリンター）・`ConfigCard`・各 store を直接再利用し、別 UI を再発明しない
- 設定フォーム（`ConfigCard`）と `systems.ts` は `/api/settings` の版付き置換契約で TN3270・VT・5250 プリンターの基本設定を作成・編集・削除できる
- TN3270 は `/api/terminals` の `tn3270` 契約（`VersionedFrame` と `text`/`key`/`aid`/`cursor`）へ結線し、非表示欄の秘匿と画面版・409 `STALE_DISPLAY` 非切断契約を守る
- VT は `/api/terminals` の `vt` 契約（`input_version` と `text`/`paste`/`key`/`resize`）へ結線し、表示版と入力版を区別して扱い、409 `STALE_DISPLAY` 時は切断せず最新画面へ追従し、結果不明・切断時は自動再送しない
- 5250 プリンターは `/api/printers` 契約（接続・snapshot ポーリング・`/preview`・`/file`・`/decision`・切断）へ結線し、EOJ 判断は明示操作のみで送信して競合時は再送せず、ログアウト/切断時に帳票本文と回線を確実に破棄する
- 未結線の詳細設定・機能は引き続き明示抑止・拒否し、旧 WS/REST URL へのフォールバックを持たない

## 非機能要件 / 制約
- 製品起動・通常ビルドに Node.js を追加しない（開発時のみ固定 Bun 1.4.5 + `ui/typecheck.ts` / `ui/build.ts` で `ui/dist` を生成）
- 移行元 `../ts5250` は読取専用。改変ファイルは `ui/provenance.json` で元 hash と変更理由を追跡する
- 認証・所有・秘匿（非表示セル・帳票本文のログアウト時消去・任意サーバーメッセージ非露出）の境界を維持する

## 完了条件 (受け入れ基準)
- [ ] AC1: 元 Vue の `ConfigCard` / `EmulatorPane` / `VtPane` / `PrinterPane` と関連 store を直接再利用し、`ui/provenance.json` の全ハッシュ整合と Node なし公式 Vue 型検査・Vite ビルド（`ui/dist`）が通る
- [ ] AC2: 保存設定の CRUD（5250 / TN3270 / VT / 5250 プリンター）と認可・所有・失効境界・未結線設定/機能の明示抑止・任意サーバーメッセージ非露出が `/api/settings`・`/api/terminals`・`/api/printers` で機能し、旧 API/WS へフォールバックしない
- [ ] AC3: TN3270・VT の接続・画面表示（非表示セルの秘匿を含む）・入力・ホスト応答・409 版競合非切断・切断・ログアウトを合成対向と単体/実 HTTP 試験で確認する
- [ ] AC4: 5250 プリンターの接続・SCS 帳票受信・プレビュー URL/取得・明示 EOJ 判断・切断・ログアウト時消去を合成対向と単体/実 HTTP 試験で確認する
- [ ] AC5: Linux 実 WebView（WebKitGTK + 専用 Xvfb）で再利用 Vue（`ui/dist`）の既存 5250 回帰および新規経路の動作を確認し、未確認範囲（Windows・実機・OS IME・HPT WebView 結合等）と進捗非加点を明記する

## 相互作用の受け入れ基準
- [ ] AC-I1 開く/閉じる: 元ランチャーから TN3270・VT・プリンターをタブで開き、タブ閉鎖・ログアウトで所有回線と表示/帳票内容を破棄する
- [ ] AC-I2 確定/取消: 入力結果不明や切断時に自動再送せず、プリンターの EOJ 判断は明示操作のみで送信し競合時は再送しない
- [ ] AC-I3 キーボード: 3270 のキー/AID と VT の打鍵/特殊キー/貼付が元のキー経路から native API へ届く
- [ ] AC-I4 フォーカス: タブ切替・閉鎖・ログアウト時に生存する操作先へ復帰し、閉鎖済みタブへの遅延応答を無視する

## 未確定事項 / 調査
- `crates/server/src/terminal/saved_display.rs` の 3270 `VersionedFrame` が元 `ScreenGrid.vue` に必要なフィールド情報（開始位置・長さ・保護/非表示）を十分に持つか、またはセル `FIELD` フラグから安全に復元できるか一次コードで確認する
- `VtPane.vue` の描画（`vtStore` の `VtRunView[][]`）と `VersionedFrame`（セル配列）の接続境界を一次コードで確認する
- `PrinterPane.vue` のプレビュー・ファイル取得・EOJ 判断 UI と `/api/printers` の対応を一次コードで確認する
