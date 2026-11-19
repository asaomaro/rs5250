# 要件: native command / program / service-program / PCML

## 背景 / 課題

ユーザーはRust/Tauriの新規製品、Node.js依存の排除、旧API/設定/JS値互換と本体移行処理の廃止、Windows必須、確認が必要な事案までaidevで継続、taskごとの検証/独立点検/local commit、最後にまとめてpushを指定している。親20261116-native-hostserver/tasks.mdの先頭未完了T4を対象とする。charterは存在しない。

前提native-hostserver-clientは339ba7eで正式test/review/local deliver済み。現物hostserverはpure auth/wire/handshake/portmapと任意clientの認証付きConnectionを提供するが、program/command/service-program/PCML moduleは無い（src/lib.rs、src/client/mod.rsを確認）。接続のみの成功では業務呼出しに使えない。親research F17/service-anchorsのcommand/service-program/PCMLは調査の起点であり、詳細仕様の承認済み実装契約ではない。

## 目的 / ゴール

利用側が明示したコマンドまたはプログラム呼出しを、正当な引数/文字表現と予算で実行し、返却引数・戻り値・hostメッセージ・部分失敗/完了不明を区別して扱える状態にする。service-programとPCMLが共通のprogram ownerを利用し、接続/認証や値変換を複製せずに後続QGY・SQL workflow・spoolから利用できる状態を目指す。

## ユーザーストーリー

- US1: 業務機能の開発者として、command/program/service-programを明示した対象と引数で呼び、結果とメッセージを取得したい。なぜなら各機能でwire/ABI/文字変換や失敗の解釈を重複させたくないから。（AC1, AC2, AC3, AC5）
- US2: PCML利用者として、明示した記述と入力から正しく呼出し、返却値を取り出したい。なぜなら低位の引数layoutを毎回手で組み立てず、型や長さの誤りを実行前に検出したいから。（AC1, AC3, AC4）
- US3: 運用/組込側として、予算・期限・取消と秘密/資源の境界を知りたい。なぜなら副作用を持つ要求を失敗後に誤って再送せず、閉じた会話とhost拒否を区別したいから。（AC5, AC6, AC7）

## スコープ

### 対象

- command実行と定義取得/型に基づくCL構築・再利用、通常program call、service-program procedure call、hostメッセージと返却値/引数、非program message queueの受信/選択/処置
- usage（入力/出力/入出力）、長さ/可変領域、CCSID/値表現、戻り領域/ABI alignment、対応能力や圧縮/DSL差の原典調査と新規native契約
- PCMLの読取/検査/呼出し/値取出し。独立socket serviceにせずprogram/service-program ownerの実consumerにする
- native入力の検証、要求/返信codec、共通Connection/Exchangeへの結線、予算/期限/取消/cleanup/完了不明/再送禁止
- Linux/Windowsの通常回帰、compiled Node無し、Source数値/安全な実機の別経路反復、公開手順と親T4のhandoff

### 対象外

- 旧Node/TS API・設定・JS値表現との互換、初回移行・自動コンバート
- SQL/LOB/plan・QGY一覧・spool・IFS・DTAQ・DDMそのもの、HOSTCNN/token方式の完成
- HTTP/MCP/認証所有ストア/永続設定/新UIへの結線。低位呼出しの追加で上位の認証・所有・信頼設定ゲートを迂回しない
- 既存host資産への推測した書込み/削除、vendor source/実資格情報/実wire/実データ/digestの追跡、元repo変更、途中push、macOS実機

## 機能要件

- 対応するcommand/program/procedureと引数・戻り・host拒否を新規native APIとして扱う。接続済みというだけで呼出し成功としない
- 文字表現・引数usage/領域長/値精度/返却長の不一致を明示し、切捨てやlossy変換・欠落の成功補完を暗黙に行わない。未対応の型/能力は黙って別方式へfallbackしない
- 複数返答やhostメッセージを保持し、transport frameと業務上の完了を区別する。共通認証/相関/期限/stream ownerを利用する
- command定義の取得/検査と型に基づく構築を同じprogram ownerへ結ぶ。記述値の引用/escape/順序/既定/未知項目を明示し、意図しないCL実行を防ぐ。定義の再利用は接続/CCSID/対象/host条件を混同しない
- 非program message queue受信は選択/待ち/処置と結果を明示し、既読化/除去を無副作用のreadと扱わない。受信/消費の取消も完了不明と再送禁止の対象とする
- PCMLの全入力/参照/配列・長さ・値表現を検査してから呼出す。明示入力以外の秘密/旧設定を自動探索せず、外部資源参照と不正な記述による意図しない実行を防ぐ。対応する書式/型の範囲は原典調査後に具体化する
- 呼出し後のtimeout/cancel/切断は副作用の完了不明を保ち、自動再試行しない。結果/cleanupの失敗を正常終了に変えない

