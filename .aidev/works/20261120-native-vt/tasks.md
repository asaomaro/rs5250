# タスク — VT端末のRust移植

作業境界ごとに合成試験と独立点検を終え、ローカルコミットする。順番は依存行に従う。単独で使える製品単位はVT端末であるため、純粋部と接続部の統合を一つのworkで評価する。

- [x] T1: 有効寸法、Telnetの分割、方向別交渉と端末申告を作る
      対象: `Cargo.toml`、`crates/vt/src/{geometry,telnet}`、`base::device_env` と共通NEW-ENVIRON、TN3270の同パーサ利用、D1とF1・F2。
      依存: なし
      AC: AC1, AC4, AC6
      検証: 行・列・セル積それぞれの有効上限と超過、トークンの全分割位置、IACのエスケープ、BINARYと非BINARYのCR処理、方向と撤回、重複、TTYPE候補、NAWSの初回・変更・再合意、明示環境の要求順・未定義名・重複・エスケープ、入力と応答の上限、破棄した割当ての解放とEOF、TN3270の回帰。

      結果: Linux／WindowsネイティブでVT 12件、TN3270 client 96件、base 13件ずつ。独立再点検0件、退行注入5件。Linuxの空PATHから新規のソケットで匿名初期画面2回。 [結果](verification/telnet-t1.json)

- [x] T2: VTの文字変換を用意する
      対象: `crates/vt/src/codec` とそのcrate依存、D2とF3。
      依存: T1
      AC: AC2, AC6
      検証: UTF-8・Shift_JIS・EUC-JP・単体ISO-2022-JP、Shift_JIS外字、JIS X 0212の逆引き、分割とEOF、変換不能数と本文を出さない診断。

      結果: Linux／Windowsネイティブに各20件。Shift_JIS 9,398文字とEUC-JP 13,303文字が各2回の合成往復で一致。退行注入6件、独立再点検0件。 [結果](verification/codec-t2.json)

- [x] T3: 有界なVTパーサで端末命令と文字を分ける
      対象: `crates/vt/src/parser`、D2とF3、T2のデコーダー。
      依存: T2
      AC: AC2, AC3, AC6
      検証: C0・ESC・CSI・OSC・DCS・SOS/PM/APC、単体C1、7ビット制御とマルチバイトの混在、コロンと空引数、文字列・パラメータ超過、CAN/SUBとST/BELでの分割復帰。

      結果: Linux／Windowsネイティブで各30件とClippy合格。独立再点検0件、退行注入9件。 [結果](verification/parser-t3.json)

- [x] T4: 物理桁、主/代替画面と有界なスクロール履歴を作る
      対象: `crates/vt/src/screen/{buffer,types}`、`base::width`、D3とF4。
      依存: T1
      AC: AC2, AC3, AC4, AC6
      検証: 幅2の上書き・切詰め・折返し・結合、1桁面、セル操作・領域スクロール、消去背景、主/代替の寸法更新、履歴の行数とセル数を超えた時の処理、投影の秘匿。

      結果: Linux／Windowsネイティブで各42件とClippy合格。tmuxの合成各2回、退行注入8件、独立再点検0件。 [結果](verification/screen-t4.json)

- [x] T5: VT制御、モード、属性と端末応答を結ぶ
      対象: `crates/vt/src/screen/{terminal,sgr,charset,modes}`、D2〜D3とF4。
      依存: T3, T4
      AC: AC2, AC3, AC4, AC6
      検証: F4の機能表を固定入力で照合し、動作と無視の範囲を記録。複数のSGRと色・個別解除、原点と余白、1049の繰返し、初期化と制御内の状態、DA/DSR/CPR、タイトルとベル、未対応OSC処理。

      結果: Linux／Windowsネイティブで各58件とClippy合格。退行注入7件、独立再点検0件。 [結果](verification/terminal-t5.json)

- [x] T6: キーと貼付け・マウス、純粋セッションを結ぶ
      対象: `crates/vt/src/{input,session}`、D1・D3・D4、F2・F4。
      依存: T1, T5
      AC: AC1, AC2, AC3, AC4, AC5, AC6
      検証: 入力一覧と修飾、マウスの境界、貼付け、入力文字の先行検査。複数の自動応答を挟む同一ブロックの消費位置と予算、画面世代、接頭順序、分割とEOF、リサイズ後のNAWS、効果件数・受信長・画面作業の予算と限界。

      結果: Linux／Windowsネイティブで各75件とClippy合格。退行注入10件、独立再点検0件。 [結果](verification/session-t6.json)

- [x] T7: ネイティブTCP/TLSと期限・ペーシングを実装する
      対象: `crates/vt/src/client`、Cargoの任意feature、`base::native_dns`、D5とF2、T6の逐次入口。
      依存: T6
      AC: AC1, AC4, AC5, AC6
      検証: TCP／TLSと信頼の拒否、段階別期限、無通信で開始、途中EOF、キャンセルと送達範囲、1バイト連続呼出しと返信の順序、CR LF・CR NUL・IACの送信単位、待機中に期限を越えた書込みの再ポーリング抑止、先行する確定イベント、ホストや本文を含めないエラー。

      結果: Linux／Windowsネイティブでclient各91件とClippy合格。退行注入9件、独立再点検0件。 [結果](verification/client-t7.json)

- [x] T8: 明示トレース、固定対向、実機初期画面と起動確認を用意する
      対象: `crates/vt/src/{trace,client}`、`crates/vt/examples`、`scripts`、`docs/reference/native-vt.md`、`.aidev/config.yml`、D6。
      依存: T7
      AC: AC1, AC2, AC3, AC4, AC5, AC6
      検証: ACK前にローカルで進んだ部分書込みと受信直後の交換を記録、I/O接頭部と切詰め、Node.js無しビルドとビルド済み往復・合成再生、指定ホストの匿名実機を両OS各2回、秘匿レシート、既存全体のsmoke。

      結果: Linux／Windowsネイティブでclient各99件、既定各79件、固定対向とレシート各5件。Node.js無しビルドと起動、匿名初期画面各2回。全体スモーク16本。独立点検の3件は対応済み。 [結果](verification/trace-t8.json)

- [x] T9: 正式レビューの画面桁・余白・端末能力の指摘を解消する
      対象: `crates/vt/src/screen/{buffer,charset,terminal}`、D3とF4、T5のDA。
      依存: T5, T8
      AC: AC3, AC4, AC5, AC6
      検証: DEC G0/G1の1桁と通常Unicodeの幅、物理CPR、領域内外の相対移動、無効余白の保持、DA1/DA2の機能・型と有効要求。

      結果: Linux／Windowsネイティブでclient各104件とClippy、tmuxの固定8ケース各2回、退行注入7件、独立再点検0件。 [結果](verification/display-attributes-t9.json)
