# 検証記録 — ネイティブアプリケーションの利用者と所有権

## 受け入れ基準

| 条件 | 根拠 |
|---|---|
| AC1 | 同じ起動設定から単体HTTPとTauriを実行した。ローカル、明示の認証、壊れた文書、二重起動、TTY入力拒否、単体の初期化・再起動を確認した。 |
| AC2 | 実KDF、未知IDと同じ失敗、アカウントの変更、最後の管理者、Cookieの期限と容量、Bearerの再起動と失効、本人の変更による失効、置換前失敗を確認した。 |
| AC3 | 管理者・一般利用者・匿名・ローカルのHTTP分岐、個人・共有・他者設定の読み書き、保存版の変更と再起動、残存個人データとID新規登録の衝突を確認した。信頼設定は共有を対象とし、ホスト資格情報は有無だけ取得できる。 |
| AC4 | 固定対向でHostとOrigin、重複資格情報、禁止される端末操作、端末生成元の失効、無関係な接続の継続を確認した。先行返信を止めた間の撤回は後続AIDを送信しない。公開先行と撤回先行を区別し、退役期限超過では公開と文書置換を止める。 |
| AC5 | 管理者は共有、一般利用者は自分の保存先を、各OSの実WebViewで選択した。合成ホストの入力、隠蔽欄、接続中のログアウトと画面・ホストの閉鎖を確認した。既存の標準・拡張のローカルフォームも再実行した。 |
| AC6 | API入力、アカウント文書、設定受付、Cookie、端末の容量、送達区分と終了確認を検証した。両OSでNode.js関連ツールをPATHから除いた単体CLIとWebViewを動かした。 |

## 検証範囲

T13のうちアプリケーションの認証・権限、設定と保存済みTN5250ディスプレイを対象にした。固定対向のTLSで名前に合う証明書を受理し、名前不一致を拒否して平文へ切り替えないことを確認した。未取得の端末接続が残る問題を、接続応答を読まずに閉じる実HTTPと、ホスト側で観測する閉鎖から検証した。

## 未検証の範囲

- T13のTN3270・VT、プリンター・ホストサービス、CLI・MCP・VS Code・HLLAPIの製品接続は後続で扱う。
- この範囲のホスト通信は合成対向を使用した。Windowsの入力はWebView2の入力経路と合成IMEイベント、LinuxはWebKitGTKとX11キーを使用した。日本語IMEのOS入力とmacOS実機は未確認。

## 失敗の証跡

正式試験R1の起動確認で、既存の負の対向が書込み時にOriginを送っていなかった。

```text
$ LIBGL_ALWAYS_SOFTWARE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1 aidev smoke
smoke: 20261120-native-application-authority
$ python3 scripts/native-smoke.py
Traceback (most recent call last):
  File "/workspaces/ts5250-rust/scripts/native-smoke.py", line 231, in <module>
    main()
  File "/workspaces/ts5250-rust/scripts/native-smoke.py", line 221, in main
    print(json.dumps(standalone(args.web_root, scratch / 'server-state')), flush=True)
                     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/ts5250-rust/scripts/native-smoke.py", line 174, in standalone
    verify_http(ready['url'])
  File "/workspaces/ts5250-rust/scripts/native-smoke.py", line 164, in verify_http
    assert status == expected and 'error' in json.loads(body)
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError
smoke: fail (exit 1, 17 本)
```
