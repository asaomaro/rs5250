# 決定記録: SQL pure wireとformat

## D1: 親T2のpure codecだけを直列に分解する

- 背景: 親のsplitとscope/依存は凍結済み。01は正式reviewを通過し、scalar/limits/secret raw/cell/container契約を提供する。02は再splitせずwire/attributes/diagnostics/RLE/metadata/row/LOB wireを担当する
- 決定: 共通envelope→attrs/operation request→diagnostics/RLE→metadata→output/input row→LOB payloadの順で依存を記述する。各taskは合成bytesで単独検証し、独立点検/両OS/strict/秘密scan/local commit/cleanの後に次へ進む。I/O/session registry/remote token/stream decoder/実機probe/UI公開は兄弟03以降へ残す
- 根拠/訂正: 親C3/F45の固定部は共通20＋SQL20、CP開始40である。元C3の40byte template表現を実装へ持ち込まない。CP番号は方向とoperationごとに意味が異なるため単一のグローバル意味enumにしない
- 所有の注意: 01 RawRegion::sliceはscalar viewのValueBytes cap。logical CP/SQLCA/metadataの非scalar rangeをこのcapへ押し込まず、必要ならT1で元backingのFrame/Expanded/Row capとsame-ledger header課金を守るcrate-private range admissionだけを追加する。public scalar sliceを弱めず、複製backingや無課金Arc抽出を作らない
- 影響: rootがactual一次資料を確認し、別contextは内部整合だけを点検する。schema/field names/unknown tailをrawで保持する際もchecked span/retained/workを省略しない。親のlive/GUI統合や旧program親の留保を当子で完了にしない

## D2: 9taskの内部整合点検を通過し、T1へ進む

- 証拠: formal tasks doccheck R1は指摘0、coverage --strictはdesign/tasks各7/7・gap0。これは家族全体の機械的被覆で、未実装の兄弟scopeやAPIの完成を意味しない
- 決定: tasks_planned=9/tasks_anchored=9でCLI承認する。T1を最初に実装し、Root原典F45と共通Headerを使う。T2以降もrootが該当actual classの実methodを確認し、未知を推測で埋めない
- 理由/代替: 親scopeを再分割せず、純粋codecの検証可能な単位へ刻む。T1一度でSQL consumer/liveまで作ることも、旧Node protocol/APIを維持することもしない
- 影響: task計画/原典訂正をstrict/明示stage/秘密scan/local commit/clean後にcodingへ移る。各taskの両OS/点検/commit直列規則と次子03へのreview依存を維持する
