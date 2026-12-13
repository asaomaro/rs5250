# Tasks: Linux実OS日本語IMEによるDBCS入力・確定・取消検証（T5.ime-linux）

- [x] T1: `scripts/ime-linux-smoke.py` を作成し、`Xvfb :98`＋独立 `fcitx5`/`mozc`＋Node 非依存 `ts5250-desktop --web-root ui/dist`＋合成 CCSID 939 TN5250 ホストで行跨ぎ DBCS・IME 確定／取消（Enter/Esc 非誤送信）・上書き・挿入・選択置換・CCSID 939 SO/SI 電文送信を連続 2 ラウンド検証する（不具合があれば既存 Vue `ScreenGrid.vue` を最小修正）
      対象: `scripts/ime-linux-smoke.py`, `ui/src/components/ScreenGrid.vue`, `ui/dist/`
      壊れ得る操作: 既存 Vue 端末画面の IME 入力・DBCS 編集
      確認: `DISPLAY=:98 python3 scripts/ime-linux-smoke.py --rounds 2`、`DISPLAY=:98 aidev smoke`
      AC: AC1, AC2, AC3, AC4, AC5
