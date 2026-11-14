# 仕様: 互換境界を保つRust移行とWebView比較

> 方針更新（2026-11-14、D14）: Tauri採用とNode.js排除はユーザー指示で確定。旧Nodeサイドカーと採否ゲートの記述は比較時の履歴であり、メモリ結果で後続移植を停止する判断は撤回した。Rustサーバー優先の現在作業は `20261114-native-server-foundation`。


## 概要

移行全体を、比較基盤→WebView候補評価→配布・データ移行→GUI非依存Rustサーバーへの段階移植として進める。Nodeを残す比較段階と、サーバーを移植した段階の効果は混ぜない。本書は最初の実装可能な境界と全体の到達条件を定める。ACS原典・実機・各OSの確認が必要な領域は、その前提を満たすまで実装／完了を主張しない。

## 設計方針

1. 最初のRust資産はGUI非依存のNode sidecar管理ライブラリとCLI。既存Nodeを所有するRustプロセスを明確にし、Tauri外枠からも同じライブラリを使う
2. WebView候補はTauri 2。比較段階ではNode自身が配信する `http://127.0.0.1:<port>/` を開き、Vue・編集ロジック・HTTP/WS/Beaconを変更しない。remote capabilityと任意shellをUIへ公開しない
3. 比較データは新規の専用ディレクトリへ隔離する。既存設定を自動で取り込まない。通常利用へ昇格する時にのみ移行機能を設ける
4. RustコアはGUIへ依存させない。将来のRustサーバーも独立実行できる形を維持し、MCP stdioをTauri内に閉じ込めない
5. TS公開ライブラリとTS共有編集層を残す。移行対象はwire実装から段階的に差し替え、TSライブラリAPIの撤去は別の互換判断にする

## 対象範囲

最初に追加するもの:

- Cargo workspace、固定Rust toolchain、`crates/desktop-runtime`（GUI非依存のsidecar所有）、`crates/desktop-probe`（検証用CLI）
- `scripts/node-sidecar.mjs`（移行元mainへの薄い起動口と親死活監視のみ）
- `scripts/smoke.py`、起動・終了・異常系の統合テスト、一時データと生ログのignore設定
- 現行機能の一覧、計測シナリオ、OS別操作表、ブロッカーの記録

その後の追加対象:

- `crates/desktop` のTauri外枠、native engine上の操作検証とプロセス全体計測
- 移行用データ管理、言語非依存の契約、Rustのbase/ebcdic/scs/hostserver/tn5250/tn3270/vt/server相当の層
- 独立サーバーと各クライアント、各OSの配布と起動検証

## 依拠する既存の事実

- F1〜F4: パッケージと提供形態の境界、TSの公開型／編集純関数の共有 — `research.md`、`docs/reference/migration-inventory.json`
- F5〜F6: 同一originと既存HTTP入口 — 移行元 `electron/main.cjs` のstartServer、`packages/web-ui/src/ws-client.ts:20`
- Node mainは `main(argv: string[])` を公開し、`--http 0` を数値0として渡せる。listen完了ログは実際のportをJSONで記す — 移行元 `packages/server/src/main.ts` のparseArgs/main/serve callback。0指定での実動作は本実装のsmokeで検証する
- healthは `{status:"ok", sessions:number}`、versionはname/version — 移行元 `packages/server/src/app.ts:140`
- F7〜F10: 保存・暗号・終了の契約 — `research.md` の根拠ファイル
- 現リポジトリにはRust製品実装が無い — 調査開始時の `git status` とディレクトリ確認。Rustツールチェーンのみ導入済み。GTK/WebKitの開発パッケージは未導入

## インターフェース / データ構造

### 比較基盤CLI

```text
ts5250-desktop-probe --source-root <既存TS版のルート>
  --data-dir <まだ存在しない専用ディレクトリ>
  [--node <実行ファイル>] [--startup-timeout-ms <100..120000>]
  [--exit-after-ready]
```

