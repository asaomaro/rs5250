# T8 検証記録

## 固定した実装
bounded stdin/stdout `display_probe` と専用8試験。devのみserde/sha2を追加し、製品runtimeのNode/API/旧形式reader/初回移行を足していない。4ソースhashは `t8-probe-source-sha256.json`、6ガード変異は `t8-probe-mutations.json`。rootも全6logのassert FAILED・compile error無しとbyte復旧を確認した。専用8試験とexamples通常再build/clippy/fmtの成功後にsourceを固定して全体検証した。

## 全体検証
- Linux: workspace39 binary/265成功/0失敗。fmt/workspace build/SCSとTN examples/clippy -D warningsすべてexit0。compiled全39本をNodeなしPATHで再実行して成功
- Windows: native MSVC workspace39 binary/264成功/0失敗、各build/examples/fmt/clippyすべてexit0。compiled全39本をNodeなしPATHで再実行して成功
- 両OSの1件差は既存Unix固有試験。compiled再実行は同じ試験の反復であり、別の新規試験として上記成功数へ足していない
- logs: `/tmp/ts5250-display-final-linux-{fmt,build,scs-examples,wire-examples,clippy,test}.log`、`/tmp/ts5250-display-final-linux-compiled.log`、`/tmp/ts5250-display-final-windows-summary.log`

## 実機RAM比較
F62/D39と `live-display-comparison.json`。ACS FullUnicode=true実値を確認し、2独立接続・各受信73byte startup/891byte表示を両OSへ同じRAM入力で渡した。actual24×80/FFT2/非blank579、全宣言欄138桁masked、各OSでgeometry/field数/masked公開文字が一致。4platform比較成功。画面/payload/識別子/live digest自体は保存しない。初版ACS観測のNullPointerExceptionは比較不成立として除き、canonical設定後に2runを取り直した。完全Session/READ送信/認証/ホスト入力/保存echo/色FFW全体はこの合格に含まない。

## native GUI
Linuxの専用Xvfb/X11でaidev smoke exit0、起動5cases＋SCS4cases（28/22/13/22＝85steps）成功。logs `/tmp/ts5250-display-final-linux-smoke.log`、`/tmp/ts5250-display-final-linux-xvfb.log`。DRI3/deprecated warningはあるが実WebKit/trusted入力の試験は成功。

Windows起動5cases/補助2suitesは成功。帳票GUIは初回と再試行で以下の実出力となり、この2runを成功やskipへ読み替えない。

```
$ python3 /tmp/ts5250-display-final-windows-gui.py
{"stage":"main-focus","reason":"native_click_obstructed","event":"scs-native-failed"}
$ python3 /tmp/ts5250-display-final-windows-scs-retry.py
{"stage":"main-focus","reason":"native_input_intervened","event":"scs-native-failed"}
```

他ウィンドウの遮蔽と外部入力介入を検出するガードを維持し、ユーザーの操作停止後に元スクリプトを再実行した。**WebView2の4cases・85stepsすべて成功**し、各caseでtrustedInput/documentFocus/noNodePath=true、exit0を確認した。成功logは `/tmp/ts5250-display-final-windows-scs-quiet-summary.log`。元log `/tmp/ts5250-display-final-windows-gui-summary.log`、`/tmp/ts5250-display-final-windows-scs-retry-summary.log`。所有processは各runのcleanupで終了した。

## 独立点検と後続
T8 round1 nit1は最終stdout write失敗でも出力無しと読めた文書。schema/処理/上限失敗に限定し、受信側exit成功/完全JSON確認を明記。round2は指摘0。コードの変更は無く、合格済み全体試験のsource hashを維持する。

T8の検証を完了し、タスクcommit後に全task cross/正式coding→test→review→deliverへ進む。親T10-3は正式deliverまでunchecked。完全editing/READ/Session/TCP/TLS/trace/PrinterSession/新UI/IME等と親の残作業は未完了で保持する。
