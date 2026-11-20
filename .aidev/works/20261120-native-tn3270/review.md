# レビュー記録

## タスク点検ログ

- [must][conv:-] `crates/tn3270/src/telnet/extended.rs` 端末型のみを返すDEVICE-TYPE ISを拒否していた。 / 対応: 修正済（T2。配布ACSの固定対向2回で追認し、型を照合した上で割当名なしを許容）
- [should][conv:-] `crates/tn3270/src/telnet/engine.rs` 交渉中のトークン境界EOFを正常終了にしていた。 / 対応: 修正済（T2。基本・拡張とも未完了として分類）
- [must][conv:-] `crates/tn3270/src/screen/projection.rs` 表示可能な文字が派生Debugに出ていた。 / 対応: 修正済（T3。CellとSnapshotのDebugは本文を持たず、表示本文を入れ替えた比較で確認）
- [should][conv:-] `crates/tn3270/src/screen/projection.rs` APLの0x0fを走査開始のSIに誤認した。 / 対応: 修正済（T3。走査開始と投影でGE判定を共有）
- [should][conv:-] `crates/tn3270/src/screen/projection.rs` ホストのDUPとField Markが空白になった。 / 対応: 修正済（T3。ACSが保持する制御コードを描画用の記号へ投影）
- [should][conv:-] `crates/tn3270/src/screen/projection.rs` 既定色を決める欄保護情報が表示セルから失われた。 / 対応: 修正済（T3。ホストの色指定を保ったまま表示セルにも欄の保護状態を渡す）
- [must][conv:-] `crates/tn3270/src/datastream/structured.rs` 読取り時点の画面と応答モードが残らなかった。 / 対応: 修正済（T4。各フィールド位置で準備し、全体成功時にだけ結果と画面を渡す）
- [must][conv:-] `crates/tn3270/src/datastream/inbound.rs` SOからSIまでオーダーをデータとして取り込んだ。 / 対応: 修正済（T4。オーダーを独立に解析し、オペランド欠落で全体を破棄）
- [should][conv:-] `crates/tn3270/src/datastream/structured.rs` 短い反復命令の展開後処理と連続フィールド数に上限が無かった。 / 対応: 修正済（T4。256件と1,048,576桁相当で反復前に検査）
- [must][conv:-] `crates/tn3270/src/datastream/structured.rs` Reply Modeの重複属性が保持され、後の各桁で線形に探索された。 / 対応: 修正済（T5。実装済み種類だけの固定上限の集合に変換し、6万件の入力で検証）
- [should][conv:-] `crates/tn3270/src/datastream/query.rs` 再送Summaryを昇順にしていた。 / 対応: 修正済（T5。初回は昇順、再送はACSの返信順）
- [must][conv:-] `crates/tn3270/src/session/receive.rs` 後続の壊れたレコードが完結済みの先行イベントを消した。 / 対応: 修正済（T6。成功した電文までを順に保持し、未完の電文のイベントだけを巻き戻す）
- [must][conv:-] `crates/tn3270/src/edit/typing.rs` 混在欄のDBCS先頭にSBCSを挿入して対を壊した。 / 対応: 修正済（T6。セルを変更する前に1バイト挿入を拒否し、整列した2バイト挿入は保持）
- [should][conv:-] `crates/tn3270/src/edit/typing.rs` 単一欄を一周すると次の入力が接頭部を上書きした。 / 対応: 修正済（T6。欄内の残り桁が減らなくなった時点で入力済み件数とFullを返す）
- [should][conv:-] `crates/tn3270/src/edit/movement.rs` 別の区間のSIをEOF消去の終了桁に採った。 / 対応: 修正済（T6。消去位置までの最新SO/SIだけで判定）
- [should][conv:-] `crates/tn3270/src/edit/movement.rs` 空欄の消去がMDTを立てた。 / 対応: 修正済（T6。実際に消すデータがある場合だけ変更し、空欄の世代も保持）
- [should][conv:-] `crates/tn3270/src/session/mod.rs` AIDのフレーム化失敗で画面・ロックだけが確定した。 / 対応: 修正済（T6。フレーム化の成功後にClear・保持AIDとロックを確定）
- [must][conv:-] `crates/tn3270/src/client/io.rs` 先行応答に待たされたPFがキー期限後にも送られ得た。 / 対応: 修正済（T7。PFの期限をフレームとともに渡し、実際の送信開始・途中にも適用）
- [should][conv:-] `crates/tn3270/src/client/mod.rs` 接続中の異常が先行する確定済みイベントも捨てた。 / 対応: 修正済（T7。操作開始と同じ失敗型に確定済みの接頭部を含める）
- [should][conv:-] `crates/tn3270/src/session/receive.rs` NVTイベントが保持する受信バッファ容量を予算に数えなかった。 / 対応: 修正済（T7。送受信イベントを実際に所有する容量で計上）
- [must][conv:-] `crates/tn3270/src/client/config.rs` 待機中のI/OをTokioのタイマーより先に再ポーリングできた。 / 対応: 修正済（T7。個々の書込みで期限を先に判定し、期限後に書込みが可能になっても次のポーリングを行わない）
- [must][conv:-] `crates/tn3270/examples/tn3270_session_probe.rs` 位置指定のJSON配列が3キーの入力契約を迂回した。 / 対応: 修正済（T8。オブジェクトを確認し、配列の接続前拒否を試験）
- [should][conv:-] `scripts/tn3270-live.py` 出力を読み切った後でしか容量を検査しなかった。 / 対応: 修正済（T8。OSネイティブ成果物の検査と共通の所有プロセス、両パイプ512バイトの上限を使用）
- [should][conv:-] `scripts/tn3270-live.py` 不正なargvが既定のstderrに出た。 / 対応: 修正済（T8。省略を認めず、固定レシートだけを返す共通Parser）
- [should][conv:-] `crates/tn3270/examples/tn3270_session_probe.rs` ラベルの部分一致・行またぎと別欄を許した。 / 対応: 修正済（T8。同一行の単語と直後の対応欄を照合し、偽陽性3例を拒否）
- [should][conv:-] `crates/tn3270/examples/tn3270_session_probe.rs` 実機ラベルの補足語とラベル・欄間の保護属性を受理できなかった。 / 対応: 修正済（T8。実機配置を別の純粋投影でも新規2回確認。コロン前の補足語と保護属性を許し、同じ行の最初の編集欄までの余白と表示区分を検査）

