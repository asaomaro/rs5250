# Design: Linux実OS日本語IMEによるDBCS入力・確定・取消検証（T5.ime-linux）

## 0. 依拠する既存の事実と対象 AC

- 現行 `target/debug/ts5250-desktop` は `--web-root ui/dist --state-dir <tmp> --smoke-test` で既存 Vue UI（`ui/dist/`, `ScreenGrid.vue`）を WebKitGTK 4.1 内に表示し、stdout に `{"event":"server-ready","url":"http://127.0.0.1:<port>/"}` を出力する。
- 現行 `ui/src/components/ScreenGrid.vue` は DBCS-Open（`O`）欄（`FCW 0x82 0x80`）・行跨ぎ DBCS 欄・IME 合成確定／取消・選択置換・挿入／上書きモード切替・変換中 Enter/Esc 非誤送信を実装しており、`ui/dist/` にビルド済み。
- 実測により、`DISPLAY=:98 GDK_BACKEND=x11 GTK_IM_MODULE=fcitx XMODIFIERS=@im=fcitx dbus-run-session` 配下で `fcitx5`（`mozc`）を起動し `fcitx5-remote -o` で有効化すると、WebKitGTK 4.1 内で X11/Xtst 実打鍵により実日本語 IME（`compositionstart`/`compositionupdate`/`compositionend`, `keyCode=229`）が動作することを確認済み。
- glibc `iconv -f UTF-8 -t IBM939` による一次確認済み CCSID 939 バイト列: `あ=44 81`, `い=44 82`, `う=44 83`, `え=44 84`, `お=44 85`, `か=44 86`（`あいう = 0e 44 81 44 82 44 83 0f`, `えおかう = 0e 44 84 44 85 44 86 44 83 0f`）。
- 対象要件（`requirements.md`）:
  - AC1: Node 非依存 PATH の `ts5250-desktop --web-root ui/dist` と実 OS IME（`fcitx5` + `mozc`）で DBCS-Open 欄へ実打鍵 IME 変換確定できる。
  - AC2: 変換中の `Return`（確定）および `Escape`（変換取消）がホストへ AID / Reset として誤送信されず、取消後は欄内容が変化しない。
  - AC3: 行跨ぎ DBCS-Open 欄へ IME 確定入力でき、最終 Enter で CCSID 939 SO/SI DBCS 電文がホストへ到達する。
  - AC4: 上書き入力・挿入モード（`Insert` 切替）での挿入入力・選択範囲（`Shift+Right` 等）の IME 確定による選択置換を行い、各編集結果が最終 Enter でホストへ到達する。
  - AC5: `scripts/ime-linux-smoke.py` が連続 2 ラウンド合格し、全体 `aidev smoke`（既存の `.aidev/config.yml` 19 項目、変更なし）が通過する。

## 1. 検証スクリプト設計（`scripts/ime-linux-smoke.py`）

- 実行環境（前提: 既存の `Xvfb :98` を利用。`--rounds 2` ではラウンドごとに一時 `state_dir`・合成ホスト・`ts5250-desktop` を新規起動・終了して独立検証する）:
  - `DISPLAY=:98`、`GDK_BACKEND=x11`、`GTK_IM_MODULE=fcitx`、`XMODIFIERS=@im=fcitx`、独立 `dbus-run-session` 内で `fcitx5 -d --disable=wayland,waylandim` を起動する（子プロセス `ts5250-desktop` へ渡す `PATH` は `/no-node-runtime` とし Node.js 非依存を強制）。
- 合成 CCSID 939 TN5250 ホスト（ループバック TCP）:
  - Telnet 交渉後に WTD（Clear + WTD）＋ Read MDT（`0x04 0x52 0x00 0x00`）を送信し、以降クライアントから受信するすべての電文（AID / 応答等）を `aid_q` キューへ積む。
  - 画面上の 2 つの DBCS-Open（`FCW 0x82 0x80`）入力欄:
    - **欄 0（行跨ぎ DBCS-Open 欄）**: `SBA(3, 75)` `SF FFW=0x4000 FCW=0x8280 Attr=0x20 Len=14`（行 3 桁 76–80 の 5 バイト＋行 4 桁 1–9 の 9 バイト、合計 14 バイト＝SO/SI 込みで全角最大 6 文字）。初期位置 `IC(3, 76)`。
    - **欄 1（単一行 DBCS-Open 欄）**: `SBA(6, 10)` `SF FFW=0x4000 FCW=0x8280 Attr=0x20 Len=16`（行 6 桁 11–26、16 バイト）。初期値として `SO (0x0E) + "あいう" (44 81 44 82 44 83) + SI (0x0F)` を設定。
