# 決定記録

## D1: 手動帳票のHPT取得は未検証として初版から残す

- 背景: 独立点検で、実WebViewのダウンロード記録はSCS由来HTMLだけで、HPT結合を証明していないと判明した
- 決定: 元の手動帳票1/14をSCS/HPT・Linux/Windowsの各1/56へ配分する。HPTは加点しない
- 根拠: native-printer-application/verification/native-printing.jsonとscripts/terminal-webview-smoke.pyのダウンロード検査
- 影響: 初回公表前の棚卸し補正であり、受入取消や開発増分として比較しない

## D2: 固定basisの指紋を各スナップショットへ保存する

- 背景: basisへの参照先だけを検査すると、そのファイルの意図しない変更を見逃す
- 決定: basis_sha256をJSONへ記録し、CLIが実体の指紋と比較する。旧basisとスナップショットは更新しない
- 影響: 重み保存と同版定義比較に加え、単独のbasis編集も拒否する

## D3: 公表台帳の更新と回帰fixtureを分離する

- 背景: T3点検で、初版得点を最新JSONへassertしているため正当な受入更新でも回帰試験が失敗すると判明
- 決定: 不正台帳・遷移のfixtureは初版snapshotから作り、最新CLIの得点は現在のFraction合計と照合する
- 影響: T3の対象へfixture修正を追加。公表時の試験を省略せず継続できる

## D4: ユーザー指示どおりPRなしでmainへ着地する

- 決定: タスク別commit・pushの履歴を保持し、正式検証と独立reviewを通したworkをmainへマージ・pushする
- 根拠: 2026-11-29ユーザー指示とAGENTS.mdのaidev運用
- 影響: deliver skillの一般的なPR停止手順より明示指示を優先する。backlogディレクトリはなく同期対象なし
