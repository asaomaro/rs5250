# 設計: nativeホストサーバーclientの所有境界

## アーキテクチャ概要
pure H0に上位のoptional clientを足す。runtimeは呼出元、DNS backgroundはlookup scope、streamはFramedConnectionまたは一時lease、業務完了判断は将来のtyped serviceが所有する。共有socket/グローバル資格情報cacheは持たない。designの新規native APIと予算が正典で、本書はその配置を決める。

```mermaid
flowchart TD
    Public[Client / Connection] --> Bootstrap[bootstrap]
    Bootstrap --> Framed[FramedConnection / Exchange]
    Framed --> Transport[transport / StreamLease]
    Transport --> Dns[dns / LookupScope]
    Public --> Config[config / TlsTrust / Deadline]
    Bootstrap --> Pure[H0 auth / handshake / wire / SecretBytes]
    Framed --> Pure
    Transport --> Mapper[pure portmap]
    Dns --> Runtime[caller Tokio runtime]
    Transport --> TLS[rustls / tokio-rustls]
```
矢印は依存で、pure側からI/Oへの逆参照は無い。configの所有型をtransport等へ渡すが、configはtransportを呼ばない。transportは最初に選んだpeer IPを内部Openedとして返し、service側は同peerへopen_pinnedしてDNS/候補再選択を行わない。TLS名は元hostを維持する。

## コンポーネント / モジュール
- `portmap.rs`（pure）: confirmed Target(SignOn/General(Service))とsecurityに応じたASCIIサービス名、5byte応答/port範囲のcodec。20byte wireと混ぜない。default service portは説明/観測に留め、失敗fallbackとして使わない。DDM/HOSTCNNをTargetへ入れない
- `client/config.rs`: Host/PortSelection/Timeouts/Deadline/TlsTrust/ClientConfig、同期のtrust/DNS/OS RNG readiness準備。DER capを受理前に検査、prepared rustls ClientConfigを内部所有。任意verifierの注入無し。Clientはこれらのimmutable設定を共有しても秘密を共有しない
- `client/error.rs`: 固定phase/kind/delivery/closed/host RC、redacted fmt。外部raw Errorをchainしない。H0 error kindを固定分類へ写し、hostの数値拒否とlocal parse拒否を混ぜない
- `client/dns.rs`: system nameserverを準備、search/domain/hostsを使わずA/AAAA絶対名。LookupScopeはtask JoinSet/closed/過大spawn検出を所有。spawn上限8を超えた場合はsilent dropでtimeoutを待たずLimitを返す。future終了/Dropはscopeを閉じabort。IP literalはresolverを呼ばない
- `client/transport.rs`: chosen peer固定、mapper Discover/Explicit、TCP/TLSの実socket、plain/TLSを閉じたenumで保持。TLS設定はroot検証済み型からだけ作る。socketのawaitをstage/overallの短いdeadlineで包む。mapperとservice socketの同時保持無し
- `client/frame.rs`: H0 Headerからstack20byte→bounded bodyの再構成と送信。raw headerとexpected server/correlation、frame数/aggregate予算を確認。request/replyはSecretBytes。bodyのCP解釈はH0/service codec責務
- `client/connection.rs`: FramedConnection、StreamLease、Exchangeと公開Connection。&mut排他、checked correlation、normal/bootstrap correlationの区別、単一exchange deadline。Exchangeの受信frame後もserviceがfinishしない限りstreamを戻さない。bootstrap/closeもこのownerを使うので未使用の将来用socket APIを残さない
- `client/bootstrap.rs`: 匿名attributes、verify_signon、6service connect。H0 request/decode/substituteを呼び、必要metadata/能力を検査。credential/factor/seed/substituteのscopeを最小化。public Connectionの認証済み構築はこの経路に限る
- `client/mod.rs`: public native型/APIの明示入口。generic transport/Exchangeはcrate内だけ。feature offならモジュール自体をcompileせず、H0依存だけでビルド可能
- `examples/hostserver_client_probe.rs`: feature client必須のbounded stdin→typed API consumer。通常試験/実機receiptは安全なenum/数値/booleanだけ。環境/秘密ファイルを自動探索しない

## インターフェース / データモデル
- public APIとcapの正典はdesign「インターフェース」「エラー処理」。Client::attributes/verify_signon/connect、Connection::metadata/closeを実装する。公開Connectionを直接newできずstream/credentialsを外へ渡さない
- prepared configはCA/DNS/OS RNG readiness準備済みで秘密無し。準備確認の8byteは消去しcacheせず、bootstrapごとにfresh seedを生成する。network callごとにoverall deadlineとLookupScopeを生成し、Clientの生存期間にlookupを引き延ばさない
- FramedConnectionはOption<Stream>、server ID、counter、limitsを持つ。別のhealthy flagは持たず、streamのSome/Noneが使用可否の真実となる。beginの局所stream→Exchange→next_frame futureの局所streamへtakeし、error/cancel時は所有streamをdropしてNoneを保つ。明示finishだけが親へ戻せる
- Exchangeは開始時に1leaseを受け取る。`next_frame`がさらに一時leaseへtakeし、完成frameを返す正常経路だけExchangeへ戻す。このfutureだけdropしてもstreamは残らない。Exchange::finishだけがFramedConnectionへ戻せる。送信factory失敗/予算超過もclose
- 初回raw bootstrap/EndJobはcorrelation0。verify signonはnormal counter1、general service seed/start0の後もnormal counterは1開始。normal counterはcheckedで枯渇を拒否し、closeは独立したraw0で消費しない（research F11/D21）
- 受信済みSecretBytesはExchangeの完成frameとしてcodecに渡す。H0 reply型が所有するためtransportのborrowは残らない。ConnectionはStartServiceReplyだけ保持しCredentialsを保持しない

