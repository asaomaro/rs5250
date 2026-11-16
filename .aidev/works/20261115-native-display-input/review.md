# レビュー: native欄入力とREAD応答

## 上流文書点検ログ
- design round1: should1。ネット保存master OR mergeのstart0条件を明確化した（D10）。外部/一次照合はroot、内部点検は別context。

- design round2: findings0。architecture round1/2: findings0。tasks round1: findings0。全て内部整合のみの別context点検

## タスク点検ログ
- T1 round1: CHECK ok / FINDINGS0。共通transaction/runtime/保存v2/予算/秘匿と対資産を別contextで点検。rootの追加一次確認D13とF36、4変異/全native再試験を併記。

- T2 round1: CHECK ok / FINDINGS0。count/emit/全予算/直接consumer/ScalarとWireUnit/列挙を別contextで点検。root一次修正D15/D16、6変異と全228再試験はD17/test-resultへ記録

- T3 round1: CHECK ok / FINDINGS0。screen serializer/queued footer/current-only AID/予算/継続と文書を別contextで内部点検。root一次確認F41–45/D18–20を区別し、6変異後にsourceをbyte一致復帰して全native再試験

- T4 round1/2: ともにCHECK ok / FINDINGS0。private classify/encode/span、共有projection、予算/秘匿/数値tableを内部点検。round2はrootがSource case240行を単一fixtureへまとめ、同じUnicode120目標を抽出する修正と全work metadata射影を再確認。外部一次照合F46–50はrootが実施

- T5 round1: must1。重複欄のEraseInputで消去済みsuffixが復活。public GDS回帰の旧実装redを確認し、全Buffer再コピーから消去spanだけのplan/commitへ修正 — 根拠: input/edit.rs::erase、D29 [conv:-]
- T5 round2: must1。欄startが受信Four内部のEraseField/Inputで片割れ消去。public WDSF回帰の旧実装redを確認し、左端が宣言外なら変更前Operator18へ修正。上限2roundのため修正後追加taskcheckは行わず正式reviewへ渡す — 根拠: input/edit.rs::erase、D29 [conv:-]

- [must][conv:-] T7 R1 `input/validation.rs:218/261`: 右寄せの移動元左端が受信Fourの途中でもprefixを移動し、欄外に残る前半と分断する / 対応: 修正済（T7 R1・実EOFでNulltailを作る有効baseline後、検査を外した変異で1 runtime fail/compile error0、byte一致復帰。初期のHost0/表示space fixtureによる失敗は検出件数へ加算しない）

- T7 R2: CHECK ok / FINDINGS 0。D35–D41とF76–F94、bounded dynamic Dup、glyph閉包、hint/保存/累積予算・全private操作の内部整合を点検。root一次照合とnative/変異は独立点検へ混ぜない

- T8 R1/R2: ともにCHECK ok / FINDINGS0。公開単一transaction、gate/processed/SOH footer、AID/queue/完全返信、ErrorText/Reset、予算/秘匿と数値fixtureを別contextで点検。R1後のroot一次訂正F101/D45と変異coverage補強もR2で点検。Source実測/394テスト/14変異は独立点検の件数へ加算しない

- [must][conv:-] T9 R1 `input/dispatch.rs::DisplayState::input`: pending Sysreqの座標/単call予算preflightまでContinuationFailedへ変換した。形検査とper-call limitを候補開始前/致命変換外へ移動。新回帰で座標InvalidPosition、InputBytes0、Commands0の元分類・pending counters/status保持・その後X/Enter成功を確認。rootが旧実装red→修正greenを確認済み

- T9 R2: CHECK ok / FINDINGS0。R1 preflight修正/後続再開、D46–D50/18新試験と13変異補強を含むT9差分の正確性/規約適合を別contextで点検。全体要件/実機/WindowsはT10と正式工程へ残す

- T10 R1: CHECK ok / FINDINGS0。strict先行schema/typed入力/outcome-status/logical replydigest/active Sysreqの全宣言maskと4referenceの内部整合を別contextで点検。9変異runtime検出/compile0/元bytes復帰はrootが別途確認。WindowsGUIのタイミング確認は未解消

- [must][conv:paired-artifact-sync!] cross R1 `control.rs::reset_mdt/erase_one`: T9が保持するinactive global欄をactive配列へ直接参照してpanicする。rootがpublic16組合せ回帰で旧panic→新pass、Source14行/2JVM2入口のF111を確認し、本文/physical MDT消費をchecked physical核へ同期。4退行変異を別記録で検出する

