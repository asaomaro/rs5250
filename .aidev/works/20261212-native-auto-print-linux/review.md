# Review — `20261212-native-auto-print-linux`

## タスク点検ログ
- T1 round 1 (`CHECK: ok`, 2 nits, all resolved): `os_print.rs` の Linux 専用インポート/定数/`TempFileGuard`/`OsPrintError` バリアントに `#[cfg(target_os = "linux")]` を付与し、`printer/mod.rs` の `read_reports` に `CancelOnDrop(Option<Arc<AtomicBool>>)` を追加して Future 外部 Drop/abort 時も確実に `auto_cancelled` を立てるようにした。
- cross round 1 (`CHECK: ok`, 0 findings): T1 と T2 のタスク間契約・状態遷移・検証妥当性に不備なし。`PrinterPolicy::auto_print_printer` に `skip_serializing_if = "Option::is_none"` を追加し既存 `server.rs` 試験との JSON 互換を確認。

## 独立最終レビュー
- 判定: **APPROVED**（MUST: 0 / SHOULD: 0 / NIT: 2）
- 対象 HEAD: `0685ad40f0fb1530890afd557b61fbe4bd431c3e`
- 要約:
  - AC1〜AC4 の全項目（共有スコープ限定・管理者/ローカル 200 vs 一般ユーザー 403・不正名 400・個人スコープ非継承、SCS PDF / HPT raw の `lp` 自動出力と `Cleared` 非適用、非ゼロ終了・タイムアウト・切断取消・`lp` 不在・`auto_pdf` 併用片側失敗での fail-closed と子プロセス回収・一時ファイルゼロ残留・実パス/stderr 非露出）の実装・結合検証証跡が整合していることを確認。
  - NIT 2 件（`design.md` 1 節の既存 API パス表記、`create_secure_temp` 連番名へのランダム suffix 余地）はいずれも受入阻害なし。
