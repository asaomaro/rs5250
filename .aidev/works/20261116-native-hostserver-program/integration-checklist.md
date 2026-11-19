# 親統合への確認表

子05 T6を起点とするhandoff。親統合R2の確認結果で現在欄を更新した。各子のtest-resultは当時のsnapshotとして残し、この表で現在地と親が新たに確認する範囲を分ける。子のpackage／合成peer／loopback失敗controlは実機成功ではない。

| 項目 | 現在の状態（親統合R2） | 親統合で採る証拠 |
|---|---|---|
| pure値／wire／service ABI、CommandClient、定義／CL／queue、PCML | 実装・子単独検証済み | 子01〜04 test-result／review。過去の「子04未実装」を現在のpendingへ戻さない |
| readonly／queue compiled probe | 合成済み。11step／12要求、32要求 | 子05 T2〜T7、verification/integration-live.json。typed CLは既知拒否controlで業務成功は未確認。PCML job-only差、raw/typed、stale/extra、内容/key/partial/cleanup異常のT2/T3留保はT4の24 scripted casesで解消 |
| 別process所有／期限／JSON／exit／秘匿 | native両OSの合成済み | T5の20 unittest／24反証、real compiled producerのopening-timeout。Rust450件は不変T4証拠を引継ぎ、新規再実行としない |
| ACS Source readonly安全live | Done: full readonly 2fresh | verification/integration-live.jsonのSource readonly。標準job/getter/PCML/direct ABI/definition/既知拒否を同じSource会話で比較。過去researchとは別記録 |
| ACS Source own QTEMP安全live | Done: own-QTEMP 2fresh | verification/integration-live.jsonのSource queue。事前不在→作成確認→own本文3/10/40→選択/action/wait→同job gate→削除/不在。原典を開き直し、raw/識別子はRAMのみ |
| Linux native readonly／queue安全live | Done: readonly/queue各2fresh | verification/integration-live.jsonのLinux。T5 harnessの完全JSON/exit/state、queue32stepと削除不在/remote_unknown=false/closeを確認 |
| Windows native readonly／queue安全live | Done: readonly/queue各2fresh | verification/integration-live.jsonのWindows。native Python/compiled成果物、各2fresh、明示env provider、private Job Object。WSL kill relayを使わない |
| 全workspace default／client／examples／Node無し | Done: Linux743/890、Windows742/889、同90成果物Node無し、両OS client例cold成功 | 事前example build、各OSの行列と実main。子package結果と分離 |
| Linux private XvfbのHTTP/Tauri/SCS/CLI smoke | Done: 親最終workspace成果物で5本pass、source477file一致 | 最終5 smoke command。child03/04の過去Linux smokeとは別に条件を残す |
| Windows launcher／GUI／SCS | launcher 5ケース成功。通常desktopでSCSを2回試し入力・フォーカスの条件で中断。詳細は末尾とreceipt | Windows用成果物、操作可能なdesktop、既存native launcher/SCS手順。業務UIの結線成功とは区別 |

## 未確認を維持する条件

- 実機TLS、実OS由来partial-write/send-stall、IME、OS clipboard、実印刷/PDF、長時間運転は今回の合成TLS／fragmentation／8byte＋Pending注入では確定しない。必要な後続workへ留保する
- macOS実機は無い。Linux/Windowsから実機成功を補完しない
- remote取消／job終了ack、同期CPUの即時中断、全copy消去、OOM回復、任意binary sandboxは保証対象外。成功待ちの検証項目として扱わない
- job identityとgetterは各同一会話内のRAM比較。fresh間やSource/native間の実job値同値を要求せず、digestや生の値を証跡へ入れない
- 不在確認RC非zero、getter0、errno非zero、REMOVE key無効、main／cleanup／local close独立を維持する

## 後続実装への境界

IFSの型とFileサービスの実装・公開probeは後続のIFS workで扱う。LinuxとWindowsネイティブのNode.js無しのread-only各2回で、範囲を確認した本人の検証データの一覧・不在OPEN・EOF・内容CCSID・閉鎖を確認した。接続条件と対応範囲は [IFS検証記録](../20261119-native-hostserver-ifs/verification/native-file-compiled-live.json) に記録した。

QGY／SQL／workflow／spool、HTTP／MCP／設定／UIは、このworkの低位native ownerを使う後続実装である。原典／業務固有ABI・成功判定、list/transaction等の資源、公開認可、秘密と信頼設定は各domainで追加所有する。具体的入口は[公開reference](../../../docs/reference/native-hostserver-program.md)を参照する。

根拠: 子01/02 test-result「未検証の穴」、子03 test-result「R2の未検証の穴」/review「正式レビューR2」、子04 test-result「受け入れ基準ごとの判定」「未検証の穴」/review「正式レビューR1」、子05 D6→D14→D15/D16と個別verification、親tasks「親の統合着地」。この表は親testで実施後に証拠と判定を追記し、未確認を推測で埋めない。

## 親統合からの訂正

初回Linux readonlyはtyped CLの送信前拒否で停止した。CHKOBJの実CDMLは未対応Depを含むため、一般builderの拒否は正しい。子05 T7で通常CHKOBJ成功を維持し、cached typed CLはnative build可能なRTVJOBAの既知CPD0031拒否controlへ訂正する（D19）。Source getXML/direct→native pure build2freshとCommandCall/QCMDEXC×2freshでこの前提を確定した。型付きCLによる業務成功は未確認として保持し、拒否control/再利用/closeと区別する。親のSource/native/Windows最終反復は修正後に再実施する。

## 後続SQLの共有数値変更による現在snapshotの留保

上表のDoneと477file一致は親R2当時のsnapshotに対する結果である。後続`20261117-native-hostserver-database/01-scalar-contracts` T1のnumeric所有移動後はProgram/CL/PCMLも変更されるため、これを現在コードの正式統合合格として使わない（D18）。当親の再開時に現在snapshotと影響を確認し、必要な通常/起動/安全liveを取り直す。SQL子の両OSpackage試験はそのsliceの回帰であり、当親のWindows GUIや全体承認を代替しない。


## Windowsの通常デスクトップでの再開

通常デスクトップを確認し、既存手順でlauncherの5ケースが成功した。SCSは初回に入力時刻が変わったため中止し、SCSだけを再試行したところ文書フォーカス検査で停止した。入力の発生元は未確認。SCSは未合格のまま保持する。検証の条件と出力は `verification/windows-launcher-scs-resume.json` と `test-result.md` に記録した。

## 現行ソースの親統合 R3

Program・PCMLに効く共有数値の変更後、両OSの現在のworkspace回帰とhostserverのNode.js無し再実行、LinuxのXvfb、Windowsネイティブのlauncher 5ケースを確認した。WindowsのSCS対話失敗記録は維持し、物理デスクトップのGUIは移行T5へ残す（D19）。当時のSourceおよびネイティブ専用QTEMPの観測に、現在の両OSでの読み取り専用各2回を加えた。実施条件と判定は `test-result.md`、`verification/integration-r3.json`、`verification/integration-r3-readonly.json` にある。
