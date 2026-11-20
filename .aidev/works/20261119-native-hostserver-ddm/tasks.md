# タスク — IBM i DDMレコード書き込み

## 実装と試験の方針

固定形式、専用wire、接続、ハンドルと転送を同じworkで積み上げる。DDMの実装が揃ってから、公開されたProgram検証コマンドの認証と終了を反復する。タスク完了ごとに独立点検、LinuxとWindowsネイティブの検証、strict、ローカルコミットを行う。

## タスク

- [x] T1: 固定レコード形式、型付き変換と生本文・NULLを実装する
      対象: `crates/hostserver/src/ddm/{mod.rs,record.rs}`、`lib.rs`。D3・F4・F5。
      依存: なし
      AC: AC2, AC5, AC6
      検証: 形式の幅・境界、全対応型、列別CCSID、無効値、負のゼロ、末尾のゼロ、NULL本文とマップ、実ACS合成値、両OS既定/client。
      結果: Linux／Windowsネイティブで既定各552件、client各1,010件、失敗・無視0、各構成の追加5件。独立点検0件。

- [x] T2: 物理DSS、LL/CP、分割と連鎖を有界に検査するcodecを実装する
      対象: `crates/hostserver/src/ddm/wire`。物理prefixと応答進行の純粋な検査を先に用意する。D2・F2。
      依存: なし
      AC: AC1, AC3, AC4, AC5, AC6
      検証: 独立固定バイト、先頭・途中・終端継続長、相関、連鎖、切り詰めと異常な長さ、累積、両OS。一般20バイト接続の回帰。
      結果: Linux／Windowsネイティブのclient各1,016件、失敗・無視0、追加6件。相関の退行注入2件、独立点検0件。

- [x] T3: 共通サインオン情報を使ってDDMを別ポート・同一ピアで認証する
      対象: `ddm/wire/auth.rs`、`client/ddm`、`client/{bootstrap.rs,config.rs,transport.rs,mod.rs}`。D1・D2・F1。
      依存: T2
      AC: AC1, AC4, AC5, AC6
      検証: EXCSAT/ACCSEC/SECCHK、全パスワードレベルと通常の置換値、追加要素条件、TLS選定、異種・別相関・拒否、実I/Oの途切れ・期限・取消と再試行なし、両OS。
      結果: Linux／Windowsネイティブのclient各1,022件、失敗・無視0、追加6件。LinuxのNode.js無し実機を新規2回、独立点検0件。

- [x] T4: 指定メンバーのS38OPEN、ハンドルとS38CLOSEを実装する
      対象: `ddm/wire/member.rs`、`client/ddm/member.rs`。D3・D4・F3・F4。
      依存: T1, T2, T3
      AC: AC2, AC3, AC4, AC5, AC6
      検証: ACS合成UFCB・ACK、不在拒否、対象・種別・幅・間隔・マップ、終端、出力バッファ値0、別ハンドル防止、閉鎖未確認・Drop退役、両OS。
      結果: Linux／Windowsネイティブのclient各1,027件、失敗・無視0、追加5件。OPEN型の退行注入1件、独立再点検0件。

- [x] T5: 単件と分割バッチの書込み・結果範囲を実装する
      対象: `ddm/wire/write.rs`、`client/ddm/write.rs`。D3〜D5・F2〜F5。
      依存: T1, T2, T4
      AC: AC2, AC3, AC4, AC5, AC6
      検証: 伴うDSSと相関、本文・0余白・NULL、全事前検査、上限、ACKと後続エラー、部分済み・結果不明・未送信、期限・通信断・取消、再送なし、両OS。
      結果: Linux／Windowsネイティブのclient各1,033件、失敗・無視0、追加6件。受信残量の退行注入1件、独立再点検0件。

- [x] T6: ビルド済み公開検証入口、両OSの実機と参照手順を整える
      対象: `crates/hostserver/examples/hostserver_program_probe`、`crates/hostserver/tests/program_probe`、`scripts/hostserver-program-live.py`、`scripts/hostserver_program/contract.py`、`docs/reference`、検証証跡と親台帳。D6・F1〜F6。
      依存: T1, T2, T3, T4, T5
      AC: AC1, AC2, AC3, AC4, AC5, AC6
      検証: 閉じたレシートと反復停止、ビルド済みLinux／WindowsネイティブでNode.js無しの新規実機を各2回。正のOPEN・書込み・閉鎖・TLS等の未確認範囲を記録。
      結果: Linux／Windowsネイティブのclient各1,035件、失敗・無視0、追加2件。Node.js無しのPython契約各34件、平文実機の専用認証とローカル終了は新規各2回。独立点検0件。
