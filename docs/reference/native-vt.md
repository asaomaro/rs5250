# ネイティブVT端末

`ts5250-vt` はVT220相当のDEC制御とxtermの端末操作を扱う。純粋な `Session` はTelnet、バイトの変換、描画と入力を所有する。`client` featureはTCPと検証付きTLSを追加する。TokioランタイムのI/Oとタイマーを有効にして使う。

## 接続と画面

- `ConnectionConfig::prepare` でホストとポート、平文またはTLSを選ぶ。TLSは `TlsTrust::from_der` に明示した信頼元と、サーバー証明書の名前・鎖・時刻を検査する。
- `session::Config` で画面寸法、文字コード、履歴、Telnet端末型を定める。IBM iでは `Options::ibm_i` にCCSIDを指定し、UTF-8・Shift_JIS・EUC-JPの画面コードを別途選ぶ。
- `Connection::connect` はTCP／TLSの確立までを待つ。`poll` は保存した画面を更新して通知を返し、`terminal` と `generation` でその時点の最新表示を取得できる。読み取り期限切れの接続は再度待てる。
- `send_key`、`send_text`、`send_paste`、`send_mouse` は現在の端末モードを使う。変換不能数を返し、画面はホストからの受信で更新する。既定の入力間隔はIBM iを明示した場合のみ20msで、`with_write_delay` で変更できる。
- 自動応答が途中で失敗した場合は、その応答に先行して確定した通知を返す。今回の送信結果は `Delivery` で、退役原因は `end_reason` で取得できる。

## 明示トレースと再生

`Trace::new` にバイト上限と件数上限を渡し、`Connection::attach_trace` で有効にする。最大4 MiB、4,096件。受信直後と、ローカルI/Oが受け付けた書込みの接頭部を順に保持する。TLSでは暗号化前と復号後のTelnetバイトに対応する。切詰め後も通信は続く。`take_trace` で記録の所有権を得て、`Frame::expose` で本文を参照できる。日常のログは種別と件数だけを扱う。ライブラリは永続化を行わない。

固定対向の再生には `trace::replay` に合成の受信ブロックと `Session` を渡す。応答を受け取るコールバックの完了を、書込みとflushの成功として進める。実通信の記録には、自動応答の失敗より先に読み取った未適用の後続バイトも残る。確定した表示の接頭部を再現するときは `Session::receive` を直接使う。別途確認した書込みとflushの成否に従い、最初の未完了応答を要求した位置でブロックを破棄する。記録の書込みバイトが応答の全長に達しても、flushの成否は記録から分からない。途中で切った合成入力には `peer_eof` を無効にする。

## 検証

LinuxとネイティブWindowsで、対象OSのRustコンパイラと同じOS用の実行ファイルを使う。

```sh
cargo build -p ts5250-vt --features client --example vt_session_probe --offline --locked
cargo test -p ts5250-vt --features client --all-targets --offline --locked
```

Linuxの固定対向とレシート検査は次のとおり。Windowsでは `vt_session_probe.exe` とネイティブPythonで同じ確認を行う。

```sh
/usr/bin/env PATH=/no-node-runtime target/debug/examples/vt_session_probe --self-check
/usr/bin/python3 -I scripts/tests/test_vt_probe.py target/debug/examples/vt_session_probe
```

許可されたIBM iで匿名初期画面を確認する場合は、利用する環境変数に `VERIFY_HOST` を設定し、`scripts/vt-live.py` に同じOSの成果物を渡す。既定は平文のポート23、別接続で2回。固定ラベル、24×80の寸法、VT220、ECHOとSGAをレシートに記録する。アプリケーション入力とトレースを使わず、初期画面でローカル終了する。

```sh
python3 -I scripts/vt-live.py --binary target/debug/examples/vt_session_probe
```