## 処理フロー / シーケンス
### 匿名属性という最初の実consumer
1. Client::prepareは同期設定検査とOS乱数readiness確認（8byteを取得後消去、初期化待ちはnetwork deadline外）。attributes呼出の最初のpollからoverall期限を開始
2. IP literalまたはscoped DNSで候補を取得、最初のTCP確立までは候補へ順に試す。選択peerを固定
3. signon portがDiscoverならmapperでportを取得してsocket drop。対象socket→必要なら検証TLS
4. FramedConnectionのbootstrap exchangeで属性要求0→H0 decode/RC確認→finish
5. raw correlation0でSignon EndJobを送信、返答は待たずbounded shutdown/drop。所有AttributesReplyを返す

### credential consumer
- verify_signonは同じ属性経路にseedを添付し、必要server/password levelとserver seedを確認してpure substituteを計算する。signon1のreply検査後raw0 close。close失敗も安全errorで返し、認証要求のReplyReceived状態を保持する
- general connectはfresh client seed付きの匿名属性/raw0 closeの後、同peerの対象serviceへ接続してseed/start0。属性versionのsigned VRM>0x00070500またはseed返信の明示AAF=trueでfactor送信可否を決め、根拠が無ければ提供factorを拒否する。successのStartServiceReplyとFramedConnectionをConnectionへ渡す
- 正常closeはCentral/Database/Command/Signonのconfirmed EndJobとsocket shutdown。他3serviceはsocketだけ。Drop/error/cancelはspawnせずdrop。remote jobの終了を確認したとは言わない

### 異常系と観測
- prepare拒否/DNS/mapper/TCP/TLS/entropy失敗はcredential未送信。write試行後の拒否/timeoutはDeliveryを保守的に保持する。host RCはReplyReceived、reply途中/相関違いはPossiblySent/Closed
- nested認証/終了段階でPhaseは現在の失敗箇所、Deliveryは関連する操作の送信状態。close失敗で成功signonをNotSentに書き換えない。generalの属性失敗を対象service業務が送られたと表示しない
- future dropは返値を返せないので、callerは「取消した要求の完了は未確認」と扱う。後続Connection利用はClosedになり再接続/再送はしない
- loopback peer EOFとscope task/socket数を対にして取消の収束を観測する。timeout数値だけで資源解放とみなさない

## 設計判断
- D3/D4/D7: Tokio+scope付きHickory、明示CA/rustls、単独stream lease。global resolver、socket共有dispatcher、業務終端を推測する自動retryを退ける
- D5: 未使用baseの旧Node keepalive数値/エラー文字列helperは削除し、native ErrorKindから固定errorへ。別のbase error語彙/端末protocol値は維持する
- D6: transportを匿名attributesの完成した実機能に結び付けてからcredentialを追加する。placeholder ConnectFailed固定/Unsupported固定の公開stubや一時dead_code抑制を避ける
- CA/OS resolver準備や固定KDFのCPUをasync deadlineの強制停止とは呼ばない。依存内部buffer/OScopyの限界はdesignに従う。TLS実機とmacは未確認

## tasks への申し送り
- 小さなpure helper削除/portmap数値は先行して局所検証可。次に依存feature/CA/DNS/transport/frame/leaseを匿名attributesで一体として成立させる。さらに資格情報/bootstrap/Connectionを足す
- 拡張する異常系・TLS peer fixture・private transportによる部分write/next_frame取消の回帰を独立taskで補う。各taskは通常試験を備え、最後まで未検証の骨組みにしない
- 最後にbounded compiled probe、両OSNode-free/安全live/必要起動と公開手順。正式test/reviewはtaskcheckの代わりにしない。各taskをlocal commitし次へ進む
- この構造は新I/O境界/所有状態が複雑なためarchitecture条件に該当する。tasksは単一workの段階commitとして扱い、内部seamを別PRに割って不完全consumerをdeliverしない

## F11による再設計の申し送り
Sourceのfresh EndJobはraw0で、D6のclose連番を採用しない。prepareが保持するのは設定だけで、OS entropyの初期化確認値は破棄する。同期準備/固定CPU/OS schedulingの強制停止は保証しない。private RNG注入は通常検証だけに閉じ、public APIへseed overrideや時刻fallbackを設けない。H0のpure encode/decode/計算は同じownerを使い、T4でT3の匿名終了試験も0へ訂正する。

## F12: date prefixと未知尾部のowner
RawDateは元から同一reply ownerのrangeを借りるため、新たな尾部buffer/cloneを作らない。signon decoderがCPごとの最低7byteを確認し、range全体を保持する。component getterは先頭7byte、exposeは全rangeを借用する。呼出側へ所有権/Serialize/可変sliceを渡さず、ownerの消去とredacted表示を維持する。33条件のpure消費とpublic clientの8byte replyをT8で確認し、H1 bootstrap/transportの規則は変えない。
