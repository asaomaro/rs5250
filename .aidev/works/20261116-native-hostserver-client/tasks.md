# タスク: nativeホストサーバーclient

## 実装方針
新規native契約のpure mapperから、完成した匿名client、認証clientへ接続する。各taskは動くconsumerと必要試験を持つ。原典/外部API照合・実機・OS/Cargo・変異・進捗/commitはroot、内部Rust編集/内部点検だけを委譲可。単一work/段階local commitで、subtaskへ分割しない。

## 作業順序と依存関係
下の`依存:`に従う。ユーザー指定でtaskをcommit/clean確認してから次へ進むため直列化する。コード/文書は独立点検中freezeし、Cargoも編集と重ねない。

## リスク / 留意点
- 取消はfuture Dropとruntimeの協調実行、remote完了は不明。scope taskとsocketを所有し、write試行後を未送信にしない
- CA/名前の検証、pure feature off、Node依存無し、秘密の非露出を維持。原典sourceはscratchだけ、receiptに実host/ユーザー/seed/raw/digestを残さない
- TLS/mac実機は未確認。DDM/HOSTCNN/業務操作/API/UIの実装完了へ広げない。新たな事実は旧記録より上位に置く

## テスト方針
各taskは限定fmt/build/clippy/意味ある回帰と独立taskcheck後commit。必要な変異はruntime失敗を確認しbyte復元する。通常CargoはACS/Java/Node/実機不要。最終taskでLinux/Windowsのworkspace、compiled Node-free、安全live別経路/反復と必要起動を実施。正式test/reviewでは6ACとtaskをまたぐ不変条件を再確認する。

## タスク
- [x] T1: 未使用の旧Node keepalive入力とsocket文字列hint APIを削除する
      対象: `crates/base/src/tcp_keepalive.rs`, `crates/base/src/lib.rs`, `crates/base/src/errors.rs::describe_socket_error/with_socket_hint`, `crates/base/tests/support_contracts.rs`, `docs/reference/base-support-compatibility.md` / 根拠: design D5相当節、decisions D5、base-support D8
      依存: なし
      AC: AC1, AC5
      検証: 全crates参照無し、base試験/clippy、workspace check。alias/converter/別adapterを追加しない。他のnative error語彙/端末device宣言を削らない
- [x] T2: pure portmapper codecと原典数値fixtureを実装する
      対象: 新規`crates/hostserver/src/portmap.rs`, `src/lib.rs`, `tests/portmap.rs`, `tests/data/port_mapper.json` / 根拠: research F3/F7/A5、port-mapper-observations.json、architecture portmap
      依存: T1
      AC: AC1, AC2, AC4, AC5
      検証: raw ASCII名/-sと全6service/sign-on、5byte/+BE signed32/short/不正lead/range、default feature off。数値fixtureは単一ownerへ移しprovenanceを残す。誤ったprefix/range等の変異で検出
- [x] T3: scoped DNS・検証TLS・bounded frameを匿名attributesの実consumerへ結ぶ
      対象: `crates/hostserver/Cargo.toml`, `Cargo.lock`, `src/lib.rs`, 新規`src/client/{mod,config,error,dns,transport,frame,connection,bootstrap}.rs`, `tests/client_attributes.rs`, 合成TLS fixture / 根拠: research F6/F8/F10/A1/A3/A4、design API/探索/所有、architecture匿名属性sequence
      依存: T2
      AC: AC2, AC3, AC4, AC5
      検証: default/client機能、Client::prepare/attributesをloopback TCP/mapper/TLSで完結。絶対名DNSのUDP/TCPとscope cleanup、明示port mapper bypass、CA/name拒否/timeout/no fallback、fragment/header上限before body/EOF/corr、当初EndJob1（F11/D21で撤回、T4でraw0へ訂正）のno-ack close。caller runtimeで内部runtime/spawn cleanup無し。future Drop/失敗後closed、秘密error非露出。未使用skeleton/stub/dead_code抑制を作らない
