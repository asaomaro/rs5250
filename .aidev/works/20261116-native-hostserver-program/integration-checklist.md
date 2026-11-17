# 親統合への確認表

子05 T6時点のhandoff（親統合で得た訂正は下記追記）。各子のtest-resultは当時のsnapshotとして残し、この表で現在地と親が新たに確認する範囲を分ける。子のpackage／合成peer／loopback失敗controlは実機成功ではない。

| 項目 | 子05 T6開始時の状態 | 親統合で採る証拠 |
|---|---|---|
| pure値／wire／service ABI、CommandClient、定義／CL／queue、PCML | 実装・子単独検証済み | 子01〜04 test-result／review。過去の「子04未実装」を現在のpendingへ戻さない |
| readonly／queue compiled probe | 合成済み。11step／12要求、32要求 | 子05 T2/T3。PCML job-only差、raw/typed、stale/extra、内容/key/partial/cleanup異常のT2/T3留保はT4の24 scripted casesで解消 |
| 別process所有／期限／JSON／exit／秘匿 | native両OSの合成済み | T5の20 unittest／24反証、real compiled producerのopening-timeout。Rust450件は不変T4証拠を引継ぎ、新規再実行としない |
| ACS Source readonly安全live | RTVJOBA定義/既知拒否は子05T7済、full suite未実施 | 2 fresh、標準job/getter/command定義の形と同会話比較。過去research実測とは別記録 |
| ACS Source own QTEMP安全live | 未実施（今回の親統合） | 2 fresh、事前不在→作成確認→own本文3/10/40→選択/action/wait→削除/不在。原典を開き直し、raw/識別子を保存しない |
| Linux native readonly／queue安全live | readonlyは子05T7で2fresh済、queue未実施 | 各2 fresh、T5 harnessの完全JSON/exit/state。失敗時は次runを開始せず、不明を補完しない |
| Windows native readonly／queue安全live | readonlyは子05T7で2fresh済、queue未実施 | native Windows PythonとWindows compiled成果物、各2 fresh。同じ資格情報の明示provider、WSL kill relayを使わない |
| 全workspace default／client／examples／Node無し | 未実施（最終sourceで） | 事前example build、各OSの行列と実main。子package結果と分離 |
| Linux private XvfbのHTTP/Tauri/SCS/CLI smoke | 子05正式R2で5本pass、親最終source一致を確認する | 最終5 smoke command。child03/04の過去Linux smokeとは別に条件を残す |
| Windows launcher／GUI／SCS | 親最終未実施 | Windows用成果物、操作可能なdesktop、既存native launcher/SCS手順。業務UIの結線成功とは区別 |

## 未確認を維持する条件

- 実機TLS、実OS由来partial-write/send-stall、IME、OS clipboard、実印刷/PDF、長時間運転は今回の合成TLS／fragmentation／8byte＋Pending注入では確定しない。必要な後続workへ留保する
- macOS実機は無い。Linux/Windowsから実機成功を補完しない
- remote取消／job終了ack、同期CPUの即時中断、全copy消去、OOM回復、任意binary sandboxは保証対象外。成功待ちの検証項目として扱わない
- job identityとgetterは各同一会話内のRAM比較。fresh間やSource/native間の実job値同値を要求せず、digestや生の値を証跡へ入れない
- 不在確認RC非zero、getter0、errno非zero、REMOVE key無効、main／cleanup／local close独立を維持する

## 後続実装への境界

QGY／SQL／workflow／spool、HTTP／MCP／設定／UIは、このworkの低位native ownerを使う後続実装である。原典／業務固有ABI・成功判定、list/transaction等の資源、公開認可、秘密と信頼設定は各domainで追加所有する。具体的入口は[公開reference](../../../docs/reference/native-hostserver-program.md)を参照する。

根拠: 子01/02 test-result「未検証の穴」、子03 test-result「R2の未検証の穴」/review「正式レビューR2」、子04 test-result「受け入れ基準ごとの判定」「未検証の穴」/review「正式レビューR1」、子05 D6→D14→D15/D16と個別verification、親tasks「親の統合着地」。この表は親testで実施後に証拠と判定を追記し、未確認を推測で埋めない。

## 親統合からの訂正

初回Linux readonlyはtyped CLの送信前拒否で停止した。CHKOBJの実CDMLは未対応Depを含むため、一般builderの拒否は正しい。子05 T7で通常CHKOBJ成功を維持し、cached typed CLはnative build可能なRTVJOBAの既知CPD0031拒否controlへ訂正する（D19）。Source getXML/direct→native pure build2freshとCommandCall/QCMDEXC×2freshでこの前提を確定した。型付きCLによる業務成功は未確認として保持し、拒否control/再利用/closeと区別する。親のSource/native/Windows最終反復は修正後に再実施する。
