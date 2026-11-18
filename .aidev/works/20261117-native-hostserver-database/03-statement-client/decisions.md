# 判断記録: statement client

## D1: 子scopeと直列実装順序

親T3/architecture C5/C6を8 taskへ分解する。再split/新要件は無い。02正式review承認済み（259b189）を確認し、親T2チェックを同期した。共有返信のtyped consumer合成を先頭に置くのは02 walkthroughの申し送りをnetwork結線前に閉じるため。public Cloneで本文/索引/予算を暗黙複製する案と、各parserでrawを再parseする案は保持/work/RLE二重処理のため採らない。具体的な共有owner設計はT1の内部実装で確認する。

原典/実機/OS/検証/状態/コミットはroot専管。通常内部実装/点検だけを委譲し、各task commit/clean後に次へ進む。task全件後のcross/test/reviewも省略しない。03のunplanned_lookupsは0から数え、02の7件を引き継がない。現時点で追加の利用者判断は必要ない。

LOB操作/streamは04、transaction/取消は05、SQL probe/live/公開referenceは06と親統合で扱う。03単独の通常成功を実機/Windows GUI/親AC全体合格へ補完しない。親requirements AC4/AC7は兄弟scopeで、家族coverageが追跡する。

## D2: tasks独立点検R1のAC参照元を明示

should 1件を修正。子tasks内に親requirementsの正確な相対パスと完了条件節/AC1〜AC7を明示した。AC本文は複製しない。点検はtasks.mdだけの内部一貫性で、一次資料照合は委譲していない。
