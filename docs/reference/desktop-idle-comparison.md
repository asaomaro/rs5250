# Linux空ランチャーの予備メモリ比較

2026-11-14。既存VueとNodeサーバーを残した外枠比較。Tauriの採用判定やRustサーバーの効果ではない。

## リリースビルドでの結果

| 外枠＋同じNodeサーバー | 総PSS（MiB、各回の観測中央値） | 直接ツリーのプロセス数 |
|---|---:|---:|
| Electron 32.3.3、1回目 | 412.37 | 8 |
| Tauri 2.12.5 release、1回目 | 628.41 | 4 |
| Tauri 2.12.5 release、2回目 | 620.30 | 4 |
| Electron 32.3.3、2回目 | 413.21 | 8 |

各方式2回の中央値はElectron **412.79 MiB**、Tauri **624.35 MiB**。この条件ではTauriが **211.56 MiB、51.25%大きい**。プロセス数だけではメモリ総量を判断できない。共有ページを重複加算するRSS総和とは分け、ここでは全対象プロセスのPSSを合計した。

先行した開発ビルドでも、Electron 412.34〜412.42 MiBに対しTauri 625.42〜640.59 MiBだった。開発ビルドだけの差とは確認できなかった。

根拠は [計測要約JSON](desktop-idle-comparison.json)。各回の最後のプロセス別値、load average、バイナリ／生データのSHA256を含む。生の時系列はローカルの `artifacts/idle-comparison.json` と `artifacts/idle-comparison-release.json` に保存した。全回でPSSの欠測はなく、観測中の対象プロセスは同じPID・生成時刻で安定していた。

## 条件と限界

- Ubuntu 24.04 x86_64、WebKitGTK 2.52.6、GTK 3.24.41、Node.js v26.13.1
- 移行元コミット `c4b69ea4dd84aedf6a016b81a8656806d6867157` の同じビルド済みVue／Nodeを利用
- Electronは元のlockfileと同じ32.3.3。公式release ZIPのSHA256を公開SHASUMS256と照合した（`0e1f1540492e48e3b8805f87c5096c3b99995c4c1b581ee57e9c836538bae813`）
- Tauriは `cargo build --release -p ts5250-desktop`、標準release opt-level=3/debug=0。Cargo.lockで依存を固定
- 両方1100×760のウィンドウで、Vueの `.launcher` が描画されてから3秒待機し、その後約10秒を0.25秒間隔で測定
- Electron→Tauri→Tauri→Electronの順。計測中にビルド・テスト・アーカイブ展開は実行していない
- DISPLAYとWaylandの両環境がある通常のデスクトップで実行。描画バックエンドの選択は固定していない
- どちらも新しい一時データを使い、既存の利用者設定・秘密を複写していない。Electronはpublicなmain/preload/server distとiconだけを一時配置し、他の公開依存とWeb UIを参照した
- 元Electronの通常起動は新規master keyを生成し、比較用Rust起動は生成しないという差が残る。初期化経路を含む比較であり、ブラウザーエンジン単独の差とはしない
- 対象はGUI本体と直接の子孫ツリー。共有portal／D-Bus／compositorや外部GPUメモリは含めない
- **ホスト未接続、起動直後の空画面のみ**。長時間待機・GC後・画面更新・OS IME・印刷・実機接続・他OSは未測定。起動時間は各2例で、p95の根拠としては使わない

## 判断

このLinux条件では、designの暫定「PSSを10%以上削減」の基準を満たしていない。**軽量化の根拠としてTauriを採用することは保留**する。WindowsのWebView2等へこの結果を一般化しない。Rustサーバーへの移植による削減量も未測定。

**その後の決定**: ユーザーがNode.js排除を優先し、メモリの結果に関わらずTauriを採用すると明示した。このため上記の採用保留を撤回する（移行work decisions D14）。測定値・未測定範囲は変更しない。

T4の動作確認と、T6の採否判断は別。外枠の試作は維持し、実機・操作・長時間運転の検証と、必要に応じた原因調査の入力とする。

## 再実行

検証済みのElectron実行ファイルを指定する。既存の接続データは不要。

```sh
cargo build --release -p ts5250-desktop
python3 scripts/compare-idle.py --electron /path/to/electron --tauri target/release/ts5250-desktop --output artifacts/idle-comparison-release.json
```

計測器の欠測・CPUのプロセス出入り・PID再利用・異常終了・孤児回収は7件の試験で検証した。終了コード検査、子孫回収、専用process groupの回収を各々外す変異でも対象試験が失敗し、復元後に合格することを確認した。