## 非機能要件 / 制約

Rust 1.100.0。pure codec/値/記述処理へsocket/TLS/runtimeを強制せず、既存の正しいownerを使う。型/APIはnativeに設計し、旧公開面を保存する目的のalias/reexport/JS値wrapperを作らない。外部入力/alloc/総受信量/記述深さと個数を有界にし、秘密は所有・消去・明示borrowを基本に、Debug/ログ/一般errorへ露出しない。

ACSの実頒布物をrootが直読し、事実だけを持ち帰る。既存TSは機能索引であって正典や移植表現ではない。実機で確かめられることはrootが複数経路/反復で測り、未確認を明記する。通常Cargo/回帰はACS/Java/Node/実機を必要としない。Windows必須、Linux/Windowsの各成果物とfeatureを検証しmacは未確認を維持する。

実機の固有識別子は.env.verifyを起点とし、秘密envは読まずprocess入力だけにする。原典で確認した標準の情報取得や接続専有資産で所有/寿命を検証できる範囲を研究し、共有資産へ推測で書かない。専用資産/必須利用者判断が必要になったときだけ確認し、それ以外は独立に進める。各taskは必要試験/独立点検/strict/local commit/clean確認後に次へ進み、正式test/review/deliverは別工程で行う。

## 完了条件（受け入れ基準）

- [x] AC1: command定義/構築・message受信を含むcommand/program/service-program/PCMLの機能割当て・対応型/能力/ABI/圧縮等と未対応境界が原典/観測へ辿れ、新規native公開面と後続責務が明確で旧互換/移行入口が無い
- [x] AC2: command定義取得/構築・実行、通常program、service-program、非program message queue受信の要求/返信とhost拒否/メッセージを扱え、共通認証済み接続の実consumerとして通常試験と確認可能な安全実機で実行・結果・closeを検証できる
- [x] AC3: 引数usage/領域長/出力/戻り・文字/数値表現を情報を落とさず扱え、不正長/値/能力不足や複数返答・部分結果を明示し、原典の数値条件と正常/境界/異常回帰で確認できる
- [x] AC4: PCMLの対応書式/型/参照/配列/長さを有界に検査し、記述と入力に対応するprogram/service-program ownerの呼出しと値取出しを検証でき、未対応/不正な記述から黙って通信/実行しない
- [x] AC5: 期限/取消/切断/host失敗/部分送受信で所有接続と資源を収束させ、未送信と送信後の完了不明、正常終了/cleanup失敗を区別し、自動再送無しを反証試験で確認できる
- [x] AC6: 不正/過大入力・メッセージ/返答・PCMLと値変換を予算内に保ち、秘密/実識別子の非露出・所有と保証限界、pure/I/Oの依存境界を型/通常試験/意味ある変異で確認できる
- [x] AC7: Linux/Windowsのbuild/test/必要examples/compiled Node無し・起動回帰と安全実機の結果/未確認が記録され、親T4と後続QGY/SQL workflow/spoolが具体的な入口/手順/責務を辿れる

## 用語の訂正（research原典確認）

message受信の対象はQMHRCVMによる非program message queueである。先の「program message」は対象APIを誤って表したため訂正した（research F15、decisions D4）。QMHRCVPMを追加機能として要求する意味ではない。選択・待ち・既読/除去・取消のACは維持する。

## 未確定事項 / 確認したいこと

command/program返信の種別・RC/メッセージ/複数返答、引数最大/usage/null/長さ、ABI/return/alignment/DSL・圧縮能力、文字/数値の型と変換、command定義XML/型/構築・cache境界、非program message queue受信/選択/待ち/処置、PCML grammar/型/参照/深さ/外部entityと安全policy、利用dependencyとnative公開API、接続ownerへの拡張点、実機の無害な呼出しと接続専有資産/cleanupはresearchで確定する。H1の成功や過去の要約を手順の直読・実機確認の代替にしない。現時点で追加の利用者判断が必須な事項は無い。

## 調査不足の自己評価

複数protocol/ABI・非可逆な呼出し・型/PCML parser/外部入力・実機条件が跨がり、詳細は未確認である。full×autonomousでrequirements独立点検後にresearchを実施し、設計・構造・task分割を具体化してからcodingする。
