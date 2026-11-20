# レビュー記録

## requirements 独立点検

- TLSの信頼元・名前・鎖・時刻と期限、送信不明の処理をAC5で検査する。
- 対応一覧と上限時の検査をAC3・AC4へ対応付けた。
- 明示トレースと共有レシートの対象、保存先と発火条件を定めた。
- Node.js無しビルド、OS別の実機条件と反復をAC6へ含めた。

## design 独立点検

- ペーシングの所有時刻、入力の送信単位、NAWSと自動応答、送信に着手した境界を定めた。
- 自動応答の失敗では後続を適用せず、確定した通知の接頭部を返す。投影は最新世代のみと明記した。
- 製品のマルチバイト入力と単体のC1指定を区別し、長さ超過からの回復を定めた。
- NAWS未成立・撤回・再交渉、無効寸法の拒否を表示と結びつけた。
- 接続成功をTCP／TLS成立として、名前解決・TCP・TLSの段階と検証条件を明記した。
- トレースは実際のローカルI/Oの接頭部と終端分類を記し、上限では通信を継続する。

## architecture 独立点検

- 返信要求を完結させるバイトを含むことを本文と図で統一し、Telnetの返信と失敗で抜ける経路を示した。
- clientの残り位置とSessionが返す消費数を区別し、再開で受信予算をリセットしないよう記した。
- I/Oトレースの確定点と、公開イベントの確定点を区別した。
- R2の指摘を修正し、失敗結果の受信済み接頭部と、Future破棄による未公開通知の破棄を図で区別した。

## tasks 独立点検

- T1に寸法の個別範囲と積、T6に同じ受信ブロックを繰り返し再開する位置と予算を加えた。
- T7に送信単位と期限を過ぎた書込みの再開、T8にclient側のトレース結線を加えた。

## タスク点検ログ

