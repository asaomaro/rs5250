# タスク — IBM iのスプール一覧と本文取得

## 実装順序と検証

強いIDとQGY一覧、NetPrintの認証済み入口、属性と本文、明示の副作用、検証実行の順に進める。各タスクで合成対向・対象回帰を両OSで行い、独立点検とローカルコミットを終えてから次へ進む。実機は自分の一覧と完全修飾した自分のSCSから読み取り専用の結果を採り、ホストに残る副作用の合成結果と区別する。

## タスク

- [x] T1: スプールの完全修飾IDと型付きQGY一覧を追加する
      対象: crates/hostserver/src/spool/mod.rs、lists/wire/spool.rs、client/command/lists.rs、lib.rs、既存QGYの合成対向。D1・F1〜F2
      依存: なし
      AC: AC1, AC4, AC5
      検証: OSPF0100 92バイトと既知文字列、OSPL0300 136バイト、全8項目の日時・数値・名前、不正行の非採用、空と複数ページ・閉鎖、両OSの公開入口
      結果: Linux／Windowsネイティブ各900件、失敗・無視0、追加5件。独立点検指摘0件。
- [x] T2: NetPrintのwireと認証済みPrint接続の初期交渉を実装する
      対象: crates/hostserver/src/spool/print_wire.rs、client/connection.rs、client/print.rs、client/mod.rs、固定TCP対向。D2・F3・F5
      依存: T1
      AC: AC2, AC4, AC5
      検証: 12バイトテンプレート、CPと数値・文字列・変位、3初期要求と受理CCSID、NLV 28、終端フォーマットと不正・別サービス・取消、両OSで認証済み所有移譲
      結果: Linux／Windowsネイティブ各907件、失敗・無視0、追加7件。LinuxのNode.js無しの実機初期交渉を新規接続で2回確認。指摘0件。
- [x] T3: スプール属性・本文・EOFとSCS復号を結線する
      対象: crates/hostserver/src/client/print/transfer.rs、spoolの本文・結果、spool/print_wire.rs、crates/hostserver/Cargo.toml、Cargo.lock、固定対向。D3・F4・F6〜F7
      依存: T1, T2
      AC: AC2, AC3, AC5
      検証: 開設・属性・読取り・閉鎖、受信0/18/19と不正、上限ちょうど・超過、予算と同じ期限、SCSと別予算・空・途中・未対応、両OS
      結果: Linux／Windowsネイティブ各917件、失敗・無視0、追加10件。独立点検2件修正、再点検0件。
- [x] T4: 応答待ちの取得、応答と削除を型付きの操作で提供する
      対象: crates/hostserver/src/client/print/message.rs、spool/print_wire.rs、固定対向。D4・F4〜F5・F7
      依存: T1, T2, T3
      AC: AC4, AC5
      検証: 14と正のCP13、同一接続によるハンドル借用と一回の応答、強いIDの削除、拒否・取消・送達不明、両OS
      結果: Linux／Windowsネイティブ各923件、失敗・無視0、追加6件。client featureのLinux doctest 71件。独立点検0件。
- [x] T5: 固定対向、Node.js無しのネイティブ実行と安全実機を整える
      対象: crates/hostserver/examples、tests、scripts、docs/reference、当workの証跡と親台帳。D5・F2〜F7
      依存: T1, T2, T3, T4
      AC: AC1, AC2, AC3, AC4, AC5
      検証: 閉じた出力と反復中止、両OSの起動と通常回帰、認証ユーザーの完全修飾SCSの受信・EOF・復号・閉鎖を反復し、副作用と実機未確認を記録
      結果: Linux／Windowsネイティブ各929件、失敗・無視0、追加6件。各OSのNode.js無し実機を新規2回、Python契約25件。独立点検0件。
- [x] T6: 拒否応答の構造・診断をすべてのPrint経路で確認する
      対象: crates/hostserver/src/client/print.rs、client/print/message.rs、client/print/transfer.rs、固定対向。D2・D3・D4、review R1
      依存: T1, T2, T3, T4, T5
      AC: AC2, AC4, AC5
      検証: 拒否RCとCP族、CPF診断の有無・変位、単独属性と本文・閉鎖・返信・削除、閉鎖の試行と再利用の分離、両OS
      結果: Linux／Windowsネイティブ各933件、失敗・無視0、追加4件と既存閉鎖試験1件拡張。独立点検0件。
