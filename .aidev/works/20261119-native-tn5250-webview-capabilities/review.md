# 点検 — TN5250の端末能力とTauriのWebView入力

## T1

CHECK: ok
FINDINGS: 0

標準を既定とし、接続のプロファイルからD9/70の返信まで同じ型が渡ること、CCSIDとUnicode、D9/72の独立を点検した。

## T2

CHECK: ok
FINDINGS: 0

本物のGDS返信によるホストの分岐、標準と拡張、窓・選択のワイヤと公開版、TCP終了を独立点検した。

## T3

CHECK: ok
FINDINGS: 0

接続の所有と取消順、版付き操作、件数制限、画面投影と秘匿、異なるオリジンと条件付き取得の入口を独立点検した。

## T4 R1

- [must] 一律の窓枠がホストの空白枠や非表示枠を上書きする。物理セルの枠をそのまま描画するよう修正した [conv:-]
- [should] 取消後にも送信待ちのClickが残る。ポインターの取消世代をPressの前と受理後に確認するよう修正した [conv:-]
- [must] DOMのterminalAvailableがRustの固定イベントから落ちる。許可項目と両OSの検査を同期した [conv:-]

## T4 R2

CHECK: ok
FINDINGS: 0

窓枠、ポインター取消、Tauriの起動観測に関するR1の3件を再点検した。

## T5 R1

- [must] Linuxの対象をウィンドウ名だけで選ぶと別のウィンドウへ入力しうる。専用Xvfbと起動した子PIDの検査を使うよう修正した [conv:-]

## T5 R2

CHECK: ok
FINDINGS: 0

公開のTauri画面、試験対象の隔離、実際の入力からホストの返信、記録と未検証事項の対応を独立点検した。
