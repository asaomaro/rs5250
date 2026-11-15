# タスク検証記録

## T1: native base（2026-11-15）
- Linux root追試: cargo test -p ts5250-base -p ts5250-scs --all-targets --offline --locked、base12/SCS23、fail0。SCS examples事前build済
- Windows MSVC/WebView2環境（GUIは未実行）: base12/SCS23、fail0。各package all-targets locked/offline test、SCS examples build、base/SCS clippy -D warningsは全てexit0。driverはscratch `/tmp/ts5250-fresh-{base,scs-paired}-windows.py`、Windows cacheログfresh-base-*/fresh-scs-paired-*
- Linux fmt/base+SCS clippyもexit0。変異3種（byte offsetをchar count化、要約上限+1、旧sink Dropをwrite lock内へ戻す）を試験が検出し、byte完全復旧後に上記最終試験成功。ログharness1件は期限付きchildで5scenarioを実行し、cargo件数とは別に扱う
- 独立taskcheck T1 round1: CHECK ok/FINDINGS0。rootはSCS trimの古い説明だけを実装に合わせて補正（コード振る舞いの追加変更無し）
- 旧fixture include/tag reader/log live helperをbase通常試験から撤去し、未使用serde_json dev-depを除去。T1で旧SCS glyph/その他corpusは変更せずT4へ残す
- 全体のGUI/compiled Nodeなし/実機/AC合格ではない。最終T6で全体検証、後続workでscreen等を実装する

## T2: native文字コードと保存用String API（2026-11-15）
- Linux/Windows MSVC: ebcdic all-targets13件、fail0、両OS clippy -D warningsもexit0。最終保存APIはCcsidText.text=String、encode text=&str。旧unit保存入口/DecodeOnly/WHATWG adapter無し
- Linuxの関連consumer: examples事前build後ebcdic13/SCS23/TN74、合計110件fail0。rawログ `/tmp/ts5250-fresh-T2-linux-tests.log`。Windows scoped driver `/tmp/ts5250-fresh-ebcdic-windows.py`、cache fresh-ebcdic-{test,clippy}.log
- rootによる公開UCM/実ICU/実ACS照合は `charset-evidence.json` とresearch F4–F7。最終String版で819/932/943の全single/pair65792列＋有効BMP63488文字を各2run、独立数値目標と差0。BMP surrogate2048slotはString型で表現不能でありencode呼出し数に混ぜない
- 943実ICU74.2とのdecode差0。encode差66は全てICU空出力対native明示FCFC置換/count1というD6方針。819は実ACS converter/JDKの全256byte identityを2run確認。932の実ホスト/ACS経由は未確認、公開UCMとの数値照合である
- 生成はhash固定のpublic UCMからPythonのみ、2回の全出力byte一致。改変inputは出力作成前に拒否、既存outputは上書きせず拒否。数値dataとUnicode/IBM noticeのみ同梱、vendor code/UCM原文は同梱しない
- 最終形の変異3種（819を旧Windows1252へ戻す、末尾DBCS byte黙殺、MBCS未定義文字の出力黙殺）を実assertionが検出、全sourceをbyte完全復旧して最終13件再pass。D7前のlossy-unit変異は最終形の件数に含めない
- taskcheck round1/round2とも独立CHECK ok/FINDINGS0。第二roundはString APIへの規則変更を再点検したもの
- encoding_rsと不要な三つのtransitive entryをlockから撤去。旧819生成表も撤去。全体GUI/実機機能の合格はまだ主張せずT6/後続workへ
