# 要件: 新規製品向けnativeホストサーバー群

## 背景 / 課題

親work `20261114-rust-webview-migration` のT11は、IBM iホストサーバー群をNode無しで利用できる状態を求めている。ユーザーはTauri採用/Node排除、新規ユーザー向け、旧Node API/設定/初回移行/互換層不要、各taskの検証とローカルcommit、確認が必要になるまで自律継続を指定した。

`native-display-input` は1713dc8でcheckpoint済みだがWindows帳票の実操作を未確認として保留している。Windows input desktopがScreen-saverでwake操作もアクセス拒否となり、ユーザーの「難しければ他の作業を進めて」に従い、表示入力に依存しない親T11へ切替えた（前work D52）。前workのT10/AC6/正式工程を完了に見せない。

機能棚卸しの起点は移行元 `packages/hostserver/src/index.ts`（現在のsignon/port mapper/database/command/spool/IFS/DTAQ/list/DDM/取り込み・plan関連のexport節）。これは機能領域の索引であり、TS名/メソッド形/JS値表現の維持を要求する公開契約ではない。実wire/アルゴリズムはACS原典と実測を優先し、必要なJTOpen等もrootが原典を直読して事実だけ持ち帰る。

## 目的 / ゴール

- 端末エミュレーションを必要としない利用者が、Rustの独立した入口からIBM iの認証・SQL・ファイル・コマンド等を安全に扱える状態
- hostserverがTN5250/GUI/Node/旧TS値表現に依存せず、既存nativeのbase/EBCDIC/SCSを所有元から使える状態
- 各サービスの返答/異常/費用/秘密の境界を再現でき、実機で確かめた範囲と未確認範囲を明示できる状態

本PJにcharterは無い。親T11と移行全体のAC7/AC8/AC11およびユーザーの自律継続指示へ紐づく。

## ユーザーストーリー

- US1: 自動化やアプリの開発者として、Nodeや端末画面無しでIBM iサービスを使いたい。なぜならnativeサーバー/CLI/MCPから同じ機能を利用したいから。（受け入れ: AC1, AC2, AC3, AC7）
- US2: 利用者として、SQL/ファイル/プログラム/スプールの内容とホストの失敗理由を正確に扱いたい。なぜなら型や符号化の損失・部分失敗の見落としで業務データを壊したくないから。（受け入れ: AC3, AC4, AC5）
- US3: 運用者として、秘密/通信/資源の境界と検証条件が明確であってほしい。なぜなら認証や大きな応答で情報露出や無制限な資源消費を起こさず運用したいから。（受け入れ: AC2, AC5, AC6, AC7）

## スコープ

### 対象

- 各機能の現物棚卸しとnativeな提供境界。signon/port mapper/credentials、database SQL・statement・結果/marker・decimal/LOB・取り込み・plan関連、command/program/service program/メッセージ/PCML、spool一覧/属性/本文、IFS、DTAQ、QGY一覧、DDM record領域を漏れなく調査し、実装/分割先/後続へ明示対応付ける
- 共通host datastreamとservice別要求/返答、認証/接続/close/エラー、文字/数値/日付/LOB等のnative値、TCP/TLSの独立I/O境界
- 受信/エンコード/確保/保持/一覧/行数/LOB/待ち/取消の有界性、部分応答・失敗と継続/再試行の契約
- 各サービスの原典/合成数値/通常native試験、Linux/WindowsとNode無しcompiled実行、実機の確認可能な比較、手順/残課題
- 複数サービスに跨がるためresearch後にarchitecture/splitを判定し、親T11の全機能領域を見失わず実装を進める

### 対象外

- 旧Node/TS公開API・Promise/JS型・旧設定/保存/初回移行/互換adapter/変換器
- TN5250/3270/VTやUIの実装をhostserverへ取り込むこと。MCP/REST/ブラウザー等への認可付き結線は親T13、アプリ設定・秘密の永続化は親T7
- 実資格情報/秘密envの読取・出力・転記、host固有名詞/実データ/通信本文/そのdigestの追跡、移行元変更、ACS/JTOpen実装表現の転用
- 利用者の既存業務データの破壊、所有/用途未確認のhost objectへの変更、通常試験での実機/Java/ACS/Node要求、中間push、macOS実機対応済みという主張

## 機能要件

