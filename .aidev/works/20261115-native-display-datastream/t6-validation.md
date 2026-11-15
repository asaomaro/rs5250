# T6 検証記録

## 修正前の凍結版

- Linux: `cargo test -p ts5250-tn5250 --all-targets --offline --locked --quiet`、20 binary / 160成功・0失敗。fmt/clippy `-D warnings`/diff check/strict成功。ログ `/tmp/ts5250-display-t6-final-all.log`、authorの凍結hash `/tmp/ts5250-display-t6-frozen-sha256.json`
- Windows: rootが `/tmp/ts5250-screen-windows.py display-t6-final` を実行しexamples/test/clippyすべてexit0。20 binary / 160成功・0失敗、Linuxと同じ内訳。ログ `/tmp/ts5250-display-t6-windows-final-summary.log` と `/tmp/ts5250-screen-display-t6-final-windows.log`
- binaryごとの件数は両OSとも40,6,1,4,4,5,14,12,5,5,2,6,10,4,11,8,4,8,10,1。rootが保存ログを再集計して合計160を確認
- この結果はT6 taskcheck round1の4件を修正する前のもの。修正後の合格として流用しない

## 初回の変異

`t6-mutations-initial.json` の15本中13本を初回で検出。narrow旧role保持とstatic fitの先行入力境界は当初のtargetでは未検出（exit0）だった。この結果を消さない。

`t6-mutations-retry.json` の再検証では両方を検出（exit101）。narrowは既存45caseのUnicode field-modeを対象にし、static fitはinput_len4に対しslot5を渡してErr/非panicを検証する。旧宣言長guardへ戻すと後段の減算がunderflow panicとなるため、実挙動の境界である。各回の編集は元byteへ復旧済み。

## 一次照合

rootが原典を開き、未接続の合成ACSコア測定を別JVM/別経路で確認した。計測器のexact短配列で起きた例外を実GDS入力制約へ一般化した誤りはF37/F40/D22で訂正した。実GDS/paddedの条件、Unicode有効の有無、source例外とtyped native拒否、先頭07の情報保持例外を区別する。

全65536unit×5 CCSIDのfallback、全65536pair×5の表示DBCS、全unitのcanonical幅、partial171・連続30・field-mode45・odd-input-span8・通常byte1280をnativeから照合。旧60caseは45一致/2 typed拒否/13 property条件差として扱い、全60一致とはしない。sourceExceptionsのpairを通常scalarへ埋めない。

独立点検4件をrootがF50–F52/19caseで追加測定しreport後に修正へ渡した。現状と修正後検証はreview.mdと以下へ追記する。

## 未確認範囲

今回のTN crate scoped結果をworkspace全体・GUI/IME・完全READ/Session・host echo保存・全codepage・RSS/長時間運転の合格としない。GUI/live RAM比較と全workspace/compiledはT8、完全Session/編集/新規UIは親T10以降へ残す。製品は5 canonical CCSIDの表示を明示受理し、未測定aliasはtyped拒否する。


## 指摘修正後と最終確認

- T6 round1はmust4、round2はmust1。すべて修正した。最終のWEA上限guardはmax2到達後のroot修正であり、第3回taskcheckは起動していない。全workの60 reviewへD29/レビュー記録と共に申し送る
- 4修正後はLinux/Windowsとも20 binary / 165成功・0失敗。ログ `/tmp/ts5250-display-t6-review-fix-final-all.log`、`/tmp/ts5250-display-t6-review-fixed-windows-summary.log`
- 4修正の対応変異9本は初回9/9検出、元byteへ復旧。履歴は `t6-review-fix-mutations.json`
- WEA上限guardの追加変異1本も初回検出しbyte一致で復旧（`t6-wea-boundary-mutation.json`）。追加の2source caseはsense268763434で拒否することをrootが二経路確認した
- **最終Linux**: all-targets 20 binary / **166成功・0失敗**、clippy `-D warnings`、fmt check、diff check成功。ログ `/tmp/ts5250-display-t6-complete-linux.log`、`/tmp/ts5250-display-t6-complete-clippy.log`
- **最終Windows**: examples build/test/clippyすべてexit0、20 binary / **166成功・0失敗**。ログ `/tmp/ts5250-display-t6-complete-windows-summary.log`、`/tmp/ts5250-screen-display-t6-complete-windows.log`
- 最終内訳は両OSとも46,6,1,4,4,5,14,12,5,5,2,6,10,4,11,8,4,8,10,1。rootがログを再集計した
- `t6-final-source-sha256.json` の47ファイルはWindows最終実行後もhash一致を確認。修正前160ログは `/tmp/ts5250-display-t6-initial-linux-all.log` へ別保存した
- sizeof FrameFieldとFieldSpecの形だけの等値assertはD28に従い撤去。現在必要なEither stateを含めた実FrameFieldの費用でretained/working境界を維持した

T6は完了、T7/T8と正式coding/test/review/deliverは未完了で継続する。
