# T8からT9への申し送り

- 公開`DisplayState::input`とinput.rsのtyped語彙は実consumer。dispatch.rsがgate→private edit/navigation/completion_key→Aid→processed footer→masked projectionを単一Transaction/Ledgerでcommitする。受信apply::publishのWCC/EORを入力へ流用しない
- T7の8expectは実consumer接続で撤去。private completion_keyはprimitive受理と後続AID/移動拒否のprocessedを区別する。Character autoAid refusalと通常leave拒否も異なる（F100/D44）
- ErrorTextはcontrolのprivate固定4byte wrapperをControlsに保持。Debug redacted、native save Selectedへ含めない。SourceはDS ownerなのでT9 whole-Frame Sysreq復帰でsnapshotの旧ErrorTextへ戻さず、live値を維持する
- narrow全方向はhint保持、wide左右はclear。SOH processed footerは方向以外もhint clearし、arrow補正だけ候補走査する。vertical empty rowは最初flat targetをsigned距離基準に保つ（F98/F99/D44）
- AID32はsigned/right-zero/right-blankのみ。共通Ffw::requires_exitは明示exit bitも含むのでAIDへ再流用しない。SOH-PFはcurrent検査を免除せず、global7だけ免除して先行cursor/processed更新を保つ（F101/D45）
- SysreqはT8までAidKey::SysReqでUnsupportedFeature::SystemRequest、InputStatus.sysreq=false。T9で実snapshot ownerからstatusを導き、placeholder境界を解消する。重複するstate袋や互換APIを足さない
- 入力pending continuationはBusy。message無しoperator Help解除はflagsだけ、message有りは既存ack subset（home/row cells/savedREAD42）を使う。InputAction Debugは文字を伏せ、完全返信bodyはBytesの安全Debugを使う
- 394全workspace試験/42binaries（tn5250-onlyとは別）、追加20試験、native direct Source parity410目標＋ErrorText中間1、14変異全runtime検出/compile0/byte復帰。Source新規336行はテストpass件数ではない。native save v2維持。Sourceheader-onlyにない直接入力のWCC/EOR footerを追加しない
- T8追加探索はroot7+author1、work累計26。原典・live/Windows/GUI/Cargo/CLI/state/tasks/stage/commitはroot、agentは内部実装/点検のみ。タスクの必要確認とローカルコミットが済むまで次タスクへ進まない
