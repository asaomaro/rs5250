# レビューガイド: nativeホスト認証とpure codec

## 変更概要 / 目的

後続native clientがNode/Java/GUI無しで使える認証と共通wireの境界を追加した。新規ts5250-hostserverはtn5250と同位で、socket/設定/永続化を引き込まない。実装は0989df0からのT1–T6のlocal commitで確認できる。

## 重要ポイント

- 借用frameと消去する所有frameを分ける。typed replyは元SecretBytes1つと検査済みrange/小descriptorで本文を参照し、外部からraw ownerを変更できない
- UserIdの元/正規化後の上限、DES専用unit変換、SHA-1用canonical wire reverse、level4用normalized Unicodeを混ぜない。Sourceの切捨てや全trim例外は固定拒否へする（decisions D2）
- encodeの長さ/個数/LL費用はwireへ一元化する。返答はfull borrowed scanの後にdiagnostic descriptorを確保する。probeは全schema/64operation/16KDFの先行検査を済ませる
- 秘密borrowはexpose*だけ。許可されたmetadata以外のfmt/probe出力を固定期待で検査する。Zeroizing/固定依存の消去と、caller/依存内部/OSの全copy消去の限界を分ける（D3/D7/D14）

## 処理フロー

```mermaid
flowchart TD
    C[明示credentialとseed] --> V[validated owner]
    V --> A[level別substitute計算]
    A --> Q[typed要求]
    Q --> W[wire費用preflightとencode]
    W --> S[SecretBytes]
    R[受信frameの所有] --> H[exact header/params検査]
    H --> T[期待reply/typed field/診断を全走査]
    T --> O[元ownerと検査済みrange]
    O --> B[明示borrowとsafe metadata]
    P[probe schema全先行検査] --> V
    P --> H
    B --> M[固定receipt]
```

## 主要な変更箇所

実装sourceは8b28050時点から変更していない。参照する責務・行は次のとおり。

- `crates/hostserver/src/wire.rs:235` — 全length/countを検査してから消去可能出力を確保する
- `crates/hostserver/src/auth/credentials.rs:14` — 単位/正規化と所有。password/factor拒否時も所有を消去経路へ置く
- `crates/hostserver/src/auth/substitute.rs:48` — explicit level/seedで計算を分離し、出力を秘密ownerへ移す
- `crates/hostserver/src/handshake/request.rs:85` — factorを黙って省略せず、typed service/closeを閉じる
- `crates/hostserver/src/handshake/reply.rs:500` — expected header、template/RC、typed fields、診断の順に検査してownerを返す
- `crates/hostserver/src/handshake/diagnostic.rs:51` — count/全7length fieldを先に走査してからdescriptorを確保する
- `crates/hostserver/examples/hostserver_probe.rs:405` — schema/累積費用を済ませてからnative APIを呼ぶ
- `crates/hostserver/examples/hostserver_probe.rs:461` — 標準I/Oと注入streamで同じexit分類を確認する

## 検証と制約

全workspaceはLinux474/Windows473、各49binaryで0fail/ignored。同artifactのNode無し再実行、両OSの空target/Node無しpackage build、Linux専用Xvfb smoke2commandを確認した。H0 package50testとfixture行数を追加加算しない。coding内62意味破損の最終runtime捕捉と当初の検証器補正は各receipt/decisionsを参照。

実socket/port mapper/host認証/TLS/entropy/期限・再試行/各service業務操作は後続clientが担当する。seed failure variantや日付のhost意味は未確認。別のWindows入力GUIはScreen-saver/error5で未完了、mac実機確認も無い。pure合格からそれらの成功を導かない。
