# 決定記録

## D1: 旧Node互換を本体要件から撤回し、削除を先行する

- 背景: ユーザーは「本体コードに初回の移行や互換性に関するコードを持つのは無意味」「完全に新規の利用ユーザー向けで構わない」と明示した
- 決定: 新規ユーザー向けを正典とし、旧API/旧保存形式/JSの癖の維持を要件から外す。必要時のコンバータは別program。screen-primitives workは旧型全member互換を前提とするためCLIでabandonし、T1保存値だけの984a657を履歴として残す
- 理由 / 代替案: 旧設計を維持したまま将来の処理だけ禁止すると、現在のJS数値/旧glyph表現等が本体へ残る。既存codeを棚卸しして削除/置換し、必要な通信・印字・安全機能だけを根拠付きで残す
- 影響: 親AC4/T7/TS API互換方針も更新する。親の全機能Rust化/Tauri採用/Node排除/Windows必須/ACS正典は継続。各taskでlocal commit後次へ進む指示も継続する。full採用は共有model/API/通常試験を変更するため

## D2: nativeの意味を保持し、旧表現だけを撤去する
- 背景: research F2–F9と二つの内部監査で削除対象とprotocol上必要な表現を分離した
- 決定: SQLはString/byte offset、loggerはimmutable文字列contextと単一sink、CCSID819はISO8859_1、932/943は各IBM UCM数値表、SCSは通常body+optional paintを採る。raw UTF16全廃や全行paint化はしない
- 理由 / 代替案: UTF16全廃は実CCSID/ACS ENVを壊し、全行paint化は不要な出力量を増す。WHATWG ShiftJISの継続は実IBM943と異なる。ICUが空出力にする未定義文字も明示置換し情報欠落を数える
- 影響: source互換は要求しない。通常試験はnative仕様へ置換し、過去の全member/snapshot一致は廃止。UCM932の実ホスト一致は未確認で記録を維持

## D3: 直列6taskで新規native仕様へ整理する
- 背景: 複数crateだが今回の単一方針変更を一体で検証する。producer/consumer/API試験は各taskで同時変更が必要
- 決定: subtaskは作らず単一tasks.mdの段階commitとする。各task完了の検証/点検/strict/local commit成功後に次へ。T6は全体検証と記録をcoding内で行い、その後のtest工程でもACを照合する
- 理由 / 代替案: base/charset/TN/SCSの各切替を緑のcommitで確認でき、subtask階層追加は状態管理を増やす。ユーザー指定に従い独立taskの並行実装もしない
- 影響: T1–T6の完了後も全体rewriteの未完了へ続く。旧screen workを再開せず新native screen workを起こす

## D4: T1の空白module撤去にSCSの直接consumerを同時同期する
- 背景: T1実物読解でscs text.rs/decoder.rsにもis_js_whitespaceの参照があり、内部監査の「testのみ」という切分けが不完全だった
- 決定: T1でこの二callsite/importだけをchar::is_whitespaceへ替えてbase旧moduleを完全に除去する。glyph等T4は先行しない
- 理由 / 代替案: 旧symbolの一時adapterを残すよりproducer/consumerを同時に変更し、緑のtask commitにする。原版結果に合わせるための空白集合は新規製品要件で不要
- 影響: T1対象アンカー補足。探索追加1件として記録し、baseに加えSCS試験を行う

## D5: 旧Vue起動のための空APIと通常smoke依存も撤去する
- 背景: rootの入口監査でserver::handleの/api/me・systems・sessions-config・versionは旧Vueを起動するための空互換応答で、native-smokeとREADMEも元repoのVue distを通常起動に要求していた。初回移行コードは無いというF1とは別に、稼働する旧API互換が存在する
- 決定: T5でこれら旧bootstrap handlerを削除し、新規の小さな製品foundation資産をrepo内へ置く。healthz/静的配信と未実装境界だけでNodeなし起動を検査する。新機能UI/APIは後続。designの「暫定で旧bootstrapを残す」は撤回する
- 理由 / 代替案: 名前だけ新UI用と読み替えて旧API応答を残すのはユーザーの不要互換削除指示に反する。元repo未buildでも新規利用者が起動できる構造が必要
- 影響: T5対象にserver::handle、desktop起動probe、Linux/Windows launcher smoke/helper、fresh assetsを追加。旧WSwitness撤去と同taskでpaired変更。設計の補正を独立点検へ出す。T1の実装範囲は変わらない