- 全パスはOSのパス型で扱い、shellコマンド文字列へ連結しない。sourceはcanonicalizeしてmain.jsとWeb UIの存在を確認する
- `data-dir` は必須で、既存なら拒否する。新規作成時Unixでは0700、生成ファイルは0600。既存利用者設定へ書き込まない
- 公開する起動結果はstdoutのJSON1行: `{ "event":"ready", "url":"http://127.0.0.1:<port>/", "pid":<owned child> }`。診断はstderr。子ログは専用data-dirのprivateファイル
- データ初期値は空の `profiles.json`、connections/macrosは明示パス。master keyを生成せず、既存の.envも渡さない

### ライブラリ境界

```text
LaunchOptions { source_root, data_dir, node, bootstrap_path, startup_timeout }
RunningServer::start(options) -> Result<RunningServer, LaunchError>
RunningServer::{url(), pid(), try_wait(), shutdown()}
```

実際のRust公開型名はこの責務を保って実装時に調整可能。起動した子をRAIIで所有し、失敗経路と通常終了でreapする。エラーは分類と安全なメッセージにし、生ログの内容を標準出力や例外へ複写しない。

### 起動ハンドシェイク

- Nodeは `--http 0 --host 127.0.0.1` でOSにbindさせる。空きポートを閉じて取り直す探索をしない
- Rustは自分の子のprivate stderrに出たlisten完了のJSONレコードを待ち、portを取得する。移行元mainのログ形式への依存はここだけに限定し、統合テストで検知する
- その子が存命であることを確認し、取得したportのhealth JSONとWeb UI取得を検証してからreadyを出す
- 起動ログの読み込み量・HTTP応答量・各I/O時間・起動全体に上限を設ける。起動ログ中の任意の `port` キーだけでは採用せず、既知のlisten完了メッセージと対応付ける

### 親死活監視

RustはNodeのstdinパイプを保持する。bootstrapはstdinを入力コマンドとして使わず、EOF／エラーで自分へSIGTERMを送り既存mainの終了処理を呼ぶ。Rustの異常死でもOSがパイプを閉じることを統合テストで検証する。NodeがRustの親PIDを定期ポーリングする方式はPID再利用の問題があるため採らない。

## 振る舞いの詳細

| 状況 | 比較基盤の扱い | 製品化で追加する確認 |
|---|---|---|
| 正常起動 | 隔離データ→子起動→自分の子のlisten確認→HTTP確認→ready | ランチャー表示とホスト接続 |
| 起動失敗／タイムアウト | 子を止めてwait、終了コード非0。残したprivateログの場所を案内 | GUIの起動エラー画面 |
| Ctrl+C／SIGTERM | UnixはNodeへSIGTERM、期限後kill、wait | 接続中ジョブ・DB・プリンターの終了順序 |
| Rustのクラッシュ | パイプEOFでNode終了 | GUI実体のクラッシュと復旧 |
| 子の異常終了 | Rustも非0で終了し、待機を続けない | GUIへ状態表示し利用者の再起動を待つ |
| データdirが既存 | 中身を読まず拒否 | 別途設計する製品用保存先とロック |
| 最後のwindowを閉じる／二重起動 | GUI未導入段階では対象外 | macOSの再activateを含めOS別に既存操作との互換を検証 |

初期CLIは接続先自動読込みをしない比較用であり、通常利用できる製品版とは表示・文書で区別する。

## 計測と採用条件

- シナリオ: 空ランチャー、固定テスト画面、ホスト1接続の待機、代表打鍵／画面更新、プリンター／保存、長時間待機。後半は実機とGUI環境が揃ってから測る
- 全プロセスツリーを採取し、LinuxはPSSとRSSを別々に記録する。共有・再利用プロセスの帰属方法を併記し、他OSの指標をLinux PSSと無条件に同一視しない
- 同一OS・同一Node／Vue・同一画面・同一条件で交互に複数回。ビルド中の値は採用しない
- 暫定の採用基準: 操作互換の必須項目は全て合格、同条件で代表シナリオの総PSS中央値を現Electronから10%以上削減、起動と操作応答のp95は現行比110%以内、待機CPUは現行から1コア換算+0.2ポイント以内。これは目標値であり観測事実ではない。サンプル不足なら判定保留とする
- 初期CLIだけの値をTauri候補の値にしない。閾値変更は根拠をdecisionsへ追記し、過去の値を書き換えない

