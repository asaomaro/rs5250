# 決定記録

## D1: 全consumerの検証probeは閉じたscenarioで提供する
- 背景: 親tasks T5は新規hostserver_program_probeとblackbox/横断失敗/公開手順を凍結している。既存の低位APIは任意program/commandを扱えるが、検証で任意の業務を実行する必要はない
- 決定: readonly（現在job/標準getter/標準定義/存在検査）と明示own-QTEMP queueのscenarioを分け、全consumerを既存CommandClientから通す。自由なcommand/target/旧JS値/任意XMLの診断口を増やさない。比較はRAM内だけ、receiptは固定分類/数値/boolに閉じる
- 理由 / 代替案: 任意操作DSLを先に作る案は検証より広い公開契約と認可/秘密表面を作る。旧形式JSON wrapperも新規native製品の方針に反する。低位Rust APIの能力は既に子01〜04で提供し、上位HTTP/MCP/UIは後続で個別に設計する
- 影響: 子tasksは6直列に分解し再分割しない。共通化は既存native例の有界admission/stdioだけで、認証/bootstrap/wire ownerは既存libraryを使う。実機/Source/Cargo/OS/変異/工程はroot所有を継続する

## D2: 子05の通常検証と親の結合検証を分ける
- 決定: 子05はcompiled helper/blackbox/合成childと公開手順を単独で検証する。安全live、Source/Linux/Windowsの別経路2fresh反復、全workspace/Windows launcher/GUIは親統合testで実行する。各子test-resultの未検証の穴を親確認表へ渡し、通常成功で実機の空欄を埋めない
- 安全条件: queueはQTEMPだけで事前不在と作成成功を条件に削除し、破損/取消時はremote完了不明を保持する。実資格情報/識別子/payload/digestを追跡せず、通常CargoはNode/Java/ACS/liveを使わない。明示local secret入力は実行プロセス内だけで受け、内容をagentの出力へ出さない

## D3: 共通failure最大予約は後続command phaseも含む
- 背景: T1共通化後、rootはmaximum_failureのphaseがauthenticateに固定されていることを実読した。既存H1 probeの範囲より、共有helperのphase_nameは既にcommand_attributesも返せる。rootが全14Kind/16Phase/3Deliveryの現在集合を数値上限host RCで組み合わせる独立oracleを追加すると、exact1の行動失敗になった
- 決定: 最大failure receiptは最長の現在labelであるcommand_attributesを使う。通常出力は変えず、I/O前の保守的な予約を共有consumerへ広げる。new probeで足りなくなってから送信後にlocal output failureを返す案は採らない
- 影響: commentはこのD3を参照する。共通化は既存native検証の責務だけで、library/auth/transportや旧Node互換を追加しない。root発見を独立taskcheckの件数へ混ぜず、補正前redと復元後のOS検証を別に記録する。T1の現在アンカー内の調査なので追加探索0

## D4: T1の抽出はnative例支援に閉じ、compiled mainも毎回検証する
- 決定: Configurationのclosed field/ports/CA/timeouts、strict unsigned/Sensitive/UTF16とowned credential admission、stdio/Count/encode/reserve、固定client failure分類をexamples/support/mod.rsへ移す。operation/request schema/runtime/evaluateは元probeに残し、pub(super)以外の公開API/認証/bootstrap/transportを追加しない。旧Node互換の維持ではなく既存native境界の共有である
- 検証方針: author3unit＋rootの全failure最大1unit/escaped duplicateとfloat UTF16の2blackboxが新規6関数。既存probe6blackbox/3unitも維持する。floating値は65/85へ変換すればvalid ASCIIとなり、不正surrogate/NULの別拒否へ隠れない。escaped keyはdecode後の同じmemberとして拒否し、先行attributesのloopback接続も起こさない
- 反証: 11種類はsemantic重複、float coercion、stdin lookahead、serializer上限、encode後alloc、reserve上限、flush、plaintext trust roots、timeout上限、Sensitive上限、旧最大phaseを個別に壊し全てexact1行動失敗で検出した。blackboxは別mainをspawnするため変異ごとにstandalone exampleをbuildし、古い成果物を使わない。最後に原文SHA256の一致を確認して復元し、最終両OSを再検証する
- 限界: 消去試験は所有したinitialized live領域の安全な検査で、旧allocationの解放後読取り/新unsafe observerを追加しない。caller/serde/依存/allocator/OS/register全copyの消去保証ではない。最初のroot helperはformat文字列のbrace1箇所でcompile拒否になり修正したが、製品不具合/行動反証へ数えない。usual testのNode/Java/ACS/live依存を増やさず、commit前の秘密検査も以後uvの明示env-file＋Python標準libraryで実施する
- 影響: taskcheck R1は0件。root/authorの追加探索はいずれも0。strict/明示stage/秘密検査/local commit/clean確認後にT2へ進み、本taskで後続scenarioの実機成功を主張しない
