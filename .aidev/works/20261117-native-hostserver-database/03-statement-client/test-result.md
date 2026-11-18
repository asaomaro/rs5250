# 検証記録: statement client

子全体の正式testは未実施。以下はcoding T1/T2の通常検証で、親のnative SQL実機/Windows GUI統合を代替しない。

## T1: 検証済み返信の明示共有

同じ最終source snapshotで以下が両OSとも成功。Windowsはnative MSVCのWindows成果物で、WSL側binaryではない。通常試験は合成入力/owned loopbackだけでJava/ACS/Node/実ホストを必要としない。

|検証|Linux|Windows native|
|---|---:|---:|
|hostserver default all-targets|538 / 60 binaries|538 / 60 binaries|
|hostserver client all-targets|688 / 62 binaries|688 / 62 binaries|
|hostserver pure docs|49|49|
|compiled client all-targets Node無し|688 / 62 binaries|688 / 62 binaries|

各行ともfailed0/ignored0。client examples build、hostserver client/all-targets Clippy（warnings拒否）、repository fmt checkも成功。失敗の無い初回Linux行列はdefault537/client687/doc49で、その後R1の試験oracleを補強したため最終行列を再実行した。初稿試験成功を最終の退行検出証拠へ読み替えていない。

receipt: `verification/t1-linux.json` / `t1-windows.json`。Node無しはLinuxの空PATH、WindowsのSystem32のみPATHでnode/npm/npx不在を確認してビルド済みtest binaryを直接実行した。ビルド時のCargo/Rust依存と、実行時のNode不在を区別する。

plain/RLEの独立合成返信で診断/属性/metadata/row/LOBの5consumerを同時保持し、physical/logical pointer同一性、元owner破棄後の読取り、最後のowner破棄でledger基準値への復帰を確認。private unitは共有indexのpointerとcontrol/index実capacity課金も直接確認する。共有のtiny work budget、元ledgerの保持上限、余剰physical/expanded/index capacityへの狭いcurrent capを独立に反証した。

## T1: root専管の意味変異

`verification/t1-mutations.json`の11件は1件ずつ適用し、関連試験のruntime assertion failureを確認してから元のsource bytesへ完全復元した。compile failureや単なる非zero終了を検出成功へ数えていない。

- physical/expanded backing capacityをlogical lengthへ、index capacityをcountへ変更
- 共有時current cap検査を省略
- 共有時work、共有handle payload、初回handle payload、shared control、shared indexの各課金を省略
- 共有時にrawを再parse/RLE再展開
- shared storageの余分なArcを解放せず保持

R1 should2はexpanded/index容量のoracleと初回handle課金oracleを補強して解消し、R2指摘0。全変異の復元後に前記最終行列を実行した。

## 未検証の穴

T3〜T8未実装。Database open/属性/statement/結果/cleanup、native SQL実機、LOB remote能力/stream、transaction/取消、SQL probe/harnessはこの結果の範囲外。Windows GUIは入力desktopがscreen_saverであり保留。Linux/Windowsのcompiled試験成功をGUI/native input成功へしない。mac実機なし、TLS実ホスト/IME/clipboard/実印刷/長時間も未確認。既存program/親の保留を完了へしない。

## T2: 接続identity・消費handoff・options・絶対期限

最終snapshotのLinuxとnative Windows MSVCで、以下が成功した。各行failed0/ignored0。

|検証|Linux|Windows native|
|---|---:|---:|
|hostserver default all-targets|538 / 60 binaries|538 / 60 binaries|
|hostserver client all-targets|696 / 62 binaries|696 / 62 binaries|
|hostserver pure docs|49|49|
|hostserver client-feature docs|54|54|
|compiled client all-targets Node無し|696 / 62 binaries|696 / 62 binaries|

client examples build、hostserver client/all-targets Clippy（warnings拒否）、全stage完了後のrepository fmt checkも成功。client-feature docsを明示実行し、defaultで除外される新公開入口のprivate/非Clone契約も検証した。独立点検はR1 should1を修正し、R2指摘0。receiptは`verification/t2-linux.json` / `t2-windows.json`。

通常回帰では、actual bootstrapをowned loopbackで2回認証させ、同じprepare由来のidentity伝達・別prepareとの不一致を確認した。これは実ホスト認証ではない。private handoffは誤service全5種/要求又は実効cap<40でpeer EOFを確認し、正しい移譲ではmetadata/version/非既定peer・close期限/correlation/capをそのまま保持する。optionsは37/1208・未知codec・exact40境界とtyped policyを検証し、Deadlineは非zero/最大1日と時間経過後の同一absolute expiryを確認した。新Phase/SQL socket操作は追加していない。

root専管の24意味変異は`verification/t2-mutations.json`。prepare identityのglobal化、bootstrap/handoffでのidentity新造、service/effective cap/要求capの破壊、peer/close/version/correlation固定、codec fallback/CCSID固定とtyped options破壊、Deadlineのzero/過大/再生成を1件ずつ適用し、runtime assertion failureを確認して完全復元した。R1のpeer/close既定値問題は固定peer/default closeの変異で実際に落ちることを確認した。復元後の最終行列が上表である。

RDB入力/属性設定/open、registry/token/prepare/execute/fetch/cleanup、native SQL live、LOB/transaction/取消は未実装又は後続scopeであり、この結果に含めない。Windows GUI保留・mac実機なし・親の未確認範囲も継続する。T4で一時dead_code expectを外し、RDBのownerと保持admissionを結線する。
