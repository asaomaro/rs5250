# 判断記録

## D1: Node排除の最初の区切りを独立workとして進める
- 背景: ユーザーがTauri採用とNode排除を明示した。既存workのD14で比較結果を採用ゲートとする判断を撤回した
- 決定: 実行時にNodeを呼ばないRust HTTPサーバーとTauri接続を先に検証する。full × autonomousを継続する
- 理由・代替案: 全プロトコルを同時に書き換えるより、サーバー所有と配信境界を実動で検証してから原典準拠の移植を重ねられる。Nodeを残したまま製品化する案は採らない
- 影響: このwork完了は移行全体の完了ではない。親workの未完了機能を維持し、未移植APIは成功に見せない。ビルド・テスト範囲の回答を待たずに独立した調査を進める

## D2: サーバーをlibraryとして共有し静的snapshotを配信する
- 背景: researchで初期3APIと既存worker構造を確認した。Nodeの子プロセス所有は目的に合わなくなった
- 決定: Axum/TokioのサーバーlibraryをTauriと専用CLIで共有する。起動時に許可staticだけを上限付きで読み込み、HTTP経路で任意ファイルを開かない。architectureは親の層構造を維持して省略する
- 理由・代替案: Rust子プロセスは追加IPCが必要。ServeDirは便利だが、今回必要な小さな配信境界はsnapshotのほうがroot外symlinkと実行中変更の検証を限定できる
- 影響: static更新時は再起動が必要。初期read API以外は失敗を返す。新たなUI部品は作らず既存起動状況とVueを使う。ビルド済みVueの参照は一時的である

## D3: 起動取消を静的資産の読込へ伝播する
- 背景: T2の独立点検で、T1の同期startへ接続したため起動途中の取消が資産読込へ届かないことを指摘された
- 決定: start_cancellableを追加し、走査・各64KiB以下の読込・listener確保前に協調取消を確認する。desktopはreadyの公開とstopの成立を同じmutexで直列化する
- 理由・代替案: threadを放棄すると背景起動やlistenerが残るため、所有とjoinを維持する。ただしOSの単一のfilesystem syscallそのものをRustで強制取消できるとは主張しない
- 影響: T2の対象をserver側の取消APIとその試験まで拡張する。通常のstartと既存CLIは維持する。ローカル配布資産を入力とし、遅延や停止したネットワークfilesystemでの終了時間上限は未確認とする

## D4: Node比較資産を独立reference workspaceへ隔離する
- 背景: 新しいdesktopはRust libraryへ接続したが、旧比較crateを製品workspaceに残すとcargo test --workspaceがNodeを要求する
- 決定: 旧比較crate・旧Tauriのスナップショット・旧smoke／試験を `reference/node-prototype/` へまとめ、製品workspaceから外す。測定資料は維持する
- 理由・代替案: Nodeを呼ぶ比較を製品のビルド／テストに混ぜず、過去の比較条件を再確認する経路を明示的に残すため。参照資産を製品から呼ぶフォールバックは作らない
- 影響: 既存READMEのNode起動例を新たなRust起動例へ置換する。旧参照はNode依存を明示し、通常のcargo／aidev smokeでは実行しない。全VueビルドのNode排除は引き続き未確定である

## D5: remoteの無い新規リポジトリへ初回ローカルコミットで着地する
- 背景: reviewとsmokeが通過した。移行先は未コミットの新規Gitリポジトリで、remoteは設定されていない。ユーザーからfull autonomousの指示を継続して受けている
- 決定: `feature/native-server-foundation` を作成し、今回の基盤とこれまで作成した参照・aidev記録を初回コミットへ収める。外部リポジトリ作成・push・PR・mergeは行わない
- 理由・代替案: autonomousプロトコルのremote無し時の着地規則に従い、検証済みの基盤をレビュー可能なローカル履歴にするため。利用者が配置したacs/とIBM配布物、秘密、target/artifactsはignoreされていることをステージ前に確認する
- 影響: 今回完了するのはnative-server-foundationのみ。親workはcoding未完了のまま保持し、人間のレビューは未実施。初回追加の規模には参照試作と既存調査資料も含まれるため、純粋なRust基盤差分の規模と混同しない

## D6: 旧Node互換の採用判断を新規ユーザー方針で置き換える
- 背景: 2026-11-15ユーザー指示で、旧Node版互換・本体内移行は不要、新規利用者向けでよいと確定した
- 決定: 本workの旧公開API/JS型/保存形式/旧Vue bootstrapへの一致を要求した判断は撤回する。最新native仕様と検証は `20261115-native-fresh-install` のdesign/decisions/task-resultsを参照する
- 理由 / 代替案: 最新のユーザー方針が過去判断に優先する。ACS/実機のwire・文字変換・印字と安全の事実は維持するが、旧表現を受理するadapterや自動移行を本体へ残す根拠にはしない
- 影響: ここまでの検証件数と観測は当時の履歴として残す。現行API/通常試験/GUIの合格をこの旧件数だけで主張しない。必要なconverterは別プログラムであり今回は作らない
