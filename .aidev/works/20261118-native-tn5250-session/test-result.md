# テスト結果 — TN5250表示セッションとネットワーク接続

## T1. 能力返信とセンス

LinuxおよびWindowsネイティブMSVCで、TN5250 examplesをビルド後に全ターゲット27バイナリーの372件ずつを実行し、両OSで失敗・ignoredは0件でした。Clippyは両OS、fmtはLinuxで通過です。

モデル2/5、CCSID37/939、Unicode有無の合成入力で、Telnet終端を含むACSの正返信24件と一致しました（research F8）。D9/72の負応答は14バイトのGDSで、同一レコードの先行返信を保持し、後続命令を打ち切りました。次レコードは処理できます（F9）。既存26ケースの制御・応答判定と、reply容量不足の拒否も通過しました。確立した実ホストとの返信の送受信は後続です。

EORを宣言長に加えない、sense後も処理する、最大返信サイズを検査しない変異をLinuxの対象試験が3件とも検出し、元のソースと合格を確認しました。`verification/t1-mutations.json` を参照してください。

## T2. Telnetモード遷移とAIDの対応

LinuxおよびWindowsネイティブMSVCのTN5250全ターゲットで377件（各27バイナリー）が通過し、失敗・ignoredは0件です。各OSのexamplesビルドとClippy、Linuxのfmtも通過しました。

同一受信batchのGDSがモード撤回通知より先に届く条件を、EOR有無の両方で確認しました。通知がイベント上限を超えた場合はbatchを破棄して終端します。READ待機のAIDと即時送信、無関係な返信、実際のREADによる解放、CLEARと同じ生AIDを含むホスト復元を区別しました。合成テストで、モード遷移通知を外す、復元へ操作IDを引き継ぐ、READと送信effectの対応を失う変異を検出し、元のソースと合格を確認しました。`verification/t2-mutations.json` を参照してください。

## T3. DNSと直接TCP/TLS

Linuxの初回3クレート回帰は1,270件が合格しました。静的検査はDNS設定を格納した `Endpoint` のサイズ差で停止したため、クローン可能な準備済みDNS設定を共有参照へ変え、最終構成を再検証しました。

```text
error: large size difference between variants
  --> crates/tn5250/src/session/transport.rs:181:1
```

共有参照を使う最終構成で、LinuxとWindowsネイティブMSVCの3クレート、両client feature、全94バイナリーの1,270件ずつが通過しました。失敗・ignoredは0件。examplesビルド、両OSのClippyとLinuxのfmtも通過です。両OSで通常構成のコンパイルを確認し、Linuxで通常構成からI/O依存を要求しないことを `cargo tree` で確認しました。

合成UDP/TCP DNSは取消・期限・タスクと実ソケットの回収、表示側の合成TLSは信頼鎖と接続名、TCP半閉鎖、接続候補の境界を試験しました。TCP/TLSで成功する送信の後始末と、試験用の容量が限られたストリームでの部分送信・取消を確認しました。証明書の照合名を書き換える、期限後の成功を通す変異を検出し、実装を戻して成功を確認しました。`verification/t3-native.json` と `verification/t3-mutations.json` を参照してください。

## T4. 開始確認、NVT、認証providerと表示

LinuxとWindowsネイティブMSVCのclient全ターゲットで各391件（各27バイナリー）が通過しました。各OSでexamplesビルドとClippy、Linuxでfmtも通過。新規合成loopback 7ケースでNVTの参照専用表示、実測の開始確認、通常画面、固定名拒否と同一ソケットでの名前再候補、seed付きとseedなし、認証の途中取消を確認しました。

T4 R1が指摘した能力返信の上限を合成loopbackで切り分けました。修正前は上限13で表示を受理してテストが終了101。修正後は送信APIの前にGDS長を照合し、接続を閉じ、画面を発行せず、合成peerは交渉返信の後にEOFを観測しました。R2の点検指摘は0です。

原典の実ホスト2接続で観測したmisc1・変動ヘッダーの数値は `verification/source-live-startup.json`。こちらは匿名ACSの計測で、Rustの実機接続試験はT7です。

## T5. 入力の世代、保留と送信結果

LinuxとWindowsネイティブMSVCのclient全ターゲットはそれぞれ397件・27バイナリーが合格し、失敗・ignoredは0件でした。初回Clippyのlet条件のネストを解消して再検証しました。

別の接続・過去の画面の入力拒否、READ待ちAIDの実送信・peer EOF・期限前の未送信、途中送信の取消時の不明、メッセージとSysReqの保留・順序、部分GDSとTelnet交渉中のEOFを検証しました。保留容量は件数とバイト数を独立に試し、バイト数ちょうどの成功と1バイト超過でのEOF・画面の失効を確認しました。

試験が、保留バイト上限を外す、別の画面の操作を受理する、途中writeの所有を未送信扱いする変異の3件を検出。元のソースに戻して対象が成功しました。`verification/t5-mutations.json` を参照してください。

## T6. アプリが使うRustセッション入口

LinuxとWindowsネイティブMSVCのclient全ターゲットはそれぞれ404件・28バイナリーが合格し、失敗・ignoredは0件です。各OSのexamplesとClippy、Linuxでfmtも通過しました。

通常の公開入口から、受信を休止した購読者へ履歴を溜めないこと、待つ操作は一枠、過去トークンは拒否、終了と接続失敗の際は現在画面を失効、参照が残ってもハンドル・runtimeの破棄で停止することを確認しました。受信境界でのアイドルを保ち、途中フレームは個別の期限で閉じます。

R1で見つかった部分受信期限の逸脱は、容量の小さい合成I/Oに入力を1部分だけ書くテストで修正前終了101、修正後通過でした。読取と操作で同じ最短期限を使い、タイムアウトの結果を操作側へ返すより先に終端状態を公開します。
