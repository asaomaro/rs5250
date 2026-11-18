# 検証記録: statement client

子全体の正式testは未実施。以下はcoding T1の通常検証で、親のnative SQL実機/Windows GUI統合を代替しない。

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

T2〜T8未実装。認証済みDatabase handoff/属性/statement/結果/cleanup、native SQL実機、LOB remote能力/stream、transaction/取消、SQL probe/harnessはこの結果の範囲外。Windows GUIは入力desktopがscreen_saverであり保留。Linux/Windowsのcompiled試験成功をGUI/native input成功へしない。mac実機なし、TLS実ホスト/IME/clipboard/実印刷/長時間も未確認。既存program/親の保留を完了へしない。
