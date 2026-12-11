# レビュー

## タスク点検ログ
- cross round1 [must]: T1 (`verify_printer_hpt`) で未認証ダミーハンドルではなく `printer-ui` の `downloadPath` から実際の `/api/printers/<handle>/jobs/1/file` を取得し、`#terminal-close` 直後の認証済み状態で HTTP `404`、ログアウト後の未認証状態で HTTP `401` を検証するよう修正 [conv:-]
- cross round1 [should]: T1 の切断後 DOM 消去確認に `item['jobs'] == 0` および `item['downloadPath'] == ''`（ダウンロードリンク `href` 消去）を追加 [conv:-]
- cross round1 [nit]: `requirements.md:13` の `.bin` を `.prn` へ統一し、`scripts/native-vue-client-smoke.py` の `peer_printer_hpt` 応答確認を `PrinterReply::NoError` 固定バイト列 `000a12a0010204000001` 一致へ厳密化 [conv:-]
- cross round2: CHECK ok / FINDINGS 0。認証済み切断ハンドル HTTP `404`・ログアウト後 HTTP `401`・DOM 消去・`PrinterReply::NoError` 固定照合を確認
