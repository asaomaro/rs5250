# 検証記録: screen primitives

## T1: 実装前の保存契約

- 原版の合成観測36,052件。attributes265 / sentinels867 / positions125 / navigation23,453 / search2,158 / validation8,659 / columns525、model33
- 分類は通常34,561 / 意図差1,440 / JS-only51。意図差はUnicode分類1,400（実際に旧結果と違う225＝新許可98/後段error127、旧一致1,175）・曖昧診断36・privacy2・geometry2。scope.jsonは保存値の件数でありRust合格数ではない
- rootが別の未作成先へ3回採取し全23,175,134byte完全一致、SHA256 `4a07f7f633fb68b4e91b0ab7d069321c60c4f3e57cf4ba9d6ef49fcb73a0b722`。T1指摘修正後の再採取も同じSHA。model/args/結果のtagをPython別経路で326,234node検査、型20宣言/13interface/117memberがall_members_0の全keyと一致
- source/base/ebcdic/tn5250の127指紋をrootが再検査。対象pure5moduleは原版のESM設定に合わせたTypeScript ESNext transpileでsrcから出したJSがdistと全byte一致（transpileModuleのNodeNext単独ではpackageのESM判定が無いので、初回のCommonJS差は実装差ではない）
- 実ACS別JVM各2回の属性32/BMP分類全65536×3/自己点検raw1400とJS trim準備後1400/FFT8layout×1920/SO4layout×1920を別の観測JSONへ保存。対象goalへ通常FFT13,440位置とSO7,680位置を明示変換。通常nextの8位置はactual内部例外→pure helperの保持位置への投影、SO Backtab起点の4例外は完全dispatcher未確認として除外し、実キーの数値観測へ読み替えない
- columns全525caseをPython regexの連続1groupという別経路で計算し原版結果と一致。ACS分類rangeの順序/非重複/許容総数2812/375/371、全navigation goalの型、型117member、出所SHAをroot検査
- original TypeScriptと実ACSのsource/comment/class/jarは取り込まず、元TS型inventoryと数値事実/自作採取器だけを保存。実機本文/識別子/秘密無し。今回hostへ新入力は送っていない

## T1: 採取器の拒否と故障注入

最初のCLI検査では重複case IDを拒否し、1x1 geometryの重複row/col候補をSetで除いてから凍結した。完成後のCLI負例7（引数無し/不足/過剰/既存出力/原版内/原版alias/出力親alias）はexit1・stdout無し・固定stderr、canary不変/原版内出力無し。初回故障5も出力未作成で拒否した。

独立点検round1でload/refの採取器故障を元例外に誤分類し得るshould1件を受け、report後にowned helperのOracleFailure化と異なるfield参照拒否へ修正した。loadを2回目（元call catch内）だけ失敗、返却field投影、foreign field、column前処理、復元、結果serializer、case抜け、IDだけ保つ別入力、IEEE tag復元の9変異を各outside copyで実行し、全て採取全体を固定stderr/exit1/未作成出力で拒否。CLI7＋故障9の16条件は全成功、実production sourceを変更せず、修正後再採取SHAも不変。証拠はoracle-guard-observations.json、実行した自作driverはscratchの`/tmp/ts5250-screen-oracle-negative.py`。

## 未検証の穴

Rust screen実装/通常試験/compiled/native最終回帰はT2以降。原版保存契約とACSの数値目標を作った段階であり、Rustや完全キー操作/host/Session/UIが成功したとはしない。完全dispatcher/逆順tableのhost作成、macOS実機は未確認。
