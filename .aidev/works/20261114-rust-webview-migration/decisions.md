# 判断記録

## D1: 独立した移行先でfull工程を開始する

- 背景: ユーザーが `/workspaces/ts5250-rust` でaidevによる着手を指示した。ディレクトリは存在しなかった
- 決定: 独立したローカルGitリポジトリを初期化し、full × interactiveで要件案を作る。共有モジュール・公開契約・外部依存に関わるためlight条件を満たさない
- 理由・代替案: 移行元は参照用に残す。worktreeや既存リポジトリ全体のコピーは要求されていないため採らない。秘密や利用者設定も複写しない
- 影響: 移行元のコミットを記録して参照する。リモート設定・コミット・公開はまだ行わない。要件の承認前に製品実装へ進まない

## D2: 対抗レビューを引き継ぎ、Tauriの採用を比較で判断する

- 背景: 会話で2つのサブエージェントによる独立レビューを行い、外枠置換案の未決事項が判明した
- 決定: 指摘を `prior-review.md` に保存し、要件のACへ対応付ける。初期試作で操作互換性と総リソースを評価してから本番化を判断する
- 理由・代替案: Tauriの採用や全面Rust化を、起動直後のNodeサーバー単体計測だけで確定する根拠はない
- 影響: researchを推奨する。Nodeの約152 MiBを不可避な固定消費とは扱わない。初期計測は比較の出発点として限定した条件で保存する

## D3: ユーザー指定と未確定の初期案を区別する

- 背景: Rust化の検討、WebView形式への置換、別ディレクトリでのaidev開始は明示された。対応OSの優先順位、性能閾値、移植境界は未指定
- 決定: 現行の提供形態と操作の維持を初期案として列挙し、未確定事項と区別して要件確認へ出す。aidevの開始工程・プロファイルの確認は、この要件案への確認にまとめる
- 理由・代替案: ユーザーが指定した対象を再選択させず、具体的な成果物を見て範囲を確認できるようにする。未回答を承認とみなすことはしない
- 影響: stateにはrequirementsの開始だけを記録し、承認済み工程は空のままにする

## D4: ユーザー指示によりautonomousへ変更する

- 背景: ユーザーがresearchを明示し、「私に確認をする必要がある事案がない限り、autonomousで先に進めて」と指示した
- 決定: 要件案からresearchへの進行承認として記録し、既存workをautonomousへ変更する。humanGatesは追加しない。承認と工程遷移は引き続きCLIで行う
- 理由・代替案: CLIの現版には既存workのmode変更コマンドが無いため、modeの1行のみを編集する。既存のイベントと成果物は再作成せず保持する
- 影響: 通常の工程承認では停止しない。不可逆な移行、互換性を落とす変更、必要な管理者権限など、利用者の判断が必要な条件が見つかった場合だけ確認する

## D5: 比較用sidecar管理を最初の実装境界とする

- 背景: GUI開発パッケージは管理者導入待ち。ACSアーカイブと実機識別子も規定位置に無い。一方、Rustはユーザー領域へ導入でき、既存Node/ビルド済みVueは利用できる
- 決定: GUI非依存のRust sidecar所有ライブラリと比較CLIを先に作る。新規の空データだけを使い、既存NodeとVueを変更しない。Tauri採用・実機互換・全面Rust移植の完了とは扱わない
- 理由・代替案: 設計だけで止まらず、GUIからも再利用できる起動・終了の境界を実動作で確かめる。ACSを読めないままプロトコル移植を始める案は規約に反するため採らない
- 影響: GUIとプロトコル移植の前提不足は残課題として明示する。データ移行・一般提供は比較PoCと分ける

## D6: port 0と所有する子の起動ログでハンドシェイクする

- 背景: 現Electronは空きportを一度閉じて再bindするため競合があり、別のhealth応答だけでは所有する子の成功を判定できない
- 決定: Nodeへport 0を渡し、自分の子の専用ログに出たlisten完了レコードから実portを取得する。既存mainの公開関数を薄いbootstrapから呼ぶ
- 理由・代替案: 移行元を変更せず、TCP portの予約競合を避けられる。net.Serverのmonkey patchや、サーバー内部を別実装で組み直す案は比較条件を変えるため採らない
- 影響: 起動ログの形式への依存は統合テストで確認する。将来のRustサーバーには専用の起動ハンドシェイクを設ける

