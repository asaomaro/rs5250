# タスク — IBM iのオブジェクト・ユーザー・ジョブ一覧

## 実装順序と検証

共通の一覧情報・要求と閉鎖を、最初の実利用側であるオブジェクト一覧と同時に検証する。公開入口の無い共通実装を先に置かず、同じ現在のソケットからProgramを呼ぶ。続くユーザーとジョブはこの境界へ結線する。各実装タスクのLinux・Windowsの通常試験と独立点検、厳密検査、ローカルコミットの後に次へ進む。実機の安全確認と全体の起動・レビューは別工程で実施する。

## タスク

- [x] T1: QGYの一覧情報、取得・閉鎖とオブジェクト一覧を結線する
      対象: crates/hostserver/src/lists、client/command/lists.rs、lib.rs、対象package内の合成試験。D1〜D3・F1〜F3・F7〜F8
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5
      検証: 36バイト、80バイト、引数マッピングとAPIエラー、0行と2ページ、上限、失敗後閉鎖、累積上限と未知の開設、通信途中と待機中の破棄、両OSでオブジェクトの公開入口
      結果: Linux／Windowsネイティブ各884件（各63バイナリ）、失敗・無視0、QGY合成11件を含む。独立点検R1は1件修正、R2は0件。
- [x] T2: ユーザー一覧をQGYの共通会話へ追加する
      対象: crates/hostserver/src/listsのユーザー条件とAUTU0250、client/command/lists.rs、対象package内の合成試験。D1・F4
      依存: T1
      AC: AC1, AC2, AC3, AC4
      検証: 選択とグループ、228バイトと説明・グループ配列、件数0・16・範囲外、通常のQGYGETと閉鎖、両OSの公開入口
      結果: Linux／Windowsネイティブ各887件、失敗・無視0。AUTU0250の追加3件と独立点検（指摘0件）が通過。
- [ ] T3: ジョブ一覧を追加して、現在のジョブを同じ会話で確認する
      対象: crates/hostserver/src/listsのジョブ条件とOLJB0200、client/command/lists.rs、対象package内の合成試験。D1・D3・F5
      依存: T1, T2
      AC: AC1, AC2, AC3, AC4
      検証: 108と60バイト、選択と現在ジョブの26バイト、範囲超過で明細を取らず閉鎖、返却の同一性と利用不能状態、両OSの公開入口
- [ ] T4: Node.js無しの検証と安全実機・スプールへの引き継ぎを整備する
      対象: crates/hostserver/examples、scripts、docs/referenceの公開手順、当workの証跡。D4・F6
      依存: T1, T2, T3
      AC: AC1, AC2, AC3, AC4, AC5
      検証: 固定対向・通常試験・コンパイル済み起動、実機の安全な対象と閉鎖をLinux／Windowsで確認し、所有・引数・行と実機未確認を区別して記録する
