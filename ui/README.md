# 既存Vueの再利用ソース

元のApp・LauncherPane・EmulatorPane・ScreenGrid・各store・スタイルを直接再利用する開発用UIです。出所は[provenance.json](provenance.json)。`src/`と必要な`browser/` helperは移行元の固定HEADからコピーし、Node版サーバーの実装は含めていません。`types/`は元の作業環境にある生成済み型の固定snapshotで、固定HEADからの再生成は未検証です。native結線に合わせて内部表示型へ整理します。

公式Vueコンパイラ・Vite・vue-tscをBunで実行します。Bun 1.4.5と依存lockを使います。開発ツールは製品へ同梱せず、Node.js実行ファイルをビルド・起動に使いません。

```sh
cd ui
bun install --frozen-lockfile --ignore-scripts
bun build.ts
```

`build.ts`は型検査が成功した後だけVite buildを実行します。両ツールを同じBun実行ファイルで直接起動し、子のPATHからNodeを除外します。`dist/`は配信用の生成物でGitには入れません。Linux/Windowsで同じ入口を使いますが、現在の確認済み環境はLinuxのみです。

この段階では元Vueのコンポーネントを取り込み、buildと型検査を可能にしたものです。旧WS・APIへの呼出しは後続のnative client結線で置き換えます。既存Rust製品の通常配信先`web/`はまだ切り替えていません。ビルド成功をRust端末操作の受入に数えません。

旧設定や旧ブラウザー保存の移行処理を製品へ持ち込まず、現行API・認可・秘密・版付き入力へ接続します。UIを別のCanvas/画面で作り直す方針には戻しません。
