# 検証 — TN5250拡張窓

## T1

LinuxとWindowsネイティブのTN5250 `client,printer` と全ターゲットは各35バイナリ・492件に成功しました。LinuxのClippyも通過しました。右端をまたぐ宣言、0寸法、ラベル範囲・現在参照の拒否、所有された公開データ、保持・作業上限、SysReqを退避しても現役窓の配列を複製しないことを確認しました。

窓を保持バイトへ算入しない変異では `windows_count_toward_retained_candidate_and_projection_storage` が失敗し、復元後に成功しました。