## D7: 採用条件を仮置きし、実測前の採用確定を避ける

- 背景: 性能閾値は未指定だが、自律進行と比較の再現性が必要
- 決定: designの暫定基準（総PSS中央値10%削減、応答p95現行比110%以内、待機CPU+0.2ポイント以内、操作必須項目全合格）を評価用の自律判断として置く
- 理由・代替案: 削減率を観測事実として約束せず、試作を採る基準を先に明確にする。サンプル不足やOS差を無視した採用はしない
- 影響: 本番化は各OSの証拠が揃うまで保留。基準変更は根拠付きの新判断で行う

## D8: T1〜T3を検証し、GUI開発依存が揃うまでT4の着手を待つ

- 背景: Rust比較基盤は実Node/Vueの起動と終了を確認し、Rust5件／Python9件の試験を通過した。pkg-configとGUI開発パッケージは依然未導入で、sudoはパスワードを要求する
- 決定: T1〜T3を完了にし、T4から再開できる状態を残す。管理者依存の導入についてユーザーへの非同期確認を維持する。移行全体のcoding/test/review/deliverは承認しない
- 理由・代替案: 管理者権限の制約を迂回せず、未検証のGUIやホスト互換を完成扱いにしない。先に進められるRustの所有・終了処理は実装と独立点検まで済ませた
- 影響: 次の着手点はtasks T4。source-mainのログへの依存とbootstrapのcheckout依存は比較基盤の制約として残る。T3で起動取消を扱うためruntimeにstart_cancellableを追加した

## D9: 開発依存の導入を確認し、Tauri 2候補を実装する

- 背景: ユーザーが導入済みと回答し、pkg-configでWebKitGTK 2.52.6／GTK 3.24.41を確認した
- 決定: T4を再開し、Tauri 2.12.5／tauri-build 2.7.4をCargo.lockで固定する。GUIとCLIの引数解析もruntimeへ共有し、保存先やtimeoutの規則を二重実装しない
- 理由・代替案: stable 2系列を候補とし、3系列alphaへ変更しない。Node所有は既存runtimeを使い、GUIスレッドは起動待ちで止めない。remote capability／invoke handlerは追加しない
- 影響: T4へGUI・共有引数・native試験の対象を追記。起動中の取消とGUI異常死も実プロセスで検証する。印刷popup・保存・OS IME・他OSはT5の検証が必要で、Tauri採用はまだ確定しない

## D10: native描画の観測をテスト時の固定イベントに限定する

- 背景: 本環境にWebKitWebDriverが無く、native API権限を増やさず実Vueの描画を確かめる必要がある
- 決定: --smoke-test時にだけDOMを観測し、titleイベントから限定した真偽値を受ける。任意JSONや画面テキストをstdoutへ写さない。--smoke-closeで実ウィンドウ閉鎖も検証する
- 理由・代替案: 別ブラウザーの成功をnative WebViewの証拠とせず、実ウィンドウのloadとVueのDOMを確認できる。Tauri IPCを検証の都合で許可する案は採らない
- 影響: この観測は描画とGUI寿命の証拠であり、OS IMEやホスト往復の証拠ではない。Windows/macOSを検証済みにはしない

## D11: 空ランチャーの総メモリ予備比較を独立したタスクにする

- 背景: T4でnative Vue描画が確認できた一方、T5の実機・OS操作は検証前提を確認中。元の検討目的にはリソース消費の把握がある
- 決定: T6-1を追加し、空設定だけでElectron 32.3.3とTauri候補をLinux上で反復測定する。T6の採用判定は引き続きT5を待つ
- 理由・代替案: 既存Electronのlockfileの版を使い、原典main/preloadを一時環境へ複写し、packagesだけを参照して利用者の.envやprofilesへ触れない。sandboxを無効化する比較はしない
- 影響: GUIの初期待機だけの予備値として記録する。TauriのdevビルドとElectron配布バイナリ等の条件差を併記し、製品の削減率保証やOS別互換の根拠にしない

## D12: Linux空画面では軽量化を確認できず、Tauri採用を保留する

