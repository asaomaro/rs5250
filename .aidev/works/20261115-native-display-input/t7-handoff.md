# T8への接続メモ

- T7はprivate edit/移動/完了だけ。public InputAction/Outcome、AID/send/lock/help/ResetはT8。SysreqはT9の明示Unsupported seamを保ち空成功にしない
- D35: 入力文字やEOFが受理された後のOperator/adjust/sign拒否は受理candidateを保持。Errは外側transaction全rollback。InputApplied.appliedの同時点frameを使う
- F93/D40: auto-enterはAid Enter要求だけ。F86 scenario8 Plus/Exit4行は先行EOF後にAID側mandatory fillが20/cursor2へ拒否する。T7はAid Enter/cursor5が正しく、T8で最終通知/状態を検証する
- character insertのauto-enterはpost-edit effective end、ready=true。overwriteはそのflagを立てない。Dup completionのreadyは非auto時だけ。Source fixtureとt7-numeric-map参照
- source keyProcessedはAccepted/Rejectedだけで決められない。Left field_exited抑止とEnd対象無しは無移動・processed=false、Home同homeはRecordBackspaceのAID側。Tab/BackTab/Newlineはguard拒否でもprocessed=true、char/arrow guard拒否はfalse。明示完了後AID側拒否でもキー処理は完了済み。cursor_move_input/footerとfield_exitedを一律分岐へしない
- hintはControlsだけ。~~左右で無条件clear~~はF99/D44で撤回。wide左右/Tab/BackTab/受理MoveTo/CUでclear、narrow左右は保持、Home/End/Newline/autonext/CF/IC/save restoreは保持。非wide上下はhintを使わず保持。wide Downはrow wrap、Sourceの範囲外Up結果はInvalidAddressでrollback（D39/F90）
- mandatory20の補正は操作別。leaving guardはstart、明示exitはDBCS sessionかつ開始ShiftOut roleならstart+1（F92）。AID側はSourceをrootが再読して確定する。Host14 fallbackをShiftOut roleと同一視しない
- 共有next/previous/self_check *_withを既存Ledgerで使う。readonly public wrappersの新Budgetをinputへ流用しない。BackTabはnative coreの減算前position契約（Sourceのn-1/inclusiveに対しnative strict<）
- canonical Whole Two/Four、NLS物理位置、signed slot、SOSI fixed ownerを共有。RootControlのDirect raw bytesをpublic escapeへしない。Source派生bool/JS値/旧API/reader/移行adapterは要らない
- consumer接続時にKey/character/keyと既存5つのexact dead_code expectsを使用箇所に応じ撤去し、unfulfilled expectを広いallowで隠さない
- rootが原典/実機/Windows/GUI、aidev/state/tasks/stage/commit/Cargo/fmtを持つ。authorは内部codeのみ。T7完了local commit成功とclean確認後にT8着手
