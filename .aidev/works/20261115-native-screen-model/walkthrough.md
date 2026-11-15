# レビューガイド: native画面モデル・参照・静的文字規則

## 変更概要 / 目的
新規製品の画面基盤をRustへ追加した。旧JS型/保存形式/初回移行の維持ではなく、物理桁・Unicode scalar・private host byteを分け、後続の命令処理と各frontendが共通の参照/静的規則を使えるようにする。27の製品ファイルに及ぶ差分と複数の安全境界のため、このガイドを作成する。

## 重要ポイント
- model.rsを先に読む。Screenはimmutable、raw/cellsはprivate。全重複hidden欄とcell属性をORし、Two/Trail両側へ閉じてからPublicWalkerが公開値を作る。snapshot/text/searchへ別の秘匿判定を置かない
- field.rs/reference.rsでは、定義順とstandard listを分け、Progressionの未指定/Sequential/Toを区別する。NavigationStateは欄から導出しない。原典の条件優先と実測による訂正はD5/D7/D8へ戻る。clearFFTでstateが残る特定経路の観測を、全clear経路の寿命へ一般化しない
- search.rsはscalar KMPとquery長ringで物理spanを返す。query/prefix/ringと全走査Workを先行予約し、count後にMatchesを検査して結果Vecを確保する。Two/補助文字/overlap/row境界の単位に注意する
- validation.rsは1scalarの静的判定であり、完全な入力操作ではない。CCSIDとform/幅/文字種を分け、host byte検算をString変換やtrimへ通さない。max_return_bytesの欄全体返却検査はD9として後続へ残す

## 検証の読み方
[test-result.md](test-result.md)のCargo159/158、各32本Nodeなし再実行、native起動5/SCS4ケース85操作は別の母集団。通常試験のnumeric目標はACS/Java/Nodeを起動せず、元となる原典読解/複数JVM/接続直後buffer metadata（GDS受信未確認、D11）はresearch/measurement-evidenceに残す。signed72観測中66scalarだけをRustで実行し、孤立surrogate6を型外と明示する。

## 未確認 / 次の責務
完全datastream/editing/READ/Session/transport/trace/PrinterSession/新UI、OS IME/clipboard/実印刷/PDF、macOS実機、長時間運転は完成していない。詳細は[native-datastream-handoff.md](native-datastream-handoff.md)。親T10を完了扱いにせず次のworkへ継続する。
