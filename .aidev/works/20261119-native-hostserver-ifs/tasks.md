# タスク — IBM i IFSの操作

## 実装順序と検証

認証済みの接続と型を先に揃え、一覧、取得、文字データ、書き込み、名前を指定した変更、ビルド済み検証へ進む。各タスクはLinuxとWindowsネイティブで対象回帰と独立点検を完了し、タスク記録とともにローカルコミットする。実機は認証プロフィールの確認済みホームの属性・一覧・再開と不在の読取り専用OPENを検査する。本文の正の操作と変更は独立TCP対向を使い、実機範囲を記録する。

## タスク

- [x] T1: パスの型と認証済みFile接続・交換属性を実装する
      対象: crates/hostserver/src/ifs/mod.rs、ifs/wire/mod.rs、client/ifs.rs、client/connection.rs、client/mod.rs、lib.rs、File固定対向。D1・D2、F1・F6
      依存: なし
      AC: AC4, AC5, AC6
      検証: 正確パスの受付と秘匿、File以外の消費拒否、VRM別提示・テンプレートとCP10、現行返信24/1200、1 GiBの交渉値とローカル配置上限、誤相関・範囲・期限・取消と両OSの公開入口
      結果: Linux／Windowsネイティブ各940件、失敗・無視0、追加7件。LinuxのNode.js無し実機初期交渉は新規2回。独立点検0件。
- [x] T2: 単一属性・ディレクトリー一覧と同一接続の再開を実装する
      対象: crates/hostserver/src/ifs/{directory.rs,wire/directory.rs}、client/ifs/directory.rs、受信枠に必要なclient/connection.rs・client/frame.rs、固定対向。D1・D2、F2・F3・F6
      依存: T1
      AC: AC1, AC4, AC5, AC6
      検証: 63行と最終64番目の終端、RC0/18/2/3、空・属性一件・複数異常、CP14の進展と循環、ドットを除く前の最後の行、累積予算と取消、両OS
      結果: Linux／Windowsネイティブ各949件、失敗・無視0、追加9件。LinuxのNode.js無し実機の自分の属性・続き・不在は新規2回。独立点検0件。
- [x] T3: 開設・バイト読取り・EOF・閉鎖を実装する
      対象: crates/hostserver/src/ifs/{transfer.rs,wire/transfer.rs}、client/ifs/transfer.rs、固定対向。D1・D3、F4・F6
      共有箇所: File接続の所有と拒否判定、スプールとIFSが使う消去付き本文バッファ
      依存: T1, T2
      AC: AC2, AC4, AC5, AC6
      検証: 水準16の前後と大きな位置、同じハンドル、短い本文・複数応答・空とRC22、無進展、予算・期限、範囲完了、部分と切断、閉鎖拒否と不明、両OS
      結果: Linux／Windowsネイティブ各957件、失敗・無視0、追加8件。LinuxのNode.js無し実機で不在OPENと再利用可を新規2回。正の本文は固定対向で確認。独立点検0件。
- [x] T4: 同じハンドルの内容CCSIDと厳密な文字変換を提供する
      対象: crates/hostserver/src/ifs/{text.rs,wire/directory.rs,wire/transfer.rs}、client/ifs/transfer.rs、固定対向、crates/ebcdic/src/strict*.rs。D3・D4、F4・F6
      依存: T3
      AC: AC2, AC4, AC5, AC6
      検証: OA2の範囲・数値、パスCCSIDとの違い、タグ・明示値・未対応、部分本文、文字出力予算と有効なバイト列、両OS
      結果: Hostserver・EBCDIC合計でLinux／Windowsネイティブ各994件、失敗・無視0、追加5件。ACS高位・直接各2回およびLinuxのNode.js無し実機2回で正の本文・EOF・内容タグ・閉鎖。CLOSEを旧解釈に戻した変異は1件失敗。独立点検0件。
- [x] T5: 排他的作成・範囲更新と明示置換の書き込みを実装する
      対象: crates/hostserver/src/ifs/{write.rs,wire/transfer.rs}、client/ifs/write.rs、client/ifs/transfer.rs、固定対向。D1・D4、F4・F5・F6
      依存: T3, T4
      AC: AC3, AC4, AC5, AC6
      検証: 副作用OPEN前の水準・範囲・全文符号化と上限、ファイル作成・置換・更新、未書込と進展、汎用RC0と送達不明、成立したOPENとWRITE未送信、閉鎖、両OS
      結果: Linux／Windowsネイティブ各969件、失敗・無視0、追加8件。書込・作成・置換は固定対向で検証。独立点検0件。
- [x] T6: 一回のディレクトリー作成・ファイル／ディレクトリー削除・改名を実装する
      対象: crates/hostserver/src/ifs/wire/mutation.rs、client/ifs/mutation.rs、固定対向。D1・D5、F5
      依存: T1, T5
      AC: AC3, AC4, AC5, AC6
      検証: 4種のテンプレートとCP、置換の明示、ルートと不変パスの拒否、既知拒否、誤形状・取消・送達不明と再送なし、両OS
      結果: Linux／Windowsネイティブ各974件、失敗・無視0、追加5件。4種の要求と応答異常を固定対向で確認。独立点検0件。
- [x] T7: ビルド済みの検証入口・読み取り専用の実機と証跡を整える
      対象: crates/hostserver/examples/hostserver_program_probe、tests、scripts、docs/reference、当workの検証記録と親台帳。D6、F1〜F6
      依存: T1, T2, T3, T4, T5, T6
      AC: AC1, AC2, AC3, AC4, AC5, AC6
      検証: 両OSのNode.js無しPATH、閉じた入出力、停止と反復中止、認証プロフィールのホーム属性・一覧・再開、同じホームでの不在OPEN、ローカル終了を新規各2回。変更操作と本文、実機TLSの確認範囲を記録
      結果: Linux／Windowsネイティブ各976件、失敗・無視0、追加2件。Python契約は各28件。Node.js無し実機の新規各2回で同一File接続の11段階。独立点検0件。

- [x] T8: 文字取得の期限を復号と接続返却まで適用する
      対象: client/ifs/transfer.rs、ifs/text.rs、固定対向。D1・D3、正式レビューR1
      依存: T4, T7
      AC: AC2, AC4, AC5
      検証: 復号前と復号中の期限、確定したバイト・EOF・閉鎖の保持、期限後の接続退役、両OSと退行注入
      結果: Linux／Windowsネイティブ各978件、失敗・無視0、追加2件。期限検査を外す隔離試験は2件失敗。独立点検0件。
