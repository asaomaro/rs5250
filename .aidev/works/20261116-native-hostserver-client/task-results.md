# task検証記録

## T1: 未使用の旧Node helper削除
- `tcp_keepalive` module/公開宣言と専用試験、Node socket文字列hint表/2関数と専用試験を削除。全crates Rust参照走査は0件（rg exit1）。alias/converter追加無し
- root実行: cargo fmt --all -- --check、cargo test -p ts5250-base --all-targets --offline --locked（10 passed/0 failed/0 ignored）、同package clippy -D warnings、cargo check --workspace --offline --lockedは全てexit0
- 端末device宣言/フォント/その他error語彙の試験は保持。削除のため代替テストや削除規則を写すテストは追加しない。Windows全workspace再検証はT7/正式testで実施
- taskcheck R1/R2は各0。root追加探索1で現行公開手順も同期し、全5filesをR2で確認済み。strictと差分を確認してtask commitする

## T2: pure portmapper
- 閉じたTarget(SignOn/6general Service)とSecurityからstatic ASCII requestを返す。exact5byte/+BE signed32を検査し1..65535だけNonZeroU16へ。原典はrootが再直読、創作的コード/コメントは持ち込まない
- 数値fixtureはtests/data/port_mapper.jsonへ単一所有で移動、来歴とSHAはport-mapper-provenance.json。Source要求32行中Native28/DDM4対象外、返信52行は正常6/Native port拒否8/lead拒否28/cut10。これを4つのRust試験で確認し、row/route/JVM数をtest数に足さない
- 初回fmt checkだけ差分でexit1、root fmtで整形。限定4試験、必要examples build、hostserver all-targets 54 passed/0 failed/0 ignored（8 binaries）、all-targets clippy -D warnings成功
- root逐次変異8件は全てcompile成功後runtime失敗し検出。source bytes/SHA復元。復元後no-default-features mapper4試験とfmt check成功。t2-mutation-results.json参照。秘密/実機値無し。追加探索0（累計1）
- taskcheck R1は指摘0。strict/差分確認後にtask commitする

## T3: 匿名attributesの完成したI/O consumer
- default-off client feature、明示CA/元hostのTLS検証、有限deadline、scope付きDNS、mapper→service、bounded frame/二段leaseを実装。Client::attributesは属性0→EndJob1/no-ack closeで終了し、資格情報を送らない。T4の公開stub無し
- rootが固定依存APIを直読しauthorへ渡した。最初のcompileはUDP同名method解決で失敗、UFCSに直して成功。Cargo.lockは43package追加、既存package/versionの削除/更新0。CA/name/timeを検証し失効CRL/OCSP照会は行わない
- 追加13 Rust tests（公開7/private6）。DNS UDP/TCPの成功/Drop/timeoutでsocket解放、TLS正常/名前・CA拒否/timeout/no fallback、断片化/host RC/corr/size before body/EOF、overall期限、send状態とlease、固定error/設定境界を確認。分岐/fixture/replayをtest数へ加算しない
- R1点検前Linuxはclient67 passed/0 failed/0 ignored（9 binaries）、no-default54（同9 binaries、feature比較で重複する）、fmt/clippy -D warnings/必要examples/workspace feature check全exit0。normal pure dependency treeにTokio/TLS/Hickory無し
- R1点検前Windows/MSVCはclient67 passed/0 failed/0 ignored（9 binaries）、必要examples/clippy全exit0。両OSとも同9compiled binaries/67試験をNode無しPATHで再実行しexit0。t3-verification.json参照
- Windowsでは通常bufferと4KiB要求の2条件とも32MiB writeが完了し、backpressure試験が各unit9pass/1failとなった。実OSのpartial writeの証明には使わない。D14をD15で撤回し、cfg(test)アダプターが実TCPへ8byte送信後だけPendingを返す条件へ変更。共通送信・leaseでTimeout/PossiblySent/peer EOFを両OS確認した。初期失敗safe receiptを保持
- R1点検前変異11件は全compile成功後runtimeで検出しbyte復元。R1は旧fixture時の履歴で加算しない。Linux/Windowsの最終再実行は復元後。実機Native client/TLS/mac/credentialの成功を意味せずT4/T7へ残す
- 追加探索はauthor API照会2とrootのsocket2/Tokio socket/Mio Windows確認3、T3で5、累計6。独立taskcheck後にcommitする

### T3 R1指摘修正後の最終確認
- taskcheck R1 should1（同期decode後のhandshake stage期限）をchecked_decodeの前後検査で修正。制御したdecoder遅延の回帰1件を追加し、post-guard除去でruntime失敗を確認。DNS上限とResolveが同時になる分類はrootがD18で補正し、上限のsticky結果をcloseと同じlockで確定
- 現行追加14試験（公開7/private7）。Linux/Windows各client68 passed/0 failed/0 ignored、同9compiled binariesをNode無しPATHで各68再実行して成功。Linux no-default54/pure normal I/O依存無し、両OSclippy/examples、Linux fmt/workspace feature check成功
- 現行guardの変異13件はLinux/WSLで全compile成功後runtime検出・byte復元。Windowsは復元後の通常/Node-free実行。旧mutation roundと単独stage guard試験は重複加算しない。現行source hashとfeature/OS別結果はt3-verification.json、点検前67試験のsnapshotはt3-verification-pre-review.json
- 実OS由来Windows partial write、Native client実機/TLS/mac、credential/service startは未確認のまま。注入8byteの経路と通常native peerを同一視しない。追加探索累計6。R2点検後にT3をcommitする

### T3 R2指摘修正後の現行確認
- taskcheck R2 should1（TLS最終non-yield pollの成功後期限）をDeadline::runの共通post-checkで修正。遅い成功futureが所有する実TCP socketを破棄しpeer EOFになる1回帰を追加し、guard除去でruntime失敗を確認
- 現行追加15試験（公開7/private8）。Linux/Windows各client69 passed/0 failed/0 ignored、同9compiled binariesをNode無しPATHで各69再実行して成功。必要examples/clippy、Linuxfmt/workspace feature check/no-default54/pure normal dependency treeも成功。feature/OS/replayの件数は重複加算しない
- 現行変異14件はLinux/WSLで全runtime検出（compile失敗0）後byte復元。両OSの最終検証は復元後。旧roundと単独stage guard試験は重複加算しない。R1/R2の2指摘は修正済で、上限2roundに従いtaskcheck R3を増やさず正式reviewへ引継ぐ
- 現行source hashはt3-verification.json。点検前67/修正後68のsnapshotはpre-review/pre-r2に保持。Windows backpressure未確認等の境界は不変。追加探索累計6。strict/差分後にT3 commitしT4へ進む
