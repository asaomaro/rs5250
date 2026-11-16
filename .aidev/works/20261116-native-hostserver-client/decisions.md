# 決定記録

## D1: 親T3を新規native接続のfull×autonomous workとして進める
- 背景: H0認証コアはab83c00でdeliver済みだが実接続は未実装。ユーザーは確認事項が無ければ全taskを継続するよう指定している
- 決定: 独立workでrequirementsからresearch/design/必要architecture/tasks/coding/test/review/deliverを実施する。通信/認証/取消/秘密が跨るためlightにしない
- 理由 / 代替案: pure計算の合格は実接続を意味しない。runtime/TLSやport探索はprimaryを確認してから選び、旧Node互換を持ち込まない
- 影響: 親T3/全service/親T11は未チェックのまま。Windows GUI保留のdisplay-inputとは独立依存で進め、quietタイミングの回答時はその検証を優先する。途中push無し

## D2: 接続I/Oの不確実性を原典・数値観測・両OS試作で確認してdesignへ進む
- 背景: H0はpureのみで、port探索/実socket/期限・取消/TLS trustの事実が必要だった
- 決定: 原典の直読と2JVMの合成数値、匿名実機の複数経路/反復、Linux/Windowsのscope付きasync DNS/TLS型構築のscratch試作を行い、F1–F10へ根拠を残す。製品コードはまだ追加しない
- 理由 / 代替案: Tokio lookup_hostのtimeoutだけではOS resolver作業を中断できず、閉じたと誤認する設計を避ける。I/Oはpureから切り離し、確認したcapabilityと原典内の別経路のpolicy差をdesignで明示する。未実装serviceをUnsupported固定で公開するstubや旧Node互換を作らない
- 影響: 匿名seed交換の初期失敗は原因未確定、最終全6service2経路2反復一致と分けて保持。TLS実peerは通常試験で、指定実機は平文のみ、実機TLS/macは未確認。依存はscratchでだけ利用し、採否/公開API/予算/構造/分割はこれからdesign/architecture/tasksで承認する

## D3: caller runtime上のasync clientと明示CAによる検証TLSを採用する
- 背景: research F7–F10でTokioのOS blocking DNSでは取消の所有境界を閉じられず、scope付きHickoryは両OSでUDP/TCP資源の終了を確認した。TLS相手検証は要件でありtrust sourceは未決だった
- 決定: optional client featureにTokio/Hickory/rustls/tokio-rustls/getrandomを隔離する。TLS constructorには上位が信頼して渡すDER CA集合を必須とし、名前/鎖/時刻検証を外せる入口を設けない。平文constructorを別に明示する。OS store/env/ネットワークからCAを自動探索しない
- 理由 / 代替案: caller-owned runtimeで組込を妨げず、DNS background taskをscopeが所有する。OS trust loaderや固定Mozilla bundleは本workでは採らない。前者の同期store読込/OS別policy、後者の配布更新policyを低層clientが暗黙に決めず、上位がCAを選ぶ契約で検証を成立させる
- 影響: TLS接続にはCAを渡す必要がある。実機TLSは未確認、通常loopback TLS peerで両OS検証する。resolver/config/CA構築は同期準備としてネットワーク期限とは区別し、hard real-timeとは主張しない

## D4: 接続の単独所有と失敗時closeで取消・完了不明を扱う
- 背景: 原典はbootstrapのraw correlation 0と後続counterを分け、4serviceの終了要求には返答を待たない。複数reply業務の終端は共通層だけでは判定できない
- 決定: ConnectionはCloneせず&mutで直列化する。各await前にstreamをRAII leaseへ移し、成功時のみ戻す。エラー/取消/future dropはcloseする。multi-reply exchangeはcrate内service owner向けに限り、next_frameのfuture dropでもleaseを落とす。書込試行後は保守的にPossiblySent、応答途中はCompletionUnknownとして自動再送しない
- 理由 / 代替案: 接続pool/自動再接続/foreign-correlation queueを持たず、部分応答の接続を再利用しない。業務終端は型付きserviceが宣言し、共通層が最初のreplyを完了と偽らない
- 影響: cancel token不要でもfuture dropで取消できる。callerがfutureをpollしない間や固定CPU/KDF中の即時中断は保証しない。local socket closeとremote job終了確認は別とする