- T10 R2: CHECK ok / FINDINGS0。cross修正のcontrol/回帰/F111と親T10-4境界を含む最終task差分を点検
- cross R2: CHECK ok / FINDINGS0。checked physical消費側の同期、全taskのFrame/Aux/予算/保存/入力/READ/秘匿のtask間不変条件を再点検。正式60 reviewの代替ではない

## タスク点検ログ（T6追記）
以下のT6記録もcoding内の履歴。正式ラウンドは後の別節に記録する。

- [must][conv:-] T6 R1 `input/edit/dbcs.rs:521/579`: DBCS独自上書きが受信Fourの2桁だけを更新しlow側pairを残す。Pure/Only/activeEither combined等で旧glyph全体の置換計画と回帰が必要 / 対応: 修正済（T6 R1・旧実装時の2試験失敗をroot確認し、R2は0件）
- [must][conv:-] T6 R1 `input/edit/dbcs.rs:778/831`: preserve付きDeleteが移動元の意味/Unicode roleへ移動先旧DBCS roleを重ね、ordinary Onlyのnarrow/SOSI/pair混在を破断する。完全glyphのroleを整合して動かす必要 / 対応: 修正済（T6 R1・旧実装時の2試験失敗をroot確認し、R2は0件）

- T6 R2: CHECK ok / FINDINGS 0。D33のR2後小guardとD34追加回帰は上限2回に従い60 reviewで再確認する。独立点検未実施の第三ラウンドを追加したとは扱わない

## ラウンド1（正式review）
- [must][conv:-] `crates/tn5250/src/datastream/input/edit.rs:958` / `input/edit/dbcs.rs:801`: EraseInputがglobal modified欄を列挙し、inactiveに保持されたUnicode Only/active Either欄のstartをactive配列へ未検査でindexする。D48/D51のphysical保持とpanic防止に反する。対応: codingへ差し戻し、rootが公開操作の再現と原典確認を行い修正する

独立read-onlyレビュー補助はCHECK findings/FINDINGS1。rootはAC/価値/規約/保守性と公開input/transaction/READ/保存v2/投影/予算を別途確認した。組込みreview toolは利用不可のためgeneric5観点と独立補助を併用。上の1件以外の未解消指摘無し、既修正taskcheck6/cross1は正式件数へ再計上しない。

## タスク点検ログ（review R1差戻しのT11）

- [must][conv:agents!] T11 R1 `input/edit.rs:942/946` / `edit/dbcs.rs:1131`: global physical化した消去計画が通常Field/Eofにも流れ、跨ぎglyphのplanがactive bufferを越えてpanicし得る。通常編集のactive境界を適用前に検査する。対応: T11内で有効回帰を追加し修正後R2点検

- T11 R2: CHECK ok / FINDINGS0。active宣言境界guard、Field/Eof拒否/全値保持とInput成功、4mode公開非zero回帰を含む同task差分を別contextで再点検。R1は修正済み。正式review R2は別工程

## ラウンド2（正式review）
独立補助はCHECK ok/FINDINGS0。R1のglobal inactive消去panicは8e295f3/D54で解消、T11 taskcheck R1由来の現欄buffer越境もD55のguard/有効Four回帰で解消。R2はR1解消とT11差分の新must/shouldに限定し、未解消0。正式通算must1/should0/nit0（coding taskcheck11件/findings7、cross1は別母集団）。

rootは5観点を併用した。要件: coverage6/6・11task/AC無し0、各ACは正式test R2の実施根拠へ対応。価値: 後続Session/UIが文字編集/READを再実装せず同じpure ownerから利用できる。正確性: original/候補/commit、domain部分受理とErr rollback、READ命令時点、Sysreq continuation/所有/保存・非表示union、T11 physical/active境界を確認。規約: 原典はroot専管・事実独立記述、safe numeric fixtureの通常試験、秘密/実画面非追跡、新規native/current-only保存・Node不要を維持。保守性: role/spanとcount/emit・Frame/Aux/ledgerの共通核を維持し、T11もpredicate/単cell消去を複製しない。

レビュー補助walkthroughは複数責務と複雑な継続/状態を持つ大きな差分のため作成する。組込みreview toolは無いためgeneric5観点と独立read-only補助を併用。人間のPRレビューは未実施、remote無しでlocal branchに着地させる。
