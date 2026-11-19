# タスク — TN5250継続欄の操作

- [x] T1: 継続欄のカーソルを既存ナビゲーションへ結線する
      対象: datastream/continued.rs、datastream/input/navigation.rsと既存movement試験
      依存: なし
      AC: AC1, AC4
      検証: F1・F2・F9、矢印・Tab・BackTab・Home・End、別SBA、通常欄混在、開いた鎖、窓境界
- [x] T2: 継続SBCS欄の文字・挿入・削除とMDTを実装する
      対象: datastream/input/edit.rs、継続用の編集、navigation.rsと既存入力試験
      依存: T1
      AC: AC1, AC2, AC4
      検証: F3・F4・F8〜F10、区間の押し出し・詰め、Backspace、MDT、書き込み満杯と自動進行
- [x] T3: 継続DBCS Openの文字と削除・再配置を実装する
      対象: datastream/input/edit/dbcs.rs、継続用の編集と既存DBCS試験
      依存: T2
      AC: AC2, AC3, AC4
      検証: F6・F8〜F10、SO/SI・デッド桁・NULと空白、継続末尾、エラーと原子性
- [ ] T4: 継続DBCS Only・Pure・Eitherの文字と削除を実装する
      対象: datastream/input/edit/dbcs.rs、継続用の編集と既存DBCS試験
      依存: T2, T3
      AC: AC3, AC4
      検証: F7、各区間のガード、欄境界の全角、Eitherの左右モード、保護
- [ ] T5: 継続欄の消去・明示完了・返送を実装する
      対象: datastream/input/edit.rs、validation.rs、navigation.rs、aid.rsと既存入力・返信試験
      依存: T1, T2, T3, T4
      AC: AC1, AC2, AC3, AC4
      検証: F3〜F8、EOF・Erase Input・Dup、Field Exit/Field±、必須とAID、予算
- [ ] T6: 継続欄の公開操作と保存・再生を両OSで検証する
      対象: display_session.rs、replay_session_probe.rs、利用文書、親の移行台帳
      依存: T5
      AC: AC1, AC2, AC3, AC4, AC5
      検証: 古い入力・ロック・操作・AID・READ・保存、両OSのNode.js無し再生
