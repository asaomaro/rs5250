# タスク検証記録

## T1: screen基礎（2026-11-15）
- screen専用error/resource/7limitsと原子的Budget、checked geometry/明示wrap、32attribute/7色/CS/hidden例外を追加。Node/外部/runtime依存追加無し、既存wire型/予算は変更しない
- Linux/Windows TN all-targetsは各71試験（従来67+新primitive4）、fail0。Windows examples事前build、両OSclippy -D warnings、fmt/diffcheck成功。root Windows driver scratch /tmp/ts5250-screen-windows.py t1、ログcache native-screen-t1-*
- rootは通常tests/dataの32numeric rowが実ACS二run観測と同一なことを検査。unknown224属性拒否、hidden/CSの明示集合、4geometry全位置のroundtrip/wrap、zero/exact/overflow/composite原子性とsafe診断をnative直接検査。vector内件数をCargo4へ足さない
- 4変異（geometry exclusive-end/limit exact/複合課金の部分更新/hidden2F色情報破棄）をassertが検出、全source byte復旧後に最終4試験再pass。独立taskcheck T1 round1 CHECK ok/FINDINGS0
- 実画面の新model/欄/参照/入力規則や実端末は未実装。既存native GUIはT6で必要回帰とし、本taskの71件をUI/Session完成の証拠にしない

## T2: native欄metadata（2026-11-15）
- native FieldSpec/FFW8shiftと各flag/adjust/実効field-exit、4DBCS種別/continued/progress/Unicode/self-checkを追加。本文/旧stringID/旧shape受付を持たず、全体progress解決はT3へ分離
- rootがactual ACS Fieldの270length組合せと全65536FFW×11predicateを別JVM2run確認。長さの条件優先をD5で訂正し、DBCS Only/Pure/Either＋M10/M11の34桁を許容。通常testへnumeric270目標と65536件のbitmask binaryを切出し、source/hash/意味を明記。compiled libraryはACS/Java/Nodeを呼ばない
- Linux/Windows TN all-targets各77件（従来71+新field4+root独立数値2）、fail0。両OS examples事前build/clippy、fmt成功。Windows scratch driver t2-finalとcache native-screen-t2-final-*。root新testのchunks_exact lintをas_chunksへ直し、最終両OS再pass
- 範囲/短DBCS/continued跨行/progress0の4変異と旧blanket33への戻しを作者が検出・byte復旧。rootもeffective-exitを明示bitだけへ戻す変異を独立ACS65536targetが検出し完全byte復旧、最終全77試験pass
- Unicode返却byte上限はOption<u16>、未指定None/Some0拒否。未知CCSIDはmetadataとして保持し実encoding可否は後続validatorが判定。独立taskcheck T2 round1 CHECK ok/FINDINGS0。root数値vector件数をCargo77へ足さず、実キー/完全DS/Sessionの完成へ読み替えない
