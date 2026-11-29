# 調査 — 受入進捗

## 参照と確認
- R1。参照プロジェクトのcommit 6cddc977ddd3a0904910b74e518176b4afee649bのprogress.json、progress.mdとローカルmigration-progress.pyを直読。Fractionで合算し、同版では定義変更を拒否、版跨は比較不能とする。分類数・得点はrs5250へ移さない。
- R2。rs5250の親tasks.mdの大分類はT1〜T14。T2〜T4の初期記述はNodeを残した試作時のものだが、現行設計はRust単体へ更新済み。現在使うRust起動・終了・異常処理の独立受入で対応させる。
- R3。native-application-authority、multiprotocol-webview、printer-associationは実装、固定対向と両OSの実WebView、独立正式レビューに証拠がある。printer-applicationはWindowsのOS印刷取消を未完としており、全workの完了を条件にせず、独立点検と実測が揃う特定経路を個別に照合する。
- R4。hostserverはライブラリ／明示probeの独立利用と、製品HTTP・WebViewの利用を区別する。SQL核心の子の正式レビューがある一方、一時表の実機結果と親統合は未完。DTAQは不在peek、DDMは認証・不在OPENだけの実機成功を、正の送受信へ拡張しない。
- R5。実OSの日本語IME、Windowsの実クリップボード、配布、現行Rustの性能・長時間は未確認。macOSは実機がなく対象範囲の最終確定も残す。親T5/T14に未確認経路として重みを留保する。

## 実装アンカー
- A1。docs/migration/{progress.json,progress-basis-v1.json,progress.md,policy.md}を新設。親tasks.mdと各workのtest-result/review、実コードを参照する。
- A2。scripts/migration-progress.pyとscripts/tests/test_migration_progress.pyを新設。標準Pythonだけで計算と負例試験を行う。
- A3。README、AGENTS、親progress-inventory.mdとtasks.mdで報告先を同期する。

## 未確認
範囲未定のOS、提供形態の未実装機能を残件にする。Gitコミットや既存テストの本数から受入率を作らない。
