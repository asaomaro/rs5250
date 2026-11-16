# 合成TLS試験fixture

外部ホスト/利用者の証明書ではありません。通常Cargo試験用に独自CAとEC P-256鍵を生成した、公開済みとして扱うtest-only資産です。leaf private keyはloopback試験server専用で、本番の秘密や信頼設定として利用しません。CA private keyは同梱しません。

- ca.der / other-ca.der: 別々のtrust anchor
- server.der + server-key.der: SAN 127.0.0.1 / localhost
- wrong-name.der + wrong-name-key.der: 同じCA、SAN 127.0.0.2
- expired.der + expired-key.der: 同じCA、SAN 127.0.0.1 / localhost、有効期限が2021年まで

通常leafの有効期間は2020-01-01〜2046-01-01です。CAとleafはOpenSSL 3.0.13のreq/x509/ca/pkcs8で生成しました。通常試験はOpenSSL/Node/Javaを呼びません。来歴・hashはH1のt3-certificate-fixtures.jsonに記録しています。
