# 仕様: 元Vueの画面からnative保存端末を使う

## 概要・設計方針
元Vueをui/に所有ソースとして取り込み、既存App/Launcher/Login/EmulatorPane/ScreenGrid/styleを配信する。接続境界と表示モデルの写像に変更を集中し、Canvas版へ部品を見せかけで重ねない。既存web/は本workの受入まで維持する。旧APIをRustサーバーへ復活させず、新規契約を直接利用する。

## 依拠する既存の事実
research F1〜F8。元Vueとそのbrowser安全なライブラリのimportは一次コードで確認した。Bun 1.4.5/Vite 8.1.4/compiler-sfc 3.5.39による元VueのbuildはNodeなしPATHで実測成功。ただしnative APIへの接続、field情報と入力所有の変更は未実装。

## 対象範囲
ui/の再利用元ソース・build・型検査・provenance、native HTTP表示metadata、既存VueのAPIアクセス/表示/入力結線、Rust配信と既存GUI試験のVue経路、README/規約/進捗への影響。

## ビルドとソースの所有
ui/は独立した開発用workspace。Bunを開発ツールとして使い、Vue/Vite/TypeScript/vue-tscの公式配布を固定する。Nodeやnpmを起動せず、Vue compilerを自作しない。元repoのソースは固定HEADで取り込み、元パス・初期hashと変更理由をprovenanceへ記録する。元Vueを読むための旧サーバー・プロトコルランタイムを製品へ同梱しない。ブラウザー安全な純粋UI helperは必要な入口から直接再利用し、ブラウザーbundleへNode I/Oを入れない。build出力はui/distで、生成物とnode_modulesは追跡しない。

## インターフェース / データ構造
- 認証・設定: Vueのauth/systems storeのAPI部分を/api/access、/api/access/sessions、/api/settingsへ変更する。local/admin/userの可視性・保存先・競合は現在Rustの応答から決める。旧URL/旧保存形式へのfallbackは持たない。UI内部の表示名や既存component propsを新しい公開サーバー契約と混同しない
- NativeTerminalClient: 接続開始、snapshot取得、版付きの編集確定/キー/カーソル/AID、切断を現在の/api/terminalsへ送る。接続の世代・画面版・入力版・取消/失効の対応を所有する。transportが旧WS frameを偽装して既存WsClientへ注入する構造は採らない
- 表示: nativeマスク済みcellと本文なしfield metadataを画面と同じ版で公開し、UI内部で既存ScreenGridの表示モデルへ変換する。旧ScreenSnapshotをネットワーク契約として要求しない。fieldのstart/len/入力可能/非表示/DBCS等の属性はPublicScreen/FieldSpecを所有元とし、生ホストbyteや隠し本文を送らない。未知の表示機能を空値で成功扱いにしない
- 入力: A案。元ScreenGrid/session-controllerのDOM/input・IME・caret・選択・貼付と未送信draftを再利用する。各打鍵はVueの下書きだけを更新する。Rustが確定状態を所有し、AID時の版付きdraftを既存Sessionの認可・直列化・送信結果管理の中で一括検証する。Characterの列へ再生せず、中間auto-enterや二重編集を生じさせない。既存useKeymap/fieldEdit等を再利用し、新しいJS editorを作らない。

## 振る舞いの詳細
起動→認証確認→元Login/システム選択→元Launcherから保存5250を選択→native接続→元のタブとEmulatorPane/ScreenGridへ同じ公開版を表示→元のキー/文字操作で下書きを更新→AIDと下書きを一括確定→Rustの新しい版を表示→元の閉鎖/ログアウトで回線終了と本文消去。接続は元workspaceのタブごとにclientを所有し、タブを隠すだけで切断しない。

IMEの既存確定・取消処理を維持し、下書きの接続と基底版を記録する。確定キーを二重のAIDへしない。非表示欄はDOMの変換中本文も保護する。選択・コピーと端末カーソル移動を区別し、マウス操作を元UIの矩形選択へ通す。nativeの意味データで表せない元UI操作は不完全な別実装で補完せず、未対応を示して残件にする。元の操作の変更が必要なら具体的な根拠と影響を利用者へ提示する。

