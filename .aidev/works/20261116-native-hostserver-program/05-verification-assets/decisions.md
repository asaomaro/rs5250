# 決定記録

## D1: 全consumerの検証probeは閉じたscenarioで提供する
- 背景: 親tasks T5は新規hostserver_program_probeとblackbox/横断失敗/公開手順を凍結している。既存の低位APIは任意program/commandを扱えるが、検証で任意の業務を実行する必要はない
- 決定: readonly（現在job/標準getter/標準定義/存在検査）と明示own-QTEMP queueのscenarioを分け、全consumerを既存CommandClientから通す。自由なcommand/target/旧JS値/任意XMLの診断口を増やさない。比較はRAM内だけ、receiptは固定分類/数値/boolに閉じる
- 理由 / 代替案: 任意操作DSLを先に作る案は検証より広い公開契約と認可/秘密表面を作る。旧形式JSON wrapperも新規native製品の方針に反する。低位Rust APIの能力は既に子01〜04で提供し、上位HTTP/MCP/UIは後続で個別に設計する
- 影響: 子tasksは6直列に分解し再分割しない。共通化は既存native例の有界admission/stdioだけで、認証/bootstrap/wire ownerは既存libraryを使う。実機/Source/Cargo/OS/変異/工程はroot所有を継続する

## D2: 子05の通常検証と親の結合検証を分ける
- 決定: 子05はcompiled helper/blackbox/合成childと公開手順を単独で検証する。安全live、Source/Linux/Windowsの別経路2fresh反復、全workspace/Windows launcher/GUIは親統合testで実行する。各子test-resultの未検証の穴を親確認表へ渡し、通常成功で実機の空欄を埋めない
- 安全条件: queueはQTEMPだけで事前不在と作成成功を条件に削除し、破損/取消時はremote完了不明を保持する。実資格情報/識別子/payload/digestを追跡せず、通常CargoはNode/Java/ACS/liveを使わない。明示local secret入力は実行プロセス内だけで受け、内容をagentの出力へ出さない
