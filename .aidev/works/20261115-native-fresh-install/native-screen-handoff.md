# 次のnative screen workへの引継ぎ

## 方針
親T10は未完了。旧 `native-tn5250-screen-primitives` workは再開しない。旧Nodeの型20/117member/JSタグや検索UTF16 offset、旧snapshot受付を要求せず、新規製品の画面・欄・属性・編集・命令適用に必要なnative modelを設計する。製品への初回移行・互換adapterは作らない。

## 調査の起点
- ACSのDS5250/PS5250/Field5250/FFT5250/Save5250等の実コードをリポジトリ外へ展開して直読する。既存researchの観測は索引であり、記憶や要約だけで設計を確定しない
- wireは`crates/tn5250`のowned event/GDS/raw unit・明示予算を使う。byte/物理column/Unicode scalar/UTF8 byteの単位を別に持ち、旧型と同じだからという理由でunit配列を新公開modelへ広げない
- `crates/ebcdic` lower codecはwireに必要なrawUTF16、保存用はString。補助文字とDBCS継続桁は情報を失わず扱う。画面の隠し文字/rawは外部へ漏らさない
- 当時のscreen researchにhidden色保持/FFW Unicode分類/FFT例外などの観測がある。新設計の採否は原典と複数測定で再確認し、ACSの情報損失例外を推測で増やさない

## 検証と安全
合成命令のnative直接期待と各cut/budget/失敗原子性を先に定義する。実機で確定できることはread-onlyで複数経路確認し、できない部分は未確認とする。秘密envは読まない。利用者/host資産を変更する診断は今回許可されていない。

新しい端末UIはrepo内web/へ結線し、旧Vue distや旧bootstrap APIを復活させない。Windows必須、WSL/Linuxと両実WebViewのGUIは直列。実IME・clipboard・印刷/保存・Session/socketはpure screen試験とは別の観点として残す。

## 継続順
新workをrequirements→research→design（独立対抗点検）→必要なarchitecture→tasksへ進め、タスクごと独立点検/検証/local commit成功を確認して次へ。screenのseamを終えた後もdatastream/Session/transport/trace/PrinterSession/hostserver/他端末/各提供形態/新規設定/配布の未完了へ続ける。中間pushはしない。
