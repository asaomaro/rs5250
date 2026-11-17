# テスト結果: native program親統合

## 実行したもの

統合test進行中。最終判定・件数は全検証後に記す。子05正式review完了・親T1〜T5完了、code HEAD f2fa6f4で開始した。

## 失敗の証跡

### 初回live実行のprovider指定不足

最初はharness既定VERIFYを使ったが、既存の明示env providerはPUB400 prefixだった。秘密ファイルは読まず、9候補キーの存在boolだけをプロセス内で確認し、公開オプション`--env-prefix PUB400`を付け直した。製品へのfallback/互換loader追加は行わない。初回はexit2の通信前拒否で、実機認証失敗ではない。

```sh
$ /home/asaomaro/.local/bin/uv run --no-project --offline --env-file .env.pub400-verification.local /usr/bin/python3 -I scripts/hostserver-program-live.py --binary target/debug/examples/hostserver_program_probe --scenario read_only --security plaintext --repeat 2 --deadline-ms 60000
{"version":1,"error":"invalid_configuration"}
```

stdoutは実行時`/tmp/ts5250-host-program-parent-linux-readonly.json`へredirectし、そのまま上記へ転記した。修正後のrunは別に判定する。

## 受け入れ基準ごとの判定

進行中。親ACはまだ完了へ変更しない。

## 起動確認（smoke）

親最終回帰で実施する。

## 未検証の穴（skip / 環境不足）

integration-checklist参照。親最終検証は進行中である。

### Linux実機readonly: 型付きCL構築拒否

```sh
$ /home/asaomaro/.local/bin/uv run --no-project --offline --env-file .env.pub400-verification.local /usr/bin/python3 -I scripts/hostserver-program-live.py --binary target/debug/examples/hostserver_program_probe --scenario read_only --security plaintext --env-prefix PUB400 --repeat 2 --deadline-ms 60000
{"version":1,"kind":"native_program_verification","scenario":"read_only","platform":"linux","requested_runs":2,"completed_runs":1,"ok":false,"runs":[{"ok":false,"status":"probe_failed","exit_code":1,"child_stopped":true,"outcome":"reported","receipt":{"close":{"attempted":true,"failure":null,"ok":true},"comparisons":{"getters_equal":true,"job_equal":true},"failure":null,"ok":false,"scenario":"read_only","steps":[{"api_available":0,"api_provided":8,"cached":false,"delivery":"reply_received","disposition":"ready","errno":null,"failure":null,"ok":true,"step":"job_before","typed":"ok","wire_return_code":0},{"api_available":null,"api_provided":null,"cached":false,"delivery":"reply_received","disposition":"ready","errno":null,"failure":null,"ok":true,"step":"existence","typed":"ok","wire_return_code":0},{"api_available":0,"api_provided":8,"cached":false,"delivery":"reply_received","disposition":"ready","errno":null,"failure":null,"ok":true,"step":"job_after","typed":"ok","wire_return_code":0},{"api_available":0,"api_provided":8,"cached":false,"delivery":"reply_received","disposition":"ready","errno":null,"failure":null,"ok":true,"step":"pcml_job","typed":"ok","wire_return_code":0},{"api_available":0,"api_provided":0,"cached":false,"delivery":"reply_received","disposition":"ready","errno":0,"failure":null,"ok":true,"step":"service_first","typed":"ok","wire_return_code":0},{"api_available":0,"api_provided":0,"cached":false,"delivery":"reply_received","disposition":"ready","errno":0,"failure":null,"ok":true,"step":"service_second","typed":"ok","wire_return_code":0},{"api_available":0,"api_provided":0,"cached":false,"delivery":"reply_received","disposition":"ready","errno":0,"failure":null,"ok":true,"step":"pcml_first","typed":"ok","wire_return_code":0},{"api_available":0,"api_provided":0,"cached":false,"delivery":"reply_received","disposition":"ready","errno":0,"failure":null,"ok":true,"step":"pcml_second","typed":"ok","wire_return_code":0},{"api_available":null,"api_provided":null,"cached":false,"delivery":"reply_received","disposition":"ready","errno":null,"failure":null,"ok":true,"step":"definition","typed":"ok","wire_return_code":0},{"api_available":null,"api_provided":null,"cached":false,"delivery":"not_sent","disposition":"ready","errno":null,"failure":null,"ok":false,"step":"defined_command","typed":"interpretation_rejected","wire_return_code":null}],"version":1}}]}
```

exit1、completed_runs1。前9step成功、defined_commandはnot_sent/Ready/interpretation_rejected、close成功。次fresh runは開始していない。実機成功に読み替えず、原因特定後に該当子codingへ戻す。rawや実識別子はreceiptに含まない。
