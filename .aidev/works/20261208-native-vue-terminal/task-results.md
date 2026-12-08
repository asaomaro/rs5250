# タスク検証

## T1: 既存Vueの所有ソースとNodeなしbuild

- source HEAD c4b69ea4dd84aedf6a016b81a8656806d6867157のソース・資産169ファイルをgit objectとのbyte一致で確認。生成済み型261ファイルは固定snapshotとして区別し、元HEADから生成されたとは主張しない
- 公式Bun 1.4.5、Vue/compiler-sfc 3.5.39、Vite 8.1.4、vue-tsc 3.3.7、TypeScript 6.0.3、zod 4.4.3。依存lockを保存。NodeなしPATHで公式vue-tscの型検査後、Vite buildがexit0
- 実行: `PATH=/no-node-runtime /tmp/rs5250-vue-research/bun-linux-x64/bun ui/build.ts`。子も同じBun絶対パスとNodeなしPATH。main/embedと元のCSS/fontを生成
- 起点の元Vue scratch buildとowned buildの生成ファイル名・サイズが一致。元の画面とブラウザーhelperを置き換えずにビルドした証拠で、native接続や操作・外観の受入ではない
- 初回の型検査ではbrowser helperのtype-only相対参照が見つからず、`rootDirs: [browser, types]`で共通構造を参照するよう修正。Zod由来の型推論に必要なdev依存を元の版へ固定して型検査を成功させた。元Vueソース本体は変更していない

初回の実出力の抜粋:

```text
browser/ebcdic/tables/ibm930-sbcs.ts(5,32): error TS2307: Cannot find module '../table-types.js' or its corresponding type declarations.
ui/src/macro-engine.ts(38,37): error TS7006: Parameter 't' implicitly has an 'any' type.
```

- 関連差分はbuildとソース取込のみ。12月4日規約に従い、このtaskの個別taskcheckは追加せずcrossで境界を点検する。独立doccheckは上流4工程で指摘0。製品全量テストは未実行
- 既存webの配信は維持。Node版server実装は取り込まず、元repoは通常buildの依存から外した。native結線/旧保存namespaceと不要な互換処理の除去/Windowsbuildは後続であり、受入加点しない

## T2: native公開画面とAPI境界

- `cargo test -p ts5250-server --lib terminal::screen --offline --locked` — 3 passed、hidden cellのマスク前後・本文なしfield metadata・progression区別を確認
- `bun test ui/test/native-api.test.ts` — 5 passed。元URLへのfallbackなし、stale非再送、不正role/handle、設定scopeの非昇格を確認
- 既存`native-authority-smoke.py`のfresh合成accountとowned serverをそのまま再利用し、`ui/test/native-api-live.ts`で実HTTPの未認証→signin→personal設定→不在session拒否→logout→失効を通した。子はNodeなしPATH、fixed分類だけ出力。実機へは接続しない
- 公式vue-tscでnative APIモジュールを含む所有UIの型検査が成功。Rustの対象ファイルをrustfmtで確認
- 実HTTP初回は、試験側のCookie jarがlogoutのMax-Age=0を空値Cookieとして再送し400になった。削除属性を守るfixtureに修正し成功。clientのerrorは実serverのcode欄、logoutは/access/sessions/current、local identityはid未付与という現契約を一次コードで確認して揃えた
- 独立T2点検: CHECK ok / FINDINGS 0。公開metadataはPublicScreen/FieldSpecから同じ版で取得し、rawやfield本文を追加しない
- native Vueの実操作はT3/T4へ残る。これらの対象試験を全体・両OS受入に読み替えず、進捗は加点しない

## 設計差し戻し

T3の接続前に元Vueの編集所有とnative InputActionの違いを具体化した。input-ownership.mdを独立点検（指摘0）し、利用者にA/Bを提示。design/architecture/tasksの承認はCLIで取り消し、T3/T4を未完了で保持する。製品配信先を変更せず、progressの受入状態は変更なし。

## T3: 下書きのnative受理入口と元認証storeの接続
- A案で設計を再開し、design/architecture/tasksの2回目の独立doccheckは各0件。元の4タスク計画はD4で5タスクへ更新。tasksの3回目doccheckはCLIが上限2で拒否したため追加ラウンドを作らず、計画差分をT3再点検と最終reviewへ渡す。workの範囲は元Vueで接続→操作→切断のまま
- 通常SBCS欄の型付き位置編集・Null/保持参照/Dup/FieldMark・欄終了・最終カーソル/AIDを一候補で扱う。既存native character/edit/validation/aidとSessionの版/admission/期限/送信結果を共有。DBCS/Unicode/継続欄・属性等の複合編集は明示拒否し、T4での残件。文字打鍵の再生や旧sentinelのサーバー解釈は追加しない
- `cargo test -p ts5250-tn5250 --features client --lib --test display_session --offline --locked`: 402 unit +25 loopback Session成功。その後のcompletion owner/離脱対象/HostError alarmの限定変更は `cargo test -q -p ts5250-tn5250 --lib --offline --locked datastream::input::draft`: 10成功。全workspace/両OS/全examplesは繰り返さない
- core負例: 後続欄不正の全体rollback、bypass/範囲/重複/保持参照の逸脱、補助hidden formatから可視桁への移動、入力予算超過。正例: 複数欄で中間auto-enterなし・単一AID、masked保持・候補基底の保持、native欄終了。最終カーソル別欄でMF/modulusを回避する指摘は修正し負例化
- `cargo test -p ts5250-server --lib --offline --locked terminal::input::draft_tests`: 2成功（意味編集を一つのowned intentへ、未知/不正shape・重複・範囲・control文字拒否）。HTTP本文上限256KiBと欄/操作数、nativeの資源予算で有界化
- `bun test ui/test/native-auth.test.ts ui/test/native-api.test.ts`: 9成功。元Vue認証storeを現native URLへ最小接続し、認証確認失敗時に無認証へ落とさない。下書きは一回の版付き要求にまとまる。実HTTPの下書きE2Eは未実施
- `PATH=/no-node-runtime .../bun ui/build.ts`: 公式vue-tscとVite成功、273 modules。元App/ScreenGridの入力制御・通常配信先は変更していない。authの元hashと差分理由をprovenanceへ記録
- 実機・OS IME・元Vue端末の一連操作・両OS比較はT4/T5へ残す。全体の受入経路に変更なし、progress加点なし

T3独立点検はround1でmust1を修正、round2で0件。T3を完了、Vue全結線/複合欄/比較はT4/T5未完了として継続する。
