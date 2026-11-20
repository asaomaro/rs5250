# タスク — IBM 3270端末のRust移植

## 検証方針

合成した独立バイト、配布ACSとs3270の比較、指定の実機は証拠の範囲を区別して扱う。新しい公開経路をLinuxとWindowsネイティブで起動する。各実装タスクは独立点検、両OSの関連試験、`aidev verify --strict` と差分確認を行い、ローカルコミットの成功を確認してから次へ進む。

## タスク一覧

- [x] T1: Rustクレート、有効なモデルと画面アドレス、Telnetの分割語彙を揃える
      対象: `Cargo.toml`、`crates/tn3270/src/{lib.rs,geometry.rs,telnet/framing.rs}`、D1・D2・D5、F1・F2・F4。
      依存: なし
      AC: AC1, AC2, AC5, AC6
      検証: ACSのモデルとアドレス、有効画面の境界、標準・代替、12/14ビット、IACの全分割、SB内のIAC、EOR、欠落・上限と秘匿済み表示。既定featureを両OSで実行。
      結果: Linux／Windowsネイティブの既定構成各7件、失敗・無視0件。LinuxのClippyと独立点検を通過。14ビット解釈の退行注入で1件が失敗。

- [x] T2: 基本TN3270と基本TN3270Eの合意、環境設定とレコード化を実装する
      対象: `crates/tn3270/src/{terminal.rs,telnet}`、D1・D5、F1〜F3。
      依存: T1
      AC: AC1, AC5, AC6
      検証: 基本のTERMINAL-TYPE無要求、方向別BINARY/EOR、別オプション無しのE、正しいDEVICE-TYPE/FUNCTIONS順と失敗、NVT切替、明示のIBM iとDEVNAME、エスケープと取消・上限。
      結果: Linux／Windowsネイティブ各18件、失敗・無視0、追加11件。退行注入4件、独立再点検0件。LinuxのNode.js無し初期Queryを新規2回確認。

- [x] T3: 画面のセル・欄、EBCDIC／DBCSと秘匿済み投影を揃える
      対象: `crates/tn3270/src/screen`、`crates/ebcdic` の公開変換の利用、D2、F4・F5・F7。
      依存: T1
      AC: AC2, AC3, AC5, AC6
      検証: 保護と秘匿、属性セルと欄の環状範囲、全機種寸法、SO/SI・SFE・SAの3経路、GE、DBCS行またぎ・終端・破損、秘匿済みセルと生桁の整合。
      結果: Linux／Windowsネイティブ各30件、失敗・無視0、追加12件。Linux Clippy、退行注入6件、独立再点検0件。配布ACSのDBCS・GE・DUP/FMとs3270のGEを新規2回ずつ固定対向で観測。

- [x] T4: 完全なデータストリームを検査し、画面とWSFへ適用する
      対象: `crates/tn3270/src/datastream/{inbound.rs,structured.rs}`、D2・D3、F4・F5。
      依存: T1, T3
      AC: AC2, AC4, AC5, AC6
      検証: SNA/EBCDIC対応、全書込み命令とオーダー、WCC、境界と途中破損、長さ0の構造化フィールド、既知の入れ子とReply Mode、先行変更の巻き戻し。
      結果: Linux／Windowsネイティブ各46件、失敗・無視0、追加16件。Linux Clippy、退行注入6件、独立再点検0件。固定対向のACSでWrite位置、PT・RA、EAUの表示とRead Buffer、入れ子EWの寸法とReply Modeを各2回確認。

- [x] T5: Query、Read Buffer／Modified／Modified AllとAID応答を実装する
      対象: `crates/tn3270/src/datastream/{outbound.rs,query.rs}`、D3・D4、F4〜F6。
      依存: T3, T4
      AC: AC2, AC4, AC5, AC6
      検証: Query／Query Listと能力、寸法・日本語・未知要求、各応答モード、短PA/Clearと保持AID、RMとRMAの形の違い、EAU後、読み取りのGE・DBCS・NULL。合成両対向の応答を数値で照合。
      結果: Linux／Windowsネイティブ各58件、失敗・無視0、追加12件。Linux Clippy、退行注入6件、独立再点検0件。固定対向のACSとs3270の対象例を各2回。Linuxの空PATHから指定実機の匿名初期画面に新規2回到達。

- [x] T6: 編集、純粋セッションとホスト固有キーの進行を実装する
      対象: `crates/tn3270/src/{edit,session}`、D1〜D5、F3・F5・F6。
      依存: T2, T3, T4, T5
      AC: AC1, AC2, AC3, AC4, AC5, AC6
      検証: 保護とロック、各編集・移動とDBCSの原子性、適用済み文字数、IBM iのPA1→解錠→PF、途中期限と切断、NVTからの遷移、出力と画面の順序・世代。
      結果: Linux／Windowsネイティブ各78件、失敗・無視0、追加20件。Linux Clippy、退行注入7件、独立再点検0件。固定対向の配布ACSでSBCS操作、混在・純DBCS入力、全角のDUPとField Markを条件ごと2回確認。IBM iのキーは合成で送信順と期限を照合。

- [x] T7: TCP/TLSと切断・取消・絶対期限をネイティブ接続に結線する
      対象: `crates/tn3270/src/client`、任意featureと公開Rust入口、D5、F7。
      依存: T6
      AC: AC1, AC4, AC5, AC6
      検証: 同じ公開セッションの固定TCPとTLS、CA・ホスト名、拒否、遅延・途中切断・取消、送信進行、close後の接続と繰返し無し、両OSの既定/client。
      結果: Linux／Windowsネイティブで既定79件、client 92件ずつ、失敗・無視0。Linux Clippy、独立点検の4件を修正、退行注入5件。平文／検証付きTLSの固定対向と、送信保留後に期限と書込み可能の両方が成立する対向を確認。

- [x] T8: ビルド済み検証と秘匿証跡、参照手順を揃える
      対象: `crates/tn3270/{examples,tests}`、`scripts` の検証入口、`docs/reference/native-tn3270.md`、D6、F1〜F7。
      依存: T1, T2, T3, T4, T5, T6, T7
      AC: AC1, AC2, AC3, AC4, AC5, AC6
      検証: Linux/Windows通常とNode.js無しの固定対向、窓口の閉じた入力とレシート、指定ホストに匿名で初期画面まで各2回、smoke、未確認範囲と親T12へ引継ぎ。
      結果: LinuxとWindowsネイティブで空PATHの契約7件と匿名初期画面2回ずつ、固定対向のTCPと検証付きTLS、Linux smoke 14本。独立点検5件を修正し、退行注入6件を検出。 [結果](verification/native-probe.json)

- [x] T9: 正式レビューのDBCS反復・局所入力・投影予算を修正する
      対象: `crates/tn3270/src/{datastream,edit,screen,session}`、D2〜D5。
      依存: T8
      AC: AC2, AC3, AC4, AC5, AC6
      検証: ACS固定対向のRAと文字セット別の入力を各2回、Rustの混在DBCS・入力と送信・投影容量を合成、両OS試験と退行注入。
      結果: 両OSで既定83件・client 96件と空PATHのclient 96件ずつ、匿名実機各2回。独立再点検0件、退行注入5件を検出。 [ACSの証跡](verification/reference-review-boundaries.json)
