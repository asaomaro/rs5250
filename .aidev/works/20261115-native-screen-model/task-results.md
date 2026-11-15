# タスク検証記録

## T1: screen基礎（2026-11-15）
- screen専用error/resource/7limitsと原子的Budget、checked geometry/明示wrap、32attribute/7色/CS/hidden例外を追加。Node/外部/runtime依存追加無し、既存wire型/予算は変更しない
- Linux/Windows TN all-targetsは各71試験（従来67+新primitive4）、fail0。Windows examples事前build、両OSclippy -D warnings、fmt/diffcheck成功。root Windows driver scratch /tmp/ts5250-screen-windows.py t1、ログcache native-screen-t1-*
- rootは通常tests/dataの32numeric rowが実ACS二run観測と同一なことを検査。unknown224属性拒否、hidden/CSの明示集合、4geometry全位置のroundtrip/wrap、zero/exact/overflow/composite原子性とsafe診断をnative直接検査。vector内件数をCargo4へ足さない
- 4変異（geometry exclusive-end/limit exact/複合課金の部分更新/hidden2F色情報破棄）をassertが検出、全source byte復旧後に最終4試験再pass。独立taskcheck T1 round1 CHECK ok/FINDINGS0
- 実画面の新model/欄/参照/入力規則や実端末は未実装。既存native GUIはT6で必要回帰とし、本taskの71件をUI/Session完成の証拠にしない
