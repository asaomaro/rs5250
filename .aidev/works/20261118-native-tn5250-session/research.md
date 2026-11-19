# 調査 — TN5250表示セッションとネットワーク接続

## 調査の問い

- Q1: ACSはソケット、NVT、5250レコード、開始確認と装置衝突をどう扱うか。
- Q2: 合成peerと実ホストの観測から何を同じ条件で検証できるか。
- Q3: 認証と能力返信の意味を既存のRust機能とどこで結ぶか。
- Q4: 現在までの純粋処理が所有する状態と、接続側が追加で所有する状態は何か。

## 判明した事実

- F1: ACS `Transport` のJavaソケット分岐は接続時に専用の期限を用い、接続後に読み取り設定とkeepaliveを適用する。`Transport::secureSocket` はTLS経路の入出力をそのストリームに切り替える。`NVT5250::process_outbound` はBINARYまたはEORの双方成立で5250を処理、それ以外ではNVT画面経路を通してキーボードを施錠する。`NVT5250::process_SB` は端末型番とNEW-ENVIRONを識別する。`acshod2.jar` の該当クラスを展開・直読した。代理サーバー等のACS設定は今回の直接接続とは別。
- F2: ACS `DS5250::processPassthru` は開始確認の0x80と診断付きの0x90を通常のレコードと別に扱い、0x40を終端に位置づける。`processStartUpConfirmation` は診断を解釈してから割当名と接続状態を更新する。Rustの `protocol/gds.rs::parse_record` には生の第1フラグ、`telnet/startup.rs::parse_startup_response` にはコードと名称の候補抽出がある。後者はレコードのフラグを検証しない。移行元 `session.ts::handleRecord` はコード候補だけでも検出し、8902で装置名展開可能なら同じ接続の次のNEW-ENVIRONを待つ。既存Rust `TelnetEngine::can_retry_device_name` は名前規則を問い合わせるだけで、接続を取り直さない。
- F3: ACS `NVT5250` は設定されたパスワードレベルを `utilities/PasswordSubstitute::getPasswordSubstitute` に渡せる。後者は0/1と2/3、4の各経路を分岐し、2/3でSHA系トークン、4でPBKDF2-HMAC-SHA512を組み合わせる。アルゴリズムの詳細とパスワード正規化はホストサーバー側Rustとの直接合致を仮定しない。`crates/hostserver/src/auth/substitute.rs::password_substitute` は同じレベルの語彙をすでに持つ。`TelnetEngine::feed` の認証要求は接続と世代に束縛したトークンと任意のサーバーseedを出し、`complete_auth` が結果と保留入力を一度だけ処理する。平文を補う互換経路は新規製品から撤回済み（`20261115-native-fresh-install`）。
- F4: `DS5250::processWSF` でD9/70のmode 0は装置能力を返し、D9/71は返さない。D9/72は長さ6で解釈、応答ビット0x80があればsense、0x40と最終バイト0ならCCSID三値、その他は短いsummaryを返す。能力の違いにはモデル、DBCS、Unicode、ENPTUIとHTML DDSの有無が含まれる。`datastream/apply.rs` が対応する照会とREADの解除を順番に処理し、`effects.rs::QueryKind` を出す。返信自体はこのpure層に存在しない。
- F5: `datastream/apply.rs::{apply_record,acknowledge_message}` と `datastream/input/dispatch.rs::input` がメッセージ確認とSysReq応答を別の保留として所有する。`datastream/mod.rs::{input_status,screen}` が入力状況と有界な公開参照を作る。`telnet/engine.rs` はflush済みと未処理を区別したI/O結果を持たず、返したbatchの停止は呼び出し側の責務。これらの複合処理の上にまだ接続所有者は存在しない。
- F6: `Cargo.lock` にTokio、rustls、tokio-rustls、hickory-resolverがあり、`crates/hostserver/src/client/{config,dns,transport}.rs` がOS設定、期限、検証付きTLSを手元で利用している。ホストサーバーのポート発見、サービス固有のpeer固定、セッション認証は表示接続のAPIではない。既存 `crates/tn5250/Cargo.toml` の通常依存はbaseとebcdicで、ソケットが要らない利用者がいる。
- F7: 比較対象の移行元を平文で別の接続から再実行し、サインオン、メインメニューとサインオフを観測した。ACSは別の直結経路で資格情報を送らず、5250で欄がある表示の開始を独立2回観測した。この回の旧ゲート付き操作比較は終了1で、原因を結果から確定できないため操作成功に数えない。過去の `20261115-native-display-input/t11-live-comparison.json` はゲート後の上り0で行った操作比較。今回のACS観測を認証成功や送信したAIDの受理に広げない。証跡は `verification/source-controls.json`。

