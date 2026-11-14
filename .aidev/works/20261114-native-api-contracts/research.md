# 調査: 公開面の採取と型の閉包

## 調査の問い
- Q1: 実登録と静的な構文件数の差、条件付き入口は何か
- Q2: WSの参照型と省略をNode非依存のデータへ閉じられるか
- Q3: ホストや秘密を使わずに原版応答を採れるか

## 判明した事実
- F1: `app.ts::buildApp` はauthオブジェクトの存在で認証middleware/login/logoutを、auditの存在でadmin registrarを登録する。`admin.ts::registerAdminRoutes` はauth.usersの存在でユーザー管理を追加する。enabledだけで登録条件を表せない。主は該当分岐を直読した
- F2: 主がcompiled buildAppへ空の合成depsを渡した実行で、Hono routesはopen68、auditあり72、authオブジェクト＋auditあり80（enabled true/falseとも）、open＋webRootあり75（unique73）。middleware/静的/404/WS/MCPも含む数でありREST件数とは呼ばない。ASTによる内部索引の79構文箇所/具体REST最大74と同じ単位ではない
- F3: `mcp-server.ts::buildMcpServer` は `registerTools` と `registerHostServerTools` を常に合流する。主がSDK Client＋InMemoryTransportで接続しtools/listを実行して50ツールを確認、全50にinputSchema、46にoutputSchemaがある。output未宣言はhost_list_messages/host_send_message/host_reply_message/host_remove_messages。`mcp-tools.ts::registerTools` のretry/cancel loopを直読し、literal抽出だけでは2名を落とすことを確認した
- F4: `ws-messages.ts::WsClientMessage/WsServerMessage` の全宣言を主が直読した。TypeScript6.0.3のCompiler APIで主もunionを走査し、client23/server26、参照型の閉包275 nodesを確認した。literal/string/boolean/number/union/object/array/undefined/nullの範囲に収まり、objectのindex signature、callable、tupleは今回0。ASTだけではmacro-types.tsのz.inferやindexed accessを十分展開できない
- F5: `ws-handler.ts::handle` はJSON.parse後のtype assertionと各handlerの個別検査。宣言は全体的な実行時schemaではない。主が合成入力を直接渡し、invalid JSON→PROTOCOL_ERROR/fatal false、null→INTERNAL_ERROR/fatal true、未openのkey→SESSION_NOT_FOUND/fatal true、activity/pong→送信なし、close→endedなしのclosedを確認した。WsError.codeはstringで、base27コードへ狭めない
- F6: `ws-handler.ts::send` はJSON.stringify。`WsClosed.ended` はhost終了ではtrue、disposeでは省略。`onOpen` はprinter/3270/vtを先に分岐し、その後5250のsessionId attachを見る。`onVtInput` のoptional入力は排他unionではなくpaste/mouse/key/textの優先順。型から実行時の意味を発明しない
- F7: `hllapi-routes.ts::requestSchema/registerHllapiRoutes` はstrict request。function必須、他3値は省略時空/0/0。不正要求もHTTP200/rc2を返す（認証middlewareの前段401は別）。主の合成実行でも一致した。function10の空一覧はrc0/dataB64空/length0、9999は未接続でrc8だった。`hllapi.ts::dispatch/withConnection` を直読して、未知でも接続前のrc8が先行することを確認した
- F8: 主がメモリ内の合成admin/userとランダムAPI tokenを作り、buildApp.requestへ渡した。systemsはoff/adminで合成server設定が見え、一般ユーザーで空、未認証は401。admin usersはadmin200/user403/未認証401、authなしは未登録404。token/ハッシュ/環境変数/実ホストは出力しなかった。根拠: auth.ts::UserStore/SessionStore、config-store.ts::publicSystem、合成実行
- F9: `server/src/index.ts` の値/型exportは、内部AST索引で51/94（classメンバー数ではない）。主もindex全文を開いた。パッケージのexports/binと名前付きexportを契約一覧へ採れる。TS公開関数のバイナリ互換をRustに暗黙で要求/廃止しない
- F10: 既存 `test/app.test.ts`、`config-routes.test.ts` はメモリ/専用ファイルの合成構成、`mcp-output-schema.test.ts` はClient/InMemoryTransportでlistTools後にcallToolする。主が該当setupを直読した。MCPのoutput検証を有効にするにはlistToolsを先行させる必要がある（同テストの実行経路）
- F11: 主の追加representation probeで、Node26.13.1のJSON.parseはescaped lone surrogateの文字列を受理してu16=55357を返し、Rustのserde_json::Valueは同じJSONを拒否した。scratch Rust/Nodeで実行し、base workのString::from_utf16による非整形式拒否の観測とも一致する。通常の整形式Unicode witnessを全JS文字列の互換証明に拡張しない。実handlerの応答はT3でraw JSON入力として採り、Rust wireでの扱いはT13へ残す
- F12: 主が追加で `ws-field-ref.ts` 全文を開いた。parseFieldRefは正の整数またはstrict row/col、parseFieldIdは正のsafe integer。parseKeyFieldsは配列の容器だけを検査し、parseKeyFieldShapeはfieldとvalueキーの存在を返す（value:nullでもhasValue=true、value/secretRef併存をここでは拒否しない）。parseFieldValueが文字列を検査する。形の検査をWS全体の受理と混同しない
- F13: MCP SDK1.29.0の不正引数/未知toolは、今回のClient.callToolで例外ではなくisError付きresultとして返った。主は実fixtureと `node_modules/@modelcontextprotocol/sdk/dist/esm/server/mcp.js::{setToolRequestHandlers,createToolError}` を開いて確認した。catchが通常errorをcontent text/isErrorへ包む（UrlElicitationRequiredは例外経路）。原版As400Errorのmissing sessionもstructuredContentを持たないerror result。SDK由来errorを一律RPC例外と推測しない

