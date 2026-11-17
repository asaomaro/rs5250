# レビューガイド: native program検証資産

## 変更概要 / 目的

Nodeに依存しない新規native APIの全consumerを、固定readonly/own-QTEMP scenarioで実compiled mainから検査する。readonlyのtyped CLはRTVJOBAの構築/送信/既知CPD0031拒否/再利用を確認するcontrolで、業務成功の確認ではない（D19〜D21）。usual回帰は合成peerだけで動き、安全liveは明示envと同OS binaryを受ける別process harnessへ分離した。旧設定・移行APIを保持する変更ではない。

## 重要ポイント

- `crates/hostserver/examples/hostserver_program_probe.rs:97`: request全体・credentials・固定PCML・最大receiptを事前admitしてからruntimeを作る。共通supportは元client例と同じ入力/消去/出力owner
- `crates/hostserver/examples/hostserver_program_probe/queue.rs:601`: 確認済み作成と同job/Readyを全て満たす同じ会話だけでdeleteする。main失敗とcleanup/close失敗を別に残す。D8〜D14を参照
- `scripts/hostserver_program/process.py:159`: private group/jobと有界pipe/期限を所有する。Windowsはstdin送信より先にJob Objectへ入れる。子停止はremote終了ackでない
- `scripts/hostserver_program/contract.py:140`: 完全JSON/固定語彙/値型/step prefix/state/exitを照合してからmetadataだけを採用する。秘密のraw出力は持ち帰らない。D15/D16を参照

## 処理フロー

```mermaid
flowchart TD
  A[明示envとtrusted native binary] --> B[harness: 有界requestをstdinへ]
  B --> C[probe: 全admissionとPCML compile]
  C --> D[同じ認証済みCommandClient]
  D --> E{固定scenario}
  E --> F[readonly: 通常とPCML比較・typed CLの既知拒否検査]
  E --> G[queue: 不在確認と作成]
  G --> H[同job確認と3cycle・wait]
  H --> I{作成確認・post job・Ready・pre job一致}
  I -->|全て成立| J[同socketでdeleteと不在確認]
  I -->|不成立| K[remote不明を保持・再送無し]
  F --> L[mainとlocal closeを別記録]
  J --> L
  K --> L
  L --> M[harness: JSON・state・exit・子停止を検査]
  M --> N[閉じたmetadataだけを公開]
```

## リスク / 確認したい点

現時点で追加ユーザー判断は不要。T7でreadonlyのnative Linux/Windows各2freshを確認した。親統合ではSource full suite/own-QTEMP、安全queueのnative各2fresh、全workspace/GUIを確認する。sliceの合成試験から実機/TLS/OS stall/IME/実印刷/長時間動作を補完しない。macOS実機は無い。全Python/OS copy消去、任意binary隔離、remote job終了ackは保証しない。現在の留保は親integration-checklistを単一の確認表とする。
