# Review: 20261213-native-ime-linux (`T5.ime-linux`)

- **独立最終レビュアー**: Independent Final Linux IME Reviewer (`4c8c9113-500c-450c-af3d-6a38eaa83d47`)
- **判定**: `APPROVED`（MUST 0 / SHOULD 0 / NIT 4）
- **点検要点**:
  - `ui/src/components/ScreenGrid.vue`: 既存 Vue UI・編集規則の再発明なし。Linux WebKitGTK 4.1 + `fcitx5-mozc` 固有の 4 箇所（`maxlength` 一時解除/復元、`ev.data` 優先、`composeStarted` フォールバック、`onSelectionChange` `pendingComposeRange`）の最小修正のみで回帰なし。
  - `scripts/ime-linux-smoke.py`: 独立 `dbus-run-session` + `fcitx5-mozc` + X11/Xtst で未改造 `ts5250-desktop --web-root ui/dist`（Node 非依存 PATH）を連続 2 ラウンド検証。行跨ぎ DBCS 確定・変換取消（Enter/Esc 非誤送信）・上書き/挿入/選択置換・CCSID 939 SO/SI バイト列厳密照合・`SIGTERM` exit 0 を確認。
  - NIT 対応: `ScreenGrid.vue` コメント表記と `scripts/ime-linux-smoke.py` の `shlex.quote` を反映済み。
