# 検証 — TN5250の端末能力とTauriのWebView入力

## T1

LinuxとWindowsネイティブでTN5250 client・printerの全ターゲット各667件、LinuxのClippyが通過した。ACSで採取したD9/70の標準8件と拡張8件を、両寸法、37・939、Unicodeの有効と無効についてGDSとTelnetを含む返信全体で照合した。D9/72の16件は両プロファイルで従来の返信と一致した。0x80を外して能力5を0x48にすると拡張のワイヤ照合が失敗した。公開TCPにおけるホストの能力選択はT2で検証する。

## T2

LinuxとWindowsネイティブでTN5250 client・printerの全ターゲット各668件、LinuxのClippyが通過した。合成ホストが生のD9/70を読んで二つの寸法それぞれの標準・拡張画面を選び、標準画面のREAD、拡張選択欄のフラグ返信、窓の部分保存と復帰、古い画面版の拒否と切断後のEOFを確認した。画面印刷・WEC・強調、スクロールバー、D9/55ポインター、Unicodeの継続欄と語送りを検証する各公開TCPテストも、同じ能力申告を受けてから拡張命令を送るようにした。

## T3

Rustサーバーの全ターゲットはLinux 34件、Windowsネイティブ32件、TN5250 client・printerは両OSで各668件が通過した。失敗・ignoredは0件。Linuxで両パッケージのClippyが通過した。実HTTPと合成TCPでD9/70の拡張グループ、接続ハンドル、別Hostと別Origin、重複Origin、4096バイト上限、古い版の拒否、現行版での複数文字、非表示欄の秘匿と内部ホスト返信、GUI辺の投影、304応答、切断と再予約・終端を確認した。取消試験では、古い接続の待機中に新しい世代を予約し、古いハンドルで操作できないことを確認した。

## T4

Linuxでサーバー・デスクトップ・TN5250 client・printerの全ターゲット703件、WindowsネイティブでTN5250の全ターゲット668件。両OSで失敗・ignoredは0件、LinuxのClippyは通過。実際のTauriをNode.js無しPATHで起動する5シナリオが両OSで通過し、WebView内で端末フォームのJavaScriptが接続ボタンを操作可能にしたことを確認した。右・下の罫線を隣のセルの近辺として出し、重なった2種類の罫線の色と線種が残ることをTN5250の既存ケースに追加して確認した。実画面でのポインター・キーとワイヤの通し試験はT5で行う。

### 修正前の失敗

Linuxの初回起動確認で受付済みの `terminalAvailable` がstdoutへ転送されず、Windowsでも同じ判定が落ちた。Rust側の固定許可項目に追加し、両OSで合格した。

```text
$ python3 scripts/native-smoke.py
    assert all(rendered.get(key) is True for key in ('foundation', 'health', 'noticeVisible', 'terminalAvailable'))
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError
$ powershell -NoProfile -File scripts/windows-smoke.ps1
{"scenario":"native-close","reason":"initial_render_mismatch","event":"smoke-failed"}
```
