# Decisions — `20261212-native-auto-print-linux`

- **D1: `PrinterPolicy` への `auto_print_printer` 追加と既存 JSON 互換**
  - 既存の `PrinterPolicy { auto_pdf_directory, auto_print }` に `#[serde(default)] pub auto_print_printer: Option<String>` を追加し、`auto_print == true && auto_print_printer.is_some()` のときに Linux `lp` 自動出力を実行する。既存の `server.rs` / `store.rs` 試験を壊さない。
- **D2: プリンター名検証の単一真実源**
  - `settings::shared::validate_printer_name` を定義し、`PrinterPolicy::validate` と `printer::os_print` の双方から参照することで検証規則の乖離を防ぐ。
- **D3: SCS PDF レンダリングの共有と `TempFileGuard` RAII**
  - `auto_pdf_directory` と `auto_print_printer` を両方設定した SCS 帳票では `render_scs_pdf` を 1 回だけ実行し、両経路へ渡す。一時ファイルは `0600` + `create_new(true)` + `TempFileGuard` で全経路確実に削除する。
- **D4: タイムアウトとテスト用上限の分離**
  - 本番既定タイムアウトは 30 秒（`DEFAULT_PRINT_TIMEOUT`）とし、結合試験でタイムアウト回収経路を現実的な時間で検証できるよう、テストビルド時または内部オプション経由で短いタイムアウトを指定可能にする（本番公開 API にタイムアウト無効化入口は設けない）。