- 対象機能の提供範囲と互いの責務を明示し、未実装を空成功/偽の値で返さない。原典差/情報損失の例外は観測根拠と判断を残す
- 認証・接続結果はホスト応答に基づき分類し、資格情報を一般Debug/エラー/ログへ含めない。失敗時に別方式や平文へ黙って降格しない
- ホストが返す型/byte/unit/CCSIDとnativeな意味値を区別し、数値精度・DBCS/Unicode/Null・LOB等を黙って文字化け/切捨て/丸めにしない
- 外部入力/応答の不正・過大・中断・失敗と部分結果を区別し、範囲外アクセスや無制限確保を防ぐ。再送が副作用を二重にする操作は安易に自動retryしない
- read/write・作成/削除等の実装は各サービスの機能として対象化する。実機の変更試験は用途と所有が確認できる専用の一時資産へ限定し、既存業務資産に影響する検証は行わない。条件が無ければ未確認としユーザー判断が必要かを記録する
- TLSは証明書/接続先の検証を既定とし、平文は明示構成だけ。ユーザー指定の実機条件は平文だが、これを製品のTLS検証省略の根拠にしない

## 非機能要件 / 制約

Rust製品・通常build/test/runtimeにNodeを要求しない。hostserverとtn5250/tn3270/vtは同位で相互依存しない。base/ebcdic/scsの既存native契約と秘密/認可の規範を維持する。純粋処理とI/Oを分離し、独立利用側にGUIやアプリloggerを強制しない。Windows/Linuxは各OSの成果物で確認し、mac実機は未確認。

原典と実機はroot専管で、ACS配布物/デコンパイル/JTOpen checkoutはscratchのみ。要約で原典直読を代用しない。原典/JTOpen等のライセンスは未確認なら未確認とし、事実から独立に書き起こす。秘密envはprocessへ渡すだけ。実機前は.env.verifyを確認し、未指定の識別子を推測して補わない。

full×autonomousでrequirements→research→design→architecture（要否判定）→tasks→coding→test→review→deliver。設計は別contextで対抗点検、taskごと必要検証/独立点検/strict/local commit/cleanの後に次へ。途中push無し。

## 完了条件 (受け入れ基準)

- [ ] AC1: 棚卸し対象の各サービス/機能がnativeな実装範囲または具体的な分割/後続へ対応付けられ、原典/観測へ辿れ、旧API互換入口が無い
- [ ] AC2: 共通の認証/port選択/接続/TLS/close/固定エラー・秘密非露出の契約をnative試験と原典/実機の確認可能範囲で検証できる
- [ ] AC3: 対象サービスの要求/返答と意味値/CCSID/精度/Null/LOB/部分結果を、合成目標とnative利用入口から検証でき、未対応を黙った成功にしない
- [ ] AC4: 読み取りと副作用を持つ操作の完了/中断/再試行/部分失敗の違いを明示し、利用者のデータを誤って再処理/破壊しない契約と試験がある
- [ ] AC5: 不正/過大/途中応答を有界に扱い、panic/越境/無制限確保や秘密の一般露出を防ぐことを、予算境界/失敗注入/回帰で確認できる
- [ ] AC6: 実機の複数観測を安全なreceiptで記録し、実データ/通信/秘密を追跡せず、変更試験の専用資産/所有と未確認・利用者判断の境界が明確である
- [ ] AC7: Linux/Windowsのbuild/test/compiled Node無し/必要な結合が成功し、親T11と利用側T7/T13へ具体的な機能/残境界を渡せる

## 未確定事項 / 確認したいこと

実装構造・native API/値型・サービス間共有・I/O/TLS/暗号・取消/上限・サーバー側接続先/認証手順・各参照原典の場所/ライセンス・実機の利用可能サービス/所有付き専用試験資産と操作順はresearch/designで確定する。現時点でユーザーの新しい選択が必須な事項は無い。WindowsGUI保留は前workに残し、本workの前提へ混ぜない。

## 調査不足の自己評価

wire/暗号/可変応答/複数サービスとnative値/I/O責務が跨がり、原典・実機の事実が必要なためresearchを必須とする。既存TS exportの存在からホストの挙動を推測せず、見つけたアンカーをrootが直読する。規模・依存・所有を確定してから分割と実装計画を定める。