- [must][conv:-] `crates/tn3270/src/datastream/inbound.rs` RAの第1バイト上限を全CCSIDで0x7fにしたためCCSID 1399の有効な対を分断した。 / 対応: 修正済（T9。各コードページの直接判定、SA・SFE・混在のACS対向を反復し、Queryと構文の上限を共有）

## ラウンド 1（2026-11-20T03:13:52Z）

`84b531c..2c17442` を独立対抗レビューし、must 2、should 1、nit 0を記録した。

- [must][conv:-] `crates/tn3270/src/datastream/inbound.rs:401` RAが書込み先のSO/SIを無視して混在DBCSの対を分断する。 / 対応: T9で修正済。書込み先とコードページで対を識別し、奇数の停止桁も物理値と照合した。
- [must][conv:-] `crates/tn3270/src/edit/typing.rs:157` 局所入力が旧桁のAPL charsetを引き継ぎ、入力結果の表示と返信を変える。 / 対応: T9で修正済。上書きと挿入の新しい文字を通常セットにし、移動したAPL桁を保つ。
- [should][conv:-] `crates/tn3270/src/screen/projection.rs:62` 欄が密な画面で欄一覧の容量が受信イベントの見積りを超える。 / 対応: T9で修正済。欄数を先に数えて確保し、最大寸法の全桁属性で容量を確認した。

## ラウンド 2（2026-11-20T03:23:46Z）

`2c17442..1213a2a` の再点検で、初回のmust 2、should 1とCCSID 1399の追加指摘を解消した。独立横断点検は0件。QueryとRAがCCSID範囲を共有し、通常入力が表示とホスト応答で一致する。密な画面の割当、送信期限と所有権、検証プロセスの入力・秘匿の境界も確認した。受け入れ基準は設計とタスクに6/6が対応し、正式試験2,450件とsmoke 14本が通過した。未解決はmust 0、should 0、nit 0。