## D5: 未使用の旧Node入力APIを削除してnative errorに置き換える
- 背景: base-support D8は旧API/JS型互換の判断を撤回済みだが、現物base::tcp_keepaliveにはOption<f64>/NaN/原版有効化引数、errorsにはECONNREFUSED等の文字列hint入口が残る。全crates走査で通常consumerは無くsupport_contracts試験だけが利用する
- 決定: tcp_keepalive module/再公開/専用試験とNode文字列socket hint関数/専用試験を削除する。alias/converterを置かない。clientはstd::io::ErrorKindを固定native分類へ写し、raw message/sourceは外へ出さない。OS既定のkeepaliveを本workでは変更しない
- 理由 / 代替案: 未使用APIにnative変換wrapperを重ねる必要はない。別のbase ErrorCode/As400Errorや端末protocol宣言はこの削除対象ではない。TCP keepaliveは操作期限の代わりにならない
- 影響: taskでbaseの通常試験と全workspace参照を確認する。base-supportの当時の試験数は履歴として保ち、本workの最終件数で現行検証を報告する

## D6: design対抗点検と実consumerからの段階実装
- 背景: design doccheck R1は0、rootがDNS絶対名/依存CNAME深さと終了counterを具体化したR2はshould1（general属性専用signon接続の終了counter未指定）だった
- 決定: 属性専用接続もnormal counterを持ちEndJobは1、verify_signonはsignon1/EndJob2と明記した。匿名Client::attributesを完成した実consumerとして先に実装し、全transportをそれで検証してからcredential経路を追加する。最大2roundに従い再doccheckは増やさず、残件無しとして次工程/正式reviewへ渡す
- 理由 / 代替案: 不完全stubや一時的dead_code許可を置かず、DNS/TLS/frameだけの公開汎用escape hatchも作らない。匿名診断はresearchと同じ有用な実操作で、認証成功とは区別できる
- 影響: designの根拠とACは6/6。境界/async所有/型が複雑でarchitecture発火条件を満たすため次に実施する。上流の公開attributes追加は同じAC2/AC5内で、要件のscopeを変えない

## D7: 実consumerからI/O寿命を閉じる構造を採用する
- 背景: designでpure/I/O feature、DNS task、stream、秘密、correlationのownerを分ける必要が確定した
- 決定: Client設定→scoped resolver/connector→FramedConnection/StreamLease→Exchange→bootstrap→Connectionの方向へ依存を固定する。匿名attributes、signon、service startとcloseを同じframe/lease ownerに通す
- 理由 / 代替案: socketの共有pool/dispatcherやserviceごとのtransport複製を採らない。1所有者/1操作とし、上位のbusiness終端判断を共通frameへ逆流させない
- 影響: 構造点検後に、小さなpure削除/mapperと、完成する匿名consumer、credential consumer、異常系証明、probe/引継ぎの順でタスク化する

## D8: 単一workで7個の検証可能なtaskを直列に実装する
- 背景: architecture doccheck R1は0。匿名接続から認証までを共同で検証する必要があり、未完成consumerの別deliverは適さない
- 決定: 小さな既存API削除/mapperを先行し、匿名client→認証→異常系証明→probe→両OS/live/手順の7taskを各local commitする。subtask分割は採らず、個々に通常試験/独立点検を行う
- 理由 / 代替案: transportを途中で未使用private skeletonにせず、匿名attributesという実consumerと一緒に成立させる。TLSや取消を後でまとめて未検証にするのではなく、T3基本経路・T5追加反証に分ける
- 影響: T7までcoding内で完結し、正式test/review/deliverはその後に別途実施。全体完了まで停止/途中push無し

## D9: T1の削除に現行公開手順を同期する
- 背景: T1の4code filesのtaskcheck R1は0。rootの公開文書走査でbase-support-compatibility.mdが削除APIを現行提供として記載していた（初期task対象外、追加探索1）
- 決定: 同taskの対象へこの公開手順を加え、提供一覧/2APIの説明を削除して現行記録へ結ぶ。過去workの試験記録は改変しない。拡張した全差分をR2で点検する
- 理由 / 代替案: 実装から削除した入口を現行利用手順に残さず、利用者を存在しないAPIへ誘導しない
- 影響: 仕様/AC/依存順は不変、coding unplanned_lookupsは累計1。R1の0をroot発見件数で書き換えない

## D10: portmapper数値の単一ownerとNative port受理範囲
- 背景: rootがT2前にACS同梱AS400PortMapDS/ReplyDS/PortMapperを再度直読。Sourceは+BE32をsigned整数として返し、0/負/>65535もparser段階では返す。サービス名は観測32行とも一致した
- 決定: 合成数値をworkからtests/data/port_mapper.jsonへ移し、workにはhash/来歴だけを残す。Nativeはexact5bytes/+と1..65535を受理し、Sourceの後段socketでの拒否をparser直後へ寄せる。DDM4request行はhandoff観測として残すがNative Targetに加えない
- 理由 / 代替案: 不正portを未定義のsocketへ渡さず、同じfixtureをwork/通常試験で二重管理しない。source32/52行・2経路/2JVMをNative test件数へ加算しない
- 影響: Sourceとの差は意図したnative入力検証で、成功wireの相違ではない。fixtureには合成数値だけが含まれ、vendor表現/実機値/秘密を含まない
