# 受入進捗の更新規約

主指標は、利用者またはライブラリ利用側が一連の操作を完了できる経路の受入達成度とする。[JSON台帳](progress.json)を唯一の状態台帳とし、[レポート](progress.md)をCLIで生成する。工数・納期比、タスク・work・テスト・commitの件数から進捗率を算出しない。

## 固定する範囲と重み

移行親のT1〜T14を大分類として維持し、それぞれ1/1とする。分類内は完了操作、OS、独立した受入契約へ整理し、固定分数の和を1にする。主指標は受入済みの分数和を14で割った値。補助の完全受入率は、全経路が受入済みの分類数を14で割った値とする。

重みは範囲の配分であり、工数見積もりではない。ライブラリの公開契約と製品画面からの利用は、それぞれの分類の受入として区別する。同じ受入状態を両者の証拠に流用しない。未実装、未検証、範囲不明は必ず残す。途中だから一律50％とする状態は設けない。

[初版basis](progress-basis-v1.json)は変更しない。各経路のoriginは初期配分元を示す。細分化する場合は新しい経路IDに元のoriginを残し、そのorigin内の分数和を厳密に保存する。受入済みだけを細かくせず、残りも同じ目的・OSの粒度で整理する。CLIは分類内とorigin別の和をFractionで検査する。

経路定義、環境、分割・統合、受入条件を変える場合はbaseline.versionを上げ、reasonに理由と旧版からの対応を記録する。必要に応じて新しいbasisファイルを作り、旧basisと旧snapshotを保存する。basis_sha256は参照ファイルの実体のSHA256であり、指紋が不一致ならCLIは拒否する。版上げを使って重みを無断で増やさない。大分類の変更は通常更新では禁止する。

## 加点に必要な証拠

acceptedへ変更できるのは、次の3種類が同じ経路・環境・受入条件を裏付ける場合だけとする。

- implementation: 対応する製品コードまたは独立公開API
- integration: 受入条件に必要な結合検証。実機、固定対向、実OS、合成入力の違いと未確認範囲を記載した記録
- review: 実装者と別コンテキストで行った独立点検の記録

存在するファイルを3つ挙げるだけでは受入にならない。更新者と独立レビュアーが本文を開き、操作、結果、OS、必要な結線が一致するか確認する。異なる機能・旧版の証拠や試験件数から補完しない。work全体が未完でも、独立経路の必要な実装・結合・レビューがすべて揃えばその分だけ受け入れる。反対に、workが完了していても未確認とされた操作は受け入れない。

実機の不在応答を正の書込み・送受信の成功に読み替えず、DOMの合成pasteを実OS clipboardの成功に読み替えない。プリンターライブラリのHPT受信をWebViewでのファイル取得へ拡張しない。秘密・実環境の固有名詞・実画面は台帳へ載せない。

remainingにはremaining_kindをunimplemented、unverified、unknown_scopeのいずれかで付け、noteへ不足条件を書く。証拠が失効した経路はremainingへ戻し、同一基準の比較で取消として報告する。

## 公表時の操作

変更前の公表JSONをsnapshotとして残してから更新する。既存snapshotを上書きしない。初版はsnapshots/initial.jsonと一致するため差は0で、旧概算60％・親チェック8/14とは比較不能とする。今回の初版再算定を開発による増分として扱わない。

例えば次回公表の作業開始時は、未使用のsnapshot名で次を実行する。

```sh
cp -n docs/migration/progress.json docs/migration/snapshots/before-next-update.json
```

その後、progress.jsonのpreviousを保存したJSONへの相対パスにし、as_of、source_revision（証拠対象の完全commit SHA）、状態・証拠・判定理由を更新する。初版snapshotのpreviousはnullとして比較を終端する。以前のsnapshotが参照するファイルも維持する。未コミットの証拠で加点せず、実装・検証・独立レビューを先に確定する。

```sh
python3 scripts/migration-progress.py --json
python3 scripts/migration-progress.py --write
python3 scripts/migration-progress.py --check
python3 -I scripts/tests/test_migration_progress.py
```

--previous <JSON>で比較元、--data <JSON>で対象を明示することもできる。同版では定義一致を要求し、受入重みの差・ポイント差・新完了・取消・残り経路を併記する。版跨では差も新完了も比較不能とし、初版や定義変更による上昇を開発成果に加えない。Markdownを手で編集しない。検証エラー時は公表しない。

## aidevと同期

各機能タスクの必要な検証・独立点検を終えた時点で、該当する受入経路への影響を確認する。単なるタスク完了で加点せず、証拠が揃った経路だけ変更し、CLIのcheckと回帰試験を通す。経路が変わらない場合もworkのtest-resultへ「受入経路の変更なし」と記録する。正式test/review/deliverで台帳と根拠の整合を再確認する。

READMEと親の棚卸しは本レポートへ案内し、別の最新百分率を手計算しない。タスク別コミットに台帳・生成物・必要なsnapshotと工程記録を含め、verify --strict後にcommit・pushし、検証済みworkをPRなしでmainへマージ・pushする。CLIのcheckはaidev smokeに含める。
