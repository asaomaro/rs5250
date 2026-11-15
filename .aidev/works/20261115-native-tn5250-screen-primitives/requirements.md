# 要件: TN5250画面の共有語彙と純粋な参照・検証

## 背景 / 課題
親20261114-rust-webview-migrationのT10-1でpure wireが完了したが、画面/欄の共通表現と参照・検証処理はNode側に残る。画面buffer/表示命令/編集/Sessionへ進む際、同じ属性や欄を異なる意味で扱わないための共有境界が必要である。原版の起点はpackages/tn5250/src/screenで、今回の対象は型と状態を変更しないhelperである。

## 目的 / ゴール
画面の文字・属性・欄・GUI付加情報を情報損失なく共有し、欄の位置/移動先/検索/検証/列区切りをNodeなしで一貫して判定できる状態にする。後続の画面状態/端末編集/自動化が同一の語彙と参照処理を利用でき、原版互換・ACSとの差・未接続範囲を追跡できる状態を目指す。

## ユーザーストーリー
- US1: 端末利用者として、表示属性やDBCS/非表示欄の区別を保ちたい。なぜなら画面情報や伏せ字の意味が移植で変わると操作を誤るから。（受け入れ: AC1, AC2）
- US2: 端末/自動化実装者として、同じ欄へ移動・検索・検証したい。なぜならGUIとMCP等で欄の判定が分かれると同じ操作が違う結果になるから。（受け入れ: AC3, AC4）
- US3: 移行担当として、原版とACSの根拠を区別し両OSで確認したい。なぜなら推測による移植や部分完了の過大申告を防ぎたいから。（受け入れ: AC5, AC6）

## スコープ
### 対象
- screen/typesの画面/セル/欄/書込範囲/GUI付加情報の共有語彙
- screen/attributes、attr-sentinel、search、field-validate、column-separatorの純粋な挙動
- 合成保存契約と原版出所、ACS原典/複数経路観測、文字/桁/非表示/曖昧一致/境界/異常と資源制限
- Rust共有APIとLinux/Windowsの契約試験、compiled Nodeなし、既存native回帰、親T10の範囲同期

### 対象外
- 可変ScreenBuffer、WTD/READ/WDSF等の表示命令適用、save/restore state、編集操作、HTML描画
- 完全Session/transport/TLS/trace/PrinterSession/サーバー/UI結線とTS外部提供形態
- 新規画面/OS操作部品、実ホスト資産作成/変更/削除・印刷・資格情報の保存、macOS実機

## 機能要件
- 文字/生byte/DBCS制御桁/非表示の既存の区別を保持し、秘密内容を公開画面や診断へ出さない
- 画面属性と内部sentinelの符号化/復元、列区切りのまとまりを原版/ACS根拠から確定する
- 位置/欄ID/前後欄/Tabと進行指定、文字列/ラベル/行の検索と曖昧一致の判定を保存契約で比較する
- 欄の文字種・自己点検等の検証結果とエラーを確定し、存在しない欄や不正入力の扱いを明示する
- 旧版に存在しないRust入力安全性/資源境界を明示し、巨大値や不完全modelを暗黙に正規化して成功へ変えない

## 非機能要件 / 制約
- full × autonomous。各taskを必要試験・独立点検・strict verify・local commit成功後に次へ進む。中間pushや個別work完了で停止しない
- 原版はread-only。ACSが正典でrootが原典を直読し、独占表現を写さず事実だけ持ち帰る。実機でしか確定できない事項は安全な既存read-only経路で複数観測し、確認できないものは未確認とする
- 通常library/build/testはNode/原版/ACSを起動しない。base/ebcdic/scs/wireの所有元・依存方向を維持する
- 秘密/実機本文/識別子を成果物へ入れない。ログstderr、診断は秘密を伏せる。macOS未確認をWindows/WSL成功へ読み替えない
- 今回はUIを追加しない。既存native smokeは回帰で、実端末操作/IME/印刷を合格にしたものではない

## 完了条件 (受け入れ基準)
- [ ] AC1: 原版の画面/セル/欄/GUI情報の全型メンバーを棚卸し、Rustで保持する意味・optional/空/特殊文字・公開時の秘密境界を対応表と試験で確認できる
- [ ] AC2: 全属性byte・sentinelの正常/未知/境界・列区切りの出力を保存契約と独立したACS等の根拠で検証できる
- [ ] AC3: 位置/欄ID/検索/前後移動/Tab/進行指定と曖昧一致を、正常・wrap・空・境界・複数一致の合成契約で比較できる
- [ ] AC4: field-validateの文字種/自己点検/失敗結果を比較し、文字/桁/非表示と入力安全性・資源上限・秘密Debugの境界を試験できる
- [ ] AC5: 保存契約の出所・指紋・再採取と意図差/JSのみの観測を区別し、通常Rust試験とcompiled成果物がNodeなしで動き、既存crateの依存方向を守れる
- [ ] AC6: Linux/Windowsの全体build/test/既存native smokeが成功し、親T10のこのsliceの達成範囲と残るbuffer/datastream/Session等を同期できる

## 未確定事項 / 確認したいこと
- 原版の型外JS入力/UTF16/regex/位置計算・曖昧一致・mutabilityの実際、ACSに対応する属性/欄検証/制御桁とPJ固有helperの境界をresearchで確定する
- Rust公開modelの構成、既存型との統合、入力model検証と上限、合成採取/独立目標の分割はresearch/designで定める
- ユーザー確認事項は現在無し。既存read-only経路で確定できないホスト依存事項は未確認を残し、資産作成/変更が必要なら別途確認する
