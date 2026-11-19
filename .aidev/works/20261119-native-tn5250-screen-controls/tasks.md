# 作業計画 — TN5250の画面印刷と拡張画面制御

ACSの実測は research.md と verification/acs-screen-controls.json を使用する。各タスクを両OSで実行し、独立点検を記録してローカルコミットする。全タスクの後に公開TCPと再生、ワークスペース正式試験・レビュー・着地を行う。

## タスク一覧

- [x] T1: 画面印刷返信へ罫線ブロックを加える
      対象: datastream/reply.rs、画面罫線、既存のGUI辺の合成、display_screen_reply.rs
      AC: AC1, AC4
      検証: 0x66/68の現行返信、0x6A/6C、行0、内部行と最終行、右端、132桁、NLS、重なり、長さと予算
- [x] T2: 窓向けWECとエラー解除を検証する
      対象: datastream/control.rs、display_short_message.rs、SOHとACK
      依存: T1
      AC: AC2, AC4
      検証: 最終と非最終行、IC、0x22の後続命令、復帰と秘匿、異常時の原子性
- [x] T3: FCW 0x89と強調属性を公開画面・画面READへ接続する
      対象: datastream/field.rs、frame.rs、projection.rs、reply.rs、入力でのフォーカス更新
      依存: T1
      AC: AC1, AC3, AC4
      検証: 属性と継続欄頭、IC・MC・クリックと通常キー、もとの属性とマスク、ワイヤの属性桁
- [x] T4: I/O強調欄でカーソルを非表示にして移動を取り扱う
      対象: datastream/input.rs、dispatch.rs、navigation.rs、公開表示状態
      依存: T3
      AC: AC3, AC4
      検証: I/Oと一般欄、横移動と元の桁からの縦移動、カーソルとエラー解除、通常の入力との独立
- [x] T5: 強調を画面保存・復帰とSysReqにつなぐ
      対象: datastream/saved.rsの拡張と input/sysreq.rs
      依存: T3, T4
      AC: AC2, AC3, AC4
      検証: 0x2000、全体・部分、範囲と重複拒否、フォーカス、元の属性、ローカル退避
- [x] T6: 公開TCPとNode.js無しの再生を検証する
      対象: display_session.rs、replay_session_probe.rs、利用文書と親台帳
      依存: T1, T2, T3, T4, T5
      AC: AC1, AC2, AC3, AC4, AC5
      検証: 両OSの画面印刷、窓向けエラーと強調、版とワイヤ、既存能力、専用DSMとD9/70の残条件
- [x] T7: 非表示I/O欄の隣接選択、保存と画面端の移動を修正する
      対象: highlight.rs、saved/highlight.rs、input/navigation.rs
      依存: T4, T5, T6
      AC: AC3, AC4
      検証: IC・画面内移動の前後1桁、全・部分保存の入口、左右端、両寸法とCCSID
