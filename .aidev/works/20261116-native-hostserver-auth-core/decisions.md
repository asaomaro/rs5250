# 決定記録

## D1: ホスト認証pure coreを独立full×autonomousで実装する

- 背景: 上位native-hostserverのT1を0989df0で点検/検証/commitしcleanを確認した。T2/H0はclient/serviceと独立に検証・着地でき、DES/admission/返答等の詳細調査が必要
- 決定: 新規nativeのpure codec/認証計算/秘密ownerを本workが所有し、requirements/research/design/必要architecture/tasks/coding/test/review/deliverを自律実施する。base/EBCDICのみを前提workとする
- 理由・代替案: 上位全体workのdeliverを前提にして循環させず、詳細researchを省くsubtaskにも落とさない。旧Node互換/移行処理を作らない。actual I/O/TLS/host認証は後続client ownerへ渡す
- 影響: 上位T2は本workの実装/検証/deliver前に完了にしない。taskごとの点検/strict/local commit後に次へ進み、最後までpushしない。WindowsGUI保留をpure workの前提にしない

## D2: Sourceの情報損失・暗黙補完をnative契約へ持ち込まない

- 背景: research F3/F5/F6で正規化後userの10byte切捨て、属性の固定offset誤読/欠落password-levelの0補完、全trim配列例外を観測した
- 決定: userは元/正規化後のUTF16長を検査して10を超えたら拒否し、切捨てない。属性はchecked LL-CPで読み、singleton重複を拒否、欠落password-levelはOptionで保持し計算へ黙ってDESを渡さない。全trimのSHA入力は固定エラーへする。国別aliasはSource同様wireと正規化文字列を分け、SHA1のcanonical reverseとlevel4の元の正規化文字列を混同しない
- 理由・代替案: Sourceの不正値/情報損失まで模倣すると別ユーザーへ送信したり誤った方式を選ぶ。合成2反復/独立計算が根拠であり、実機が並替え/重複を送るとは主張しない
- 影響: 対応正常値の計算/通常要求は原典へ合わせ、異常/曖昧な入力はnativeエラーへする。上位の過去のF10は当時のSource観測のまま残し、native採否をこの決定へ紐付ける

## D3: protocol用cryptoと自前secret ownerを使用し、消去の限界も明示する

- 背景: DES/SHA1/2/PBKDF2の独立数値目標があり、依存のzeroize feature/Dropと一時bufferの限界をrootが現物で確認した
- 決定: des0.9.0/sha1 0.11.0/sha2 0.11.1/hmac0.13.0/pbkdf2 0.13.0/zeroize1.9.1を固定候補とし、必要zeroizeを有効にする。秘密ownerを手書きの固定Debug/DisplayとZeroizing storageで持つ。依存の一時値、コンパイラ/OS/callerの全copy消去までは保証しない
- 理由・代替案: 暗号primitiveを独自実装/Source逐語移植せず、確認済みRustCryptoを使用する。DES/SHA1はホストの当該password-level用であり、TLS/秘密永続化の方式選定ではない
- 影響: 通常ログ/serdeへの本文露出と自前bufferの消去を試験・型・依存根拠で検証し、解放済みメモリをunsafeに読む試験や全内部消去の偽の主張を作らない


## D4: probeの部分stdout保証を処理段階と最終I/Oに分ける

- 背景: design独立点検R1で、最終stdoutのI/O失敗まで部分出力無しと読むと保証できないというnit1件があった
- 決定: schema/処理/出力上限では途中結果を書かず、全体組立て後の最終I/O失敗はexit3と部分JSONの可能性を明記する。受信側はexit codeと完全JSONを両方確認する
- 理由・代替案: 単一JSONの組立てとOS書込の原子性は別であり、pipe failureまで出力transactionを保証しない
- 影響: 該当2箇所を最小修正。native encodeのResultで部分frameを返さない契約は維持する


## D5: Source数値ownerをcrate内test dataへ単一移動する

- 背景: 通常試験を.aidev/ACS/Nodeから独立させるため、architectureのfixture所有で7観測fileの単一移動を定めた
- 決定: T1で7fileをcrates/hostserver/tests/dataへ移し、全SHA256不変を検査した。観測metadataのfixtureをrepo相対へ明記、各researchとfixture-owners.mdから辿れるようにした
- 理由・代替案: 同じ期待数値のコピーを複数workへ残さず、production tableからexpectedを生成する同義反復にもならない。出典/計算条件は元workに保持する
- 影響: 開発用fixtureの配置だけを変更。旧ユーザーのデータ/設定/互換codeは作らない。base/ebcdicの既存APIを使わないpure段階に未使用Cargo依存を足さない（domain errorと認証固有文字規則はhostserver所有）


## D6: T1のsecret所有と回帰を実経路へ結線する

- 背景: 別context作者のT1をrootが確認し、encode中のVecと生成後ownerの境界、code table対照テストの役割を確認した
- 決定: encode中からZeroizingを使い成功時だけSecretBytesへ所有transferする。コード対照だけの22行テストを、秘密を含む実際の不正LL/過大frameから固定error/非露出/原因無しを確認する回帰へ置換した。通常testは8件で、Source59frameは1件の内部対象
- 理由・代替案: 自前中間bufferも所有/消去下へ置き、実装tableの同義反復を避ける。数値目標と意味破損7件で挙動を検証する
- 影響: Linux/Windowsとも8test/Node無し2binary/format/clippy成功、mutationは全件runtime捕捉/compile0/byte復元、独立T1点検0を確認。実認証や全内部copy消去は主張しない
