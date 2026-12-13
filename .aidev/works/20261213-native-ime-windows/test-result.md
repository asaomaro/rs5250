# Test Result: 20261213-native-ime-windows

- **対象ブランチ**: `feature/native-ime-windows`
- **実行環境**: Windows 11 x86_64（WebView2 + Microsoft Japanese IME `HKL 0x4110411`, `ImmIsIME == 1`, `conv_mode=0x19`, `PATH=%SystemRoot%\System32;%SystemRoot%` Node 非依存）
- **AC 照合**:
  - AC1（実 OS Microsoft IME 有効化・行跨ぎ DBCS-Open 欄 `"aiu"`+`Return` → `"あいう"` 確定・Enter AID 非誤送信）: PASS（`11 03 4c 0e 44 81 44 82 44 83 0f`）
  - AC2（IME 変換取消 `"ka"`+`Escape` で Escape/Reset 非誤送信・取消 `"か"` 非混入）: PASS（`aid_q.empty()`, `44 86` 出現回数 == 1）
  - AC3（単一行 DBCS-Open 欄での上書き `"e"`→`"えいう"`・挿入 `Insert`+`"o"`→`"えおいう"`・選択置換 `Ctrl+A`+`"ka"`→`"か"`、Enter AID 非誤送信）: PASS（Field 1 `11 06 0b 0e 44 84 44 85 44 82 44 83 0f`, Field 2 `11 08 0b 0e 44 86 0f`）
  - AC4（IME オフ後の素の `Return` で Enter AID `0xF1`＋厳密な CCSID 939 SO/SI バイト列到達、`CTRL_BREAK_EVENT` 終了コード 0、連続 2 ラウンド）: PASS（2/2 rounds, `exit_code: 0`）
  - AC5（`DISPLAY=:98 aidev smoke` 回帰なし）: PASS（19/19 pass）
- **受入進捗**: `T5.ime-windows` を独立最終レビュー通過後に `accepted` へ加点予定。