- [x] T4: sign-onと6service seed/start認証、所有Connectionを実装する
      対象: `src/client/{bootstrap,connection,mod,error,transport,config}.rs`, `Cargo.toml`/`Cargo.lock`, `tests/client_auth.rs`, 既存`tests/client_attributes.rs`, t4-close/factor数値のtests/data単一owner化、H0 `auth::password_substitute`, `handshake::encode_*/decode_*` / 根拠: research F4/F5/F9/A2/A3、design bootstrap、architecture credential consumer
      依存: T3
      AC: AC1, AC2, AC3, AC4, AC5
      検証: 同期prepareのRNG readiness/取得値消去とfresh seed/失敗、level0..4をH0に接続、各service/frame/corr/host RC/metadata、factor能力はsigned VRM>0x00070500または明示AAF=trueを48数値で確認しunknown/falseは拒否、Signon auth1/EndJob raw0とgeneral属性seed付き→別service seed/start0→通常counter1、全EndJob0を4原典数値で確認、close4種/no replyとsocket-only3種、最初のpeer IP固定/元hostのTLS検証名維持、Credentials非保持/非Clone/再送無し、loopback限定で副作用無し
- [x] T5: 部分通信・取消・多返答・予算・TLS異常系を反証試験で固める
      対象: `src/client/{dns,transport,frame,connection,bootstrap}.rs` private試験、`tests/client_failures.rs`, 合成TLS fixture / 根拠: design検証/異常系、architecture lease/Exchange、research F8/F10
      依存: T4
      AC: AC2, AC3, AC4, AC5
      検証: partial write/read/timeoutでDelivery保持、next_frame futureだけDropしても接続close、Exchange finish以外の返却禁止、aggregate/frame count/counter枯渇、DNS task上限の明示Limit、allocation admission、過大CA/host/timeouts、不正TLS鎖/別CA/名前/IP/期限切れ。意味ある変異をruntimeで検出、復元。T3/T4基本試験を重複件数として計上しない
- [x] T6: bounded compiled probeを新規native clientのconsumerとして提供する
      対象: 新規`examples/hostserver_client_probe.rs`, `tests/client_probe.rs`, `Cargo.toml` required-features、docs初稿 / 根拠: research A3/A4、design検証、architecture probe
      依存: T5
      AC: AC2, AC3, AC4, AC5, AC6
      検証: stdin全体1MiB/64操作、文字列/bytes/CA上限と重複/未知key拒否、秘密所有、出力64KiB/安全enum数値bool、完全JSON/exit code、timeout/host拒否もraw error/seed/substitute/host名を出さない。env/旧形式自動探索無し、通常試験はloopback/合成入力のみ
- [x] T8: 実機で反証されたsign-on日付exact7検証を訂正する
      対象: `crates/hostserver/src/handshake/reply.rs::{RawDate,signon,date_1106,date_1107,date_1108}`, `tests/handshake_reply_contracts.rs`, `tests/client_auth.rs`, `tests/data/signon_date_widths.json`, `docs/reference/native-hostserver-auth-core.md`の必要箇所、H0 design/decisionsの誤った事実主張 / 根拠: research F12、design日付訂正、architecture date owner、decisions D35/D36
      依存: T6
      AC: AC1, AC2, AC3, AC4, AC5, AC6
      検証: 全3CPで0..6拒否/7,8,9,16の33Source数値条件、先頭component一致、expose全尾部保持、redacted/lifetime、既存invalid-width試験の誤仮定訂正、public verify_signonの8byte日付reply、両OS/pure/client/Node無し、意味ある変異、独立点検後local commit。実機の尾部値/意味を推測・保存せず、実機再確認はT7へ戻す
- [x] T7: 両OSと安全実機の検証、公開手順・親への引継ぎを完成する
      対象: 新規`docs/reference/native-hostserver-client.md`, README/AGENTS関連手順、workのsafe receipts/verification、必要な両OS検証script / 根拠: design AC6、research F9/F10、architecture tasks申し送り
      依存: T8
      AC: AC1, AC2, AC3, AC4, AC5, AC6
      検証: Linux/Windows fmt/build/clippy/tests/client/default/no-default、全必要examples事前build、compiled Node-free。rootがprocess入力でSource/Native平文signonと可能な全6service start/closeを別経路反復確認。業務/資産変更無し、初期失敗/未確認を保持。必要起動smokeはGUI条件を守る。TLS実機/mac/後続DDM/業務の未確認を明記し、親チェックは正式deliver後だけ更新。自前docs/receipt差分をtaskcheckする

## F11の訂正範囲
T1–T3のチェックとcommitは履歴として保ち、T3で仮に採用した終了相関1はT4でraw0へ訂正する。T4は同じ接続・認証/終了taskの範囲でtransport/configと匿名試験も同期する。同期prepare（CA/DNS/OS乱数初期化）とprepared APIのnetwork deadlineを混同しない。新しいユーザー判断は無く、上流再承認後にcodingを再開する。