- 背景: releaseでの総PSS中央値はElectron 412.79 MiB、Tauri 624.35 MiB。各2回・完全なPSS・安定したプロセス生成時刻で確認した。開発ビルドだけの差ではなかった
- 決定: D7の軽量化基準を達成したとは扱わず、この条件のTauri採用は保留する。T4の動作する試作は維持し、測定条件と未測定範囲を資料に残す
- 理由・代替案: 新しい実測が、WebView化で軽くなるという期待より上位。都合に合わせて閾値を緩めたり、Node単体の値を全体消費と比べたりしない
- 影響: T6と後続の製品化は未完了のまま。OS別・長時間・実接続の結果へ一般化しない。計測器のtaskcheckは2ラウンド上限まで実施し、最後の指摘も実プロセス試験と変異で修正確認したが、正式な全体reviewは未実施

## D13: ユーザー配置のACSアーカイブを参照用に準備する

- 背景: ユーザーがpjルートにZIPを配置した。実ファイルは移行先の `IBMiAccess_v1r1.zip`
- 決定: ZIPを.gitignoreへ追加し、acsbundle.jarと入れ子のplugins/emulator/acshod2.jarだけをリポジトリ外scratchへ抽出する。CFRもscratchで使う
- 理由・代替案: 原典の準備を進めつつIBMの頒布物とデコンパイル成果物を追跡対象へ入れない。移行元へは複写しない
- 影響: 規定位置にACSが無いという調査時の未確定は、移行先ZIPとscratch参照で解消する。実機の.env.verifyと接続検証はまだ未確認

## D14: ユーザーの指示でTauri採用とNode.js排除を最優先にする

- 背景: ユーザーが「node.jsに依存しなくしたいので、結果に関わらずtauliは採用します。node.jsは撲滅します」と明示した
- 決定: Tauri採用を確定し、Nodeを残す段階移行案からRustバックエンド優先へ変更する。D7のメモリ削減閾値を技術採用のゲートにする判断、およびD12のTauri採用保留を撤回する。比較値自体は事実として維持する
- 理由・代替案: 技術採用の判断者がNode.js非依存を優先すると決めたため。リソースを理由にElectronへ戻す案は採らない
- 影響: Node比較基盤は履歴／参照用途に限定し、製品の起動経路から排除する。Node無しの独立RustサーバーとTauri接続を、独立して検証できる別workで先に進める。ビルド・テストまでのNode排除範囲はユーザーに確認中で、Rustバックエンド開発は継続する

## D15: ACS配布物の新しい配置をacs/へ統一する

- 背景: ユーザーがZIPをacsフォルダへ移動し、他のダウンロード物も配置したと報告した。実際にacs/内の6ファイルを確認した
- 決定: 原典ZIPの参照先を `acs/IBMiAccess_v1r1.zip` へ更新し、acs/全体をGit追跡から除外する。他の配布物もファイル名・サイズ・SHA256だけを台帳へ記録する
- 理由・代替案: IBM配布物をリポジトリへ同梱しないため。旧root配置で採ったSHA256と移動後のSHA256が一致し、既にscratchへ抽出した5250原典を継続利用できる
- 影響: APパッケージとHLLAPI実行ファイルは存在とZIPエントリーを確認しただけで、インストール・実行・互換性検証はしていない。ACS原典の不在という旧F17の判断を撤回し、実機識別子の未確認とは分ける

## D16: 各タスク完了時にローカルコミットしてから次へ進む

- 背景: ユーザーがaidevに則りタスク完了ごとのローカルコミットと、最後に履歴ごとの一括pushを明示した
- 決定: 今後は各タスクの実装・必要な検証・独立点検・進捗更新・strict verifyを終えてローカルコミットし、成功を確認してから次タスクへ進む。途中のpushは行わない
- 理由・代替案: タスク単位で変更と点検の履歴を辿れるようにするため。work完了時だけに変更をまとめる進め方から、タスク境界で履歴を残す進め方へ変更する
- 影響: 開発規約へ順序と継続許可を記録した。既存の初回コミットは維持する。タスクのコミットを工程の承認や全移行の完了と混同せず、最終push時にもタスク別履歴を保持する

## D17: 全体の継続実行と、T5で必要なユーザー確認

- 背景: ユーザーが確認必要事項が生じるまで全タスクを止まらず遂行するよう明示した。次のT5はOS別の実操作検証であり、requirementsには必須OS・CPUと検証環境が未確定として残っている
- 決定: 個別workの完了だけでは全体実行を止めない。T5の前提を実際に調べ、必須OS・CPU／Windows・macOS検証環境と、後続ホスト検証の.env.verifyの所在をユーザーへ確認した
- 理由・代替案: Linuxの起動成功を他OSの操作互換へ広げたり、実機の既存装置名を推測したりしないため。前提の確認結果はverification-prerequisites.mdに記録する
- 影響: T5は未チェックのまま、親workのcodingを再開したことをCLIへ記録した。確認待ちを製品完成や全体の停止状態の承認として記録しない。今回のローカルコミットは前提調査と運用記録だけであり、T5完了のコミットではない

