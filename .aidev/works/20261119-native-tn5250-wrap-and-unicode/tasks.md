# タスク — TN5250の語送りと複合Unicode継続欄

- [x] T1: FCW 0x8680の受付、継承、保存を実装する
      対象: datastream/field.rs、frame.rs、saved.rs
      依存: なし
      AC: AC1, AC4
      検証: 単独欄と継続欄、FFW競合、短い欄、両FCW順、子の継承、再SF、全体・部分保存
- [x] T2: 単独欄の有界な語送りを編集に接続する
      対象: datastream/inputの候補列とnavigation・edit
      依存: T1
      AC: AC2, AC4
      検証: 物理行、空白とNUL、長語、挿入・Delete・Backspace、カーソルとAID、DBCS停止、予算
- [x] T3: 継続語送りとホストD9/54を接続する
      対象: datastream/inputの語送り、continued/write.rs、structured.rs
      依存: T2
      AC: AC2, AC3, AC4
      検証: 登録順と逆SBA、DBCS Open・SO/SI、子からのD9/54とカーソル・SBA・MDTの保持
- [x] T4: 複合Unicodeの定義とホスト書き込み・READを実装する
      対象: datastream/field.rs、text.rs、continued/write.rs、reply.rs
      依存: T1, T3
      AC: AC1, AC3, AC4
      検証: 区間独立CCSIDと返送長、D9/54の区間境界と拒否、頭のSBA、UTF-16のTDと生EBCDIC、通常READ、原子性
- [x] T5: 複合Unicodeのキー上書き・移動と制御を実装する
      対象: datastream/inputのUnicode候補、navigation.rs、validation.rs
      依存: T4
      AC: AC2, AC3, AC4
      検証: 物理幅、通常／継続、EOF・Field Exit、MDTとAID、ロック、保護・容量、Unicode語送りの有限性
- [x] T6: 複合Unicodeの挿入・Delete・Backspaceを実装する
      対象: datastream/inputの継続編集候補
      依存: T5
      AC: AC2, AC3, AC4
      検証: UCS-2・補助平面・DBCSの完全な単位、NUL・空白、区間間の配置、上限時の拒否と元の値
- [x] T7: 公開TCP・再生・保存を両OSで検証する
      対象: display_session.rs、replay_session_probe.rs、利用文書と親台帳
      依存: T6
      AC: AC1, AC2, AC3, AC4, AC5
      検証: 語送りと複合Unicodeのセッション編集・AID・READ・保存・復帰、LinuxとWindows、Node.js無し、能力申告の残条件
- [x] T8: 継続欄に書かれた明示的なU+FFFFを保持する
      対象: datastream/text.rsと公開表示・READ回帰試験
      依存: T4, T6, T7
      AC: AC3, AC4
      検証: 原典の受信と返信、先頭と子の変更READ、保存・復帰、二列の完全な削除、既存フィラーの扱い
