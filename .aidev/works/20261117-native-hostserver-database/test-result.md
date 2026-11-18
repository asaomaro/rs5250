# 統合テスト — Native Database

検証を開始したスナップショットは `e92aab9`。正式試験を実行した `4d5084b` との差分はaidevの記録だけで、製品、試験、smoke設定は同一です。

## 両OSのビルド・ローカル回帰

| 構成 | Linux | Windows MSVC |
|---|---:|---:|
| workspace default all-targets | 988 | 987 |
| workspace client all-targets | 1,319 | 1,318 |
| hostserver default doctest | 49 | 49 |
| コンパイル済みclientをNode.js無しで再実行 | 875 | 875 |
| SQL実行入口の合成TCP peer | 12 | 12 |

同一コードの正式試験結果は子06 `verification/formal-linux.json`、`verification/formal-windows.json`、`verification/formal-platform-difference.json` を参照。失敗・ignored各0。Linuxだけの1件は既存のUnixシンボリックリンク試験です。workspace、SCSとhostserver client examples、Clippy、fmtの結果も同じ証跡に含みます。

## 実ホストの読み取り専用SQL

ACS同梱のJTOpenと、Linux・Windowsのコンパイル済みRust probeを、ユーザー指定の平文接続で別々に実行しました。各方式が新しい接続を2回作り、同じ固定SQLで1つのprepared markerの再利用2回、NULL・負の小数・文字を比較する1回、各結果の終端とローカル終了を確認しました。Rust版はいずれも同OSのPythonが所有し、Node.jsをPATHから外して実行しました。実機からの本文、値、識別子は成果物へ保存していません。証跡は `verification/integration-read-only.json` です。

## 失敗の証跡

初回のSource用Javaソース直接起動はSQL3操作・ローカル終了・終了コード0を確認しましたが、stderrを伴いラッパーが反復を停止しました。その回を合格数に含めません。コンパイルを分離すると、コンパイラーの非推奨API通知が出ました。その後はコンパイル済みクラスを起動し、各回stderrなし、終了コード0でした。

```json
{"attempt":1,"ok":false,"exit_code":0,"stderr_empty":false,"receipt":{"scenario":"read_only","ok":true,"sql_operations":3,"local_closed":true,"status":"verified","code":0}}
```

LinuxネイティブのLOB検証は出力読み取り側の1操作を完了し、入力側で `unsupported_capability` を返しました。応答受信後に会話を閉じたことと、要求した2回のうち1回でハーネスが停止したことを確認しました。段階と応答本文は、この初回出力からは特定できません。証跡は `verification/integration-lob-initial.json` です。

```json
{"version":1,"kind":"native_database_verification","scenario":"lob","platform":"linux","requested_runs":2,"completed_runs":1,"ok":false,"runs":[{"ok":false,"status":"probe_failed","exit_code":1,"child_stopped":true,"outcome":"reported","receipt":{"failure":{"closed":true,"delivery":"reply_received","error":"unsupported_capability","phase":"database_exchange"},"ok":false,"scenario":"lob","sql_operations":1,"version":1}}]}
```

## LOB書き込み応答の対照

ACS同梱JTOpenから、接続専有のBLOB・CCSID 37 CLOB入力ロケーターに対する書き込み12回を各2回の新規接続で確認しました。認証後に応答をRAMで調べると、書き込み `0x1817` の応答に本文0バイトの `0x380e` が現れました。両回で同じ形を観測し、別ビルド・GUI検証・実ホスト試行は並行させていません。原典 `DBBaseReplyDS.parse` はこの形を空のextended resultとして扱います。Rustの書き込み確認はこのCPを拒否するため、子04のcodingに戻して合成応答で反証・修正します。元の失敗の原因は修正後の実機で検証します。証跡は `verification/integration-source-lob-write-shape.json` です。

## 修正後の実ホストLOB

`78819e0` のnative probeをLinuxとWindowsで各2つの新規接続から実行し、全4回で3操作とローカル終了を確認しました。出力のBLOB・単一バイトCLOB、および別々の入力LOBの書き込み・上書き・切り詰め・読み取り・bind・解放を検証しました。初回の失敗は別の記録に保持しています。当時の接続やロケーターは再利用していません。証跡は `verification/integration-native-lob-r2.json` です。

## Windowsの起動とSCS操作

通常の入力デスクトップでTauriの起動・終了を5ケース確認しました。SCS操作は元の手順とSCS単独の再試行で、どちらも `main-focus / native_click_obstructed` で停止しました。失敗位置を読み取り専用で観測すると、ウィンドウ中央域の3点すべてで別ウィンドウが返り、検証対象は前面ではありませんでした。どちらの失敗もクリック検査の手前で停止しました。SCS操作は未合格です。証跡は `verification/integration-windows-gui-r2.json` です。

```json
{"stage":"main-focus","reason":"native_click_obstructed","event":"scs-native-failed"}
```

## 検証中の項目

一時表と取消は親の統合テストで確認します。WindowsのSCS操作は前面ウィンドウの条件が整った再試験を要します。過去のF59で不明となった一時表の状態は維持し、同じ操作の再試行や他の会話からの後片付けは行っていません。