## D18: Windows必須・WSL連携と指定された実機設定で再開する

- 背景: ユーザーがWindows必須、現在はWSL、macOS実機なしと回答し、公開検証先の認証情報と平文接続を明示した
- 決定: Windows x64実環境をWSLから調べ、T5-1としてnativeビルドと起動確認を切り出す。macOSは機能廃止と判断せず、実機検証が未実施の候補として保持する。ユーザー指定の秘密は追跡資料へ転記せず、mode600のignore済みローカル設定にのみ保持する
- 理由・代替案: WindowsのPowerShell、MSVC、WebView2が実際に利用でき、Linux成功だけでWindows検証を代替する必要がないため。Windows用Rustは既存設定と分けたユーザー領域へ用意する。実機のライブラリ・既存装置名は未確認であり、認証情報から推測しない
- 影響: OS前提の確認待ちは解消して作業を継続する。接続先・利用者名・パスワード・画面の原文は追跡しない。ACSの参照プローブは元リポジトリの自作Javaを直接コンパイル／実行し、Nodeへ依存させない。ホスト上の変更を伴う診断は、その対象が確定してから行う

## D19: 元実装での成功を根拠に認証情報の確認依頼を撤回する

- 背景: ACSプローブではパスワード欄が残り完了を確認できず、認証情報・変更要求の確認を依頼した。その後ユーザーが元のts5250での接続検証を明示し、元のSessionManagerによる実機接続は成功した
- 決定: 認証情報は元実装で有効と確認したものとして先へ進み、確認依頼を撤回する。ACSプローブの不成立は交渉／コードページ等も含む未解決の差異として調べる。今回の検証をT5-2として記録する
- 理由・代替案: 実際の成功が、認証情報に原因があるかもしれないという仮説より上位にあるため。元のサーバーが使うSessionManager.openと代替パスワード経路をそのまま使い、自動再接続せず、メインメニューとサインオフまで確認した
- 影響: Nodeは元版を検証する参照プロセスでのみ使用し、Rust製品の依存へ戻さない。移行元のソース・設定を変更せず、秘密と画面の原文を成果物へ入れない。T5-2は検証実行だけのため、実装差分を対象とするtaskcheck件数には加えない

## D20: ACS参照プローブのキーボード設定を明示する

- 背景: 原版の接続成功を受け、ACS原典のNVT5250とCodePageをscratchで開いた。キーボード設定キーを渡さない場合とKEY_USを渡す場合で、申告するキーボード種別が異なることを確認した
- 決定: CCSID37の参照ではKEY_USを明示する。実際に同じローカル認証設定でこの指定を加えたプローブはサインオンとメインメニューまで成功した
- 理由・代替案: 原典NVT5250の設定読取とCodePageのgetKbdTypeの事実、および元版・ACSの別経路の実機結果に従うため。省略したプローブ設定をGUIのACSと同等とみなさない
- 影響: 最初のプローブ不成立を認証情報の不一致とする仮説を撤回する。独占物のコード／コメントは持ち帰らず、設定キー・定数・原典メソッド名と成否だけを記録する

## D21: Windows smokeの厳密な型判定と有限の拒否待機

- 背景: T5-1の点検でPowerShellの単一要素配列展開を検出した。主エージェントの新helper試験でも修正前の受理を再現した。閉鎖確認を厳密にしたところ、1秒の拒否待ちではこのWindows環境で不足した
- 決定: 配列を保持し、event名にもstring判定を加える。listenerの閉鎖は明示的なConnectionRefusedだけを合格とし、待機上限を5秒とする。起動済みプロセスはreader初期化中の失敗でも回収する
- 理由・代替案: timeoutを閉鎖とみなすと偽陽性に戻るため。実helperが正常／異常なJSONの容れ物、開いたlistener／閉じたlistener、引数の引用を検証する
- 影響: T5-1の独立点検は2ラウンド上限に達した。最後の定数修正は実helper／実画面で確認し、これ以上タスク点検を反復せず全体reviewへ引き継ぐ。Windowsの単独server強制停止を正常Ctrl+C終了と混同しない

