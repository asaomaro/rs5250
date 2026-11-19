# 検証記録

## T1。正確パスとFile交換属性

LinuxとWindowsネイティブで各940件、各63バイナリ、失敗・無視0。LinuxとWindowsの対象追加7件、LinuxのClippy全ターゲットと既定featureのコンパイルも通過した。

固定対向は、ACSと同じ4種類のVRM提示、実機と同じ水準24・パスCCSID 1200、相手上限1 GiBとローカル上限の両方を照合した。不正なサービス、未提示CCSID、対応していない61952、POSIX戻り値のフラグ、不正CP・相関・チェーン、手前のフレーム上限と期限・取消を検証した。正確パスの試験は、Unicodeと大文字小文字を保持し、空成分・相対成分・NUL・パターンを拒否することを確認した。独立点検は指摘0件。

LinuxでNode.js無しのFile接続を2回新規に開き、属性を交渉してローカル終了した。両回とも水準24・CCSID 1200、相手上限1 GiB、ローカルフレーム上限256 KiB、本文チャンク上限32 KiBだった。 `verification/native-file-bootstrap.json`
