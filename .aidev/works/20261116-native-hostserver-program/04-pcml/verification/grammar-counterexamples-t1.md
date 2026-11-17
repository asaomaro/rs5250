# T1: 追加Source条件を使う独立反証

rootは実ACS constructorの追加placement5/numeric16を各2fresh JVMで測り、同じ契約を独自合成のnative oracleで検査した。以下の2testは補正前の本体でexact1testずつ行動失敗した。compile拒否ではない。補正後はoracles3/通常parse9/XML9の計21を成功。Source input/grammarとnative compile/executionを混同しない。

```text
$ cargo test -p ts5250-hostserver --test program_pcml_oracles source_program_attribute_placement_and_empty_declaration_names_are_preserved --offline --locked -- --exact
running 1 test
test source_program_attribute_placement_and_empty_declaration_names_are_preserved ... FAILED

failures:

---- source_program_attribute_placement_and_empty_declaration_names_are_preserved stdout ----

thread 'source_program_attribute_placement_and_empty_declaration_names_are_preserved' (1388733) panicked at crates/hostserver/tests/program_pcml_oracles.rs:125:76:
called `Result::unwrap_err()` on an `Ok` value: PCML { redacted }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    source_program_attribute_placement_and_empty_declaration_names_are_preserved

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 2 filtered out; finished in 0.00s

   Compiling ts5250-hostserver v0.1.0 (/workspaces/ts5250-rust/crates/hostserver)
    Finished `test` profile [unoptimized] target(s) in 0.46s
     Running tests/program_pcml_oracles.rs (target/debug/build/ts5250-hostserver/dcd8985034980c10/out/program_pcml_oracles-dcd8985034980c10)
error: test failed, to rerun pass `-p ts5250-hostserver --test program_pcml_oracles`
```

```text
$ cargo test -p ts5250-hostserver --test program_pcml_oracles source_numeric_tokens_blank_defaults_and_numeric_looking_references_are_not_reinterpreted --offline --locked -- --exact
running 1 test
test source_numeric_tokens_blank_defaults_and_numeric_looking_references_are_not_reinterpreted ... FAILED

failures:

---- source_numeric_tokens_blank_defaults_and_numeric_looking_references_are_not_reinterpreted stdout ----

thread 'source_numeric_tokens_blank_defaults_and_numeric_looking_references_are_not_reinterpreted' (1388746) panicked at crates/hostserver/tests/program_pcml_oracles.rs:135:91:
called `Result::unwrap()` on an `Err` value: ProgramError { kind: InvalidPcml }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    source_numeric_tokens_blank_defaults_and_numeric_looking_references_are_not_reinterpreted

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 2 filtered out; finished in 0.00s

    Finished `test` profile [unoptimized] target(s) in 0.06s
     Running tests/program_pcml_oracles.rs (target/debug/build/ts5250-hostserver/dcd8985034980c10/out/program_pcml_oracles-dcd8985034980c10)
error: test failed, to rerun pass `-p ts5250-hostserver --test program_pcml_oracles`
```
