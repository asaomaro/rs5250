# T1: owned XMLの保持容量境界

rootが既存XML入力ownerを受け取る経路へ、logical XmlBytesとretained TotalBytesの区別を検査する独立回帰を追加した。元Vecのcapacity1024/65536に対し余分なmetadata量は通常parseから観測し、保持capacity直前拒否/exact成功を要求する。新PCML parserやXML syntaxの写経ではない。変更前の製品でexact1testの行動失敗を確認した。compile拒否ではない。

```text
$ cargo test -p ts5250-hostserver --test program_xml owned_xml_spare_capacity_is_counted_without_changing_the_logical_xml_limit --offline --locked -- --exact
running 1 test
test owned_xml_spare_capacity_is_counted_without_changing_the_logical_xml_limit ... FAILED

failures:

---- owned_xml_spare_capacity_is_counted_without_changing_the_logical_xml_limit stdout ----

thread 'owned_xml_spare_capacity_is_counted_without_changing_the_logical_xml_limit' (1346088) panicked at crates/hostserver/tests/program_xml.rs:356:56:
called `Result::unwrap_err()` on an `Ok` value: Document { redacted }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    owned_xml_spare_capacity_is_counted_without_changing_the_logical_xml_limit

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 8 filtered out; finished in 0.00s

   Compiling ts5250-hostserver v0.1.0 (/workspaces/ts5250-rust/crates/hostserver)
    Finished `test` profile [unoptimized] target(s) in 0.45s
     Running tests/program_xml.rs (target/debug/build/ts5250-hostserver/0d0752e2579f7256/out/program_xml-0d0752e2579f7256)
error: test failed, to rerun pass `-p ts5250-hostserver --test program_xml`
```
