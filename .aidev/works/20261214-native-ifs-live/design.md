# Design: 20261214-native-ifs-live

## 1. `crates/hostserver/examples/hostserver_ifs_live_probe.rs`
- `crates/hostserver/Cargo.toml` に `required-features = ["client"]` で登録する。
- `--self-check`: ネットワーク無しで準備検査を行い `{"version":1,"scenario":"ifs_lifecycle","ok":true,"network":false,"steps":12}` を返す（AC1）。
- 通常モード: `support::read_input` → `admit` → `drop(input)` → `reserve_output(1024)` で事前検証・早期ゼロ化を行い、認証プロフィールの `/home/<profile>/ts5250_ifs_live` 配下で以下 12 工程を実行する（AC1, AC4）:
  1. `file_open`
  2. `home_stat`（非シンボリックリンクディレクトリ確認）
  3. `mkdir`（`/home/<profile>/ts5250_ifs_live` 作成）
  4. `write_file`（`sample.txt` を `CreateNew`・CCSID 1208 で作成書込）
  5. `list_dir`（`ts5250_ifs_live` 一覧で `sample.txt` を確認）
  6. `read_file`（`sample.txt` 読取・内容一致・handle close 確認）
  7. `update_file`（`sample.txt` を `ReplaceExisting` で上書更新）
  8. `rename_file`（`sample.txt` → `renamed.txt` 改名）
  9. `read_renamed`（`renamed.txt` 読取・更新後内容一致＋旧 `sample.txt` 不在確認）
  10. `delete_file`（`renamed.txt` 削除）
  11. `rmdir`（`ts5250_ifs_live` 削除＋不在確認）
  12. `file_closed`（`IfsClient::close()`）

## 2. `scripts/hostserver-ifs-live.py`
- `hostserver_verification.py`・`hostserver_program/contract.py`（`decode_document`）・`STEP_FAILURES` を再利用し、Linux / Windows 双方で連続 2 ラウンド検証と厳格契約検査を行う（AC2, AC3, AC4）。
