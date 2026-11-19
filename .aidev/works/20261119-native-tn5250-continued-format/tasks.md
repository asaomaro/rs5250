# タスク — TN5250継続欄の定義とホスト入出力

- [x] T1: 継続欄のSF登録とクリア時の未完状態を実装する
      対象: datastreamのfield、continued、frame、control、writeと物理面試験
      依存: なし
      AC: AC1, AC2, AC4
      検証: F1〜F4・F10・F12、複数レコード、継承、SBA再利用、禁止形、sense、CFT・SOH・CU
- [x] T2: 継続欄のREADとMDTをホストの列挙に結線する
      対象: datastreamのreply、reply/selection、continuedとcontrol
      依存: T1
      AC: AC1, AC2, AC4
      検証: F4〜F6・F14、標準とGUI、先頭SBA、NUL、最大返送長、DBCS結合、WCC
- [x] T3: D9/54の継続区間へのEBCDIC書き込みを実装する
      対象: datastreamのstructured、continued、writeと物理面試験
      依存: T1, T2
      AC: AC1, AC3, AC4
      検証: F7・F8・F13・F14、先頭・中間・末尾、SBA、容量、DBCS補完、本文境界と後続停止
- [x] T4: 保存・復帰とSysReqで継続欄の所有を検証する
      対象: datastreamのsaved、frame、continued、input/sysreq
      依存: T1, T2, T3
      AC: AC2, AC3, AC4
      検証: F3・F9・F14、全画面・部分、未完、途中復帰、フラグ、既存の混成順と予算
- [x] T5: LinuxとWindowsネイティブで公開セッションと再生を検証する
      対象: 既存TN5250公開テストと再生、利用文書、親台帳
      依存: T4
      AC: AC1, AC2, AC3, AC4, AC5
      検証: 受信・書き込み・READ・復帰・Node.jsなし、合成と実機範囲、キー入力と語送りの残作業
- [x] T6: WCC・D9/54でSBCSセッションの後続区間のDBCSロールを保持する
      対象: datastreamのcontrol、write、structured、text、continued/write
      依存: T1, T2, T3
      AC: AC3, AC4
      検証: Unicode幅広文字とTD、37・939、両寸法、先頭と後続の物理plane、WCCとD9/54
