# タスク: native Database LOB

## 実装方針

親T4の担当を分解する。02の有界wire・binding・row codecを再利用し、03の同じ会話、資源台帳、絶対期限、保持／操作予算へLOCを結線する。入力はstatementとmarker、出力はresultを親とする。出力markerのLOCと出力LOCへのwriteは明示Unsupportedとする。transaction／取消と実機対照は05／06および親に引き継ぐ。

## 作業順序と依存関係

下記の依存に従う。逐次文字変換と資源所有を確定してから、binding／fetch、read、write、free／closeへ結線する。タスクごとにコードを固定し、実測、独立点検、strict検証、明示stage、秘密走査、ローカルコミットとcleanを確認する。

## リスク / 留意点

- 既存のstrict変換と逐次変換で文字表や置換規則を分岐させない。1入力片の検査と出力admissionで成功を確定してから状態と出力を更新する。carryに残る入力はログに出さず、不要時に消去する
- LOCの数値は外部へ公開しない。scope、owner、親の状態・世代、型、方向とmarker ordinalを照合してから送信に使う。NULLやmapping error、未検査または用途の異なる生handleから操作能力を作らない。rowの次回取得／通常EOFだけでは失効させない
- byteとGraphicUnitsの換算、符号付きwire位置、宣言した長さと実body、requested/received/currentの一致関係をcheckedで扱う。短readだけでEOFとせず、失敗後の再送や推測フォールバックは設けない
- write／truncateはackと続く長さ取得を同じ絶対期限・操作予算へ収める。先行ack後の長さ取得失敗は先行処理の事実を保持し、会話を再利用しない
- 結果・statementの閉鎖前後で測定されたケースと、未知の応答を区別する。結果に伴うLOC失効と、要求で確認したfreeを別に記録する。remote state不明の資源やそのwire IDを使い回さない
- 現在の通常試験は実機・Java／ACS／Node.jsを要求しない。親F59の初回リモート状態は未確認のまま扱う

## テスト方針

全分割点と1byteずつの変換、末尾の欠け・不正mapping・出力不足後再試行・UTF-8／UTF-16／SBCS／mixed／pure DBCSを確認する。ループバックで独立した要求・返信literalを用い、owner・世代・LOC上限、reply/data/lengthの負境界、途中失敗の診断・既知受領、接続閉鎖、free後の操作拒否を検証する。参加OSはLinuxとWindowsネイティブMSVC。子正式testは全workspaceと起動回帰を行い、利用可能な安全実機とGUIの未確認を親へ記録する。

## タスク

ACの参照元は親の `../requirements.md`。各タスクの試験は変更と同じ所有元に置く。

- [x] T1: strict codecの逐次decodeを追加する。入力片ごとに有界carry、countとemit、状態更新、EOFの検査を結線し、既存one-shotと全分割点で照合する
      対象: `crates/ebcdic/src/{strict,strict_stream,lib}.rs` とstrict decoder試験 — 親architecture C4、design「LOB能力・分割と寿命」、research F16/F17
      依存: なし
      AC: AC3, AC4, AC6
- [x] T2: LOCの台帳と封印tokenを追加する。実handleを親・marker／result・方向へ結び付け、上限、世代、照合、確認済み解放まで非再利用を固定する
      対象: `client/database/{registry,lob,mod}.rs`、pure `database/{format,row,lob}.rs` — 親research F15/F30/F31/F33/F60、architecture C5
      依存: なし
      AC: AC1, AC4, AC6
- [x] T3: verified markerから入力LOCを登録し、executeの入力bindingへ結線する。fetchの全行検証後に出力LOCを登録して能力を公開する。全体が成立するまで台帳とbatchを部分公開しない
      対象: `client/database/{lob,execute,fetch,registry}.rs`、pure `database/{binding,format,row}.rs` — 親research F24/F25/F31/F33/F56/F57/F60、architecture C4/C6
      依存: T2
      AC: AC1, AC3, AC4, AC6
- [x] T4: LOCの長さと有界readを結線する。unit、実body、位置、現在長と終端を検査し、取得済み診断と有界bytesを保持する
      対象: `client/database/{lob,registry,exchange}.rs`、`database/lob.rs::{LobRequest,LobReply}` — 親research F15/F17/F20/F60、architecture C6
      依存: T3
      AC: AC3, AC4, AC6
- [x] T5: 入力LOCのwrite／truncate／明示位置での追記を結線する。対応codecで片の境界を確認し、ackと長さの取得を同じ操作に保つ
      対象: `client/database/{lob,registry,exchange}.rs`、`database/lob.rs::{WriteChunk,LobRequest,LobReply}`、`ebcdic::strict` — 親research F15/F24/F25/F33/F60、architecture C6
      依存: T4
      AC: AC3, AC4, AC6
- [x] T6: 明示freeとresult／statement／全資源解放にLOCを結線する。入力と出力の異なる寿命、既知失効、応答で確認した解放、途中失敗・未知状態と非再利用を検査する
      対象: `client/database/{lob,cleanup,fetch,registry}.rs`、`database/lob.rs::LobRequest` — 親research F15/F30/F31/F33/F60/F67、architecture C5/C6
      依存: T5
      AC: AC1, AC4, AC6
- [x] T7: TextReaderを有界readと逐次decodeに結線する。同codecとunit、進行・EOF、decode失敗の分類、親の失効を検査し、後続の公開検証へAPIと未確認範囲を引き渡す
      対象: `client/database/lob.rs`、`ebcdic::strict_stream` — 親research F16/F17/F20/F31/F60、architecture C4/C6
      依存: T1, T6
      AC: AC3, AC4, AC6
- [x] T8: 統合の実機観測に従い、LOB書き込み応答の空extended resultを受理し、本文付き・重複と別操作での要求外CPを拒否する
      対象: `client/database/{lob,lob/write,cleanup,lob_tests}.rs` — 親test-result「LOB書き込み応答の対照」
      依存: T5, T6
      AC: AC4, AC6
