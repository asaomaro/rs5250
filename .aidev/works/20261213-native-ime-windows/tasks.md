# Tasks: Windows実OS日本語IMEによるDBCS入力・確定・取消検証（T5.ime-windows）

- [x] T1: `scripts/ime-windows-smoke.py` を作成し、Windows 11 実 OS 日本語 IME（`HKL 0x4110411`, `ImmIsIME == 1`, `ImmGetDefaultIMEWnd`/`WM_IME_CONTROL`）＋Win32 `SendInput`＋Node.js 非依存 PATH の未改造 `ts5250-desktop.exe --web-root ui/dist`＋合成 CCSID 939 TN5250 ホストで、行跨ぎ DBCS 確定・変換取消（Enter/Esc 非誤送信）・上書き・挿入・選択置換・CCSID 939 SO/SI 電文到達・`CTRL_BREAK_EVENT` exit 0 を連続 2 ラウンド検証する（Windows 固有不具合があれば既存 Vue `ScreenGrid.vue` を最小修正し Linux 回帰確認も実施）
      対象: `scripts/ime-windows-smoke.py`
      壊れ得る操作: なし（新規検証スクリプト）
      確認: `powershell.exe ... C:\Windows\py.exe -3 -I scripts/ime-windows-smoke.py --rounds 2`、`DISPLAY=:98 aidev smoke`
      AC: AC1, AC2, AC3, AC4, AC5
