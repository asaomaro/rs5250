# Test Result: 20261213-native-ime-linux

- **対象ブランチ**: `feature/native-ime-linux`
- **実行環境**: Linux (`Xvfb :98`, 独立 `dbus-run-session` + `fcitx5` + `mozc`, `PATH=/no-node-runtime`)
- **AC 照合**:
  - AC1（実 OS IME `fcitx5-mozc` 起動・行跨ぎ DBCS-Open 欄の変換確定・Enter AID 非誤送信）: PASS（`0e 44 81 44 82 44 83 0f` = `"あいう"`）
  - AC2（IME 変換取消 `Escape` で Reset 非誤送信・欄内容不変）: PASS（`44 86` 混入なし、`aid_q.empty()`）
  - AC3（上書き `"e"`→`"えいう"`・挿入 `Insert`+`"o"`→`"えおいう"`・選択置換 `Ctrl+A`+`"ka"`→`"か"`）: PASS（Field 1 `0e 44 84 44 85 44 82 44 83 0f`, Field 2 `0e 44 86 0f`）
  - AC4（Node.js 非依存 PATH・既存 Vue `ui/dist/` 無改変配信・`SIGTERM` 終了コード 0・連続 2 ラウンド成功）: PASS（2/2 rounds, `exit_code: 0`）
  - AC5（`aidev smoke` 全件維持）: PASS（19/19 pass）
- **受入進捗**: `T5.ime-linux` を独立最終レビュー後に `accepted` へ加点予定。