- F8: ACSの合成WSFをモデル2/5、CCSID37/939、Unicode有無の各組み合わせで6種ずつ発行した。GDSレコード経路での独立JVM2回は48件が完全一致し、WSF直接呼出しでも異常要求以外の40件は同一。異常要求はレコード終端でsenseを独立送出するため、直接WSF呼出しの結果には返信が出ない。D9/70の実GDSは81バイト、D9/72のsummaryは22、三値入りは25、異常のsenseは14。D9/72の正の2方式だけ、ACSの先頭長は後続のEOR 2バイトを含め24または27を示す。`DS5250::sendData` と `Transport::send` はこの長さを変更せず、移行元 `protocol/query-reply.ts::buildWsfD972Reply` も実機TCPでの既確認差として明記している。Rustの通常GDS受信側の長さ検証は変更不要。`verification/source-capability.json` に数値と測定条件を記録した。実ホストがこの照会を送る条件は未確認。

- F9: D9/72の異常処理を同一レコードの2命令でもACSで測定した。モデル・CCSID・Unicodeの8組×3行が別JVM2回で一致した。「異常→D9/70」はsenseだけ、「D9/70→異常」は正返信→sense、「異常→異常」はsense 1本。既存Rust `datastream/apply.rs::saved_command` は応答ビット付きD9/72をエラーとして返し、この負の応答を生成していない。レコード内の打ち切りは通信断と区別する。`verification/source-wsf-order.json` を参照。

- F10: `DS5250::tokenizeData` のヘッダーを直読後、2本の匿名ACS接続をRAMリレーで確認した。開始確認は両方とも73バイト、先頭のmisc1=0x90、variable header=5、後ろのflag1=0x60、flag2=6、opcode 0。次の通常表示opcode 3はmisc1とflag1が0。Rust `ParsedRecord` の `reserved[0]` が前者、`raw_flag1` が後者であり、開始扱いに使うのは前者。確認コードがpure parserの候補位置にあったことだけを集計した。`verification/source-live-startup.json`。過去の別経路 `20261115-native-display-datastream/live-display-comparison.json` も同じ通常フラグを2接続で記録している。

## 影響範囲と実現性

表示セッションの単一所有者を作れば、pure wireと表示ownerを保存層やUIから独立に継続利用できる。状態の世代、通信の受付と結果、auth処理の境界、能力返信で出す機能の選択を先に決める必要がある。実ホストは平文での観測に用い、TLSの正負は管理できる合成peerで検証する。通常試験でACS・Java・Node.jsを起動する必要はない。

## 実装アンカー

- A1: `crates/tn5250/src/telnet/{engine,options,startup}.rs`、`protocol/gds.rs`、`terminal_type.rs` — wire設定、受信イベント、出力フレーミング、開始の候補、表示端末申告。
- A2: `crates/tn5250/src/datastream/{mod,apply,effects}.rs`、`input/dispatch.rs`、`telnet/nvt_text.rs` — 表示状態、保留、入力、イベント、NVT変換、能力返信の境界。
- A3: `Cargo.toml`、`crates/hostserver/src/client/{config,dns,transport}.rs`、`crates/hostserver/src/auth/substitute.rs` — 依存バージョン、OS設定、TLS、期限と資格情報処理の既存実例。
- A4: `20261114-native-tn5250-wire/live-evidence.json`、`20261115-native-display-input/t11-live-comparison.json`、`docs/reference/original-connection-check.json` — 過去の実測の範囲と、再測定が必要な区分。

## 実装時の注意と設計への申し送り

- 受信中に返信が一部しか送れなかったとき、同じbatchの後続画面を公開せず、成功に見える通知を出さない。パーサーに渡った入力、wire送信、ソケットへのwriteと、ホストの処理結果は別の境界にある。
- continuationの種類ごとに新規入力・受信を許す条件を決める。画面に結びついた入力を新たな接続や新たな欄へ流さない。取消と部分フレームEOFでは接続を終端にし、既存世代の認証と反応を無効にする。
- 原典値が利用者に使える製品能力と一致するかを確認する。通常の表示、CCSID、Unicode、ENPTUI、HTML DDSの広告を一括して有効にしない。ホストへ返信を送る試験、LinuxとWindowsの実機サインオフ、TLSについて本workの実装後に検証する。
