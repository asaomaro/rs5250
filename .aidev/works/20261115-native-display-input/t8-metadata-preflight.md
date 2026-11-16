# T8 観測メタデータの事前点検

- 独立agentはF95/F96・D42/D43、t8-primaryと旧aid/entry/sequence metadata、および参照6fixtureを読取り限定で点検し、実矛盾0。元観測hashの再計算・原典実行・実装は対象外。これはtaskcheckの代替ではなくtask_checksへ加算しない
- その後rootがF97のgate72行を独立fixtureとmetadataへ追加し、全7fixtureの存在/SHA256/件数とsequence14cases/65stepsを機械確認した。F96の160行は変えず、F97の72行と別に記録した
- この事前点検時点の新規Source観測は160+72=232行。既存aid96/entry12/sequence14caseは別assetであり、全354container行や65stepsをnative pass数へ加算しない
- author freeze後のT8 taskcheckでは、実装とfixture利用・除外規則・公開docsをまとめて点検する。この事前点検はその結果を先取りしない

F98でempty-row vertical footer48行を追加し、累計280行となった。上記の独立事前点検はこの追加前であり、最終T8 taskcheck/機械検算へ含める。
