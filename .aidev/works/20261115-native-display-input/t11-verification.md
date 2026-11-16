# T11: global消去のphysical owner補正

正式review R1で追加したtask。D54/D55/F112を現行契約とする。rootの公開GDS/Sysreq/restore/Reset/EraseInputで旧active1920/index3433の実panicを確認。初期CCSID/mode誤り、4mode補強時のinactive savedcursor setup失敗は最終結果と区別しtest-resultに履歴を保持する。

実装は共通cell predicateをchecked読取へ整理し、global消去のwhole-glyph/span/適用/MDTを実physicalへ統一。追加の全physical cloneやinactive skip無し。active専用現欄Bufferの範囲は計画前に宣言末尾を検査する。全欄のplan/費用/metadata検査後にまとめて適用し、overlap情報の復活を防ぐ既存処理を維持する。NLS/Only・activeEither予約slot/意味role保持も維持する。

追加native試験は3関数。公開4mode（Only/Pure/Either/Open）で非zero漢字を作りactive cursorへ移動→Sysreq→normal restore→Reset→global消去、実glyph消去/予約slot保持を確認。privateはactive/inactive跨ぎFour/全消去/NLSとactive caret境界、inactive MDT/後方孤立Lead拒否で全欄非変更。通常Field/Eofのcross-active plan拒否と全値保持も同じFour回帰で確認。

独立taskcheck R1 must1（shared physical plan→active Buffer）をrootがend1922/active1920の実slice panicで再現・修正し、R2 findings0。正式review R2は別工程。T10/crossは上限2回済みのため3回目を作らない。

Linux最終workspace49binary/477pass/0fail/0ignored、fmt/build/SCS・TN・hostserver examples/clippy -D warnings/test全exit0。logprefix /tmp/ts5250-input-t11-linux-*、summary /tmp/ts5250-input-t11-linux-final-summary.log。

意味破損7件: Only bounds active化、global span active化、inactive skip、global write active化、MDT active化、NLS破棄、現欄active guard削除。すべて実runtime failure/compile error0/元bytes復帰、t11-mutation-results.json。新規4modeやSource2入口/2JVMを別test関数数へ加算しない。

Windows全段階/両OScompiled Node無し/96AID replay/実機RAM2接続の最終結果は進行中で、完了後追記する。launcher/SCS製品33hashは維持し、ユーザーquiet時のWindows5case+SCS4case85stepと正式test R1のLinuxsmokeを再利用する。TN core変更を端末UI/IME/host受理/Session完成へ広げない。

## 最終判定
Windows49binary/476pass/0fail/0ignored、fetch/fmt/workspace build/全3package examples/clippy/test全exit0、compiled同49本Node無し成功。Linuxも変異復帰後の全49compiledをNode無しで再build/実行477pass。通常/Node無しの同試験を重複加算しない。新規3関数を含むworkspace実行はLinux477+Windows476=953、H0追加50は全workspace内の既存試験。

合成96SourceAID目標のlogical完全返信/statusが両OS compiledで一致（t11-compiled-replay.json）。実機も修正後の最終成果物で2独立接続のactualACS/replay/両OS比較一致、gate後上り0、payload/返信/digest保存無し（t11-live-comparison.json）。これはhost受理・実認証成功を意味しない。

launcher/SCSの33依存hashが完全一致し、GUI source/製品assets不変。quiet後Windows起動5/SCS4case85stepと正式test R1のLinuxsmokeを条件付き再利用する。新たな共有Windows操作は要さない。t11-final-verification.json/t11-source-sha256.jsonが最終code/公開docを指す。T11 R2 0、7変異runtime検出/compile0/全source byte復帰、diff check0。追加lookup root1+author1/work累計38。