- [must][conv:-] `crates/vt/src/telnet/options.rs` NEW-ENVIRONの明示要求が順序と重複、未定義名を失った。 / 対応: 修正済（T1。TN3270で検証済みのパーサをbaseの任意featureへ移し、両端末が使用。値の供給元はそれぞれ既存の許可済み設定）
- [should][conv:-] `crates/vt/src/telnet/framing.rs` 不正なSBを捨てている間も都度大きなバッファを消去した。 / 対応: 修正済（T1。最初の拒否で割当てを退役し、終端まで再保持しない）
- [must][conv:-] `crates/vt/src/codec/mod.rs` Shift_JISの復号専用外字を送ろうとすると置換された。 / 対応: 修正済（T2。全バイト候補の厳密復号と別方向の発見、10先行バイト×188後続バイトの逆写像と全件の試験）
- [must][conv:-] `crates/vt/src/parser/mod.rs` 上限超過後にもCSI内のベルが実行された。 / 対応: 修正済（T3。数値・件数・ヘッダー長を受信時に検査し、拒否した列では復帰境界まで埋込C0を抑止）
- [must][conv:-] `crates/vt/src/screen/buffer.rs` 全角先頭からの右移動が後続セルで同じ位置へ戻った。 / 対応: 修正済（T4。相対右移動だけ次の表示桁へ進め、右端と左移動の境界を検証）
- [should][conv:-] `crates/vt/src/screen/buffer.rs` 履歴保持0で全領域スクロールの累計を失った。 / 対応: 修正済（T4。主画面の変化を保持前に計上し、0行と累計が両立することを確認）
- [must][conv:-] `crates/vt/src/screen/terminal.rs` 1049終了時にリサイズ前の座標が復帰した。 / 対応: 修正済（T5。主画面が保持する補正後の座標と退避属性を復帰）
- [must][conv:-] `crates/vt/src/screen/terminal.rs` 分解形の濁点と半濁点が独立セルになった。 / 対応: 修正済（T5。U+3099/U+309Aを幅2の基底セルの結合列へ追加）
- [should][conv:-] `crates/vt/src/screen/terminal.rs` 未対応モードが表示通知を発行した。 / 対応: 修正済（T5。モード値か表示操作に変更がある場合に通知）
- [should][conv:-] `crates/vt/src/screen/terminal.rs` 応答のDebugがカーソル座標を含むバイトを表示した。 / 対応: 修正済（T5。Debugには種別を表示し、送信側でのみ明示取得）
- [must][conv:-] `crates/vt/src/session/mod.rs` 効果512件後、効果を持たないNULや未対応OSCも失敗した。 / 対応: 修正済（T6。実際に効果を出す端末操作だけが適用前に枠を要求する）
- [must][conv:-] `crates/vt/src/telnet/mod.rs` 返信の効果枠がないときも交渉状態が公開された。 / 対応: 修正済（T6。Telnetトークンの状態更新を保留し、先行印字と効果枠の確定後に反映）
- [should][conv:-] `crates/vt/src/screen/terminal.rs` 作業上限でも単純なC0でカーソルが移動した。 / 対応: 修正済（T6。C0の移動を処理前に計上し、0残量で4種の操作を確認）
- [must][conv:-] `crates/vt/src/client/io.rs` 退役後の別の送信に前回の送達不明を返した。 / 対応: 修正済（T7。新規操作はClosed・未送信、履歴はend_reasonに保持）
- [should][conv:-] `crates/vt/src/session/mod.rs` 書込みが成立しない交渉返信でも合意が公開された。 / 対応: 修正済（T7。返信完了を示す受信再開時に状態を確定し、失敗と取消では前回値を保持）
- [must][conv:-] `crates/vt/examples/vt_session_probe.rs` 画面中の単語だけで匿名サインオンと判定した。 / 対応: 修正済（T8。再実測した入力カーソル、利用者ラベルと隣接する資格情報ラベル、空欄を照合。通常の文章を固定対向で拒否）
- [should][conv:-] `docs/reference/native-vt.md` 受信した生データと確定した表示の再生条件が曖昧だった。 / 対応: 修正済（T8。合成再生は応答完了を仮定すること、実通信の未完了応答で純粋ブロックを止める方法を明記）
- [should][conv:-] `crates/vt/src/trace/mod.rs` 返信バイトが全部残ってもflushの成否は分からない点を再点検で補足した。 / 対応: 修正済（T8 R2。Rustdocと参照文書へ記録単体の限界を明記し、全返信バイトを記録後のflush失敗で後続未適用となる回帰を追加）
- [must][conv:-] `crates/vt/src/screen/terminal.rs` SGR隠蔽中の結合文字が、直前の可視セルの属性を継いで公開された。 / 対応: 修正済（横断点検。受信時の属性を格子へ渡し、可視の基底文字と元の結合列を保ったまま隠蔽中の結合文字を画面・履歴へ出さない）
- [should][conv:-] `crates/vt/src/screen/terminal.rs` 所有側の寸法変更が必要な132桁をDA1で申告した。 / 対応: 修正済（T9。DA1はVT220クラスとANSI色のみ）
- [should][conv:-] `crates/vt/src/screen/terminal.rs` 最下行を超えるDECSTBMの下端を拒否した。 / 対応: 修正済（T9。tmuxの2反復とxtermの実装に従い、最下行に丸めて有効な範囲だけ採用）

## ラウンド 1（2026-11-20）

`e938102..22af3a3` を独立レビューした。正式試験2,560件と16本の起動確認は通過。追加の固定対向と一次資料の照合でmust 2、should 2を確認した。

- [must][conv:-] `crates/vt/src/screen/terminal.rs` DEC Special Graphicsの置換先Unicodeを日本語の幅規則で数え、1桁分の罫線が2桁になった。 / 対応: T9で1桁の表示とCPRを検証済み
- [must][conv:-] `crates/vt/src/screen/terminal.rs` 原点モードがオフのCUU・CUDが余白の内側から領域を越えた。 / 対応: T9で相対移動の停止位置を検証済み
- [should][conv:-] `crates/vt/src/screen/terminal.rs` 無効なDECSTBMが既存余白を消してカーソルを移した。 / 対応: T9で余白とカーソルの維持を検証済み
- [should][conv:-] `crates/vt/src/screen/terminal.rs` DA1が未実装のプリンターと選択消去を申告した。 / 対応: T9で実装範囲とDAの値を照合済み

## ラウンド 2（2026-11-20）

`22af3a3..b246b8c` の独立再点検で、DEC文字集合の物理桁と直接Unicodeの幅、余白の保持と丸め、相対移動、DA申告の4指摘を解消したことを確認した。T9点検の追加2件も解消した。AC1〜AC6は設計とタスクに対応し、正式再試験2,588件、起動確認16本、両OSの匿名初期画面各2回が通過した。未解決のmust、should、nitはいずれも0件。
