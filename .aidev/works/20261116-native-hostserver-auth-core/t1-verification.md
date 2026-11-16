# T1 検証

共通error/limit/秘密owner/header/LL-CP/encodeのpublic APIを実装した。auth/typed handshake/socketをstubで公開しない。正常と全cut・末尾・不正LL・template幅・zero/exact/+1・保持借用・count・固定error/Debug/clearを8つの通常試験で確認した。1試験内のSource合成59frameは独立のtest件数へ加算しない。

LinuxとWindows MSVCで各8test/失敗0/ignored0、fmt/clippy（警告拒否）成功。各OSの当該compiled test binary2本（lib0+integration8）をNode無しPATHでも実行し、同じ8caseの再実行として記録した。通常依存はzeroize1.9.1だけで、JSONはdev依存。

Rootが7つの意味破損を直列に注入し、全件をruntime failureで検出、compile rejection0、変更したsourceのbyte復元を確認した。対象はframe上限+1、template開始位置、LL5受理、correlation endian、parameter上限+1、secret Debug露出、clear no-op。clearは論理状態を通常試験で確認し、解放済みmemoryの消去を観測したという主張はしない。

Zeroizing<Vec>の所有/Drop/clearの根拠はzeroize1.9.1 src/lib.rsのVec::zeroize（初期化済み領域と余剰capacityを消去しlen0）、Zeroizing::zeroize/Drop。以前のreallocation、caller/OS/依存内部の全copyは消去保証外。encode中もZeroizingで保持し、成功時だけ所有をtransferする。rootは22code対照の同義反復を実入力の固定error/非露出回帰へ置き換えた。

Fixture7fileの単一移動では全SHA256不変、観測metadataのrepo相対path/元research/上位進捗とfixture-owners.mdを同期した。数値ownerは合成だけで、実wire/seed/job/資格情報は含まない。詳細safe receiptと対象source hashはt1-verification.json。

このT1はpure共通wireだけの検証で、実認証・socket/TLS・業務操作・GUI/macの成功ではない。全workspaceと正式test/review/deliverは後続task/工程で行う。
