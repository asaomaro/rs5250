# レビューガイド — Databaseのトランザクションと取消

コミット、ロールバック、設定変更は資源解放から最後の応答までを一つの期限と作業予算で扱います。取消は同じクライアントで認証した専用のDatabase接続から送信します。

## トランザクションの応答

- 明示した分離レベルとauto-commit設定を独立に扱い、設定変更後は分離レベルの最終確認を待って公開値を更新します。
- locatorとcursor、必要なstatement資源を先に解放します。全体の予定が上限に入ることを確認してから最初の解放を送ります。
- 手動設定でSQL実行を確認した後にauto-commitを有効にする場合は、設定前にcommitします。後続の失敗でも、確認済みの解放とコミット応答を保持します。

## 取消と元のSQLの競合

```mermaid
sequenceDiagram
    participant SQL as 元のDatabase接続
    participant Gate as 操作の共有状態
    participant Control as 取消専用接続
    SQL->>Gate: 操作を開始
    Control->>Gate: Activeの取消権限を取得
    Control->>Control: 同一準備元とpeerを照合し、属性設定
    alt 元SQLが先着
        SQL->>Gate: 操作を確定
        Control->>Gate: Activeの再照合で拒否
    else 取消の送信開始が先着
        Control->>Gate: 送信開始を記録
        Control->>Control: 0x1818の応答を解釈
        SQL->>Gate: 元SQLの結果を確定し、接続を終了
    end
```

対象は初回に確認した属性のjobです。制御設定中に元SQLが終了した場合は、制御処理が片付くまで後続の要求を送信前に拒否します。取消の送信を試みた対象は、開始済みの応答を保持して接続を閉じます。制御の受理応答、制御接続の終了、元のSQL結果はそれぞれの所有者が返します。

主要なコードは `client/database/{transaction,cleanup,execute,fetch,gate,cancel}.rs` と `client/database/cancel/control.rs` にあります。競合と部分書き込みは `client/database/cancel/races.rs` で、両OSの証跡は [test-result.md](test-result.md) で確認できます。実ホストでの中断とrollbackによるデータ復元は06と親の統合へ引き継ぎます。
