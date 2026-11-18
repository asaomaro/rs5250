# 決定記録

## D1: 製品変更と分離したfull autonomous補正workを直列で行う

- 背景: database child02 T2は独立点検R2まで完了したが、Windows Node無しの既存Program peerが完全送信を仮定して失敗した。点検上限を増やして別差分を混ぜない
- 決定: T2差分を明示pathsのstashで保持し、本workは既存a7edc1dからtest peerだけを修正する。profileは無人時既定のfull、requirements/design/tasksの独立点検を通す。製品API/設定/挙動は変更しない
- 影響: 本workのtask別検証/独立点検/strict/秘密scan/local commitと正式test/review/deliver後にT2を復元する。push/PRは全移行の最後まで行わない

## D2: 単一private test helperのためresearch/architectureを追加しない

- 根拠: 現象はWindowsの実行失敗で確認済み、前提はrootが既存testコードを直読。変更は単一test module内で、外部仕様/製品状態機械/永続schema/新依存の判断を含まない
- 決定: full標準3文書を独立点検し、tasksは実装1件とformal testで消化する検証だけに分ける。過剰splitと共有peer全体の緩和を行わない

## D3: test moduleを末尾へ移しlintも通す

- 事実: 初稿Linux24/Node無し24、Windows通常24は通過したが、Windows clippy -D warningsがitems_after_test_moduleを検出した。新設test moduleを既存queue helperより前に置いたことが原因で、Sourceや製品の失敗ではない
- 決定: 新test moduleの本文を変えずfile末尾へ移す。lint抑制を入れない。独立R1の0件と別のroot実行検出として記録し、最終検証とR2へ含める
- 影響: 初稿Windows結果をverification/task-initial-windows.jsonへ分離し、lintと適切な両OS/Node無しを修正後に検証する

## D4: T1の両OS契約と反証を確認してlocal commitへ進む

- 証拠: verification/task-{linux,windows}.json、mutations.json。最終Linux/WindowsでProgram契約24とNode無し24、client examplesとclippy成功。8意味変異はruntime失敗、完全復元を確認した。初稿Windows lint失敗を別receiptへ残した
- 決定: T1完了をチェックし、strict/明示stage/秘密scan/local commit成功とclean確認の後cross/正式coding承認へ進む。formal testはfull Linux package回帰とworkspace起動確認を追加し、Windowsの同snapshot24/Node無し24をscopeに適した証拠として再用する
- 影響: test-only補正でありnative SQL/実機/Windows GUIの完了を意味しない。T2はstashのまま保持、補正workを正式review/deliverした後に復元する

## D5: 正式test/reviewを通過しlocal deliver後にT2を再開する

- 証拠: test-result.mdとverification。Linux全hostserver372/522/doc24、両OSProgram24/Node無し24、workspace/SCS/examplesとprivate Xvfb smoke5成功。正式reviewはrootの要件/価値/規約判断と独立正確性/保守性点検で指摘0
- 決定: ローカルfeature/native-server-foundation上のtask commit2c21a62と工程commitで着地する。remote/他branch/外部ticketは無いためdefault branch既着地の比較は不可、事後記録モードではない。push/PRはユーザー指定の全移行完了まで行わず、人間のPRレビューは未実施とする
- 影響: deliver承認を同じ工程commitへ含め、strict/明示stage/秘密scan/commitとclean確認後、stash c038c4dのT2差分をapplyしaidev useで元子へ戻す。T2のWindows全package失敗を補正workの成功で閉じない
