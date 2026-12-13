# Requirements: Linux実OS日本語IMEによるDBCS入力・確定・取消検証（T5.ime-linux）

## 目的

Linux native 版 `ts5250-desktop`（WebKitGTK 4.1）で既存 Vue UI（`ui/dist/`、`ScreenGrid.vue`）を表示し、実 OS の日本語 IME（`fcitx5` + `mozc`、`GTK_IM_MODULE=fcitx`）および X11/Xtst 実打鍵を用いて、合成 CCSID 939 TN5250 ホストの DBCS 欄（行跨ぎ DBCS 欄を含む）に対する入力確定・変換取消（Enter/Esc の非誤送信）・選択置換・挿入／上書きモード切替、および最終 Enter による CCSID 939 SO/SI DBCS 電文送信を一連の E2E で検証し、`T5.ime-linux`（`1/15`）を受入可能にする。

## スコープ

- 対象経路: `T5.ime-linux`（`linux x86_64`, 重み `1/15`）
- 対象ファイル:
  - `scripts/ime-linux-smoke.py`: 独立 `dbus-run-session` 上の `fcitx5` + `mozc`、`Xvfb :98`、Node.js 非依存 PATH の `target/debug/ts5250-desktop --web-root ui/dist`、合成 CCSID 939 TN5250 ホストを起動し、X11/Xtst 実打鍵で以下を一連検証する E2E スクリプト。
  - （実機 IME 検証で既存 `ui/src/components/ScreenGrid.vue` 等に不具合が見つかった場合のみ最小修正と `ui/dist` 再ビルドを行う。UI の再発明は行わない。）
- 非対象（本 work では変更・主張しない）:
  - Windows OS IME（`T5.ime-windows` で別 work 検証）
  - macOS（`T5.macos-scope`）・実 IBM i ホスト接続
  - 既存 Vue UI（`ui/src/`）の再発明や旧版互換層の追加

## 受け入れ基準

- [ ] AC1: Node.js 非依存 PATH 上の Linux native `ts5250-desktop --web-root ui/dist`（WebKitGTK 4.1）と実 OS 日本語 IME（`fcitx5` + `mozc`、`fcitx5-remote -n == mozc`）を用いて、合成 CCSID 939 TN5250 ホストの DBCS-Open（`O`）欄へ X11/Xtst 実打鍵で日本語 IME 変換確定（`compositionstart` → `compositionend`）を行える。
- [ ] AC2: 変換中の `Return`（確定）および `Escape`（変換取消）がホストへの Enter AID / Reset として誤送信されず（確定・取消の直後に合成ホストへ AID 電文が届かない）、変換取消後は欄の内容が変更されない。
- [ ] AC3: 行を跨ぐ DBCS-Open 欄（例: 行 3 桁 75 から行 4 へ跨ぐ 14 バイト欄）に対して実 OS 日本語 IME で確定入力でき、行跨ぎ境界を含めて最終 Enter でホストへ正しい CCSID 939 SO（`0x0E`）〜SI（`0x0F`）DBCS 電文が送信される。
- [ ] AC4: DBCS-Open 欄で既存文字の上書き入力、挿入モード（`Insert` キー切替）での挿入入力、および選択範囲（`Shift+Left` 等）の IME 確定による選択置換を行い、それぞれの編集結果が最終 Enter で合成ホストへ期待どおりに到達する。
- [ ] AC5: `scripts/ime-linux-smoke.py` が連続 2 ラウンド合格し（Node.js 非依存 PATH、既存 Vue `ui/dist/` 使用）、全体 `aidev smoke` が通過する。
