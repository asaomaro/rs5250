# 検証記録: TN5250 wire

## T1: 実装前の保存契約
- 原版pure/ordered callbackの合成観測6,428件。protocol1,513 / device167 / vocabulary415 / NVT-startup2,132 / environment85 / telnet2,116
- 分類はoriginal_replay5,659 / intentional_correction676 / js_observation93。意図した差のold outcomeはRustの正解へ読み替えない。missing/短いseedはAuthRequest(None)をcallerへ返すためauth-missing-seedに分類する
- rootは独立した新規ディレクトリ2か所へ再採取し両者19,250,258byteが完全一致。SHA256 `52707ae4ed21d1d3e2fac7ae4f6f1a68043d6cec6ae108a22bd99db7fc0b460a`。採取器の作者採取とは別経路
- root独自のframe構成で3桁device巡回2系列×46,658callを原版から再計算し保存SHA256と一致。上位4byteのUTF16unit長・各unit BE2byte・retry1byteを逐次hashへ供給した
- rootは凍結fixtureと再採取2個の一致、原版133file指紋、tag308,682nodeのIEEE754/UTF16/RLE構造、独立目標の出所と合計を検査済み
- rootの隔離copyへrestore故障/投影故障をそれぞれ注入し、original例外へ化けず採取全体が失敗して出力未作成となることを確認
- root CLI負例5件（引数無し/不足/既存dir/原版内/過剰引数）は全拒否・stdout無し・固定stderr。既存canary不変、原版内出力無し
- 独立目標は12family / 6,495case / 36,358check。8観測文書のSHA256・全case/check合計をrootで照合済み。checkは比較すべきpropertiesの数で、製品試験合格数ではない
- token generation枯渇は有限public手順で到達できないため未解決目標として保存。T7のprivate test seamで確認する
- ACSは実JVM2回の独立観測、source直読とprobe条件はresearch/acs-probeへ記録。実機匿名数値はlive-evidenceで、今回Rust未実装なのでRust比較は未実施

## T2: 共通型・予算・raw UTF16
- Linux/Windows MSVCの両方で新crateの6試験が全成功。保存済みuppercase21例をNodeなしで再生し、孤立surrogate・補助面・I-dot・展開上限も確認
- rootは全workspace fmt、package all-targets clippy（offline/locked、-D warnings）、package testをLinux/Windowsで確認。Windows GUIはこのtaskの対象ではなく起動していない
- Linuxのcompiled test binary2本をPATH=/no-node-runtimeだけの環境で直接実行し、同じ6試験が成功。通常依存treeはtn5250→baseのみ
- 作者の隔離された4変異（overflow、複合課金の部分更新、孤立surrogate置換、uppercase1例脱落）は検出され、元sourceへ全byte復旧後に試験が再成功
- rootは変更したmodel/limits/text/試験を直読し、logical上限10種類、zero/exact/+1/usize overflow、複合失敗時のcounter原子性、raw優先でも保持valueを免除しない集計、Debug秘匿を確認。独立taskcheckは0件

## T3: byte/GDS・全定数・AID
- Linux/Windows MSVCで全13試験（foundation6、protocol7）が成功。保存されたnormal protocol1,462件とAID293件（37名/全256byte）を全再生し、operation別の厳密件数を検査
- 共有試験補助はnormal5,659件のargs/outcomeとraw UTF16/RLE/IEEE bit/own undefinedを往復照合。数値の範囲外/負零/2^64を型へ暗黙変換しない。JSONの整数/float表現差はIEEE bit比較に限定して扱い、余分なtag二重展開を除いた
- rootは両OSのfmt/clippy（all-targets・offline/locked・-D warnings）/testと通常依存treeを確認。Linux compiled binary3本もPATH=/no-node-runtimeだけで直接実行し同じ13試験が成功
- readerの1byte u16失敗消費/borrow/usize overflow、writerのzero/exact/+1と失敗原子性、GDS最大payload65525/超過65526・全header借用/Debug秘匿・既定flag2=0/negative形を確認
- 作者はpartial-u16、writer exact-limit、GDS最大長の3変異を対応する試験が拒否することを確認しsourceを全byte復旧。復旧後の全試験/clippy成功。独立taskcheckは0件
- rootはA4/A5原版のbytes/gds/constants/telnet constants/aidとACS DS5250::tokenizeData/sendAid/sendAllを直接確認。ACSのflag2は応答種別で異なるというclass事実であり、新たな実機送信試験の結果とは主張しない

## 未実施
T4以降のRust実装、両OS実装試験、Node無しprobe、凍結後実機3者比較は未実施。最終testの合格をこの記録で先取りしない
