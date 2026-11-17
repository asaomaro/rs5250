# T8: cached targetの応答待機中の寿命

rootは元のtargetのObjectName allocationを明示borrowで記録し、実deallocation直前の初期化済みprefixを既存ERASE observerで観測する。peerがCL要求を受信しても返信はoneshotで保留し、futureはpinしたまま保持する。cached snapshotやcallerの別copyまで消えたと主張しない。

変更前の製品sourceで追加したexact1回帰が行動失敗した。実コマンドと出力（コンパイル後）:

```text
$ cargo test -p ts5250-hostserver --features client --test client_command definition_tests::cached_target_is_erased_before_waiting_for_the_command_reply --offline --locked -- --exact
running 1 test
test definition_tests::cached_target_is_erased_before_waiting_for_the_command_reply ... FAILED

failures:

---- definition_tests::cached_target_is_erased_before_waiting_for_the_command_reply stdout ----

thread 'definition_tests::cached_target_is_erased_before_waiting_for_the_command_reply' (1207638) panicked at crates/hostserver/tests/client_command/definition.rs:607:9:
assertion failed: ERASE.with(|watch| watch.get().2)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

failures:
    definition_tests::cached_target_is_erased_before_waiting_for_the_command_reply

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 32 filtered out; finished in 0.00s
error: test failed, to rerun pass `-p ts5250-hostserver --test client_command`
```

最小修正後の同じコマンド:

```text
running 1 test
test definition_tests::cached_target_is_erased_before_waiting_for_the_command_reply ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 32 filtered out; finished in 0.00s
```

このold→new対比を1件の意味ある反証として採用する。外した版を再度同じ入力で実行して反証件数を水増ししない。全OS行列とNode無し再実行はT8 receiptに別記する。
