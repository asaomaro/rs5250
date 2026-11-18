# テスト結果 — 新規利用者向けの設定・秘密・状態保存

## T1. 認可と検証済み入力

server全ターゲットはLinuxで17件、WindowsネイティブMSVCで16件が通過しました。差の1件は既存のUnix限定symlink試験です。両OSで新規4件が通過し、認証モード×3アクター×4scopeの許可と拒否、IDと表示名のバイト境界、接続先とポートの拒否、装置パターン保持を確認しました。Clippyとfmtも通過しました。

認証モードを無視した場合とID上限を超えて受理した場合の変異2件で試験が失敗しました。元のソースを復元し、独立点検の指摘は0件です。証跡は `verification/t1-linux.json`、`verification/t1-windows.json`、`verification/t1-mutations.json` です。
