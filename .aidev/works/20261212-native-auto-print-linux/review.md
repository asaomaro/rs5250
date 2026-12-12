# Review — `20261212-native-auto-print-linux`

## タスク点検ログ
- T1 round 1 (`CHECK: ok`, 2 nits, all resolved): `os_print.rs` の Linux 専用インポート/定数/`TempFileGuard`/`OsPrintError` バリアントに `#[cfg(target_os = "linux")]` を付与し、`printer/mod.rs` の `read_reports` に `CancelOnDrop(Option<Arc<AtomicBool>>)` を追加して Future 外部 Drop/abort 時も確実に `auto_cancelled` を立てるようにした。
- cross round 1 (`CHECK: ok`, 0 findings): T1 と T2 のタスク間契約・状態遷移・検証妥当性に不備なし。`PrinterPolicy::auto_print_printer` に `skip_serializing_if = "Option::is_none"` を追加し既存 `server.rs` 試験との JSON 互換を確認。
