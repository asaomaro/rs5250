# タスク: Databaseの検証資産

## 実装方針

確立したRustの認証・SQL・予算・診断APIから、固定シナリオだけを選べるネイティブの検証入口を作る。合成peerの通常試験で各経路を検査し、Sourceとnativeの実機観測は親の統合で実施する。確認済みの旧版原典と以前の実測は、選んだ要求形と受理境界の根拠にする。

## 順序と依存

入力契約と受理を先に確定し、通常SQL、LOB、トランザクション・取消へ進む。その入口を同じOS上のプロセス所有に結び、入力・出力の対資産、起動前ビルド、公開手順を整える。各タスクは通常検証と独立点検の後でローカルコミットする。

## 実機シナリオの境界

- 定数値と選択した型は閉じたfixtureに固定し、入力で任意SQL、対象job、IFSパスや業務表を指定する入口を作らない。
- 一時表は選んだ試行の会話で作成応答を確認できた場合だけ同じ所有者から操作する。初回不明、会話変更、追走取消では追加書込みや他のjobからの解放を行わない。F59の不明な操作は記録どおり保つ。
- 取消は元SQLの完了とCancelRequestedおよび制御の終了をそれぞれ返す。既存のホスト機能レベル、認証済み制御会話、期限と保持上限を通す。
- 検証資産では用意した入力と閉じた分類を返し、実資格情報・実識別子・本文・実機rawを成果物に保存しない。

## テスト方針

Rust exampleの入力・出力をブラックボックスで検証し、対応するstdlib harnessから同じ語彙と容量を検査する。合成peerの受理、拒否、部分応答、子終了を独立に確認する。両OSでNode.js無しのコンパイル済み入口を実行し、実機の未確認は親の統合記録に渡す。

## タスク

- [x] T1: 固定シナリオ、入力サイズ・型・必須要素・時間上限を閉じ、認証と出力上限を送信前に確定する
      対象: `crates/hostserver/examples/hostserver_database_probe.rs`、`examples/support/mod.rs` — 親design「検証」・research A7/A10
      依存: なし
      AC: AC1, AC6, AC7
- [x] T2: 認証済みDatabaseとread-only定数・prepared markerの再利用、型境界、結果終端、明示解放を有限の受付結果へ結線する
      対象: `hostserver_database_probe` の read-only シナリオ、`client/database` 公開API — 親research F14/F19/F27/F37、architecture C5/C6
      依存: T1
      AC: AC1, AC2, AC3, AC6, AC7
- [x] T3: 入出力LOBのバイナリ・単一バイト文字、長さ・分割・更新と明示解放を固定シナリオと有界検証へ結線する
      対象: `hostserver_database_probe` の LOB シナリオ、04のtyped tokenと長さ／変換API — 親research F24/F25/F60、architecture C4/C5
      依存: T2
      AC: AC3, AC4, AC6, AC7
- [x] T4: 同会話での一時表と独立した取消の検証を、確認済み所有、結果不明時の停止、応答／クローズの型に結線する
      対象: `hostserver_database_probe` の transaction と cancel、05の明示境界・取消API — 親research F21/F26/F38/F59、architecture C6/C7
      依存: T2, T3
      AC: AC1, AC5, AC6, AC7
- [x] T5: 既存の子所有とsecret providerを使う同OS標準ライブラリーharnessを実装し、入口・パイプ・期限・終了を検証する
      対象: `scripts/hostserver_database*`、`scripts/hostserver_program/process.py` の既存所有機構 — 親design「検証」・research A7/A10
      依存: T1, T2
      AC: AC1, AC6, AC7
- [x] T6: Rustとstdlibで共有するphase、失敗分類、容量、禁止出力を同期し、通常ブラックボックス回帰を全シナリオに通す
      対象: `examples/support/mod.rs`、`scripts/hostserver_program/contract.py`、`scripts/tests` とRust example回帰 — 親research A10、architecture C2/「tasksへの申し送り」
      依存: T2, T3, T4, T5
      AC: AC2, AC3, AC4, AC5, AC6, AC7
- [x] T7: 事前buildと通常smokeを同期し、公開API、実機の起動と利用手順、運用制約、未確認と次の責務を公開文書に記録する
      対象: `docs/reference/native-hostserver-database.md`、`README.md`、`AGENTS.md`、`.aidev/config.yml` — 親design「検証」・research A7/A10
      依存: T6
      AC: AC1, AC6, AC7
- [x] T8: mode2の一時表検証を観測した件数で継続し、未分類のDECLARE応答で停止する
      対象: hostserver_database_probeのtransaction、対応するPythonの契約と合成対向
      依存: T4, T5, T6, T7
      AC: AC5, AC6, AC7
      検証: rollback後1行・2行と範囲外、DECLAREの応答受理後に未分類で閉鎖、反復停止と後片付けの不実行、両OSの固定対向
