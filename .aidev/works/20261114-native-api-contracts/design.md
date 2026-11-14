# 仕様: サーバー公開境界の契約baseline

## 概要
参照専用採取器で原版の実登録・SDK schemas・WS型閉包・合成応答をJSONへ保存する。通常のRust試験はそれを読み、宣言witnessと既に実装した初期APIを比較する。入口一覧を全機能の実行互換の証明にしない。

## 設計方針
- 実登録を採る。RESTはHono routes、MCPは実Clientのtools/listを使い、構文の件数だけで補わない
- WS宣言はTypeCheckerで参照先まで閉じる。実handlerの受理は別fixtureとし、宣言を新しい本番validatorへ転用しない
- 採取器は `reference/api-oracle/` に隔離する。製品workspace/通常試験からNodeを起動しない
- 本workは静的なbaselineと試験を追加するだけで、新しい製品層・I/O所有・認可経路を導入しない。別architecture工程は不要

## 対象範囲
- 新規 `reference/api-oracle/` の採取器、`contracts/api/{surfaces.json,ws-declarations.json,fixtures.json,README.md}`
- `crates/server/tests/server.rs` と新規test support。必要なdev dependency宣言があればserver Cargo.toml/lock
- root README、親workの契約対応表/進捗、work記録

## 依拠する既存の事実
- research F1/F2/A1: buildAppのauth/audit/webRoot条件、Hono routes実採取。sourceはapp.ts::buildApp、admin.ts::registerAdminRoutes、auth.ts::createAuthMiddleware
- research F3/A2: mcp-server.ts::buildMcpServer、2 registrar、SDK Client/InMemoryTransportの実tools/list。50 input/46 output schemaを採取可能
- research F4〜F6/A3: ws-messages.tsの両unionとws-handler.ts::handle/send/dispose。TS6.0.3で275型nodes、未対応kindなしを主が実行確認した
- research F7/F8/A4: HLLAPI route/dispatchとメモリ内の合成role試験。応答と任意値の省略を実行で確認済み
- research F9/A5: server/index.tsとpackage exports/bin。公開名の一覧でclassメンバーの全APIを表現したとはしない
- research F10/A6: 旧版のテストsetupと、Rust既存server統合試験の初期API/owned listener

## インターフェース / データ構造
### 参照採取
`node reference/api-oracle/generate.mjs <source-root> <output-dir>` を参照環境でだけ明示実行する。output-dirは未作成の新しい出力先に限定し、完成した3 JSONを比較してからbaselineへ反映する。専用の一時領域と新しい出力先以外へ書かず、既存設定や.envを読まない。サーバーをlistenさせずHonoのrequestとMCPのInMemoryTransportを使う。安全な固定操作だけを呼び、実session open/ホスト接続/印刷/コマンド/ファイル転送のhandlerを実行しない。

共通metadataはschema_version、source_commit、oracle runtime/dependency versions、参照したsrc/dist/declarationの相対pathとSHA256。ソースのfingerprintは保存対象であり、禁止対象の資格情報のhashと区別する。絶対利用者path、token、パスワード/tokenのhash、Cookie、一時ファイル名、時刻を出力しない。出力順を固定し再採取のbyte一致を確認する。

### surfaces.json
- registration_profiles: auth absent/disabled/enabled × audit false/true × webRoot absent/presentの12構成。各flags、Honoの登録順、method/pathとhandler数を保持する
- routes: unique method/path、category（REST/health/WS/MCP/static/middleware/fallback）、観測profile、source registrar、contract_status
- mcp_tools: SDKが返した名前/inputSchema/任意outputSchema/description等。別々にregistrarを観測して所属を付け、SDKの名前集合との一致を検査する
- packages: プロジェクトpackageの公開entry/binと、server/index.tsのnamed exports（value/type-only、元module）。未展開のclassメンバーを勝手に作らない
- hllapi: 原版HF/HRC定数、request/responseの参照、実装済み番号はdispatchの根拠と区別する
- coverage: 各公開入口の採取種別と後続担当。入口だけのものはinventory_only、schema採取済みはschema、実行したものはfixture等として区別する。未実装のRust機能をimplementedへしない

