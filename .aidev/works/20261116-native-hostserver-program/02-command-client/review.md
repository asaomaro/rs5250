# レビュー記録

## タスク点検ログ（coding）
T1: delegated R1/R2ともCHECK: ok / FINDINGS: 0。R2はeffective capの大小両方向を補強したtestを含む。CLI記録はmetrics.yml。rootは認証version/stream所有/相関番号/prefix制限/秘匿の差分を確認。指摘なし

T2: delegated R1/R2ともCHECK: ok / FINDINGS: 0。rootはABI配置/secret所有/全予算/返却mapping/API拒否とerrno/raw保持を確認。初回Clippyのstyle診断とliteral期待値の補強はroot検証としてD6へ分離した。12mutations検出後に原文復元し8試験が成功

- [must][conv:-] crates/hostserver/src/client/command.rs:224（CommandClient::open / OperationGuard::execute）の属性open/executeがdecode成功前と失敗時からReplyReceivedを返す。親architectureの「terminal replyを解釈できた」契約と矛盾 / 対応: 修正済（T3 R1）。decode成功前/失敗時はPossiblySentへ訂正し、malformed/予算超過のpeer期待値を補強。R2はCHECK: ok / FINDINGS: 0

T3 root検証: 両OS pure113/client175/Node無し175、clippy/examples、Linux workspace/fmt成功。15mutationを行動失敗で検出し復元、client内部28/公開peer8が成功。原典RC制御フローはsource-returncodesへ、実機未確認の範囲はD12へ分離した

T4: delegated R1 CHECK: ok / FINDINGS: 0。rootが同一guard/borrowed ReplyPlan/typed raw keeper/期限/PhaseProgramの差分を確認。両OS179とNode無し179、8mutation検出・復元後guard5/公開peer11成功。型解釈だけの失敗をtransport errorや業務成功へ混同しない

T5: delegated R1/R2は各CHECK: ok / FINDINGS: 0。rootはWindows初回queued testの受信仮定を破棄し、queued/確認済みlateの二経路へ修正。文書のRust例を両OS外部Cargo consumerで型検査。7mutation検出/原文復元後client31/公開peer15成功。Windows OS-origin stallや実ホスト業務の未確認を埋めない