## D22: 契約とRust実装を、実端末の操作検証・計測に先行させる

- 背景: Tauri採用の確定とRust server/Windows空画面の完了により、旧比較の採否を待つ順序は不要になった。一方、T5の実端末操作を未実装のRust端末で合格にはできない
- 決定: tasksを再承認し、T8の契約・T9〜T13の実装を先に進め、その後にT5全操作、T6計測、T14配布を行う。共通語彙と純粋処理はT8-1/T9-1として独立したfull workへ切り出す
- 理由・代替案: 実装と検証の実際の依存関係に合わせるため。旧T6の計測を契約整理・設定移行の着手ゲートとして使う判断を撤回する。狭いbase sliceを全base/EBCDIC/SCSの完了と混同しない
- 影響: 要件の受け入れ条件は省かず、全体の完了は引き続き未承認。各タスクの点検とローカルコミットの順を守り、個別work完了だけでは実行を止めない

## D23: 共通契約fixtureを確定し、純粋baseのOS検証を残す
- 背景: `20261114-native-base-primitives` で共通語彙・識別子・CSV・SQL・幅を実装し、合成fixture採取を再実行して一致を確認した
- 決定: T8-1を完了とする。T9-1はコードとLinux契約試験が揃った段階では未完了とし、Windows/workspace/native smokeを通してから完了へ更新する
- 理由・代替案: fixtureの確定とOS上の製品検証を混同しない。純粋baseができても全base、EBCDIC/SCS、wire契約や端末機能はまだ揃わない
- 影響: T8/T9/T10以降は未完了。実行時依存ゼロと通常Rust試験のNode非依存を維持して、領域別のfull workへ続ける

## D24: WindowsとLinuxの検証成功により純粋baseのsliceを完了する
- 背景: `20261114-native-base-primitives/test-result.md` でLinux19/Windows18テスト、各OSのnative smoke5、Windows helperを実行して成功した
- 決定: T9-1を完了に更新する。D23で残していたOS最終確認は本記録の範囲で解消した
- 理由・代替案: 実行時依存ゼロのlibraryとNodeなしの起動を両OSで確認したため。端末やIME/印刷等の合格へ拡張しない
- 影響: T8/T9全体とT5全操作は未完了。baseのlogger/device-env等、wire契約、EBCDIC/SCSへ継続する

## D25: 公開境界のbaselineを確定し、機能別の実行互換へ進む
- 背景: `20261114-native-api-contracts` で実登録、SDK schemas、WS型閉包と合成応答を言語非依存JSONに保存し、出所と後続担当を確定した
- 決定: T8を互換範囲の整理として完了する。各機能のpayload拡充、接続後の状態遷移、TS classメンバー、孤立surrogateのwire表現はT7/T9〜T14で続ける
- 理由・代替案: 全機能の移植前に一覧の採取だけを全互換と呼ばず、機能実装とその契約拡充を同じ領域で検証するため。現在のRust実応答比較は初期5APIだけである
- 影響: T9等へ進める。全体のcoding/test/deliver、Node排除の全工程は未完了。詳細対応表は `docs/reference/api-contract-coverage.md`

## D26: EBCDIC領域をT9-2として記録し、情報損失を修正する
- 背景: native-ebcdicで原版ebcdicの表・通常/純DBCS・表示・CCSIDテキストの契約15試験が成功した
- 決定: T9-2へ切り出してOS最終確認を残す。1399/16684/300の303補助文字切詰めはACS2経路303/303の完全CP一致に従って修正し、旧出力をfixtureへ残す
- 理由 / 代替案: 原版の情報損失を互換として固定しない。ShiftJISは原版ICUとの差を全pair実測に基づいて補正する
- 影響: T9全体は未完了。base残り/SCS、実機端末/全ACS設定、TS提供形態、フロントエンドNode排除、配布の通知を引き続き後続へ残す。T9-2は両OS最終検証後に完了へ更新する

## D27: 両OSの成功によりEBCDIC領域を完了する
- 背景: native-ebcdicの契約15を含むLinux39/Windows38試験、各OS native smoke5とWindows helperが成功した
- 決定: D26の最終確認待ちを解消してT9-2を完了する。T9全体はbase残り/SCSがあるため未完了のまま継続する
- 理由 / 代替案: 実際の両OS結果を採用し、純粋変換と空ランチャー起動を実端末の成功へ拡張しないため
- 影響: 次の領域へ自律継続。中間pushなし、タスク別履歴を保持する

