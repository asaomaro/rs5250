# レビューガイド: native hostserver client

## 変更概要 / 目的

既存pure認証を実接続へ結び、Node依存/互換処理を足さずにsign-onと6サービスへ認証付き接続を確立する。既定pure/I/O任意featureを維持し、期限・取消・送信不確実性・秘密とsocketの所有を1経路に集める。

## 処理flowと重要点

```mermaid
flowchart LR
  T[typed config / owned credentials] --> C[Client]
  C --> D[scoped DNS / mapper / verified TLS]
  D --> B[typed bootstrap + pure auth / codec]
  B --> E[Exchange owns one socket]
  E -->|complete finish| R[Connection metadata / close]
  E -->|error / future Drop| X[socket drop / fixed error]
```

- `crates/hostserver/src/client/bootstrap.rs:35` / `:106`: verifyは通常相関1、generalの属性/seed/startは0。最初のpeerへ固定し、提供されたfactorの能力不足を送信前に拒否する。送信後はcredentials/factor/substituteをreply待機前に破棄
- `crates/hostserver/src/client/connection.rs:201`: begin局所stream→Exchange→next_frame局所streamと所有を移し、finishだけが親へ返す。read futureだけの取消でも親は閉じたまま
- `crates/hostserver/src/client/config.rs:314` / `client/bootstrap.rs:299`: deadlineはfuture成功後と同期decode前後も同じ絶対時刻で確認する。遅い成功を安全と扱わない
- `crates/hostserver/src/client/dns.rs:66`: lookupごとにtask scopeと上限を所有し、完了/取消でabortする。limit確定とscope closeは同じMutex内で行い、resolver errorへ隠さない
- `crates/hostserver/src/handshake/reply.rs:442`: Source/実機でexact7を反証したdate3CPは最低7byte＋全尾部を保持する。未知尾部の意味を推測しない（F12/D35）
- `crates/hostserver/examples/hostserver_client_probe.rs:639` / `:669`: strict stdin全体/資格情報/設定/最大出力を検証・予約してから通信する。本文・identifier・seed/date/digestは出力しない

## 検証と限定

全workspace clientはLinux524/Windows523、同55成果物のNode無し再実行、fresh client examples cold buildも両OS成功。Source/native Linux/native Windowsの各2反復で単独signon＋6接続/正常local closeが成功。これはwire同一性やremote job終了ackではない。

初期date拒否とWindows backpressure/起動wrapperの不成立は消さず、個別receiptとtest-result.mdで区別した。各task/変異/replayの数を合算したunique coverageとして扱わない。

実機TLS/mac、date尾部意味、Windows OS起因partial write、OS IME/clipboard/実印刷/長時間運転、業務/上位API/UI結線は未確認または後続scope。任意clientの利用者がruntimeと信頼CAを明示する。CRL/OCSP照会、依存/OSの全copy消去、同期準備/CPUの強制中断は保証しない。
