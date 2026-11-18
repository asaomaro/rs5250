# T2: SQL属性codec

- baseline `a7edc1d`。set/retrieve、明示CCSID/ISO/extended/trueauto広告/transaction parser設定、元envelopeと有界metadata indexの返信所有を追加した。要求はborrow planで、Zeroizing固定stack scratchだけをcall内で使う
- 原典/別経路はrootの親F47とsource-attributes-pure/retrieve各2freshへ分離する。実機prefixはserverCCSIDと一致せず、意味は未確認のopaque保持。Source pooled末尾を写さずfunctional requestの末尾2byteは0。Schema長を含まない旧short形は未確認/非対応、reply suffixは4桁数字、invalidを0へ補完しない
- 初稿Linux381/528・doc27と7番目までの変異はinitial receiptsへ分離した。signed schemaLen→unsignedが初稿で生存したため、i16 MIN/-1へ十分な65535byte後続を付ける独立oracleを追加した
- 最終10変異はすべてcompile後runtime失敗。ISO番号/CHG-CS番号/functional末尾省略/非space pad/返信へのrequest pad文法転用/prefix基点/schema符号/index無課金/VRMだけのcancel gate/隠れたheap scratchを反証し、sourceを完全復元した（t2-mutations.json）
- 別workでProgram peerを修正する前のLinux381/528・doc27とNode無し528はhistorical receiptへ分離した。T2 source/oracle4fileをbyte同一で復元後、Programの新oracle3件を含む最終Linux default381/client531・doc27、examples/clippy成功。54 compiled binaryをNode/npm/npx無しPATHで直接実行し531件成功、ignore0。各runを重複加算しない（t2-linux.json / t2-before-peer-correction-linux.json / t2-restoration.json）
- 既存observerを再用しattribute new/count/成功emit/短out拒否の範囲にallocation0を確認。新たなunsafe/observer/runtime依存は作らない。retentionはlogical accountingで物理RSSの実測ではない
- 独立R1/R2各0。R2はrootの追加negative-length assertionも点検した。正式60 reviewは全9task後に別途行う
- codecは要求値と返信値を扱うのみ。広告/autoCommit flag/VRMをnative open成功や取消効果/host設定ackに読み替えない。native client/実SQL・全workspace/GUI統合は後続で検証する
- 初回Windowsは通常381/528・doc27とclippy成功後、compiled Node無しで既存program_probe Extra peerの完全受信仮定によりConnectionResetとなった。成功へ読み替えず、T2をstashへ退避して20261117-program-extra-reply-peerをfullで処理しtask2c21a62/正式deliver20172deへ独立着地させた。T2再開後の最終Windows結果は別receiptへ記録する（D9/D10、t2-initial-windows.json）
- 最終Windows MSVCはdefault381/client531・doc27、54 compiled binaryのNode/npm/npx無しPATH直接実行531、すべてfailed/ignored0。examples/clippy/fmtも成功。初回失敗を消さず別receiptから補正workと最終runを辿れる（t2-windows.json）
