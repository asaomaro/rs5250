# 構造: 既存Vueとnative保存端末

## 概要
元Vueをowned sourceとして再利用し、UI内部モデルへの投影とnative clientを接続境界に置く。Rustの認可・接続・編集・秘密を所有する既存層は継続する。旧WS/RESTを模倣するserver facadeと新規Canvasは作らない。

```mermaid
flowchart LR
  A[元Vue App / Launcher / Login] --> S[既存storesのnative API境界]
  A --> E[元EmulatorPane / ScreenGrid / style]
  E --> N[NativeTerminalClient]
  N --> R[既存Rust認可 / 保存 / Terminal API]
  R --> D[DisplaySession / Draft commit / InputAction]
  R --> P[マスク済み画面とfield metadata]
  P --> V[UI内部表示モデルへの投影]
  V --> E
```

## コンポーネントと依存
- ui/: 元Vueの所有ソース、公式Vue/Vite/Bun build、必要なbrowser安全helper、provenance。配信対象はdistのみ。元repoとNodeを通常build/runの前提にしない
- frontend native boundary: 既存auth/systems/session storesが新Rust APIを呼ぶ。workspaceのタブと表示設定は既存Vueが所有する。旧WsClientの旧wireメッセージを擬似生成する互換層を置かない
- NativeTerminalClient: タブごとの接続handleとgrant、取得・入力・切断を所有。各操作は接続世代・画面版・入力版を捕捉。切断/失効で待機を無効化し、古い完了を新しいタブへ適用しない
- 公開投影: RustはPublicScreenのマスク済みcellと本文なしfield metadataを同じ世代から投影する。UI側はそれをScreenGridの内部表示データへ写す。rawや非表示本文を公開しない
- 端末UI: 元のDOM/input、選択・描画・styleとキーマップを再利用。ローカルdraftと確定状態を分け、打鍵は既存Vueだけが下書きへ適用する。AID時に基底版付き意味編集をRustへ送り、確定した版を再描画する。元のUIの操作を維持できないケースは黙って別動作にせず残件へ出す
- tests: 元のcomponent操作、既存認証/固定対向/実WebView probeを再利用。新UI用の汎用試験基盤は作らない

## データと順序
1. /api/accessで認証状態を得る。未ログインでは保存先と端末内容を取得しない
2. /api/settingsの認可済みscopeから元Launcherの内部システム/セッション表示を作る。既存の設定URLを復活しない
3. タブ作成時にnative接続を開始し、同じタブ/接続世代だけに応答を適用する
4. native publicationをUIのsnapshotへ変換し、文字/field/カーソル/罫線を同じ版で描く。元のUIに必要だがnativeから未公開の属性は、source ownerへ追加し、推測のdefaultで同等としない
5. 画面入力は既存Vueのdraftへ保持する。AID時の欄集合・カーソル・終了操作を同じ基底版のDraftとして送る。Sessionの既存gate内の一候補でnative符号化/検証/保持参照解決/AIDを行う。Character列への再生と途中送信を避け、確定結果だけを表示へ戻す
6. タブを隠すときは接続を維持。閉鎖・失効・ログアウトでは取得/入力/本文を無効化し、owned回線を終了する

## エラーと運用
結果不明と未送信を区別し、勝手な再送・別接続へのcleanupをしない。設定競合は既存Rust versionの応答で表示する。未接続の元機能はcapabilityで明示する。旧ブラウザー保存を読むためだけのfallbackや変換は移植しない。

## 移行順序
同一work内で、再利用ソースのbuild→native公開/接続境界→元Vueの操作結線→結合/外観比較の順にtaskを消化する。各taskは検証・必要な点検・commit/pushを済ませてから次へ進む。新経路の受入完了前に既存web/を削除せず、主配信先と進捗の受入証拠を偽って更新しない。

## 参照
research F1〜F8、designの各境界とAC対応が入力。新しいネットワークサービスを増やさず、既存Rust APIの安全と既存VueのUI資産を両立させる。

## 下書きと確定の境界
Vueは既存の未送信編集を所有し、Rustはホストに対する確定状態・入力規則・送信を所有する。Draft型はdatastreamの公開native意味型で、SessionのInteractionはそれを所有して版/gateの中で処理する。HTTPは上限付きで型へ変換するだけとし、別の編集エンジンを持たない。既存InputActionはCLI等の逐次操作用として保つ。詳細はdesign「編集確定のnative契約」。
