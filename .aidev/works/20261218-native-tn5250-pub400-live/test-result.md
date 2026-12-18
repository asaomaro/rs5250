# テスト結果: 20261218-native-tn5250-pub400-live

## 検証結果サマリー
1. **`crates/tn5250` 単体・結合試験（`N5SF` v3 圧縮セル符号化導入後）**:
   - `cargo test -p ts5250-tn5250 --features client,printer --offline --locked`: 全 410 単体試験＋全結合試験 PASS（失敗 0 / ignored 0）
2. **PUB400 実機検証（Linux ネイティブ）**:
   - `python3 -I scripts/tests/test_tn5250_session_live.py`: 6/6 PASS
   - `enhanced_live`（`--env-prefix PUB400 --password-level 3 --repeat 2`）: **2/2 PASS**（`enhanced_profile`, `prompt_opened`, `help_opened`, `returned_to_menu`, `signoff_confirmed`, `local_stopped` 全 `true`）
   - `printer_live`（`--env-prefix PUB400 --password-level 3 --repeat 1`）: `ok: false`, `error: "printer_startup_rejected"`, `printer_closed: true`（PUB400 側ポリシーによる仮想 `IBM-3812-1` 起動拒否を実測）
3. **PUB400 実機検証（Windows ネイティブ: `cargo.exe` + `py.exe -3 -I`）**:
   - `py.exe -3 -I scripts/tests/test_tn5250_session_live.py`: 6/6 PASS
   - `enhanced_live`（`--env-prefix PUB400 --password-level 3 --repeat 2`）: **2/2 PASS**（Linux と全項目一致）
   - `printer_live`（`--env-prefix PUB400 --password-level 3 --repeat 1`）: `ok: false`, `error: "printer_startup_rejected"`, `printer_closed: true`
4. **Linux 非退行 & 進捗台帳整合**:
   - `env -u WAYLAND_DISPLAY DISPLAY=:98 GDK_BACKEND=x11 aidev smoke`: 19/19 PASS
   - `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check`: `OK 98.3% / full 85.7%`
   - `python3 -I scripts/tests/test_migration_progress.py`: 12/12 PASS
