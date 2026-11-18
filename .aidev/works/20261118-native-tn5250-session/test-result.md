# テスト結果 — TN5250表示セッションとネットワーク接続

## T1. 能力返信とセンス

LinuxおよびWindowsネイティブMSVCで、TN5250 examplesをビルド後に全ターゲット27バイナリーの372件ずつを実行し、両OSで失敗・ignoredは0件でした。Clippyは両OS、fmtはLinuxで通過です。

モデル2/5、CCSID37/939、Unicode有無の合成入力で、Telnet終端を含むACSの正返信24件と一致しました（research F8）。D9/72の負応答は14バイトのGDSで、同一レコードの先行返信を保持し、後続命令を打ち切りました。次レコードは処理できます（F9）。既存26ケースの制御・応答判定と、reply容量不足の拒否も通過しました。確立した実ホストとの返信の送受信は後続です。

EORを宣言長に加えない、sense後も処理する、最大返信サイズを検査しない変異をLinuxの対象試験が3件とも検出し、元のソースと合格を確認しました。`verification/t1-mutations.json` を参照してください。

## T2. Telnetモード遷移とAIDの対応

LinuxおよびWindowsネイティブMSVCのTN5250全ターゲットで377件（各27バイナリー）が通過し、失敗・ignoredは0件です。各OSのexamplesビルドとClippy、Linuxのfmtも通過しました。

同一受信batchのGDSがモード撤回通知より先に届く条件を、EOR有無の両方で確認しました。通知がイベント上限を超えた場合はbatchを破棄して終端します。READ待機のAIDと即時送信、無関係な返信、実際のREADによる解放、CLEARと同じ生AIDを含むホスト復元を区別しました。合成テストで、モード遷移通知を外す、復元へ操作IDを引き継ぐ、READと送信effectの対応を失う変異を検出し、元のソースと合格を確認しました。`verification/t2-mutations.json` を参照してください。