### ws-declarations.json
- directions: client/serverの各unionと各variant。方向＋typeを識別子にする
- nodes: 型IDからkindへの辞書。kindはstring/number/boolean/null/undefined/literal/union/object/array（必要なら明示対応tuple）。objectはpropertiesの名前、type参照、optionalと出所を持つ
- unsupported: 未対応type kindやcallable/index signatureを落とさず記録する。現在の閉包で空であることを検査し、増えたときに通常の契約試験を失敗させる
- witnesses: 各variantの必須値を持つ合成payloadと、optional boolean/string等の省略/false/null境界。原版TypeCheckerでvirtual sourceの代入を検査しacceptedを保存する。これはdeclaration由来であり、実handler/実機の成功例ではない

Rustのtest supportはこのJSON型モデルの範囲だけを検査する。objectの未知fieldを本番で弾く仕組みにはしない。undefinedはJSON値で表現せず、不在とnullを区別する。循環/参照不正/未対応kindは合格へ丸めない。

### fixtures.json
- bootstrap: 空構成の初期5API（healthz/me/version/systems/sessions-config）。Rustで比較できる既存面
- http: role off/admin/user/unauthenticatedをラベルで持ち、安全な一覧、認可拒否、未知API、設定入力の代表的な失敗/許可を保存する。信頼設定の許可を測る場合は専用合成ファイルだけを使う
- ws: 固定raw入力と実handleが送ったJSON列。closedのended不在、invalid JSON、未知type、未open操作、activity/pong等。nullに対するNode固有error messageはengine依存と明示する
- mcp: listTools後の安全な一覧/未存在session/入力不正等の成功/エラー応答。実ホストへ行くツールは実行しない
- hllapi: strict requestの正常/異常、省略とnull、空一覧、未接続の順序。HTTPstatusとrcを別に保存する
- coverage: 入口/variantからfixtureへの対応と残り。scopeはobserved、declaration-only、inventory-only等を明示する

採取用ランダムtokenはラベルをHTTP authorizationへ変換するためだけにメモリへ保持し、入力/出力JSONへ書かない。動的ID/時刻が返る操作は避けるか、安易な全体正規化をせず明示的な比較範囲を定める。

## 振る舞いの詳細
- ASTだけでHTTP/MCPの登録集合を確定しない。出所の索引としてASTを利用してよいが、実登録との突合で未解決があれば記録する
- WSは49variantを方向ごとに保持し、macroSecretRef等の参照型も解決する。nullableとoptionalを統合しない
- MCP output未宣言4ツールは未宣言のまま保持する。schemaを発明しない。エラーがstructuredContentを持たない契約を正常output schemaへ強制しない
- HLLAPIの未知functionは未接続でrc8が先行する。定数の存在だけで実装済みとしない
- TS公開entryは保持する前提を記録し、Rustの型とTS APIのバイナリ互換を宣言しない

## ドメイン固有の考慮
認証オフ/admin/一般ユーザーと未認証のケースを分ける。server設定の参照不可や秘密非露出を既存の判断に従って記録する。実ホストやIBMコード/画面をfixtureへ混ぜない。既存Vueや操作ルールは変更しない。

## エラー処理 / 異常系
未知schema kind、参照切れ、採取集合の不一致、秘密の混入、実行失敗を黙って無視しない。採取失敗では完成扱いのbaselineを更新しない。通常試験が行うのは保存済みデータとRust初期APIの検証であり、他の機能を対応済みへ丸めない。

## 受け入れ基準との対応
- AC1: 入力は12構成のbuildApp.routesとregistrarの出所。分類/条件/未解決をsurfacesへ保存し集合を点検する
- AC2: 入力はws-messages両unionのTypeChecker閉包と代入witness。方向/optional/undefined/nullをJSONとRust試験で比較する
- AC3: 入力はSDK tools/list、HLLAPI route/定数/dispatch、package manifests/server named exports。coverageで後続担当と未検証を辿る
- AC4: 入力はホストなしの原版Hono/WS/SDK呼出しと合成role/専用設定。成功・異常・省略をfixturesへ保存し、採取再実行で一致を確認する
- AC5: 入力は参照metadata/READMEと保存済みJSON。Rust通常試験をNodeなしで実行し、generatorを起動しないことを確認する
- AC6: 入力はLinux/Windowsの契約試験とworkspace検証、既存起動の変更影響。親の達成範囲と残りを同期する。型/保存済みfixtureだけで実機parityを合格にしない
