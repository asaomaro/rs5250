# レビュー記録

## タスク点検ログ
- [should] T1 round1: observeが戻り値のtag変換失敗まで原版例外として捕捉していた。callだけをtryしtaggedを捕捉外へ移した。Map戻りの採取器失敗と原版Errorを別に確認し、旧版へ戻す変異を検出・復旧。修正後の新規a/bはfixture全byteと同一。round2は0件 — 根拠: reference/scs-oracle/values.mjs::observe [conv:-]
- T1検証: decoder1653/report729/HTML50/primitives32、108指紋。作者の2snapshot/RLE完全等価/CLI7拒否/既存先不変/canary/計算中throw未出力に成功。rootも別a/b再採取・全指紋・全tag/bits/unit/object順序/RLE28箇所のlengthを検査。必須alt未指定をJS-onlyへ修正後に再採取した。4,265,296bytes、sha256 90a811b5589cebf58cac760172843b0d39c58afcefccb74100463059687ea8fe。rootのnative目標は37case236checksで別保存し、1399の未定義pairも別に確認。ACS/実機/両nativeの証拠を保存。未計画探索0

- T2独立点検round1は0件。公開model/raw UTF16/InvalidPaint/原因保持/checked予算を追加し、base空白集合はpublic化だけで不変。LinuxとWindowsそれぞれbase13/EBCDIC15/SCS5の33試験、両OSのscoped all-targets clippy、fmt成功。SCSの原版primitives32件を比較し、rootがUTF16 pair分断・paint倍率欠落・checked加算の飽和化の3変異を実際のassert失敗として検出、各sourceをbyte単位で復旧しSCS5試験を再実行。SCS直接normal依存はbase/ebcdic/ryu-js=1.0.3のみ。private text/budgetの未使用許可は後続consumer待ちに局所化。未計画探索0

- T3独立点検round1は0件。全typed原版1649件（original466/EOF1132/その他意図差51）を実行し、JS型外4件だけを明示除外。EOFはrootが実ACS別起動2回で境界とSPCCを採取し、全確定prefix/次job sentinelと独立期待値を照合。別の修正39件262checksも成功。root事前照合でSFSS len2縦peek、trim前課金、複合予算前の行確保を是正し、それぞれ独立入力/試験を追加した（D16〜D18）。Linux/Windows各41試験、両OS scoped all-targets clippy、fmt、example build成功。Linux compiled SCS2 binary/13試験とCLIの正常2種/引数異常6種/64MiB超拒否をNodeなしPATHで確認。DBCS制御消費・len2誤縦peek・paint倍率欠落・部分TRN適用・重なり無視・trim前課金・preflight除去の7変異は全てassert失敗で検出しbyte復旧。最後の変異で最初のselectorが0試験を選んだ実行は検出に数えず、実在する正確な試験名に直して失敗を確認した。復旧後SCS13試験/fmt/clippy成功。初版の実機read-only二重取得では3589bytes/3pagesが原版全legacy投影と一致し、ACS3pages/remaining0を確認（最終T8で凍結後を再確認）。未計画探索0

- T4独立点検round1は0件。原版report全691件（display17/segments567/lineHasAlt34/overGlyph67/rule6）をraw UTF16/optional/IEEE754 bitsで再生し、JS型外38件は明示除外。NaN payload/負0等のscale全67件とbits専用5件をJSON numberへ丸めず比較。line_has_altは原版型どおりreading必須（D19）。paintはstream columnsで読み/幅を決め、Sbcs1+UnicodewideとDbcs2+ASCIIの独立反例を検証。Linux/Windows各44試験、両OS scoped all-targets clippy、fmt成功。rootの先頭字だけ返して尾欠落・全角を1桁前進・scaleへ+0して負0喪失・paintへUnicode幅を流用の4変異をassert失敗として検出し全byte復旧。復旧後SCS16試験/fmt/clippy成功。未計画探索0
