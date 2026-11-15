# T7 検証記録

## 対象と境界

- 基準コミット: `05e76a6`（T6完了）
- 原典照合・独立JVM測定はrootが実施し、実装agentと内部点検agentには原典照合を委譲していない
- synthetic数値fixtureは下表の17ファイル・784観測行。通常nativeテストのpass件数ではない。各観測メタデータのpath/行数/hashをrootが照合し一致。dict形式のrows wrapperと配列形式を区別して数えた
- UnicodeのSource情報欠損はD37、Pure Unicodeの奇数fillはD38。これらを通常Source一致目標へ混ぜない
- ICは原典の位置設定経路を確認したが、合成pending READ経路でcursor変化は未確認（F82）。実機受理・GUI/Sessionの合格に読み替えない

| 数値fixture | 観測行 |
|---|---:|
| `crates/tn5250/tests/data/display-auto-enter.json` | 120 |
| `crates/tn5250/tests/data/display-navigation-checksum.json` | 36 |
| `crates/tn5250/tests/data/display-end-navigation.json` | 4 |
| `crates/tn5250/tests/data/display-vertical-navigation.json` | 8 |
| `crates/tn5250/tests/data/display-field-exit.json` | 120 |
| `crates/tn5250/tests/data/display-navigation-hint.json` | 28 |
| `crates/tn5250/tests/data/display-minus-numeric-shift.json` | 2 |
| `crates/tn5250/tests/data/display-move-acceptance.json` | 12 |
| `crates/tn5250/tests/data/display-newline-navigation.json` | 24 |
| `crates/tn5250/tests/data/display-wide-dup.json` | 64 |
| `crates/tn5250/tests/data/display-wide-field-exit.json` | 192 |
| `crates/tn5250/tests/data/display-wide-zero-exit.json` | 64 |
| `crates/tn5250/tests/data/display-caret-boundary.json` | 20 |
| `crates/tn5250/tests/data/display-restored-navigation-hint.json` | 16 |
| `crates/tn5250/tests/data/display-character-auto-enter.json` | 32 |
| `crates/tn5250/tests/data/display-explicit-mandatory-fill.json` | 10 |
| `crates/tn5250/tests/data/display-open-control-start.json` | 32 |

## native検証

初回はcompile成功、lib153pass/1failで停止、integration未実行（`/tmp/ts5250-input-t7-initial-test.log`）。期待値とHome/BackTab/End境界を修正後、2回目は25 binaries /307pass /0fail /0ignored /警告0（`/tmp/ts5250-input-t7-second-test.log`）。その後F90の問題を発見して修正中のため、この307件を最終sourceの合格としない。

workspace clippy初回は3件で失敗（`/tmp/ts5250-input-t7-clippy.log`）：manual_is_multiple_of、redundant_pattern_matching、field_reassign_with_default。修正後に再実行する。

## 独立点検と変異

T7実装完了後のtaskcheckと変異は未実施。文書メタデータの内部preflightをtaskcheckやnative試験へ加算しない。

## 追加診断の履歴

- R1の回帰は最初Host0/表示spaceをNulltailと取り違えていた。実EOFでWireUnit0を作り前提をassertする形へ訂正。初期setup failureは製品redや変異検出件数へ算入しない。有効green後のguard変異はt7-r1-mutation.json（runtime1fail/compile0/byte復帰）
- F91追加テストの最初はplain caseのcursor5 setupが欠けていたため除外。修正後のvalid redはinsert完了cursor10対Source9を検出した。autoEnter直前のend cursor/insert-readyと、AutoDupのready設定条件を修正
- F86四行はAID自身の再検証なのでT7のpre-AID意図へ分離（F93/D40）。最終AID拒否はT8へ申し送る
- F92の有効redはcursor4対Source2。code20だけSourceの明示exit専用cursor補正を加えた
- 以上修正後のpre-mutation全検証は25binaries/313pass/0fail/0ignored/警告0（/tmp/ts5250-input-t7-pre-mutation-test.log）。F94追加前の結果であり、最後に再実行する

## R2前の最終検証

- 新規Rust試験23件、全25 binaries /316pass /0fail /0ignored /警告0（/tmp/ts5250-input-t7-final-test.log）
- workspace全target clippy `-D warnings` 成功（/tmp/ts5250-input-t7-final-clippy.log）。build/examplesはR2中に最終sourceで再確認する
- 数値観測17ファイル784行。直接状態の目標590行、pre-AID途中時点4行、native glyph保持8行、Source範囲外4行を分ける。詳細はt7-numeric-map.json。これらを316passへ足さない
- 有効変異16件が全てruntime失敗で検出（compile error0、各byte一致復帰）。CU clear変異は初回surviveしたため専用のCF/IC保持・両CU clear回帰を追加して再検出。初回結果はt7-mutation-first-run.json、最終16件はt7-mutation-results.jsonへ保持。matcher不一致で途中停止したrunではsourceを変更していない
- R1 left-boundaryの有効greenと検査無効化redはt7-r1-mutation.json。setup不足だった以前のredは検出件数へ算入しない

## T7確定

R2 CHECK ok/FINDINGS0をCLI report済み。最終build・両examples・fmt/diffも全exit0。新規23試験・316passと16有効変異は上記の最終結果。タスクはT7まで7/10完了、work全体のtest/review承認はT10後。t7-source-sha256.jsonに最終Rust sourceとsynthetic fixtureのfingerprintを保持する。
