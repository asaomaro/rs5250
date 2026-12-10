# タスク: 元Vueからnative端末を使う

## 方針・順序
利用者の接続→操作→切断を一つのworkとし、build/backend/UIを別workへ分割しない。以下は同じ受入経路を完成させるtaskで、直列に検証・必要な点検・commit/pushする。sourceの一次照合・実行・工程管理はroot。12月4日の規約に従い、文書/buildだけのtaskはcross、重要な公開状態/権限/所有の変更はtaskcheck、最後の独立reviewは省かない。

## 実装タスク
- [x] T1: 元Vueと必要なbrowser helperを所有ソースとして取り込み、元repo/Nodeに依存しない公式Vue buildと型検査、source provenanceを用意する。
      対象: ui/、.gitignore、READMEの開発手順、research A1
      依存: なし
      AC: AC1, AC5
- [x] T2: 元Vueに必要なnative公開metadataと接続・認証・設定client境界を用意し、秘匿・認可・画面版を維持する。
      対象: crates/server/src/{terminal/screen.rs,application/{access,settings,terminals}.rs}、ui/srcまたはui/packages/web-ui/srcのnative clientとstores、research A2/A3
      依存: T1
      AC: AC2, AC3, AC5, AC-I2
- [x] T3: 元Vueの下書きを確定するnative入口を追加する。通常SBCS欄の意味編集・同一欄保持・明示終了・AIDを一候補へ束ね、Session/HTTPの版・認可・期限・送信結果を維持する。複合欄は明示拒否しT4へ残す。元認証storeは現行APIへ接続する。
      対象: crates/tn5250/src/datastream/input/ とsession/、crates/server/src/terminal/input.rsとapplication/terminals.rs、ui/src/native/api.tsとstores/auth.ts、各対象試験、research F9
      依存: T2
      AC: AC2, AC3, AC5, AC-I2
- [x] T4: 元App/Launcher/EmulatorPane/ScreenGridをnative経路へ結び、表示・入力・タブ・focus・失効の操作を完成する。DBCS/継続欄等のnative意味編集と必要な公開metadataは実際の元Vue操作に合わせて拡張する。新Canvasへの代用や旧保存移行を入れない。
      対象: ui/の既存component/stores/入力結線、元theme/表示namespaceの必要差分、crates/tn5250/src/datastream/input/とnative公開metadata、research A3/F9
      依存: T3
      AC: AC1, AC2, AC3, AC4, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
- [ ] T5: 元Vueの画面と操作の比較・必要なOS結合を既存試験へ追加し、配信手順と受入証拠・未確認・進捗への影響を同期する。
      対象: scripts/terminal-webview-smoke.py等の既存probe、ui/関連試験、README、.aidev/config.yml、docs/migration/、research A4
      依存: T4
      AC: AC1, AC2, AC3, AC4, AC5, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5

## 変更と検証の対応
T1はNodeなしPATHのbuild/型検査とブラウザーbundleのNode依存排除・元sourceとの対応。T2はserver公開画面と認可clientの対象試験（古い版/失効/非表示/結果不明を含む）。T3はnative draft候補の原子性・型/文字/保持境界・版/認可/送信結果。T4は元componentの操作・二重編集の防止と複合欄。T5は本workの一連の結合、外観/DOM比較とOS差の明記。未変更crateの全workspace/全exampleをtaskごとに繰り返さない。全体受入と新経路の試験は同一候補をまとめて実施する。

## 完了の意味
T1のbuild成功を端末接続の受入に数えない。新Vueで未検証の旧Webの受入証拠を流用しない。必要な実OS入力・品質の比較が未確認ならそのまま残し、進捗率を加点しない。UI操作の変更やNode導入の判断が必要になったときは具体案を作って利用者へ提示する。