## D28: 残るbase共有機能をT9-3として追跡する

- 背景: `20261114-native-base-support` T1〜T4で原版契約、装置/フォント、TCP/socket、共有loggerを実装・独立点検・タスク別commitした
- 決定: T9-3へ分け、両OS最終検証前なので未完了を維持する。baseのfactory実体を一つにし、任意型live bindings/生UTF16/再入/旧Drop/thread/panicを検証する
- 理由 / 代替案: ~~String限定や初回factory固定では公開契約が失われる~~（D34で撤回）。pure層のruntime依存0を維持し、アプリ監査・transport I/Oをここへ混ぜない
- 影響: T9全体はSCS等が未完了。JS identity/宣言外container/FFIとアプリ監査はT13、実端末結線や全Node排除は後続へ残す

## D29: base共有機能の両OS最終検証を完了する

- 背景: `20261114-native-base-support/test-result.md`でLinux45/Windows44試験、両OS fmt/clippy/buildとnative smoke各5、Windows helperが成功した
- 決定: D28の最終確認待ちを解消してT9-3を完了する。SCSが残るT9全体は未完了のまま次workへ進む
- 理由 / 代替案: pure baseの契約・共有寿命と実ランチャー回帰を確認した範囲に限って記録し、未結線の端末/監査やmacOSを完了に混ぜないため
- 影響: SCSの追加requirements/research/designから継続する。JS外部提供形態/FFI、アプリ監査、実socket、全Node排除の残りは維持する


## D30: SCSの実装範囲と最終検証待ちをT9-4へ分ける

- 背景: `20261114-native-scs`で原版fixture/独立ACS目標/EOF全1132件、全ジョブdecoderとpaint、report、自己完結HTMLを実装し、T1〜T6/T6-1を独立点検・local commitした。両OSのbase/EBCDIC/SCS50試験、共有4case/84stepの実WebView、生成物Nodeなしを確認している
- 決定: T9-4へ切り出し、native-scsの最終T8/test/review/deliverが終わるまではT9-4/T9を未完了に保つ。T9の対象は既知の3crate/契約へ更新し、歴史的な未特定という説明は現在の事実に合わせる
- 理由 / 代替案: 型付きpure libraryと合成帳票の操作は実証できたが、未実施の最終workspace試験や実機凍結後比較まで済んだことにしないため。standalone HTMLのSelection/print CSSをOSclipboard/実紙/IMEやアプリ全体結線へ拡張しない
- 影響: T9はT9-4を待つ。TN5250/hostserver/TN3270/VT/サーバー認可・MCP・HLLAPI・各frontend/Nodeなしfrontend build/TS FFI/配布と最終resource計測は引き続き未完了。SCSの再測定・未確認は `contracts/scs` とscs-compatibilityの記録へ同期する


## D31: SCSの最終検証を終えpure libraryのT9を完了する

- 背景: D30の最終待ちを解消し、native-scsのT8/c5cc5e8でLinux67/Windows66、両OS旧起動5caseとSCS4case/84step、全compiled14本/67試験のNodeなし実行、既存spool二重取得/原版Rust3page投影一致・ACSremaining0を確認。最終reviewはmust0/should0/nit0
- 決定: T9-4とT9をpure libraryの範囲で完了し、SCS workをlocal deliver後に次のTN5250移植workへ進む。親全体のcoding/test/review/deliverは承認しない
- 理由 / 代替案: 全ジョブdecoder/report/自己完結帳票と独立修正契約のseamが成立したため。紙/clipboard/IME/アプリUI/PrinterSession/TS FFI、未確認spool CCSIDを完了へ混ぜない
- 影響: T10/T11の依存を満たす。T7/T10〜T14、OS操作・最終resource/長時間計測とNodeなしfrontend build/testは引き続き未完了。Mac実機なし、人間PRレビュー未実施、remoteなし、中間pushしない条件を継続する


## D32: TN5250の既知pure wire領域をT10-1へ分け、全体未完了を維持する

