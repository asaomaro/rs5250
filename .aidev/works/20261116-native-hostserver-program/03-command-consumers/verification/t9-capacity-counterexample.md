# T9: 移譲Decimalの保持容量

旧製品sourceでexact1testの行動失敗を確認し、同じtestで最小修正後の成功を確認した。compile拒否ではない。元Vecは64又は1MiBを予約し桁は1個、実際のVec capacityに対して直前拒否/exact成功を検査する。値や容量を複写・縮小して見かけを変えない。これは標準allocatorの実ページ量の測定ではない。

```text
$ cargo test -p ts5250-hostserver --test program_cl decimal_retained_capacity_is_admitted_before_publishing_a_cl_value --offline --locked -- --exact
running 1 test
test decimal_retained_capacity_is_admitted_before_publishing_a_cl_value ... FAILED

failures:

---- decimal_retained_capacity_is_admitted_before_publishing_a_cl_value stdout ----

thread 'decimal_retained_capacity_is_admitted_before_publishing_a_cl_value' (1265070) panicked at crates/hostserver/tests/program_cl.rs:614:59:
called `Result::unwrap_err()` on an `Ok` value: ClValue { redacted }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    decimal_retained_capacity_is_admitted_before_publishing_a_cl_value

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 14 filtered out; finished in 0.00s

   Compiling ts5250-hostserver v0.1.0 (/workspaces/ts5250-rust/crates/hostserver)
    Finished `test` profile [unoptimized] target(s) in 0.37s
     Running tests/program_cl.rs (target/debug/build/ts5250-hostserver/0b1676420130a782/out/program_cl-0b1676420130a782)
error: test failed, to rerun pass `-p ts5250-hostserver --test program_cl`
```

同じコマンドの修正後:

```text
running 1 test
test decimal_retained_capacity_is_admitted_before_publishing_a_cl_value ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 14 filtered out; finished in 0.01s

   Compiling ts5250-hostserver v0.1.0 (/workspaces/ts5250-rust/crates/hostserver)
    Finished `test` profile [unoptimized] target(s) in 0.75s
     Running tests/program_cl.rs (target/debug/build/ts5250-hostserver/0b1676420130a782/out/program_cl-0b1676420130a782)
```
