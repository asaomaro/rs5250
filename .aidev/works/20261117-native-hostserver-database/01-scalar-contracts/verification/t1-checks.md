# T1 coding検証記録

対象は共有numericの所有移動であり、SQL consumerの実装/実機成功や子正式test完了ではない。

- Linux/Windows各: hostserver default 310 passed/0 failed/0 ignored（45 binaries）、client 457/0/0（47 binaries）。構成は重複し合算しない
- 各OSの同じclient 47成果物をNode/npm/npxが無いPATHで再実行: 457/0/0。再実行を新規case数へ加算しない
- 両OS client必要examples build、client all-targets clippy -D warnings、非Clone compile-fail doc1件が成功。Linux fmt --check成功
- 独立taskcheck T1 R1: CHECK ok/FINDINGS0、CLI report記録済み。rootはactual ACS該当method/既存Programの意味維持を別途直読確認
- rootの意味変異3件（packed負符号欠落、decode負符号欠落、不正decodeの出力破壊）は全てruntime試験失敗で検出。compile errorは数えず、完全byte復元と関連5件の再成功を確認
- 最初のWindows scratch runnerはMSVC設定commandの引用符でCargo起動前に失敗。setup receiptを残し、call形式へ訂正後の同snapshotで全行列を実行した
- Program/CL/PCMLのcodeが変わるため、program親R2の477file一致を現在snapshotへ流用しない。親D18/確認表へ同期。全workspace/GUI/安全liveは親統合に残す

原典/code表現・秘密/実識別子・live payload/digestを追跡せず、通常試験はRust合成fixture/owned loopbackだけを使った。
