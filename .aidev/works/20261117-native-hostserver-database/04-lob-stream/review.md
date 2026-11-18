# 点検記録

## タスク点検ログ

### T1 R1

CHECK: ok
FINDINGS: 0

一括と逐次で共有するdecode、全分割点、状態更新順序、carryの上限、失敗時canary、出力長とEOFを差分から独立確認しました。


### T2 R1

CHECK: ok
FINDINGS: 0

遅延台帳の保持費用、複数方向と親、本人と実execution、符号付きhandleを使うwire context、確認前の非回収、親回収後のRPB非再利用、予算不足での非公開を独立点検しました。

### T3 R1

- [must] 実行時のmarker返信に、準備時と同じ入力LOCが含まれると既存分岐が拒否する。native型・配置・方向とlocator metadataが一致する返信を認め、handleが変更された場合は返信・診断を保ったまま閉じる回帰を加えた。出力markerの拒否は維持する — 根拠: client/database/registry.rs::ReservedExecutionGuard::inspect_markers [conv:-]


### T3 R2

CHECK: ok
FINDINGS: 0

R1の指摘に対する同一入力定義の受容、不一致時にdiagとmetadataを保持する閉鎖、出力marker境界を確認しました。


### T4 R1

CHECK: ok
FINDINGS: 0

送信前の所有元・unit・cap、同じ絶対期限と実execution、同じ返信backing、現在長と要求・本体を照合する終端、診断保持と閉鎖を独立点検しました。


### T5 R1

CHECK: ok
FINDINGS: 0

入力locatorの所有元、codec・単位・上限、応答と長さを一つの絶対期限・操作予算に保持する経路、長さ取得に失敗した際の書き込み応答と実接続の閉鎖を独立点検しました。
