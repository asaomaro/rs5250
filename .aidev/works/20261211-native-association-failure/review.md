# レビュー

## タスク点検ログ
- T1 round1 [must]: `Runner::run_associated` で `self.printers.attach(...)` が `Err(printer::Error::Access(_))`（grant 失効・認可失敗）を返した場合はフォールバックせず `drop(startup); return Phase::Closed;` で終了するよう修正 [conv:-]
- T1 round2: CHECK ok / FINDINGS 0。認可境界・プリンター回収・`IBMASSOCPRT` 不在・`reason` 出力を確認
- cross round1: CHECK ok / FINDINGS 1（nit 1: `--smoke-test` 専用 `observeAssociation()` の連続同一 `notice` 時の重複抑制余地、実製品挙動への影響なし。サーバー `/printer` `reason`・`web/assets/terminal.js` 通知表示・`#terminal-status` 非上書きの横断契約を確認） [conv:-]

## 独立最終レビュー
- round1: VERDICT approve / MUST 0 / SHOULD 0 / NIT 0（指摘なし）