## 編集確定のnative契約
- `Draft`は欄の識別（基底版の開始位置と宣言長）、欄内位置への意味編集、明示的な欄終了操作、最終カーソル、AIDを保持する。文字・Null・Dup・FieldMark・同一欄内の保持参照を閉じた型で区別する。生ホストbyte・旧JS sentinel文字列・旧WS型は受理しない。変更しないセルは暗黙に保持し、移動する未公開内容だけを同一欄の基底位置で参照する。非表示原値はサーバー内だけで解決し、他欄へのコピーを許さない
- 既存SessionのDisplayVersion/admission/期限/gateを通し、一つの候補frame/共通Ledgerで検証・編集・AID判定・公開を行う。複数HTTP入力への分解や自動再送をしない。欄重複、編集範囲重複、bypass、文字種、符号化、幅、glyph境界、容量を検査する。リソース/構造/符号化の失敗は候補全体を破棄し、途中AIDを送らない
- 入力文字の符号化、MDT、MF/FE/ME・modulus、明示欄終了、AID返信は既存nativeのcharacter/edit/validation/aidの所有処理を再利用する。単なるクライアントの「検証済み」フラグで検査を省略しない。AIDの業務拒否は既存の入力と同じく受理済み編集とoperator通知を保持するが、AID本文を送らない
- 継続欄・DBCS O/E・Unicode・属性等の複合編集は同じ候補の中でnative意味型として扱う。途中実装で扱えない種類をSBCSへ潰さず明示拒否し、T3/T4の未完了に残す。部分コアの成功をVue全経路の受入へ読み替えない
- 元UI内のsentinelは描画/下書きの内部表現として残しても、送信時に意味編集へ変換する。保持参照は同じ基底版・同じ欄だけに限定し、サーバーで元glyph全体と境界を検査する。基底版交代中のdraftは上書き再送せず競合として破棄/利用者通知する

## ドメイン固有の考慮
元のテーマ・書体・画面枠・アクセシビリティを維持して比較する。新しい外観・保存は新製品namespaceを使い、旧ブラウザー保存の初回変換を加えない。native未結線のhostservice/マクロ等は既存componentを保持し、対応能力に沿って未対応表示にする。元画面の実装を削除して機能を消したまま同等と扱わない。

## エラー処理 / 異常系
認可失効で接続・本文・ローカル入力draftを破棄。旧接続と古い版は拒否。timeoutと結果不明では勝手に入力を再送しない。切断は待機中の操作を取り消し、完了済みと不明を分ける。Nodeが使えたためbuild成功したものをNodeなしと記録しない。UIの初期化不足を旧APIの空成功応答で埋めない。

## 受け入れ基準との対応
- AC1: 固定HEADの再利用ソース/provenanceと生成bundleを確認し、元componentのDOMがRust配信で動くことを確認する
- AC2: 保存fixtureと既存の認証/合成ホストを使い、元Vueで接続・入力・応答・切断・失効を通す。grantと古い版の負例を維持
- AC3: 元ScreenGridの既存試験・操作を起点に、必要なキー/文字/非表示/IME/選択/貼付の比較とnative版への入力の一意性を確認する
- AC4: 元のDOM/styleと両画面を比較し、元UIの画面枠・フォント・テーマ・タブ・操作導線を確認する。未対応と未検証は別記する
- AC5: 独立ソースbuildとRust単独/Tauriの必要なOS試験、終了、NodeなしPATH、aidev/progress同期を確認する。新Vue受入前の旧Webの得点を流用しない
- AC-I1: 元Launcher/タブ開閉と失効後の本文・回線を観測
- AC-I2: 元入力の確定/取消、失敗・不明での非再送を観測
- AC-I3: 元UIの接続選択→入力→閉鎖を実キーで検証
- AC-I4: 接続・閉鎖・取消・版交代で元のfocus経路を確認
- AC-I5: メニューと端末入力、矩形選択、ホイールの境界を確認

## 構造設計へ渡す論点
build/owned UI、型/表示変換、通信所有、Rust編集、componentイベントの5境界があるためarchitectureを行う。単一利用caseのworkとして保ち、backend/画面ごとに別workへ分けない。