- 背景: native-tn5250-wire T1〜T8でcrate/保存原版契約/独立ACS・安全目標、byte/GDS/AID、装置名/申告、NVT/起動応答、ENV/duplex engine/opaque token/closeとbounded probeをタスク別local commitした。T8時点で両OS74試験/compiled各10本Nodeなし、実機受信2runの原版/ACS/両Rust8応答122byteとRust2recordの一致を確認した
- 決定: pure wireをT10-1へ切り出す。child workのT10全workspace/native回帰・最終review/deliverまでT10-1を未完了に保つ。親T10の現状を過去の未特定という説明から、既知pure領域と未着手領域へ同期する
- 理由 / 代替案: 元TCPから採った同じchunkのpure replayはWindows直接socket/完全Session/画面の実証ではない。ACSが捨てたIAC/UTF16の情報は明示補正し、原版5659という旧scope数とeffective literal5658＋override1を混ぜない。未実装screen/datastream/Session/transport/trace/PrinterSession/端末UIを済んだことにしない
- 影響: T10全体、T7/T11〜T14、IME/DBCS編集/印刷/clipboard、全frontend build/testのNode排除と配布/最終resource計測は引き続き未完了。wire最終検証を終えたら次の領域へautonomousで続け、親全体のcoding/test/deliverは承認しない


## D33: TN5250 pure wire sliceの完了を親T10-1だけへ反映する

- 背景: `20261114-native-tn5250-wire`の全task・両OS最終test302項目・review指摘0が完了した。途中のWindows入力desktop/測定基準/前面化の問題も検証条件を緩めず解消した
- 決定: T10-1を完了とし、親T10は未完了を維持する。次は画面model/datastreamとそれに続くSession等を追加research/designで分解する
- 理由 / 代替案: 原版effective5,658比較・独立ACS目標・凍結後実機2runはpure wireの証拠であり、Rustの直接TCPや実端末操作ではない。古いD32/tasksのWindows待ちは当時の記録として残すが現在の保留条件にはしない
- 影響: 完了根拠はwire workのtest-result/review/walkthroughとa519139。親全体のcoding/test/review/deliver、T5実端末/T6実運用計測/T7移行/T11〜14は未承認。中間pushせず次workへ続ける

## D34: 新規利用者向けに旧Node互換と本体内移行を撤回する
- 背景: ユーザーが2026-11-15「互換性や移行の為の処理は不要、別コンバートプログラムで済む」「完全に新規の利用ユーザー向けで構わない」と明示した
- 決定: 過去のD25/D28等の旧JS公開型維持・Any/live logger・初期空API維持、旧設定/storage移行、TS外部提供互換の要求を撤回する。T7は新規設定と秘密の安全な保存、T13はnative連携、T14は新規配布とデータ保全に改定する
- 理由 / 代替案: 最新ユーザー指示が旧互換判断より優先する。ACS/実機のwire・端末操作・印刷と認可/秘密の機能は維持するが、旧TSのshape/member/表記や旧ファイル受付は製品要件ではない。必要なコンバータは本体と別に将来設計し、今回は作らない
- 影響: requirements/design/architecture/tasksとAGENTSを同期。native-fresh-installでbase/charset/TN/SCSをnative型へ変更し、旧Vue bootstrapと元repo dist依存・未使用screen契約/oracleを撤去。旧screen-primitivesは中止し、新native screenから全体T10へ継続する。旧workの検証件数は当時の事実として保持し、現在APIの合格へ流用しない


## D35: native表示datastreamをT10-3として完了し後続の入力/READへ進む
- 背景: `20261115-native-display-datastream`の8taskを個別local commitし、Linux265/Windows264、各39 compiled本Nodeなし、両OS起動5/SCS4case85step・Windows helper2、実機2接続×両OSの同一受信比較が成功した
- 決定: T10-3の標準表示適用と有界なnative保存/応答意図を完了する。正式reviewはnit1コメント訂正済み・must/should0、全task cross0。親T10全体は未完了とし、入力編集/完全READ/Session等の追加workへ自律継続する
- 理由 / 代替案: actual受信表示の合格は完全な端末操作/認証/新UIの合格ではない。宣言範囲とinput_len、wire単位とscalar、live/private/public、予算/継続と情報保持例外を明確にして後続へ渡せるseamができた
- 影響: 根拠は子work test-result/review/walkthroughと861a6bf..f83b613、最終source manifest。親T5/T6/T7/T10全体/T11–T14、Mac実機と人間レビューは未完了/対象外を維持。remote無し、中間push無しで次workへ進む
