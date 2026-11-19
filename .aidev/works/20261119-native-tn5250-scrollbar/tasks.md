# タスク — TN5250スクロールバー

受信と公開、寿命、READ、入力、保存、公開セッションの順に実装する。各タスクの試験・独立点検後にローカルコミットする。

- [x] T1: D9/53の閉じた主部とマイナー、独立バーの物理描画・公開・予算を結線する
      対象: datastreamのバー・描画・structuredとscreenの公開型・投影・限界
      依存: なし
      AC: AC1, AC2, AC4
      検証: F1・F2・F9、縦横・短い寸法・フラット端・非表示属性・共有件数と保持
- [x] T2: 独立・付属バーの登録とクリア・窓・D9/5Bの寿命を結線する
      対象: datastreamのバー、選択欄、窓、structured、control
      依存: T1
      AC: AC1, AC2, AC4
      検証: F1・F5〜F9・F14・F16、SBA一致、再定義、SOH/CFT、D9/5F、包含・範囲外、物理面の保持
- [x] T3: 共有順と独立・親選択欄・付属の変更フラグをREADに結線する
      対象: datastreamのframe、reply、control、バー・選択欄内部
      依存: T2
      AC: AC1, AC3, AC4
      検証: F3〜F7・F10・F12・F17、全欄READと変更READ、付属の2種類のSBAと逆転防止、WCC
- [x] T4: 版付きの独立バークリックと付属クリックの共通計算を追加する
      対象: datastreamのバー内部とinput、sessionの公開操作
      依存: T3
      AC: AC2, AC3, AC4
      検証: F3、両方向の矢印とページ・つまみ、キーボードと窓の制限、カーソル・量、旧画面版
- [x] T5: 独立・付属の完了ドラッグを描画、AID、MDTに結線する
      対象: datastreamのバーとinput、screenのつまみ・公開状態
      依存: T4
      AC: AC2, AC3, AC4
      検証: F4・F5・F10・F15、開始位置、端への丸め、同セル、量と符号、つまみとホスト位置、登録別MDT
- [x] T6: 全件・部分N5SFとSysReqの所有を結線する
      対象: datastreamのsaved、バー、選択欄、frameとapply
      依存: T3, T5
      AC: AC2, AC3, AC4
      検証: F6〜F8・F11・F15、混成順、保存領域、量・つまみ、登録解除、退役、借用範囲と予算、原子性
- [x] T7: Windowsネイティブ・Linuxの公開セッションと再生を検証する
      対象: crates/tn5250の既存テスト・再生、利用文書、検証記録
      依存: T6
      AC: AC1, AC2, AC3, AC4, AC5
      検証: 受信から操作・READ・復帰、版、両OSのNode.jsなし、合成と実機の範囲
- [x] T8: 画面末尾でFFT仮欄を作れない横バーの物理セルを描く
      対象: datastreamのバーと保存レコード検証
      依存: T7
      AC: AC1, AC2, AC4
      検証: F18、CCSID 37/939、24×80・27×132の登録境界と物理面
- [x] T9: 完了ドラッグの再描画と右端をまたぐ横座標を合わせる
      対象: datastreamのバーとinput、部分保存の回帰試験
      依存: T8
      AC: AC2, AC3, AC4
      検証: F19・F20、同位置のAIDとMDT、物理面、D9と4バイトの量
