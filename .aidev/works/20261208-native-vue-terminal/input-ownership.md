# 入力制御の接続方式: 利用者判断用

## 確認できた違い
- 元Vue: ScreenGrid.vue::onInputKeydown/onPaste/onComposition系がブラウザー内の編集を更新し、EmulatorPaneとsession storeに未送信入力を保持する。session-controller.ts::sendKey（1264行以降）がEnter/Fキー等で編集済み欄とカーソルをまとめる
- 元Node側: packages/tn5250/src/session/session.ts::setField（521行以降）が非表示の未変更部分を内部の原値へ戻し、欄の文字種・DBCS幅・符号化等を検証して値を設定する。単なる文字列の無検証上書きではない
- 現Rust側: datastream/input.rs::InputActionはCharacter/Key/Aid/MoveTo/Pointer等の操作単位。session/conversation.rs::interactが版・認可・候補を管理する。編集済み欄の集合を確定する入口はまだない
- 現designの「各打鍵をRustへ送る」案はRustの現在の入口に沿うが、元Vueの入力制御をそのまま流用できることを意味しない。画面枠だけの再利用で、入力制御まで再利用したと主張しない

## A: 元Vueの入力制御を維持する（推奨）
画面・選択・貼付・IMEと未送信編集は既存Vueが扱う。Rustへ、現行画面版に対して編集済みの欄とAIDを検証・確定する新native APIを追加する。公開APIは旧WS/RESTを復活させず、非表示の保持部分を生byteや旧JS sentinel文字列で表す互換形式も新設しない。nativeな意味データ・保持参照と版で設計する。

- 利点: 利用者の既存の操作と実装資産を最も維持できる。文字入力を毎回HTTPの往復に結び付けずに済む
- 変更: UI内の未送信編集を認め、Rustは受信した確定データを検証・commitする。AGENTSの「共有端末編集規則はRust側の所有元」と、クライアント側の下書き編集の範囲を明確化する必要がある
- 必要な実装: native draft確定・非表示保持・DBCS/継続欄・カーソル・AIDの所有/拒否/結果不明の契約。文字列を既存の1打鍵APIへ単純再生すると、auto-enter等が途中送信を起こしうるため、その代用はしない

## B: Rustの毎打鍵処理を維持する
Rustを1打鍵ごとの編集状態の所有元とし、元Vueの描画・画面枠を再利用する。Vueのキー・IME・貼付・カーソル/選択の接続処理はnative操作へ合わせて変更する。

- 利点: 現RustのInputActionと版付き入力の構造を維持できる
- 変更: 元Vueの入力制御の一部を変更・再構成する。元のローカル編集とRustの編集を二重に適用しない仕組みが必要で、API URLの差替えだけでは済まない
- 必要な確認: 操作の同等性、応答待ちとIME/貼付/矩形選択の保持、実OS入力とfocus。実測前に操作感を同じと主張しない

## 判断を求める理由
既存Vueの画面に加えて入力制御を維持する方針と、既存Rustの毎打鍵所有をどちらも無変更では採れない。Aは入力の下書き/確定境界を変更し、BはVueの入力制御の一部の再構成を伴う。2026-12-05追加のAGENTS規約は、再実装・UI置換の着手前に具体的な理由・代替案・機能/操作/品質/外観/保守への影響を示して明示承認を得るよう求めている。

## 判断前に完了した範囲
T1の固定元Vueの取り込みとNodeなしbuild/型検査、T2のマスク済みnative field metadata/API clientと対象試験・実HTTP失効確認。各taskはcommit/push済み。元ScreenGrid/EmulatorPaneの操作処理はまだ変更せず、通常のweb配信も維持する。進捗受入は加点しない。

独立点検: CHECK ok / FINDINGS 0。両案の変更範囲と未承認・未実装・未検証を区別していることを確認。
