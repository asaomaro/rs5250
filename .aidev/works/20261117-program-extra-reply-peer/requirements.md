# 要件: Program余剰返信peerの部分送信境界

## 背景 / 課題

SQL child02 T2のWindows compiled Node無し再実行で、既存Programの余剰返信ケースがConnectionResetで失敗した。tests/program_probe/fault_peer.rsのExtra枝は次要求を完全受信するが、検証対象は次要求がPossiblySentで終わる会話である。製品側の異常検知による途中切断を、検証相手の完全受信要求で不具合に見せている。

## 目的 / ゴール

Programの余剰返信と接続閉鎖の回帰検証が、次要求の送信進捗やOSのEOF/reset差に左右されず、不正な追加通信と閉鎖失敗を検出できる状態になる。

## ユーザーストーリー

- US1: native版の開発者として、Windows/LinuxのNode不要検証を信頼したい。正しい途中切断を誤検出せず、実際の余剰送信や再接続を見逃さないため（AC1, AC2, AC3）

## スコープ

対象はProgram synthetic peerのExtraケースと、その観測器の決定的な合成試験。製品の通信/取消/配信分類、厳密に完全要求を必要とする通常peer、SQL属性の実装、実ホスト/GUIは対象外。

## 機能要件

次要求の未送信・部分送信・完全送信の各位置での閉鎖を区別して受理し、観測できた要求識別/相関と長さ境界を検査する。EOFと接続reset/abort/broken pipeは閉鎖で、待機期限や追加byteは閉鎖として成功させない。

## 非機能要件 / 制約

Nodeや外部依存を追加しない。有限byte/時間の観測とし、実値/raw/OSエラー本文を新たに記録しない。原典/製品protocolを変更しない。T2差分はignoreされた秘密を含めず明示pathsでstashへ退避済み。補正task完了のlocal commit/clean後に元workへ戻す。

## 完了条件 (受け入れ基準)

- [ ] AC1: 同じ次要求の全prefix（0byteから全長）とEOF/reset/abort/broken pipe、fragmented readを有界な合成入力で検証でき、許容閉鎖だけが成功する
- [ ] AC2: 不正な要求識別/相関、宣言長の下限/上限違反、宣言長を越えたbyte、期限/未閉鎖が拒否される。観測器は有限範囲だけを読む
- [ ] AC3: Linux/Windowsの実compiled Program probe契約試験とNode無し再実行が成功し、既存PossiblySent/correlation_mismatch/close非試行/再接続禁止のassertionを保持する

## 未確定事項 / 確認したいこと

実ホスト挙動の新規主張はしない。TCPの途中閉鎖は今回のWindows失敗と既存fault_peer::closedの取扱いを根拠とする。外部protocol調査を要する変更を持ち込まない。
