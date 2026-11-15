# タスク検証記録

## T1: native base（2026-11-15）
- Linux root追試: cargo test -p ts5250-base -p ts5250-scs --all-targets --offline --locked、base12/SCS23、fail0。SCS examples事前build済
- Windows MSVC/WebView2環境（GUIは未実行）: base12/SCS23、fail0。各package all-targets locked/offline test、SCS examples build、base/SCS clippy -D warningsは全てexit0。driverはscratch `/tmp/ts5250-fresh-{base,scs-paired}-windows.py`、Windows cacheログfresh-base-*/fresh-scs-paired-*
- Linux fmt/base+SCS clippyもexit0。変異3種（byte offsetをchar count化、要約上限+1、旧sink Dropをwrite lock内へ戻す）を試験が検出し、byte完全復旧後に上記最終試験成功。ログharness1件は期限付きchildで5scenarioを実行し、cargo件数とは別に扱う
- 独立taskcheck T1 round1: CHECK ok/FINDINGS0。rootはSCS trimの古い説明だけを実装に合わせて補正（コード振る舞いの追加変更無し）
- 旧fixture include/tag reader/log live helperをbase通常試験から撤去し、未使用serde_json dev-depを除去。T1で旧SCS glyph/その他corpusは変更せずT4へ残す
- 全体のGUI/compiled Nodeなし/実機/AC合格ではない。最終T6で全体検証、後続workでscreen等を実装する
