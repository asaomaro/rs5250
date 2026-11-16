# レビュー記録

## タスク点検ログ（coding）
T1: delegated R1/R2ともCHECK: ok / FINDINGS: 0。R2はeffective capの大小両方向を補強したtestを含む。CLI記録はmetrics.yml。rootは認証version/stream所有/相関番号/prefix制限/秘匿の差分を確認。指摘なし

T2: delegated R1/R2ともCHECK: ok / FINDINGS: 0。rootはABI配置/secret所有/全予算/返却mapping/API拒否とerrno/raw保持を確認。初回Clippyのstyle診断とliteral期待値の補強はroot検証としてD6へ分離した。12mutations検出後に原文復元し8試験が成功

- [must][conv:-] crates/hostserver/src/client/command.rs:224（CommandClient::open / OperationGuard::execute）の属性open/executeがdecode成功前と失敗時からReplyReceivedを返す。親architectureの「terminal replyを解釈できた」契約と矛盾 / 対応: 修正済（T3 R1）。decode成功前/失敗時はPossiblySentへ訂正し、malformed/予算超過のpeer期待値を補強。R2はCHECK: ok / FINDINGS: 0

T3 root検証: 両OS pure113/client175/Node無し175、clippy/examples、Linux workspace/fmt成功。15mutationを行動失敗で検出し復元、client内部28/公開peer8が成功。原典RC制御フローはsource-returncodesへ、実機未確認の範囲はD12へ分離した

T4: delegated R1 CHECK: ok / FINDINGS: 0。rootが同一guard/borrowed ReplyPlan/typed raw keeper/期限/PhaseProgramの差分を確認。両OS179とNode無し179、8mutation検出・復元後guard5/公開peer11成功。型解釈だけの失敗をtransport errorや業務成功へ混同しない

T5: delegated R1/R2は各CHECK: ok / FINDINGS: 0。rootはWindows初回queued testの受信仮定を破棄し、queued/確認済みlateの二経路へ修正。文書のRust例を両OS外部Cargo consumerで型検査。7mutation検出/原文復元後client31/公開peer15成功。Windows OS-origin stallや実ホスト業務の未確認を埋めない

横断点検 cross R1: CHECK: ok / FINDINGS: 0。T1..T5のeffective cap、同一socket/metadata移譲、ReplyPlan単一所有、予算、全public guard/deadline、raw/typed/接続disposition、paired close deliveryとbootstrap floor、Phase formatter/公開手順の不変条件を独立確認した。タスク内で修正したT3 R1を正式reviewの指摘へ再計上しない

## ラウンド1（2026-11-16T21:49:24Z）

対象はffa7ca4..a570afaの本子T1..T5と正式test記録。組込みcode-review toolが無いことを確認し、rootの5観点と独立した内部Rust/文書点検を併用した。

- 要件適合: coverageはfamily AC7/7、design7/7、tasks7/7、no_ac0/gaps0。子02の担当AC1/2/3/5/6を親T2の範囲で実装しており、AC4のPCMLとAC7の親最終検証を完了扱いにしない。親requirements checkboxは維持する
- 価値適合: 認証済みConnectionの実consumerを提供し、command/program/serviceがwire/ABI/認証/socketを別々に持たない。後続の高位consumerが同じguard/plan/raw keeperを使える状態になった。旧Node API/設定/JS値互換や移行処理を足していない
- 正確性: effective capをprepare/受信で共有、normal correlation/EndJob0分離、全public guardと単一期限、raw/typed/disposition/Delivery境界、host拒否後再利用、部分I/O/旧返信/枯渇/消去を両OS行列と個別変異で確認。T3のdecode前ReplyReceivedはcoding内で解消済みで再計上しない
- 規約適合: 実ACSの事実はrootが直読、vendor表現は未取込、実機raw/資格情報/識別子は未追跡。通常CargoにJava/ACS/Node/liveを要求せず、pureへI/Oを強制せず、formatは秘匿/明示borrow。各taskの検証/点検/strict/local commitを保持し、途中push無し
- 保守性: pure serviceは既存names/record kernel/ReplyPlanを共有し、FramedConnectionのproducer/receiver上限を一つにする。outer guardがtyped stage後まで所有し、mutableな公開raw streamや再認証shortcutを作らない。既存probeの閉じたPhase matchと公開手順を同期した

独立正式点検R1: CHECK: ok / FINDINGS: 0。rootのmust/should/nitも0。taskcheck/crossは正式reviewの代替にしていない。

レビュー補助は、pure ABIとI/O所有を跨ぐ大きな差分/非自明な期限・取消のため必要と判断しwalkthrough.mdを作成した。安全実機、全consumer結合、Windows launcher、全workspace行列は親統合へ残し、未確認をtest-resultに明記した。
