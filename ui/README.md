# 既存Vueの再利用ソース

元のApp・LauncherPane・EmulatorPane・ScreenGrid・各store・スタイルを直接再利用する開発用UIです。出所は[provenance.json](provenance.json)。`src/`と必要な`browser/` helperは移行元の固定HEADからコピーし、Node版サーバーの実装は含めていません。`types/`は元の作業環境にある生成済み型の固定snapshotで、固定HEADからの再生成は未検証です。native結線に合わせて内部表示型へ整理します。

公式Vueコンパイラ・Vite・vue-tscをBunで実行します。Bun 1.4.5と依存lockを使います。開発ツールは製品へ同梱せず、Node.js実行ファイルをビルド・起動に使いません。

```sh
cd ui
bun install --frozen-lockfile --ignore-scripts
bun build.ts
# 型検査だけを行う場合
bun typecheck.ts --noEmit -p tsconfig.json
```

`build.ts`は型検査が成功した後だけVite buildを実行します。両ツールを同じBun実行ファイルで直接起動し、子のPATHからNodeを除外します。`dist/`は配信用の生成物でGitには入れません。Linux/Windowsで同じ入口を使いますが、現在の確認済み環境はLinuxのみです。

型検査には`typecheck.ts`を使います。固定版BunのCommonJS読み込みでは、`vue-tsc`の`fs.readFileSync`フックが適用されず、通常のCLI入口だけではVueファイルが検査されませんでした。公式Volarの`transformTscContent`を事前適用した一時入口をTypeScriptの標準ライブラリと同じディレクトリへ作り、公式`vue-tsc.run`で検査します。親プロセスが終了結果を検査し一時入口を削除します。独自のVueコンパイラ・型検査器は作っていません。scriptとtemplate双方へ型エラーを入れる負対照で検出を確認しています。

保存された5250（通常SBCS・満杯直後終了・DBCS O/E/J/G・継続欄・Unicode・wordwrap・Reset/SysReq・ENPTUI表示/選択）・TN3270・VT・5250プリンター（SCSプレビュー/ファイル取得/明示EOJ判断）・認証・基本設定CRUD、およびホストサービス5ペイン（ホスト一覧：ジョブ/オブジェクト/ユーザー、SQL、IFS一覧/プレビュー、スプール一覧/本文、CLコマンド直接実行）をnative APIへ結線済みです。Linux実WebViewの合成ホストでは2利用者のログイン・設定フォームからの新規セッション作成・単一AID・非表示保持・Field Exit右ゼロ寄せ・切断・ログアウトを確認しました。Windows・OS IME・実機・外観のピクセル比較・HPT WebView結合・監視/マクロは未確認です。未結線の設定や機能は選択を抑止または明示拒否し、旧WS・APIへfallbackしません。既存Rust製品の通常配信先`web/`はまだ切り替えていません。

旧設定や旧ブラウザー保存の移行処理を製品へ持ち込まず、現行API・認可・秘密・版付き入力へ接続します。UIを別のCanvas/画面で作り直す方針には戻しません。
