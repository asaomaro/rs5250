# 仕様 — 利用経路別の受入進捗

## 概要
親T1〜T14を固定大分類として各1/1、分類内を固定分数の受入単位にする。主指標は受入分数和／14、補助指標は全経路を受入済みとした分類数／14。従来の親チェック8／14と旧概算60％は来歴として記録し、新指標との実績比較は行わない。

## 依拠する既存の事実
research R1〜R5に参照実装、親の14分類、OSと実機の確認範囲を記載した。原典は親tasks.mdおよび各workのtest-result.mdとreview.md。受入状態の根拠はファイルの存在だけでなく、経路の操作・環境・結果を本文で照合する。

## 対象とデータ
progress.jsonはbaseline、as_of、source_revision、basisへの参照、previousへの参照、分類と経路を持つ。各経路はid、title、environment、acceptance（完了操作と必要な検証）、weight、origin、status、remaining_kind、note、evidenceを持つ。acceptedだけ加点し、evidenceのimplementation、integration、reviewを必須とする。remaining_kindはunimplemented、unverified、unknown_scope。

progress-basis-v1.jsonは初版の定義を固定し、各分類とその初期経路のid、title、環境、受入条件、weightを保持する。初期経路ごとにoriginを固定する。細分化は同じorigin内の分数を配分し、origin別の総和が元の重みと一致する必要がある。定義変更は基準版を上げ理由を記す。同じ基準版では前回と定義を完全一致させる。分類の追加削除は通常更新で拒否する。

## CLIと報告
標準ライブラリのFractionで厳密に計算する。--data、--previous、--json、--write、--checkを提供する。既定のpreviousは初版のstatusスナップショットを指す。初回は前回なし、開発増分として比較不能と明記。同版は重み差とポイント差、新受入・取り消し経路、残りを出す。版跨は差分を計算しない。--checkは生成文書とJSONの一致を検証する。曖昧な50％の状態は持たない。分数を表示し、百分率は小数1桁で丸める。

## 証拠と棚卸し
大分類の既存の責務を維持し、T9の公開ライブラリ等は独立利用契約の受入として検証する。製品への結線はT13で残す。OS別経路は同じ受入条件を使う。受入済みだけの分割を避け、未実装のSQL業務、CLI/TUI、MCP両輸送、VS Code、HLLAPI、自動出力、各OS配布も独立単位へ分ける。既知の関連プリンター失敗時fallback差は未検証へ留保する。

## 異常系
重複JSONキー、IDの重複、分類欠落、非正規分数、重み総和、証拠パスの逸脱・欠落、acceptedの三種証拠不足、同版の定義変更、originの重み喪失、差分報告のずれは非0終了。証拠内容の適合は独立レビューで検査する。

## 受け入れ基準との対応
- AC1: 14分類の固定basisと経路の証拠を独立点検する。
- AC2: Fractionによる集計、初版、同版、別版の比較と経路リストを試験する。
- AC3: 不正台帳と変異でCLIの拒否、重み保存、生成ずれを検証する。
- AC4: policyと案内文書を同期し、CLI自身をaidev smokeに含め、正式レビューとmain反映を行う。

## 構造と工程
既存製品のコードには変更を加えず、JSONを唯一の状態台帳、basisを定義の基準、Pythonを計算の所有者とする。新しいサービスや複数実装層がなく、architecture工程を追加する必要はない。
