# 数値fixtureの単一owner

H0 T1で既存7観測fileを通常Rust試験のtests/dataへ移動し、T2で境界600case、T4で診断2領域/4messageを追加した。内容とSHA256は観測時のまま。元のwork名/ファイル名による研究中の参照は下表を解決先とする。通常試験はこの表や.aidevを読まず、crate内dataだけを読む。Source raw出力はscratchに残るが製品/通常試験の依存ではない。

| numeric owner（repo相対path） | provenance record（.aidev/worksからの相対） | 観測範囲 |
|---|---|---|
| crates/hostserver/tests/data/acs-authentication.json | 20261116-native-hostserver/authentication-observations.json | 合成765、public user準備+private getPassword |
| crates/hostserver/tests/data/acs-common-messages.json | 20261116-native-hostserver/messages-observations.json | 要求42、時刻seed明示zero-normalize |
| crates/hostserver/tests/data/acs-credential-units.json | 20261116-native-hostserver/credential-unit-observations.json | 単unit forward/uppercase2mode全65536 |
| crates/hostserver/tests/data/acs-des.json | 20261116-native-hostserver-auth-core/source-observations.json | raw DES484と独立計算 |
| crates/hostserver/tests/data/acs-user-preparation.json | 20261116-native-hostserver-auth-core/source-observations.json | public user準備全BMP、受理115 |
| crates/hostserver/tests/data/acs-attribute-replies.json | 20261116-native-hostserver-auth-core/source-observations.json | 合成属性6、順序/重複/欠落/Source例外 |
| crates/hostserver/tests/data/acs-more-messages.json | 20261116-native-hostserver-auth-core/source-observations.json | 追加要求11、時刻seed明示zero-normalize |
| crates/hostserver/tests/data/acs-auth-boundaries.json | 20261116-native-hostserver-auth-core/source-observations.json | public password setter含む追加600、長いUTF8 key/空白/上限 |
| crates/hostserver/tests/data/acs-diagnostics.json | 20261116-native-hostserver-auth-core/source-observations.json | 合成診断2領域/4message、単体/一覧と独立Python照合 |

全dataは合成/数値で、実資格情報/実wire/seed/job/digest/vendor source/classを含まない。Source成功/例外件数はnative件数ではない。実機receiptとbinary/source archiveのhashは各workの記録へ残す。
