# レビュー: statement client

## タスク点検ログ

### T1 R1

- [should] expanded/indexのcurrent cap反証が長さ/件数でも落ちるため実capacity検査の退行を捕捉しない — 根拠: `tests/database_shared_reply.rs` current cap試験。移行元条項`verify-by-mutation`。修正: private fixtureで有効なexpanded bytes/検証済みindexを有償で余剰capacityへ拡大し、長さ/件数が許容されてもshareが拒否される独立試験を追加 [conv:-]
- [should] 初回handle課金の期待値がgetter依存で0byte課金を捕捉しない — 根拠: `tests/database_wire.rs` envelope accounting試験。移行元条項`verify-by-mutation`。修正: 初回handleを`size_of::<ReplyEnvelope>() + ENTRY_BYTES`と直接比較 [conv:-]

正式reviewは未実施。taskcheckは前段の内部正確性/規約点検で、要件・価値・原典照合の代替ではない。

### T1 R2

CHECK: ok
FINDINGS: 0

rootの11意味変異は全てruntime assertion failureを確認して完全復元し、最終Linux/Windowsの通常行列も通過した。詳細は`verification/t1-*.json`と`test-result.md`。

### T2 R1

- [should] Database handoffのpeer/close_timeoutが既定値fixtureで固定値への退行を捕捉しない — 根拠: `client/connection.rs` handoff移譲試験。移行元条項`verify-by-mutation`。修正: documentation用合成IPv6識別子と750msのclose policyを保存metadataへ明示し、実loopbackの接続先/既定2秒とは異なる値の完全移譲を検査する。実接続peerの観測値を変えたという主張はしない [conv:-]

### T2 R2

CHECK: ok
FINDINGS: 0

rootの24意味変異は全てruntime assertion failureを確認して完全復元した。最終両OS行列も成功し、詳細は`verification/t2-*.json`とtest-resultのT2節へ記録した。T4で一時expectを除去する責務とRDBの未結線はD6に残す。