## 影響範囲
参照専用の採取器、`contracts/api/`、Rust側の保存済み契約試験、親T8の対応表と進捗。既存製品の入口やGUIは変更しない。

## 実現性 / リスク
- buildApp.routes、実SDK tools/list、TypeCheckerの閉包により構文の推測ではなく採取できる
- fixtureの宣言適合と、実handlerの受理/送信を必ず別に分類する。型のwitnessを実機由来や実handler由来と表示しない
- 参照は合成構成で原版を動かす。ネットワーク操作はしない。資格情報/ランダムtoken/ハッシュ/時刻/一時pathをfixtureへ入れない
- HLLAPIのHF定数の存在と実装済みを混同しない。ここで確認したのは当PJの実装であり、標準/ACSの正しさを新たに検証したことにはならない

## 実装アンカー
- A1: `../ts5250/packages/server/src/app.ts::buildApp`、各register*Routes、auth.ts::createAuthMiddleware、admin.ts::registerAdminRoutes — routesと条件
- A2: `mcp-server.ts::buildMcpServer`、mcp-tools.ts::registerTools/errorResult、host-server-tools.ts::registerHostServerTools — toolsとschemas
- A3: `ws-messages.ts::WsClientMessage/WsServerMessage`、ws-handler.ts::handle/send/dispose、vt-wire.tsのWsVt*、macro-types.ts::MacroSecretRef、tn5250/src/screen/types.ts::ScreenSnapshot — WS閉包
- A4: `hllapi-routes.ts::requestSchema`、hllapi.ts::dispatch/withConnection、hllapi-types.ts::HF/HRC — bridge
- A5: `packages/*/package.json` exports/bin、server/src/index.ts — TS公開面
- A6: 移行先 `crates/server/tests/server.rs`、crates/base/tests/contracts.rs、Cargo.toml — Nodeなしの契約試験
- A7: codingで追加確認した `../ts5250/packages/server/src/ws-field-ref.ts::{parseFieldRef,parseKeyFieldShape,parseKeyFields,parseFieldId,parseFieldValue}` — 実行時の純粋な境界検査

## 実装時の注意
- 実登録順と重複middlewareを保つ。Hono内部routes数を具体REST件数に読み替えない
- WSの同じtype文字列watch-historyは両方向に存在する。キーは方向＋typeにする
- 型のoptional、undefined、nullを別々に記録する。defaultを生成して原文へ混ぜない
- 参照採取で実sessionをopenしたり、ホストへ接続したりするhandlerは呼ばない。明示した安全な操作だけを実行する

## designへの申し送り
実登録の一覧とschema、宣言由来witness、実行由来fixtureの出所を分ける。参照環境だけで再採取し、通常のRust試験は保存済みJSONと既存の初期5APIを検証する。全機能の実装・parityは後続T7/T9〜T13へ対応付ける。
