# タスク: nativeホスト認証・pure codec

## 実装方針

pure contractをproducer→consumer順に段階実装する。新規crateで責務は強く結び付くため、このworkは独立work/subtaskへ分けず、6つの実装taskとローカルcommitにする。詳細原典/数値はresearch済みだが、編集する既存fileと参照原典をrootが開く責務は維持する。

## 作業順序と依存関係

下の依存に従い直列に処理する。taskごとに必要な通常回帰・独立点検・strict・local commit成功とcleanを確認して次へ進む。author編集中のCargo/fmt/別reviewは行わない。原典/実機/OS/Cargo/変異/CLI/進捗/commitはrootが所有する。

## リスク / 留意点

- Source観測/Source例外とnative採否を区別。切捨て/全trim panic/欠落0補完/追加factor無視をそのまま持ち込まない
- ownerの移動は開発fixtureだけで、旧ユーザー/API/設定/初回移行のcodeではない。Source表現/実env/実wireやderiveddigestを追跡しない
- pure成功を実socket/auth/TLS/GUI/macへ昇格しない。Windows input desktopの問題は本workのpure試験を止める理由にしない
- packet/param/diagnosticのlimitとKDF回数、secret Debug/所有・失敗経路をまたぐ不変条件は最後にcross点検する

## テスト方針

各taskでpublic native APIから固定numeric/失敗/境界/secret sentinelを検査し、意味のある変異をrootが確認する。testsはJava/ACS/Node/実機無し。Linux/Windowsは当該OS成果物を直列で検証。package試験とcompiled Node無しを段階で行い、T6で全workspace fmt/build/examples/test/clippy/Node無し/native smokeと統合する。examplesの明示buildをcompiled child試験前に行う。最終I/O部分JSONはexit+完全parseの受信契約で扱う。

## タスク

- [x] T1: fixed error/limits/secretとchecked common wireの実利用入口を追加する
  対象: Cargo.toml、crates/hostserver/Cargo.toml、src/{lib,error,limits,secret,wire}、tests/wire_contracts.rs/tests/data、上位と本workのnumeric owner/metadata参照（research A1/A2、architecture所有とfixture節）
  依存: なし
  AC: AC1, AC4, AC5, AC6
  完了: header先行/全長/LL-CP/checked encode/個数・費用/不正全cut/秘密非露出/clearと公開API利用を検証し、source fixture単一移動・hash/参照同期を点検してcommit。fake auth/handshake APIを作らない

- [x] T2: validated credentialsとlevel0–4の計算を実装する
  対象: crates/hostserver/src/auth/{mod,credentials,conversion,substitute,des,sha}.rs、Cargo.lock/crypto依存、tests/auth_contracts.rs、tests/dataの単位/765/484/user-preparation（research F2–F5/F9/F12、design計算、D2/D3）
  依存: T1
  AC: AC2, AC4, AC5, AC6
  完了: 元/正規化後の長さ、alias/uppercase、空/全trim/未知level・unpaired、DES carry/長さ、SHA/level4 encoding/短いsalt/補助scalarを検証し、Sourceとnativeの期待policyと消去限界を記録してcommit

- [x] T3: typed sign-on/一般service要求と既知close codecを実装する
  対象: crates/hostserver/src/handshake/{mod,request}.rs、tests/handshake_request_contracts.rs、tests/dataのcommon/more messages（research F10/F11、上位F11、design要求codec）
  依存: T1, T2
  AC: AC1, AC3, AC4, AC5, AC6
  完了: Signon/6一般service/4closeのnative encoderをnumeric目標と照合し、HOSTCNN等の対象外、factor無視をしない、誤長/誤service/予算時の部分出力無しを検証してcommit

- [ ] T4: typed返答・metadata・diagnosticとunknown保持を実装する
  対象: crates/hostserver/src/handshake/{reply,diagnostic}.rs、tests/handshake_reply_contracts.rs、tests/dataのattribute reply/合成返答（research F6–F8、design返答codec/secret owner）
  依存: T1, T2, T3
  AC: AC1, AC3, AC4, AC5, AC6
  完了: expected server/reply/correlation、RC/optional/unknown/duplicate/診断countと全variable field、raw date/CCSID/user/job、所有/非露出を検証。Sourceの固定offset/0補完/例外との違いを明示してcommit

- [ ] T5: bounded verification probeをcompiled入口として追加する
  対象: crates/hostserver/examples/hostserver_probe.rs、tests/probe_contracts.rs、dev依存（research A3/A4、design probe schema v1）
  依存: T1, T2, T3, T4
  AC: AC1, AC2, AC3, AC4, AC5, AC6
  完了: frame/attributes/substituteの3operation、全schema先行/duplicate/unknown/unit/size/64operation/16KDF/64KiB出力と固定errorを検証。examples事前buildの後、env隔離/無書込/絶対path/pipe drain/期限/kill+waitとNode無しを両OSで確認しcommit

- [ ] T6: 公開手順・依存根拠・全体統合とhandoffを完成する
  対象: docs/reference/native-hostserver-auth-core.md、docs/reference/windows-native-verification.md、AGENTS.md、全workspace/Node無し/各OSの根拠・本work台帳・上位T2参照（research A2–A4、architecture tasks申し送り）
  依存: T1, T2, T3, T4, T5
  AC: AC1, AC2, AC3, AC4, AC5, AC6
  完了: source/numeric/native/未確認の対応・再現例/secret消去限界/後続client契約、cross点検、全workspace必要checks/Node無し/compiled/native smokeを確認してcommit。本work正式test/review/deliver後に上位T2を更新する
