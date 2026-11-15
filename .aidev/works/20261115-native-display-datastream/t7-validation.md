# T7 検証記録

## 実装範囲

Native v1（header48/cell12/field17）の単一形式、借用preflight→予約→decode、snapshot専用clone、full保存/partial last slot/continuation、GDS4の直経路とgeneric、query intention/no-reply control、inactive owner/flat dirty、全欄の復元操作を検証した。旧Java/Node reader・初回移行・互換adapter・無制限inflateは無い。完全READ/capability reply/Session/UI/host echoは実装済みとはしない。

## 一次照合と限定差

rootがSave5250/Save5250Net/DS/PS/FFTを直読しF54–F61のnumericを複数JVM/別経路で確認。Source opaque bytesは正常な自己生成物だけRAM内で扱い、保存物・host画面・秘密をfixtureへ残さない。片側の測定だけでgeometry外をNullとしてよいと判断せず、実測に従いinactive ownerを追加した。

D30/D32の限定情報保持例外としてmessage Unicode、末尾Four、row1default hiddenをnativeは保持する。source row replayのprivate Null→spaceは公開space同値と分ける。通常partialのglobal restored field操作は情報保持例外で省略せずF61/D35どおり実施する。

## 段階結果と変異

- 初版193成功はrestoreFFT接点前。接続後197成功、round1の説明/comment修正と共有geometry境界追加後198成功。これらを最終結果へ混ぜない
- 初期変異18本、restoreFFT対応7本はいずれも初回assert失敗で検出、各元byteへ完全復旧。rootも保存logのFAILED/compile error無しを確認した。`t7-initial-mutations.json` / `t7-restore-field-mutations.json`
- 18本はrestoreFFT修正前、7本はその後であり、全25本を最終ソース上で再実行したとは主張しない
- authorの初期fixture訂正はcol74のsource fullfallbackと、文字ordinalをphysical80としていた参照。前者はvalid col73、後者はsnapshot cell80で検証し、製品反例の修正と混同しない
- round2のquery72長さは元の5/7列挙へ戻す変異をrootが初回assert検出・byte復旧。`t7-query-length-mutation.json`

## 独立点検

T7 round1はshould1（D33のcross-config拒否説明が広すぎる）/nit1（inactive翻訳comment）、D36で契約を明確化して修正。生成元alternate identityではなくCCSID一致/復元先geometry上限を検査する。共有normalの両方向受理とunsupported geometry拒否を直接回帰した。

round2はmust1、query72が測定fixture5/7以外の正常no-reply長を拒否する不備。report1後に一般分岐へ修正し4/5/7/8/20/255で既存READ解除/返信無しを検証した。max2を守り第3回taskcheckは起動せず、最後の小さい修正と直接試験/変異は正式60 reviewへ申し送る（D37）。

## 最終検証

- Linux: `cargo test -p ts5250-tn5250 --all-targets --offline --locked --quiet`、**21 binary / 199成功・0失敗**。scoped clippy -D warnings/fmt/diff check成功。logs `/tmp/ts5250-display-t7-complete-linux.log`、`/tmp/ts5250-display-t7-complete-clippy.log`
- Windows: examples/test/clippyすべてexit0、**21 binary / 199成功・0失敗**。logs `/tmp/ts5250-display-t7-complete-windows-summary.log`、`/tmp/ts5250-screen-display-t7-complete-windows.log`
- 最終内訳は両OSとも66,6,2,4,12,4,5,14,12,5,5,2,6,10,4,11,8,4,8,10,1。rootがlogを再集計
- `t7-final-source-sha256.json` は最終19ファイルのhash。全workspace/compiled/native GUI/live RAM比較はT8で行い、このscoped結果へ混ぜない

T7完了後もT8と正式coding/test/review/deliverを継続する。全体移行の親T10以降は未完了のまま。
