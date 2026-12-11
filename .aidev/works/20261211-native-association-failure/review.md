# レビュー

## タスク点検ログ
- T1 round1 [must]: `Runner::run_associated` で `self.printers.attach(...)` が `Err(printer::Error::Access(_))`（grant 失効・認可失敗）を返した場合はフォールバックせず `drop(startup); return Phase::Closed;` で終了するよう修正 [conv:-]
- T1 round2: CHECK ok / FINDINGS 0。認可境界・プリンター回収・`IBMASSOCPRT` 不在・`reason` 出力を確認