## データ移行とサーバー移植の方針

- 利用者データは明示的な移行操作のみで取り込む。元を残し、書き先を準備・検証してから切り替える。暗号鍵と暗号文を対で扱い、ログやAPIへ値を返さない
- 旧originのlocalStorageは、旧版側での明示的exportか読み取り可能な移行経路を検証してから設計を確定する。OS固有DBを根拠なく解析・上書きしない
- Node／Rustの契約検証は合成fixtureから開始し、画面・WS省略値・認可・暗号の往復を比較する。実機traceは秘密を除いた取り扱い基準が整うまで追跡対象にしない
- Rustの各プロトコル移植はその機能の原典確認と実測の前提が揃ってから行う。ACSと実機が無いまま、5250の挙動をTSコードだけから確定しない
- GUI非依存の新サーバーとwire互換を段階的に検証し、TS library利用の互換層は残す

## ドメイン固有の考慮

5250の編集規則・DBCS・IME・AIDは互換性の中心であり、外枠の都合で変えない。設定とAPIは認証／所有／信頼設定の境界を維持する。MCP stdoutのプロトコル専用を守る。独占物の表現をコードへ転用しない。

## エラー処理 / 異常系

source未ビルド、Node不足、既存data-dir、bootstrap不在、起動ログ不正、bind／child失敗、HTTP不正、タイムアウトを区別する。health確認失敗で別プロセスへ接続し直すfallbackはしない。各失敗で自分の子だけを止める。ユーザー向けメッセージは日本語・句点なし。

## 受け入れ基準との対応

- AC1: 入力は移行元manifestと公開入口。`migration-inventory.json` とresearchの索引を使い、各領域の段階移行先をarchitecture/tasksへ対応付ける
- AC2: 入力は同条件のElectron／WebView実行。上記シナリオと暫定閾値で採否を記録する。未測定なら保留
- AC3: 入力は承認対象OSの配布物とホスト。CLI基盤からGUI・インストーラーへ段階化し、OS別チェック表で判定する
- AC4: 入力は明示指定の旧ファイルと旧storage export。新規保存先で検証して元を残す。初期比較では取り込まない
- AC5: 入力は所有する子PIDとGUI/OSイベント。上記状態表から親子クラッシュ、window閉鎖、二重起動を個別に検証する
- AC6: 入力はPrinterPane等の既存機能と合成帳票／ファイル。各native engineの保存／印刷／取消を実測する
- AC7: 入力はws-messages、API登録、MCPツール、HLLAPIの既存契約。合成fixtureと両実装の応答で省略・型・認可を比較する
- AC8: 入力は合成ユーザー3パターンと各設定API。サーバー境界のテストを移植し、GUIのcapabilityを必要範囲に限定する
- AC9: 入力は全関連プロセスの反復計測と長時間運転。単体CLI／空画面／接続中を区別し、採用判定へ使う
- AC10: 入力はTS純関数と既存編集fixture。TS共有を保ち、置換する場合は両クライアントで同じfixtureを比較する
- AC11: 入力はACS原典と実機の複数経路測定。各移植判断に根拠を残し、前提未充足なら移植タスクを止める
- AC-I1: 入力は起動・接続・切断・windowイベント。CLI段階からGUIの状態表へ拡張し、対象外を合格扱いしない
- AC-I2: 入力はOS IMEと保存／印刷ダイアログ。確定・取消のイベントとホスト送信を確認する
- AC-I3: 入力は既存keybindingsと各OSの実キー。予約キーとの競合を含め接続から切断まで検証する
- AC-I4: 入力は元のinput/caretとダイアログ操作。閉鎖後のfocus/selectionをnative engineで確認する
- AC-I5: 入力は既存編集fixtureと日本語実機画面。OS IME、DBCS、選択置換、ホイール等の操作表を全項目確認する
