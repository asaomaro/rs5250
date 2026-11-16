# T10検証計画（実行前）

T9は3d7373e97d38554b9c851ae65deca47d31992f65でcommit/clean確認後にT10を開始。authorは有界probe/契約試験/docsを担当し、rootは一次/Windows/実機/全Cargo・fmt・変異/工程/commitを所有する。author freezeまでCargo/fmtを走らせない。

1. strict JSONの全先行parse、typed入力/固定outcome/status、全logical replyのdomain分離SHA256、pre-Sysreq宣言mask unionを内部契約で確認
2. 最終sourceのLinux/Windows workspace build、SCS/TN examples、all-target tests、clippy、fmt。両OS compiled全test binaryをNode無しPATHで再実行し、反復をpass件数へ二重加算しない
3. probeの正常入力/READ/AID/Sysreq/Unicode/失敗/既知数値目標をcompiledで照合。壊した処理を試験が検出するtargeted mutationと元byte/hash復帰を記録。タスク単位T10とcross独立点検は別にCLI記録
4. ignore済みenvはprocessへ渡すだけ。匿名実機2接続をACS actual→RAM受信→ACS未接続replay/Linux/Windows compiledへ比較。gateをlock下で閉じてからcanary X/Enter。全upstream送信callを計測しgate後転送0を要求。画面/返信/derived digestはRAM以外へ保存しない。公開receiptは構造metadataと一致boolだけ。startupをdisplay適用へ数えない。host受理/認証/サインオン/UI/IMEの成功へ拡大しない
5. 既存native launcher/SCS回帰を両OSで確認。Linuxは専用Xvfbで分離。共有Windows GUIは過去2分quietが失効済みのため、介入が避けられる実行環境を確認し、必要なら最後に新quietを調整する。focus/owned process/外部入力guardを弱めず、失敗runをpass/skipへ変更しない
6. 最終fingerprint/diff/strict→T10だけをlocal commit/clean→正式coding承認/test/review/deliver→親残件へ続く。途中push無し

各段階はまだ未実施。T9の412合格をT10新source合格へ先取りしない。
