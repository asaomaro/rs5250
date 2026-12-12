# Research — `20261212-native-cli-tui-linux`

## 既存資産の確認（事実）
1. **端末セッション制御 (`crates/server/src/application/terminals.rs`)**:
   - `call_start(api, principal, Request)` が `{"session": "<id>", "selection": {"scope": "personal"|"shared"}}` を受け付け、`202 Accepted` で `{"handle": "<32-hex>"}` を返す。
   - `call_snapshot(api, principal, handle)` が `{"state": "connecting"|"open"|"closed"|"failed", "protocol": "tn5250"|"tn3270"|"vt", "view": {...}, "reason"?: ...}` を返す。
   - `call_input(api, principal, handle, Request)` が版付き入力 JSON（TN5250/TN3270 は `{"version": "<v>", "action": {...}}`、VT は `{"input_version": "vt-<n>", "action": {...}}`）を受け付ける。
   - `call_disconnect(api, principal, handle)` が `200 OK` で `{"state": "closed"}` を返しソケットを閉じる。
2. **マスク済み画面スナップショットの共通構造 (`terminal/screen.rs` & `terminal/saved_display.rs`)**:
   - TN5250 (`View`) と TN3270/VT (`VersionedFrame`) の双方が `view.version`, `view.input_version?`, `view.rows`, `view.cols`, `view.cells`（各要素配列の `[0]` が `Option<String>`、`[1]` が幅 `0|1|2`）, `view.cursor`（線形添字 `row * cols + col`）, `view.locked`, `view.insert` を持つ。
   - 秘匿入力欄（5250 `0x27` / TN3270 非表示属性）はすでにネイティブ画面モデルでマスクされた上で `cells` に投影されるため、TUI は生文字を受け取らない。
3. **Linux TTY 環境**:
   - `/bin/stty` および `/usr/bin/stty` が標準配置されており、`Stdio::inherit()` で TTY fd 0 を渡すことで `stty -g` 保存・`stty raw -echo` 適用・`Drop` 復元が新規外部クレートなし（`--offline --locked` 維持）で実装できる。
