# Decisions — `20261212-native-lifecycle-windows`

## D1: 既存 Vue.js 資産（`ui/dist`）と Windows 原生シグナル/終了で検証する
- 既定 `--web-root` を `ui/dist` とし、`vue-ready` / `vue-ui (role=guest)` 到達を必須条件とする。
- 通常終了は `CREATE_NEW_PROCESS_GROUP` + `CTRL_BREAK_EVENT`（終了コード 0）、クラッシュ模擬は `process.kill()`（Win32 `TerminateProcess`、非ゼロ終了）で検証する。
