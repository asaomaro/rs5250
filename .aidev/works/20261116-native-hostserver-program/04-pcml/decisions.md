# 決定記録

## D1: 親T4のscopeを既存XML/値/program owner上の7taskへ落とす
- 背景: 子03はb9e4971で正式test/review済み、cursorが子04へ進んだ。親design/architecture/researchを継承し、子で要件/scopeを再決定せず再分割もしない。rootが現物XML/Value/名前/guardと実ACS pcml.dtd、PcmlData.checkAttributes、PcmlDocNode.getUsage/resolveRelativeNode、PcmlProgram.checkAttributes/getPath、PcmlDataValues.parseBytes/convertValueを開き直した
- 決定: typed parse→compile graph→bounded native値/codec→入力prepare→返却layout/atomic結果→client→cross/referenceの7taskを直列で実装する。新しいXML parser、decimal/strict text、認証/socket/独自sendを複製しない。raw XML/typed metadataを一つのownerから辿り、公開recursive enum/旧JS値wrapperや自動外部file探索を追加しない
- 理由・代替案: grammarの受理、静的参照の成立、能力/入力値によるlayout、返却intに依存するdecodeは検査時点が異なる。一つの巨大taskにせず各中間契約を通常pure/peerで反証する。入力と出力layoutは共通の型/checked evaluatorを所有元にし、方向依存のoffset/parseorderだけを分ける
- 影響: rootは原典/実機/OS/Cargo/fmt/変異/工程/台帳/commitを担当し、author/点検は内部Rustだけ。各taskを検証/独立点検/strict/local commit/clean確認後に次へ進む。SourceのN4/N7/L1/L6をnative実行の合格へせず、最終probeと安全native実機は子05/親へ残す

## D2: task開始時の原典追補と未確認を分ける
- 事実: 実DTDはdata nameをoptional、struct/program nameをrequiredとする。nativeは全nodeに数値identityを持たせ、名の無いdataを文字列名の捏造でref解決しない。公開値は明示typed schema/nodeの選択を通し、未知の参照や別schemaのIDを黙って解決しない
- 事実: PcmlProgram.getPathはpath欠落時にQSYS namespaceのprogram名.PGMを使い、QSYSObjectPathName.parseはlibrary component欠落時QSYSを選ぶ。path/objectの厳密検査とPCMLの字句解釈は既存names ownerへ接続し、任意IFS/IASPやsearch fallbackを追加しない。文字大小や追加path表現の細部はT2前にrootが必要な事実を確定する
- 事実: PcmlProgramのentrypoint/returnvalueはversion>=2、threadsafe指定>=3、epccsid>=4、data passbyはversion>=2かつprogram直接子、trim/chartype>=4。既知versionを無視して機能を後方適用しない
- 事実: offsetfromの名前参照はint値参照ではなくancestorの起点を指す。count/length/ccsid/offset/outputsizeのint値参照と別のedgeとしてcompileする。返却parseBytesは指定offsetがcursorより前なら巻き戻さず、前進分だけskipする。入力側へ出力offsetを勝手に適用しない。配列/structと合わせた数値oracleはT5前にrootが実ACSで確認する
- 事実: init欠落時にPcmlDataValues.bytesToValueは未設定nullを返し、勝手なzero/default値を生成しない。initのbyte token/数値表現等は既存値codecの契約と原典をT3前にrootが照合し、未確認を推測しない。Javaの値coercionをnativeの公開wrapperへ持ち込まない
- 限界: ここでは原典の事実を確認しただけで、Sourceの新しいlayout/実機/値成功を測定したとは記録しない。vendor DTD/コード/コメントを追跡へ取り込まない

## D3: T1の所有XML入力も保持capacityを予算へ結ぶ
- 背景: rootがT1アンカーのxml::Document::parse/admit/parse_copyを読んだ。owned SecretBytesを消費するparseはraw.lenだけをTotalBytesへ数え、callerが予約した余分なVec capacityを保持する。借用copy側はraw.lenの新しいallocationであり同じ意味ではない。前子T9のcapacity規則は移譲されたXML ownerにも必要である
- 決定: T1のbounded入力検査として、共有admit核へその経路が保持する容量を渡す。owned parseはSecretBytes::capacity、borrowed-copy parseは必要なcopy長を使い、XML論理byte cap/grammar/node/展開の計算は変えない。metadata予約より先にcheckedな全保持量を課金する。元XMLを縮小/複写して見かけを合わせない
- 理由・代替案: PCMLが移譲XMLを保持する新しいconsumerであるため、共有入口を経由した容量境界をT1で反証する。前子の正式R2はClValue容量の解消と差分へ絞る規律に従ったもので、無関係な旧XML処理まで再差し戻ししていない。今回の新T1で対象xml/limitsに沿って処理する
- 影響: T1の既存アンカー内でowned XML capacity直前拒否/exact成功とlogical XmlBytesの区別をrootが旧sourceで行動反証し、authorが共有核を修正する。新parser/外部参照/公開API/新scopeを増やさず、T5の借用copy/累積Budget回帰も維持する。これはallocatorのページ量や内部copyの完全消去を保証するものではない
