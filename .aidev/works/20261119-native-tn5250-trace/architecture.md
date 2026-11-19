# 構造設計 — TN5250通信診断と再生

## アーキテクチャ概要

通常経路は接続設定からTCP/TLSのstreamを作る。合成経路は専用streamを作る。いずれも `Transport` を一つの会話が所有し、既存の画面・帳票・認証・停止の動作を実行する。

## モジュールと所有者

- `session/trace.rs` は固定イベントとリング・読取側を所有する。単一の `TraceCapture` だけが追加できる。観測側は共有可能で、接続やソケットを生存させない。
- `session/transport.rs` はstreamと任意の記録側を所有する。write時の短寿命ガードが記録と送信結果を対応させる。readのpendingはtransportに所有権変更を起こさない。
- `session/replay.rs` は検証済みの有界入力、実際にpollされた順序、終了結果を所有する。既存の `Transport` の非公開stream変換でのみ接続する。EOFとshutdownは個別に確定し、途中dropは未完とする。write/flushを保留する入力は、到達の時点を固定の観測値で公開する。fixtureがなくても通常のtransportを使える。
- `session/{client,conversation}.rs` と `printer/{client,connection}.rs` は共有transportから会話を作る。合成は会話初期化を共有し、プロトコル処理やactorの入口を重複させない。合成にだけ付く所有処理がactorの外から絶対期限を監視し、結果を固定してからactorを破棄する。

## インターフェースとデータの流れ

通常は `connect`、明示診断は一回限りの記録側を受ける同系統の接続入口を使う。再生入口は `ReplayScript` を消費し、対象会話を開始する。再生の観測側に入力・期待出力のbyte型を含めない。通常の通信では合成用の入力や状態を所有しない。

一回のwriteの結果は、前提不足なら `NotSent`、streamに処理を渡したら返却まで `PossiblySent`、flushが期限内で成功したら `Flushed`。通信の停止と会話の停止理由は既存の固定型で観測できる。記録は同じスレッド上で短時間だけ同期し、ネットワークや観測者の処理を保持中に待たない。

## タスクへの申し送り

固定診断型、共通transportの観測、合成stream、表示・プリンター公開入口、両OS確認に分ける。再生の順序、強制異常、通常停止が競合する境界を合成streamのテストで固定する。保留中のread中断・write中断と最後の終端順をtransportの単体テストで固定する。