- 操作シナリオ（すべて実 X11/Xtst 打鍵＋`fcitx5-remote` で駆動）:
  1. `GET /api/settings` で現行 `version` を取得し、`PUT /api/settings`（`systems: [{id: "sys1", endpoint: {host: "127.0.0.1", port: host_port, security: "plaintext"}}], sessions: [{id: "disp1", label: "IME939", system: "sys1", kind: "display", ccsid: 939, device: null}]`）で保存済みセッションを登録する。続いて `POST /api/terminals`（`{"session": "disp1"}`）で端末を起動して `GET /api/terminals/{handle}` が `state == "open"` かつ `view != null` になるまで待機し、既存 Vue 画面（`ui/dist/`）が自動的にオープン済みセッションを表示・フォーカスするまで待つ（または画面のリロード／接続ボタン押下で表示する）。
  2. `XSetInputFocus` で `ts5250-desktop` ウィンドウへフォーカスを与え、欄 0 の描画座標をクリックしてフォーカスを確定した後、`fcitx5-remote -o` で `mozc` を有効化し `fcitx5-remote -n == "mozc"` を確認する。
  3. **行跨ぎ DBCS 確定＆変換取消（AC1, AC2, AC3）**:
     - 欄 0（行 3 桁 76〜行 4 桁 9）で `"aiu"` → `Return`（IME 確定 → `"あいう"`、行 3→行 4 境界を跨ぐ）。直後に `aid_q.empty()` を確認（変換確定 `Return` がホストへ Enter AID 誤送信されないこと）。
     - 続けて `"ka"` → `Escape`（IME 変換取消）。直後に `aid_q.empty()` を確認（変換取消 `Escape` がホストへ誤送信されないこと。欄 0 に `"か"` が混入せず `"あいう"` のまま保たれることはステップ 5 の最終受信電文でバイト検証する）。
  4. **上書き・挿入・選択置換（AC4, AC2）**:
     - `fcitx5-remote -c` で一時的に IME をオフにし `Tab` で欄 1（初期値 `"あいう"`）の先頭へ移動する。
     - `fcitx5-remote -o` で `mozc` を有効化し、**上書きモード**（既定）で `"e"` → `Return`（先頭 `"あ"` を `"え"` で上書き → `"えいう"`）。直後に `aid_q.empty()` を確認。
     - `fcitx5-remote -c` → `Insert` キーで**挿入モード**へ切替 → `fcitx5-remote -o` → `"o"` → `Return`（2 文字目位置へ `"お"` を挿入 → `"えおいう"`）。直後に `aid_q.empty()` を確認。
     - `fcitx5-remote -c` → `Insert` キーで上書きへ戻し、`Shift+Right` で `"い"` を選択 → `fcitx5-remote -o` → `"ka"` → `Return`（**選択置換** → `"えおかう"`）。直後に `aid_q.empty()` を確認。
  5. **最終 Enter 送信＆CCSID 939 バイナリ検証（AC3, AC4）**:
     - `fcitx5-remote -c` で IME をオフにし、素の `Return` を打鍵する。
     - 合成 TN5250 ホストが受信した電文に Enter AID（`0xF1`）、欄 0 の `0e 44 81 44 82 44 83 0f`（`"あいう"`、取消した `"か"` `44 86` を含まない）、および欄 1 の `0e 44 84 44 85 44 86 44 83 0f`（`"えおかう"`）が含まれることをバイト単位で検証する。
     - `SIGTERM` で `ts5250-desktop` を正常終了（exit 0）させる。
  - なお、実測で既存 `ScreenGrid.vue` に IME 上の不具合が見つかった場合は最小修正して `ui/build.ts` で `ui/dist/` を再ビルドし、原因と修正を `decisions.md` へ記録する。

## 2. 検証計画

- `DISPLAY=:98 python3 scripts/ime-linux-smoke.py --rounds 2` を実行し、2 ラウンド連続合格を確認する。
- `DISPLAY=:98 aidev smoke` を実行し、全項目通過（exit 0）を確認する。

## 3. AC トレーサビリティ

- AC1 → §1 独立 `fcitx5`+`mozc` + Node 非依存 `ts5250-desktop --web-root ui/dist` + X11/Xtst 実打鍵
- AC2 → §1 ステップ 3・4 の各確定 `Return` / 取消 `Escape` 直後の `aid_q.empty()` とステップ 5 の取消分非混入確認
- AC3 → §1 ステップ 3・5 の行跨ぎ DBCS 欄（行 3 桁 76〜行 4 桁 9）への確定入力と CCSID 939 SO/SI バイナリ検証
- AC4 → §1 ステップ 4・5 の上書き（`"え"`）・挿入（`"お"`）・選択置換（`Shift+Right` + `"か"`）と CCSID 939 バイナリ検証
- AC5 → §2 `--rounds 2` 連続合格＋`DISPLAY=:98 aidev smoke` 通過
