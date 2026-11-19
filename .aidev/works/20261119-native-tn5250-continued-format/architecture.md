# 構造設計 — TN5250継続欄の定義とホスト入出力

## アーキテクチャ概要

FormatTableとFrameが現役の欄を所有する。継続区間の関連は既存の宣言順とContinuedSegmentで表し、公開画面は各区間の位置を使う。ホスト入出力は物理面を共用し、READは先頭を一度だけ列挙する。D9/54は書き込める全区間を確認してから消去と更新を行う。

```mermaid
flowchart TD
    WTD[既存WTDトランザクション] --> SF[SFの区間認証]
    SF --> Format[FormatTableと宣言順]
    Format --> Chain[区間範囲の走査]
    Format --> Save[N5SFの形式と未完状態]
    Save --> Format
    Chain --> Inbound[READの先頭SBAと連結]
    Chain --> Plan[D9/54の区間計画]
    Plan --> Cells[物理セルと既存のSBA]
    Cells --> Inbound
    Cells --> View[公開画面と保存領域]
```

## モジュールと所有

- datastream/field.rsはFCWを解析し、既存欄の再利用と新規欄の検証を区別する。datastream/continued.rsは既存宣言順から頭、現在開いている鎖、区間列を予算つきで解決する。
- datastream/frame.rsのFormatTableに空の未完状態を保持する。take_format/put_format、Frameの複製、CFT、SOH、CU、SysReqで他の表メタデータと一緒に移す。現役未完は区間種から求める。
- reply.rsとreply/selection.rsは同じ論理欄の入口を使い、対象のDS表を渡す。連結値は既存の二段階のSinkで計数し、先頭SBAや最終NULの処理を共有する。最大返送長と宣言長の不整合は応答を組み立てる前に閉じる。
- structured.rsのD9/54は通常／継続の容量を共有し、継続のDBCS補完を専用の区間計画に委ねる。消去対象と書き込み区間を同じ事前計画から確定する。write.rs::host_bytesは生の区間だけを受け取る。
- saved.rsは標準欄レコードの区間種と未完ヘッダーフラグを借用段階で検証する。物理面の編集や公開前に欄の関連を確定し、既存の保存領域と混成宣言順を使う。

## インターフェースと限界

FrameFieldは既存のFieldSpecと宣言順を保持する。関連の逆引きは元の表を参照するため、SysReq中でも現在のPS表とDSが保持する表を混同しない。N5SFの新規ビットは現役の頭が無い未完状態にだけ使う。表示・ホストREAD・D9/54は本工程で対応し、押下と語送りの規則は親タスクを続ける。

## タスク分割

定義とクリア、READとMDT、D9/54の割り付け、保存・復帰、公開TCPと両OSの順。
