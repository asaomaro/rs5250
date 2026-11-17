# T1: data EMPTYのlexical境界

Source strict constructorの独自5caseを2fresh JVMで測り、space/newline/reference-space/commentを拒否、空のstart/end pairを受理した。rootは従来nativeのsemantic child countだけでは無視したcomment/空白を受けることをexact1testの行動失敗で確認した。共有XMLownerへ数値flagだけを追加し、元XMLの再parse/複写なしで補正した。修正後はPCMLoracle4/通常9/XML10の計23が成功。

```text
$ cargo test -p ts5250-hostserver --test program_pcml_oracles source_empty_data_content_model_rejects_even_ignored_markup --offline --locked -- --exact
running 1 test
test source_empty_data_content_model_rejects_even_ignored_markup ... FAILED

failures:

---- source_empty_data_content_model_rejects_even_ignored_markup stdout ----

thread 'source_empty_data_content_model_rejects_even_ignored_markup' (1441148) panicked at crates/hostserver/tests/program_pcml_oracles.rs:212:53:
called `Result::unwrap_err()` on an `Ok` value: PCML { redacted }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    source_empty_data_content_model_rejects_even_ignored_markup

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 3 filtered out; finished in 0.00s

   Compiling ts5250-hostserver v0.1.0 (/workspaces/ts5250-rust/crates/hostserver)
    Finished `test` profile [unoptimized] target(s) in 0.39s
     Running tests/program_pcml_oracles.rs (target/debug/build/ts5250-hostserver/dcd8985034980c10/out/program_pcml_oracles-dcd8985034980c10)
error: test failed, to rerun pass `-p ts5250-hostserver --test program_pcml_oracles`
```
