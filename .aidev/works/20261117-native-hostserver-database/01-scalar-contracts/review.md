# レビュー: scalar基礎（coding記録）

## タスク点検ログ

- T1 R1: CHECK ok / FINDINGS 0。numeric所有移動、Program adapter、直接importと新規numeric/allocator oracleの差分を別コンテキストが点検した。原典/実機検証と正式60 reviewはこの点検に含めない
- T2 R1: must1 — ExecutionWorkのsession長期排他borrowによりDatabase/台帳が自己参照になり、複数executionの累積予算を保持できなかった。独立所有counter＋operation中だけのsession結合へ修正し、owned registry/交互操作と別session拒否の回帰を追加した。通常初稿passを構造合格へしない — 根拠: 初稿database/limits.rs::ExecutionWork、親architecture C5/C6 [conv:-]
- T2 R2: CHECK ok / FINDINGS 0。所有ルールの書換えを含むT2全差分を再点検し、台帳とbudgetの同居/複数execution/誤owner/課金の整合を確認した。正式60 reviewや実機の代替ではない
- T3 R1: CHECK ok / FINDINGS 0。数値descriptor/owned値/全pass予算/失敗時原子性とmetadata情報保持の差分を別contextで点検。actual ACS/実機照合はrootが親F39で別実施した
- T3 root一次照合: signed16 getterを確認し、u16 metadataの初稿を破棄してi16 owner/negative fixtureへ修正。R1内部点検0とは別の原典検証で、delegated件数へ混ぜない — 根拠: 親research F40/子D8 [conv:-]
- T3 R2: CHECK ok / FINDINGS 0。signed metadataへ訂正したT3全差分を再点検した。root原典F40の照合と修正後両OS/変異は別証拠であり、内部点検だけで一次準拠を主張しない

- T4 R1: CHECK ok / FINDINGS 0。descriptor別prefix/codec/padding、Boolean全byte、容量/work/秘密ownerとatomic emitを別contextで差分点検した。Source原典/実機照合はrootのF41に分離する

- T5 R1: nit1 — value.rs::planの「非秘密metadataのみ」というコメントはTemporal ASCII scratchと不一致だった。secret scratchのDrop消去を明示する説明へ最小修正した — 根拠: value.rs::plan / temporal.rs::{Plan,Ascii} [conv:-]
- T5 root変異: 初稿fraction oracleは10..12桁目が全0なので、9桁以降0補完の変異がruntime成功した。初稿結果を保存し、非0の11/12桁目を持つ別wire oracleを追加した。独立点検件数へ混ぜない — 根拠: verification/t5-initial-nanosecond-mutation.json / database_temporal.rs::subnanosecond_digits_have_independent_nonzero_wire_oracles [conv:verify-by-mutation]

- T5 R2: CHECK ok / FINDINGS 0。コメント修正とrootの非0 subnanosecond oracleを含むT5全差分を再点検した。両OS/変異の実行と原典/実機はrootが別に実施した

- T6 R1: CHECK ok / FINDINGS 0。raw backing/view/cell/container、input NULL、signed indicatorと境界・secret所有のT6差分を独立点検した。一次照合はroot F44へ分離した
- T6 root変異: raw view inline costとowned sparecapacityを省く2変異が初稿fixtureで生存したため、独立サイズ期待値と不足予算による受理拒否のoracleを追加した。R1点検の件数とは別記録 — 根拠: verification/t6-initial-mutations.json / database_values.rs::raw_view_inline_and_owned_spare_capacity_have_independent_admission_oracles [conv:verify-by-mutation]

- T6 R2: CHECK ok / FINDINGS 0。D19の独立課金oracle追加を含む差分を再点検した。以後rootがvalid nested viewのassertionを追加したことはD20に分離し、このR2で確認済みとは主張しない
- T6 root変異追加: nested viewの基点を親relativeから全backing relativeへ誤変更する変異が生存した。valid nested byteとnested→cellのraw byte oracleを既存境界試験へ追加し、最終変異で反証する。taskcheck上限2のためR3を作らず、新assertionの独立確認は正式60 reviewへ引き継ぐ — 根拠: verification/t6-pre-nested-mutation.json / D20 [conv:verify-by-mutation]
