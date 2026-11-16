# 要件: nativeホストサーバー接続と認証

## 背景 / 課題
ユーザーはRust/Tauriによる新規製品、Node.js依存の排除、旧API・設定互換と本体内移行処理の廃止、Windows必須、確認事項が無ければ全taskを自律継続、taskごとのlocal commit・最後にまとめてpushを指定している。親 `20261116-native-hostserver/tasks.md` T3を担当する。charterは存在しない。

前提 `20261116-native-hostserver-auth-core` はab83c00でdeliver済み。現物 `crates/hostserver/src/lib.rs` はauth/error/handshake/limits/secret/wireのみ、Cargo.tomlにsocket/TLS/runtime依存は無い。pure認証計算・要求/返答codecだけでは実ホストに接続できない。親のarchitecture「PureとI/Oのビルド境界」とdesign「I/O・取消・資源」の詳細は本workで確定する。

## 目的 / ゴール
利用側が接続先と資格情報・安全方針を明示してIBM iの対象サービスへ認証付き接続を確立し、時間切れ・取消・通信切断で接続や秘密を放置せず、要求が未送信か完了不明かを判断できる状態にする。後続serviceが接続・認証・frame境界・相関を重複実装せずに利用でき、pure利用者に通信基盤を強制しない状態を目指す。

## ユーザーストーリー
- US1: 利用側開発者として、接続先・明示port/探索・資格情報を指定して対象serviceへ接続したい。なぜなら各業務clientで認証と接続手順を重複させたくないから。（AC1, AC2）
- US2: 運用者として、TLSの相手検証と明示した平文接続を選べ、期限・取消で処理が収束してほしい。なぜなら意図しない信頼や無期限の待機を避けたいから。（AC2, AC3, AC4）
- US3: 後続service開発者として、通信失敗時の送信・完了状態と再利用可否を知りたい。なぜなら副作用を持つ要求を誤って再送せず、接続とhandleの寿命を管理したいから。（AC3, AC4, AC5）

## スコープ
### 対象
- ACS頒布物の実接続・port探索・sign-on・service bootstrap・close、TLS/相関/失敗の原典をrootが直読し、確認可能な範囲を複数観測する
- 接続先/port/セキュリティ/資格情報の明示入力と、対象serviceの認証済み接続を提供するnative契約
- DNS・TCP・TLS・frame・操作全体の待ち時間、取消、部分送受信、相関、終了・再利用可否と完了不明の境界
- 共通frame/認証コアを実consumerから利用する。DDM専用bootstrapと通常hostserverの共通範囲を調査して引継ぐ
- Linux/Windowsの通常試験、compiled Nodeなし、許可済みホストでの安全な接続検証、公開手順と未確認の記録

### 対象外
- 旧Node/TS API・設定・値表現の互換、初回移行・自動変換
- SQL/IFS/DTAQ/program/spool/QGY/DDM業務操作そのもの、HOSTCNN等の全派生認証、token方式の完成
- 認証/所有/HTTP/MCP/永続設定/新UIの実装。これらの上位信頼境界を接続成功で迂回しない
- 既存host資産の変更や削除、実資格情報/seed/返信/実画面/digestの追跡保存、元repo変更、途中push、macOS実機

## 機能要件
- サービスとport探索・明示指定、TLS/平文と信頼方針、接続/認証/終了の対応範囲を原典と結び付ける。未対応を別方式へ黙ってfallbackしない
- 通信・暗号・認証の順序とhost応答を検証し、不正frame/相関/過大応答を利用側へ明示する。pure ownerの認証やcodecを複製しない
- 接続全体/各操作の期限と取消が失敗時にも収束する条件を定義し、応答途中の接続を安全と偽って再利用しない
- 送信前失敗と送信済みの完了不明、host拒否を区別する。自動再接続・自動再送で副作用の有無を隠さない
- 秘密とhost本文を汎用ログ/Debug/公開errorへ出さず、保持・消去・closeの責任と保証限界を明示する

## 非機能要件 / 制約
Rust 1.100.0、新規native公開API、純粋処理へsocket/TLS/runtime依存を強制しない。通信はI/O境界に隔離する。ACSを正典とし、事実だけ独立に書き起こす。実機は複数回・別経路でrootが検証し、未確認を明示する。通常Cargo試験はNode/ACS/Java/実機不要。TLS相手検証を既定とし平文は明示、接続設定をenvや旧ファイルから自動探索しない。TLSの具体的なtrust source・runtime・取消機構・APIはresearch/designで選ぶ。Windows必須、WSL/LinuxとWindows成果物を別検証し、mac実機は無い。host固有名詞と秘密はignore済みprocess入力に留める。taskごとの検証・独立点検・strict/local commit後に次へ進み、正式test/review/deliverを別工程で実施する。

## 完了条件 (受け入れ基準)
- [x] AC1: 接続/探索/認証/終了と通常service・DDM等の境界が原典・観測へ辿れ、新規native APIと後続責務が明確で旧互換入口が無い
- [x] AC2: 対象serviceについて明示port/探索と対応する認証を利用でき、TLS相手検証・明示平文・拒否/未対応を通常試験と確認可能な実機検証で区別できる
- [x] AC3: DNS/TCP/TLS/部分frame/応答/操作の期限・取消・終了が有界に収束し、失敗後の再利用可否と送信前/完了不明を検証でき、自動再送が無い
- [x] AC4: 不正/過大/相関違い/切断/host拒否/資源不足を明示し、秘密の非露出・保持寿命・予算とcleanupの保証/限界を回帰で確認できる
- [x] AC5: 後続serviceの実consumerが共通接続・frame/認証ownerを利用でき、pure/I/Oの依存境界とDDM等への引継ぎを型と通常試験で確認できる
- [x] AC6: Linux/Windowsのbuild/test/compiled Nodeなし・必要起動回帰と安全な実機確認が成功し、TLS等の実機未確認・mac未確認を明示し、親T3へ具体的な実装/手順/証跡を渡せる

## 未確定事項 / 確認したいこと
原典のport探索wire/既定・TLSサービス名・bootstrap差・closeの応答要否、I/O runtime/TLS依存とtrust source、DNS取消/期限の保証、接続/要求の所有と取消後状態、乱数/相関/対向能力・追加factorの扱い、再現可能な通常transport試験とsafe live範囲をresearchで確定する。ユーザーの追加判断が必須な事案は現時点では無い。新UIを作るworkではない。

## 調査不足の自己評価
実wireと接続寿命、複数I/O段階、runtime/TLSのprimary API・Windows実buildに未確認がありresearchを行う。上位計画の候補を採用済みと誤認せず、根拠を集めてからdesign/architecture/tasksを確定する。
