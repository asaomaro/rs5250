# 要件定義: PUB400 実機での TN5250 拡張画面・プリンター検証

## 背景
- 2026-12-18 のユーザー指示「実IBMiは、pub400を使ってください」に基づき、移行進捗台帳で未受入のまま残っている `T10.live-host-linux` / `T10.live-host-windows`（「専用DSMの拡張画面・保存復帰と専用プリンターの帳票受信・返信・関連付けを実機で確認する」）について、実際の PUB400 ホストに対する実測証跡を取得する必要がある。
- `.env.verify`（`VERIFY_TARGET=PUB400`, `VERIFY_TLS=false`）に従い、秘密ファイル（`.env.pub400-verification.local` 等）は直接読まず、実行プロセスへ環境変数として渡す。

## ゴール（達成すべき状態）
- `crates/server/examples/display_session_probe.rs` と `scripts/tn5250-session-live.py` に PUB400 向けの拡張 5250 表示（`DisplayProfile::Enhanced`）および 5250 プリンター／関連付け（`IBM-3812-1` / `IBMASSOCPRT`）の実機検証シナリオが統合され、Linux・Windows ネイティブ双方で秘密非漏洩の固定 JSON レシートによる実測結果が得られている状態。
- 実測結果と独立最終レビューに基づき、進捗台帳（`T10.live-host-linux` / `T10.live-host-windows`）および参照文書が過大主張なく誠実に同期され、台帳整合検査と既存 smoke が通過している状態。

## 受け入れ基準（AC）

- [ ] AC1: PUB400 拡張 5250 表示・保存復帰の実機検証
  - 既存の `crates/server/examples/display_session_probe.rs` および `scripts/tn5250-session-live.py` を拡張し、`DisplayProfile::Enhanced`（`D9/70` 拡張能力申告）で PUB400 へ `seeded_signon` 接続できること。
  - 認証後の標準 IBM i 画面操作（例: F1 ヘルプ / F4 プロンプト・コマンド入力・F3/F12 復帰・`SIGNOFF`）を通じ、PUB400 が実際に送信する拡張 5250 構造（窓・選択欄・スクロールバー・保存/復帰等）の有無と正常処理を固定分類 JSON レシートで観測・検証できること。

- [ ] AC2: PUB400 5250 プリンター・関連付けの実機検証
  - AC1 と同じ `crates/server/examples/display_session_probe.rs` および `scripts/tn5250-session-live.py` へ、5250 プリンター（`IBM-3812-1`）および表示関連付け（`IBMASSOCPRT`）の実機検証シナリオを統合すること。
  - PUB400 が仮想プリンター装置を割り当てた場合、認証ユーザー自身の無害な読み取り出力（例: 自身のジョブ出力 `DSPJOB OUTPUT(*PRINT)` 等、他者資産へ影響しない範囲）を用いて、帳票受信・SCS 復号・`PrinterDecision::Written`（`NO_ERROR`）返信・関連付け表示・正常切断を確認すること。
  - PUB400 のホスト側ポリシーで仮想プリンター割り当てや印刷経路が拒否・制限される場合は、推測や合成結果で補完せず、実測された固定エラー分類をそのまま記録すること。

- [ ] AC3: Linux / Windows 両 OS 実測・安全境界・非退行
  - Linux ネイティブおよび Windows ネイティブ（Windows ビルド済み `display_session_probe.exe` と Windows ネイティブ Python）の双方で PUB400 実機検証を実行し、既存 `--self-check`・`scripts/tests/test_tn5250_session_live.py`・Linux `aidev smoke` の非退行を確認すること。
  - 接続先ホスト名・ユーザー名・パスワード・装置名・実機画面本文・秘密値を stdout/stderr・証跡・追跡対象へ一切出力・記録しないこと。

- [ ] AC4: 進捗台帳と参照文書の誠実な更新
  - PUB400 実測と独立最終レビューの結果に基づき、`docs/migration/progress.json` / `progress.md` および `docs/reference/t10-codebase-comparison.md` を更新すること。
  - `T10.live-host-linux` と `T10.live-host-windows` はそれぞれ OS 単位で判定し、対象 OS で受入条件（拡張画面・保存復帰・プリンター帳票受信/返信/関連付け）が実測成立した場合は `accepted` へ更新する。PUB400 のホスト制約等により一部が未成立の OS 経路は過大主張せず `remaining`（`unverified`）のまま実測範囲と制約を明記すること。
  - `python3 scripts/migration-progress.py --check` および `python3 -I scripts/tests/test_migration_progress.py` を通過すること。

## スコープ外
- macOS 実機 GUI/IME/印刷（`T5.macos-scope` は別経路・対象外）。
- PUB400 上での他ユーザー資産への操作・永続オブジェクト作成・スプール削除等の破壊的操作。
- 新規の汎用検証基盤や Node.js 依存の追加。
