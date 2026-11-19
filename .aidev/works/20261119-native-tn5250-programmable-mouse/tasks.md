# タスク — TN5250のプログラマブルマウス

- [x] T1: D9/55の定義を受理する
      対象: datastream/mouse.rs、structured.rs、Frameの初期化・クリア
      依存: なし
      AC: AC1, AC4
      検証: 空の定義、置換の順、予約値、端数、第一イベントの上限、拒否の原子性、Clear UnitとClear Format
- [x] T2: 版付きポインター入力と二段階AIDを返す
      対象: datastream/input.rsとdispatch、mouse.rs、projection.rs、reply.rs
      依存: T1
      AC: AC2, AC3, AC4
      検証: ボタンとShift、無定義、座標、単発と二段階、位置とマーカー、有効なREADの各本文・prefix、コード0
- [x] T3: FCW 0x8Aを受理し、既存のGUI・ポインター欄とエラー状態に結線する
      対象: datastream/field.rs、input/gui.rs、navigation.rs、dispatch.rs
      依存: T1, T2
      AC: AC1, AC2, AC3, AC4
      検証: バー・選択肢・FCW 0x8A・D9/55の先行順、メッセージ行、必須埋め、選択欄とカーソルの既存挙動
- [x] T4: ロック中とREAD待ちのAIDを扱う
      対象: datastream/input/aid.rs、control.rs、apply.rs、reply.rs
      依存: T2, T3
      AC: AC2, AC3, AC4
      検証: 単発先着一件、二段階保留時のキュー拒否、鍵盤解除と再ロック、READ待ちの第一位置と返信の一回性
- [x] T5: ダブルクリックの期限を公開セッションに接続する
      対象: datastreamの入力期限、session/config.rs、conversation.rs、client.rs
      依存: T2, T4
      AC: AC2, AC3, AC4, AC5
      検証: 既定とネイティブ指定の間隔、仮想時間、競合・取消・期限到達、切断、通常の通信Timeoutとの独立
- [x] T6: 保存・復帰とSysReqに定義とマーカーの寿命を接続する
      対象: datastream/saved.rsの拡張、input/sysreq.rs、関連の状態検査
      依存: T1, T4, T5
      AC: AC1, AC3, AC4
      検証: 0x1000の全体・部分保存、FCW 0x8A、マーカー、確定済み二段階返信、重複と範囲の拒否、進行中の操作を復元しない
- [x] T7: 公開TCP・再生と利用文書を両OSで確認する
      対象: display_session.rs、replay_session_probe.rs、利用文書と親台帳
      依存: T3, T4, T5, T6
      AC: AC1, AC2, AC3, AC4, AC5
      検証: 版、ワイヤ・優先、保存・復帰、待機の取消、LinuxとWindows、Node.js無し、D9/70と専用DSMの条件
- [x] T8: Telnetレコードモード終了で配送結果のないポインター予約を取り消す
      対象: datastreamの入力文脈の取消、公開TCPの再交渉
      依存: T4, T5, T7
      AC: AC3, AC4, AC5
      検証: 施錠中の受理と期限後のREAD待ちの二経路で、レコードモードを再交渉した後、新しいREADを通常Enterで処理する
