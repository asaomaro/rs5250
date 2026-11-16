# レビューガイド: pure program基礎

対象codeはcommit `a2eb00b`。この子は送受信/PCML/UIの結線前のpure sliceです。新native APIの利用契約は[値と要求/返信の資料](/workspaces/ts5250-rust/docs/reference/native-program-values.md)を参照してください。

## 重要な判断

- 値/名前/全引数と予算を検査してframeを完成し、metadataを先に分離する。bindでは相関4byte以外の意味検査やallocationをしない
- request容量/宣言長/RLE実長を同一視しない。rawはCallReplyが持ち、型解釈の失敗で捨てない。plain zero suffixは実copyを要求されるまで論理保持する
- 実ACS/実機が示した属性warning260/262を成功可能な警告へ訂正した。未知job CCSIDはraw保持でもReady能力へ変換しない
- messageの宣言長付きstringと観測例の固定幅を混同しない。診断CCSID65535はopaque metadataとして保持する。legacy CP1102は実測後に確定した
- T6のEuro表示差、NaN bits等はACSの情報廃棄を模倣しない限定差であり、全ACS/全DBCS一致の宣言ではない

## 処理フロー

```mermaid
flowchart LR
    A[名前・能力・native値] --> B[strict count と予算検査]
    B --> C[完成した消去所有frame]
    C --> D[ReplyPlan と bindable を分離]
    D --> E[相関だけをbind]
    E --> F[後続clientの送受信]
    F --> G[raw返信と検査済range]
    G --> H[logical zero またはRLE実長]
    H --> I[明示した型の解釈]
    I --> J[成功値または型失敗と元返信]
```

## 読む箇所

- [strict count/emit](/workspaces/ts5250-rust/crates/ebcdic/src/strict.rs:64): 保存用textと違いBOM/NELを本文として扱う
- [共有scalar](/workspaces/ts5250-rust/crates/ebcdic/src/codec.rs:177): host値/表示の情報保持差を単一ownerで管理する
- [予算](/workspaces/ts5250-rust/crates/hostserver/src/program/limits.rs:73): logical上限とowned確保の累積を区別する
- [exact値](/workspaces/ts5250-rust/crates/hostserver/src/program/values.rs:173): 63桁/scaleと固定byte幅、NaN bits、失敗時の部分出力を確認する
- [RLE](/workspaces/ts5250-rust/crates/hostserver/src/program/rle.rs:14): 仮想zeroとpair位相、完全検査後emitを共有する
- [要求](/workspaces/ts5250-rust/crates/hostserver/src/program/wire.rs:191): 全入力事前検査、metadataとframeの所有分離
- [raw返信](/workspaces/ts5250-rust/crates/hostserver/src/program/wire.rs:657): 件数の意味がoutput/diagnosticで異なる両pass、rawとtyped失敗の分離

## 次子へ残す検証

C9の受信prefix16MiB、属性warning/fatal/未知RCと接続状態、単一Connection/相関/期限/取消guardは未実装です。Interpretation::Supportedを接続再利用の保証にしないでください。service/定義/CL/queue/PCMLとnative安全実機は後続と親統合testへ残します。mac実機は未確認です。
