# 作業計画: TN5250画面の共有語彙とpure参照

## 実装方針 / 順序
T1で原版の合成観測と独立目標を保存し、T2で型/安全な借用境界、T3〜T7でpure処理、T8でbounded検証入口、T9で文書/親、T10で凍結後回帰を行う。自前差分のあるtaskは試験・独立taskcheck・strict verify・local commit成功後だけ次へ進む。ACS/原版/一次資料との照合はroot、各作者/点検者へは内部契約の実装/整合だけを委譲する。

subtask化しない（D6）。可変buffer/datastream/Session/UIは追加workで扱う。通常crateはNode/JSON/ACS/I/Oに依存せず、既存wireのAPI/limits/fixtureを変更しない。

## テスト方針
原版の全pure入口をUTF16/undefined/数値等のtag付きで明示採取し、別の未作成先2回とroot別経路の再採取/指紋/serializer故障/CLI拒否を検査する。各caseのtyped/intentional/JS-onlyとoperationを厳密に数える。20型117memberの全値/optional空/false/marker、属性全byte、sentinel/raw/属性/split/keep/UDC/孤立/補助面、全短CS組合せ、位置全範囲/前後/進行/SO、重なり/行境界/UTF16/ラベル/narrow/曖昧、FFW/current/codec/DBCS/自己点検を比較する。

ACS観測32属性、全BMP65536×3分類、準備後modulus1400、FFT通常13440位置/SO7676位置を独立目標とし、逆順/先頭例外/hidden色情報保持/Unicodeの旧ASCII拒否を別manifestへ記録する。全limit zero/exact/1超過/overflow、先行確保検査、公開privacy、tinycodec分割/一括置換一致、候補数/work/失敗時非変更/Debugを確認し重要assertを変異で壊してsourceを復旧する。通常testは保存値とRustだけ。最終両OSworkspace/examples/compiled Nodeなしと既存native回帰を直列実行する。macOS/完全端末/host入力は合格へ読み替えない。

## タスク
- [x] T1: 原版screenの合成保存契約と独立目標・型inventoryを凍結する
      対象: 新 `reference/tn5250-screen-oracle/` と `contracts/tn5250-screen/`、既存 `reference/tn5250-wire-oracle/values.mjs` の再利用、本workの観測/根拠/指紋。参照: research A1〜A7/F1〜F16、design契約保存とD3/D4/D5
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5
- [ ] T2: 全共有modelとscreen用予算・error・検査済みviewを作る
      対象: 新 `crates/tn5250/src/screen/{mod,types,limits,error,search}.rs` とprivate共通walker、既存src/lib.rs、新 `tests/screen_model_contracts.rs` と必要support、型member対応表。参照: research A1/A8、design型/秘匿/上限、architecture ownerと公開境界
      依存: T1
      AC: AC1, AC4, AC5
- [ ] T3: 属性とraw/split/keep sentinelを実装する
      対象: 新 `src/screen/{attributes,sentinel}.rs`、既存screen/mod.rsと必要budget/text共通補助、新 `tests/screen_attribute_sentinel_contracts.rs` とsupport。参照: research A2/A3、design属性/sentinel、D3情報保持例外
      依存: T2
      AC: AC2, AC4, AC5
- [ ] T4: 位置・欄・前後移動と進行/Tab参照を実装する
      対象: `src/screen/search.rs` と必要private submodule/型、`tests/screen_navigation_contracts.rs` とsupport。参照: research A4/F4/F12、design参照、architecture Result/Option/借用signature、D4 known差
      依存: T3
      AC: AC1, AC3, AC4, AC5
- [ ] T5: UTF16文字検索・ラベル/行・曖昧候補とwork境界を実装する
      対象: `src/screen/search.rs` と必要private submodule、既存src/text.rsへJS trim補助、新 `tests/screen_search_contracts.rs` とsupport。参照: research A4/F5/F10/F13、design検索/秘匿/上限、architecture NarrowOptions/候補
      依存: T4
      AC: AC3, AC4, AC5
- [ ] T6: ACS文字分類・欄入力検証と自己点検を実装する
      対象: 新 `src/screen/validation.rs` と数値data、既存screen/mod.rs/型とtext共通補助、新 `tests/screen_validation_contracts.rs` とsupport。参照: research A5/F6〜F8/F14〜F16、design欄検証、D3/D5、既存ebcdic Codec
      依存: T5
      AC: AC1, AC4, AC5
- [ ] T7: 列区切りrunと共通走査・予算を実装する
      対象: 新 `src/screen/column_separator.rs`、既存screen/mod.rs/共通walker、`tests/screen_column_contracts.rs` とsupport。参照: research A6/F9、design列区切り、architecture共通cell検査
      依存: T6
      AC: AC2, AC4, AC5
- [ ] T8: bounded screen検証入口とNodeなし比較経路を追加する
      対象: 新 `examples/screen_probe.rs` と必要dev専用schema補助、`tests/screen_probe_contracts.rs`、必要全model JSON往復support。参照: research A7/A8、design検証入口/全model契約、architecture typed API/serialization境界
      依存: T7
      AC: AC1, AC2, AC3, AC4, AC5, AC6
- [ ] T9: 公開範囲・意図差・再実行と親T10の進捗を同期する
      対象: 新 `contracts/tn5250-screen/README.md` / `docs/reference/tn5250-screen-compatibility.md`、README/AGENTSの検証前提、親20261114-rust-webview-migrationのtasks/decisions。参照: research A8、design/architecture全体、各taskの検証記録
      依存: T8
      AC: AC1, AC2, AC3, AC4, AC5, AC6
- [ ] T10: test工程で凍結後の両OS/全compiled Nodeなし/nativeを最終検証する
      対象: workspace fmt/build/examples/clippy/test、全compiled/screen_probe、両OS既存起動/SCS nativeとWindows helper、本work test-resultと親進捗。参照: research A8、design全AC、architecture検証入口
      依存: T9
      AC: AC1, AC2, AC3, AC4, AC5, AC6

## 留意点
各taskは前のlocal commit成功後に開始する。元のfixtureを都合よく補正せず、差の新targetと旧snapshotを保持する。型外JS観測・controlled ACS table・raw fieldと公開trim wrapperを正常な実機入力へ読み替えない。予定外の対象へ探索が必要なら回数/理由を記録し、新taskが必要ならACも明示する。
