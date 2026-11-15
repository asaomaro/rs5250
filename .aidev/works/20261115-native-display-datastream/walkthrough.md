# レビューガイド: native表示datastream

## 変更概要 / 目的
完全なGDSをpure Rustのprivate表示状態へ適用し、秘匿済みimmutable Screenと型付きeffectsへ分ける。旧Node公開型/API/保存や初回移行は導入しない。8タスクを個別commitし、両OSと匿名実機の同一受信で確認した。

## 重要ポイント
- `crates/tn5250/src/datastream/apply.rs:312`: 通常はscratchで試行し、投影と予算検査後にcommit。message待ちは有効prefixだけcommitしtape/context/累積ledgerを保持する。ack再開失敗は直前stateへ戻してfatalを返す
- `crates/tn5250/src/datastream/frame.rs:95`: host/NLS/DBCS/真正wire unitと翻訳値を分離し、縮小時にvisited inactive tailを失わない。公開geometryはactiveだけ、費用とdirty処理は実保持全体を扱う
- `crates/tn5250/src/datastream/projection.rs:57` / `screen/model.rs:16`: One/Two/Fourは物理桁。破断した役割はOneへ分解し独立値を消さず、秘匿は全spanへ閉包。retained欄の宣言lenと現在input_len/独立maxReturnを混同しない
- `crates/tn5250/src/datastream/saved.rs:354`: native v1を借用preflight→予約decode。全欄metadataを復元する操作はpartial物理範囲外にも及ぶ。原典が捨てるmessage/末尾Unicode/row1defaultだけ実測例外D30/D32として保持する
- `crates/tn5250/examples/display_probe.rs:229`: 公開Screenから全欄masked digestを作り、実機payload/hashはRAMのみ。startupを表示適用件数へ含めず、actual FFT2/非blank579の受信を2接続・両OSで比較した

## 処理フロー
```mermaid
flowchart TD
    A[完全GDS record] --> B[長さとheaderの借用検査]
    B --> C[同一ledgerでscratch予約]
    C --> D[commandとorderを適用]
    D --> E{message確認待ち}
    E -->|はい| F[prefix投影とcommit / tapeとledger保持]
    F --> G[明示ack / 同一contextで再開]
    G --> D
    E -->|いいえ| H[dirty翻訳と公開投影 / 全予算検査]
    H --> I[private state commit / owned Screenとeffects]
    D -->|通常失敗| J[scratch破棄 / 元state不変]
    G -->|再開失敗| K[ack直前へrollback / fatal Session破棄要求]
```

## リスク / 確認したい点
Linux265/Windows264試験、compiled各39本Nodeなし、native起動各5/SCS各4case85step、実機2接続×両OSが成功。Windows GUIの初期2環境失敗と観測設定不成立はtest-resultに残す。正式reviewはnit1解消、crossは0。人間レビューとremote pushは未実施。

完全READ返信/capability bytes、editing/Session/TCP/TLS/trace/PrinterSession、新端末UI/IME/実印刷、未対応ENPTUI等は親T10以降へ残る。初期基盤画面のsmokeを完全な端末操作と呼ばない。
