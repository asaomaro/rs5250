# レビューガイド — Database LOB

実装はDB会話に紐づく入力・出力locatorを使い、値全体を保持せず長さ、分割読み取り、入力書き込み、解放を扱います。文字読み取りは既存の厳密なCCSID変換を使い、wire上の位置とUTF-8の出力長を個別に保持します。

## 所有関係

```mermaid
flowchart LR
    db[Database] --> statement[Prepared statement]
    statement --> marker[Input marker locator]
    statement --> result[Result cursor]
    result --> output[Output row locator]
    marker --> write[Write and length confirmation]
    marker --> read[Bounded raw or text read]
    output --> read
    marker --> release[Explicit free receipt]
    output --> release
```

入力は検査済みの準備メタデータから、出力は全行の取得結果の検査後に発行します。解放済みの入力handleを指すどのmarkerからも、同じ準備済みstatementでは再発行を拒否します。結果の通常EOFは出力locatorを失効させず、確認済みcursor closeで利用を止めます。入力locatorはstatementを閉じるまで独立して使えます。設計判断は [decisions.md](decisions.md) のD3、D4、D7にあります。

## 応答と期限

- 0x1816の短い返信は、返ってきた単位数で進みます。実データ長、要求範囲、ホストが報告する現在長が一致した後に公開します。
- 0x1817の書き込みは0x1816の長さ確認まで同じ絶対期限と予算で扱います。後続の照会が失敗しても、確認済みの書き込み応答を返します。
- 0x1819の応答と、親cursorが既に閉じていると確認したlocatorの消失を区別します。部分解放で失敗した場合は、確定した先行応答と未回収ownerを残して接続を閉じます。
- TextReaderはrawの共有受信経路で変換費用と出力の実容量を計上します。文字境界をまたぐ場合は空の出力でもwire位置が進みます。終端に欠けがある場合は、そのチャンクを公開しません。

## 主要な変更箇所

- `crates/hostserver/src/client/database/registry/locators.rs` のlocator台帳と変換前の親照合
- `crates/hostserver/src/client/database/lob.rs` と `lob/{write,text}.rs` の応答、書き込み、逐次読み取り
- `crates/hostserver/src/client/database/cleanup.rs` の明示解放と部分失敗の証跡
- `crates/ebcdic/src/strict_stream.rs` の同一codecによる有界carryと終端の検査

Sourceの実機観測は各条件に限定され、nativeの動作は合成peerで確認しました。実機対照、transaction境界、取消、Windows GUIのSCSフォーカスは後続工程に引き継ぎます。検証構成と合格件数は [test-result.md](test-result.md) にあります。
