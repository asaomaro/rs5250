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

### T6 R1

- [must] 同じprepared metadata内の別markerが同じhandleを指すとき、free後の空き台帳から旧handleを再発行できた。解放履歴のmarkerが指すhandleも課金付きで照合し、元のmarkerと別markerからの再発行の両方を拒否する回帰を加えた — 根拠: client/database/registry/locators.rs::Resources::input_from_metadata [conv:-]


### T6 R2

CHECK: ok
FINDINGS: 0

同じhandle hintを持つ別markerからの再発行防止と、解放手順の所有元・返信証拠・未解決時の物理閉鎖を独立再点検しました。

### T7 R1

- [must] 受信後のValueBytes・保持・作業量上限超過も文字内容の不正と同様にReadyへ分類していた。文字内容のInvalidValue／MappingErrorだけは既に検査済みのraw会話を保持できる。上限・期限超過や内部エラーはraw診断を保持して実socketを閉じるよう修正し、DB所有中にpeer側でEOFを確認する回帰を更新した — 根拠: client/database/lob/text.rs::decode_failure、親design「予算・秘密と異常系」 [conv:-]


### T7 R2

CHECK: ok
FINDINGS: 0

受信後の予算／期限超過を検知した分岐から証拠保持と実socket閉鎖へ到達すること、文字内容だけの変換エラーがdevice側のraw所有を保つことを再点検しました。

### 横断点検

CHECK: ok
FINDINGS: 0

逐次変換、入力bindingと出力fetch、raw read／write／text、明示解放と親の手順を通して、metadataからの単位、所有元と世代、診断と接続状態、保持と操作予算を独立点検しました。

## 正式レビュー R1

CHECK: ok
FINDINGS: 0

要件と設計の子04範囲、試験構成と件数、各OSの差、起動確認、05と06への未検証範囲を差分・台帳・検証結果から独立照合しました。横断点検とタスク点検の解消済み指摘は正式レビューの件数に加えていません。

### T8 R1

CHECK: ok
FINDINGS: 0

書き込みに限る空拡張結果の受理、本文・重複・未知CPの拒否、解放と長さ取得の境界、合成peerの回帰を独立点検しました。

## 差し戻し後の正式レビュー

判定は承認。must、should、nitは各0件です。書き込みだけに許す空CP、長さ確認、解放、予算と所有、両OSの正式試験を独立に点検しました。6,366件は構成別と再実行を含む集計です。初回不合格、Sourceの形の確認、修正後のLinux・Windows各2回の実機成功を個別に記録しました。WindowsのSCS操作、ログ付き表のrollbackと取消の実際の中断は親の検証へ引き継ぎます。
