# T10 コードベース比較監査（`../ts5250` 対 `crates/tn5250`・`crates/server`）

- 実施日: 2026-12-14
- 対象経路: `T10.live-host-linux`, `T10.live-host-windows`（「専用DSMの拡張画面・保存復帰と専用プリンターの帳票受信・返信・関連付けを実機で確認する」）
- 前提: 専用 DSM 拡張画面および専用 5250 プリンター実機環境が用意できないため、利用者指示（2026-12-14「実機は用意できないので、ts5250と比較してコードベースでの検証に留める」）に基づき、移行元 `../ts5250` とのコードベース比較と既存自動試験・合成再生プローブの照合結果のみを記録する。実機受入とは区別し、`progress.json` の `status` は `remaining`（`unverified`）のまま保持する。

## 6 領域パリティ比較サマリー

| 領域 | 移行元 (`../ts5250`) | Rust 実装 (`crates/tn5250`, `crates/server`) | 判定 | 主な根拠・差異 |
|---|---|---|---|---|
| 1. DSM 拡張窓 (`D9/51`, `D9/52`, `D9/59`) | `wdsf-parser.ts`, `wtd-applier.ts`, `screen/buffer.ts` | `datastream/window.rs`, `window/paint.rs`, `screen/window.rs`, `saved/window.rs` | **Rust 上位互換** | タイトル/フッター独立保持（移行元は単一 `title` 上書き）、非表示秘匿連携、`D9/52` 制約解除と添字保持、否定応答時先行オーダー保持。`DisplayProfile::Enhanced` に `D9/70` 拡張能力申告実装済み。 |
| 2. グリッド罫線 (`D9/60`, `D9/61`) | `wdsf-parser.ts`, `screen/buffer.ts` (`GuiGridLine.holes`) | `datastream/grid.rs`, `screen/grid.rs`, `saved/grid.rs` | **Rust 刷新** | 物理セル 4 辺モデルへ刷新。隣接セル同一境界辺の独立保持、主構造色/線種継承、異寸復帰時固定辺保持、N5SF v2 往復保存。 |
| 3. 拡張選択欄 (`D9/50`, `D9/58`, 混成 READ) | `wdsf-parser.ts`, `screen/buffer.ts`, `session.ts` | `datastream/selection.rs`, `screen/selection.rs`, `input/gui.rs`, `reply/selection.rs`, `saved/selection.rs` | **Rust 上位互換** | 移行元は付属バー 8B スキップ・AID 送信のみ。Rust は 4 種別＋付属バー、セル描画・非表示秘匿、画面版検証 (`StaleDisplay`)、標準欄＋選択欄のバッファ順混成 READ、N5SF v2 部分復帰再描画まで実装。 |
| 4. 独立・付属スクロールバー (`D9/53`, `D9/5B`) | `wdsf-parser.ts`, `screen/buffer.ts`（解析のみ） | `datastream/scrollbar.rs`, `screen/scrollbar.rs`, `input/gui.rs`, `reply/selection.rs`, `saved/scrollbar.rs` | **Rust 上位互換** | 移行元は解析・スナップショット公開のみ。Rust は縦/横独立バーと付属バー、ホスト位置とつまみ位置分離、クリック/ドラッグ（負の 4B 増分）、親と付属バーの MDT/SBA 分離、N5SF v2 全件/部分復帰を実装。 |
| 5. 画面保存・復帰 (`0x02`/`0x12`, `0x03`/`0x13`) | `save-screen.ts`, `screen/buffer.ts`（ローカル `savedStack`） | `datastream/saved.rs` + `saved/{grid,highlight,mouse,scrollbar,selection,window}.rs` | **Rust 刷新** | 移行元はローカルスタック退避＋部分保存パラメータ無視。Rust は有界バイナリ `N5SF` v2 で全画面・部分領域（不正範囲は ACS 準拠全画面フォールバック）をワイヤ上で完全往復。 |
| 6. 5250 プリンターセッション・表示関連付け | `printer-session.ts`, `associated-printer.ts`, `session-manager.ts` | `crates/tn5250/src/printer/*`, `crates/server/src/printer/*`, `terminal/registry/runner.rs` | **MATCH（Rust 厳格化）** | `NO_ERROR`/`CLEAR_PROCESSED` スティッキー応答、EOJ・`OP_CLEAR`・HPT/SCS・8902 リトライ、`IBMASSOCPRT` 待機・フォールバック・共有参照カウントが一致。Rust は `PrinterOutputPolicy`・トークン付き `submit_decision`・認可ゲート・SCS 途中末尾抑止を追加。 |

## 既存自動検証・合成プローブ証拠
- 拡張画面・保存復帰: `crates/tn5250/tests/{display_window,display_grid,display_saved,display_session,display_field_reply}.rs` および `replay_session_probe --self-check`（`aidev smoke` 内 19 本の一部として常時実行・合格）。
- 5250 プリンター・表示関連付け: `crates/tn5250/tests/{printer_core,printer_job,printer_connection,printer_session}.rs`、`printer_session_probe --self-check`、`crates/server/tests/server.rs`（関連付け待機・共有解放・タイムアウトフォールバック）、`auto_pdf.rs`, `auto_print.rs`, `auto_print_windows.rs`。

## 未確認範囲（実機環境不在による制約）
- 専用 IBM i ホスト上の DSM 実プログラムが発行する拡張画面・部分保存復帰のライブ往復。
- 専用 5250 プリンター装置での実機帳票受信・返信・表示関連付け。
