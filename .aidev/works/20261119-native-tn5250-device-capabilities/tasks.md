# タスク — TN5250拡張書き込みと能力申告

- [x] T1: D9/54のEBCDIC通常欄を既存の生バイト書き込みへ結線する
      対象: datastream/structured.rs、write.rs、既存の物理面試験
      依存: なし
      AC: AC1, AC2, AC4
      検証: F1〜F3・F11、37/939、欄の先頭と内部、バイパスとMDT、予約、埋め込みオーダー、最終セル、容量拒否と原子性
- [x] T2: D9/54のUnicodeと対応CCSID・長さの否定応答を合わせる
      対象: datastream/text.rs、structured.rs、既存の物理面試験
      依存: T1
      AC: AC1, AC2, AC4
      検証: F6・F11、二つのフラグの優先、3 CCSID、容量と表示幅、奇数の拒否、非対応CCSID、通常欄・Unicode欄
- [x] T3: D9/70・72の現行申告をACSに照合し、申告に必要な機能を親に記録する
      対象: tn5250/tests/session_query.rs、照会記録、親tasks、利用文書
      依存: T2
      AC: AC1, AC3, AC4
      検証: F4・F5・F7〜F10、16構成・非申告の8構成と負の返信、能力申告に必要な継続・語送り・マウス・画面印刷の追跡
- [x] T4: LinuxとWindowsネイティブの公開TCPで書き込み・照会・READを検証する
      対象: tn5250/tests/display_session.rs、既存Node.jsなし再生、検証記録
      依存: T3
      AC: AC1, AC2, AC3, AC4, AC5
      検証: F1〜F3・F6〜F7、公開画面とREAD、否定後の更新、D9/70・72、両OS、合成と実機の範囲
