# 検証結果 — TN5250継続欄の定義とホスト入出力

## T1

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各572件、失敗とignored 0。LinuxのClippyを通過した。両画面寸法で複数レコードの初期FFW継承、途中の標準欄、SBA再利用、不正区間・寸法・重複、未完と完了後のCFT/SOH/CUを確認した。追加3試験は実装前にUnsupportedFeature(FieldControl)で失敗し、実装後に通過した。既存の構造エラー用fixtureの0x8600を、同じロールバックを検証できる未対応0x8680へ変更した。
