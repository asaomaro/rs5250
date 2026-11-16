# T10 Linux native回帰

rootがT9 build済みのworkspace/SCS exampleを専用Xvfb :193、X11/software rendererで検証。T10 authorはprobe/tests/docsだけを編集中で、GUI基盤/SCS sourceは変更していない。最終sourceで同ファイル群hash維持を確認する条件で再利用する。

初回はXvfbのfilesystem Unix socketへready接続できず、smokeを起動せず終了。WSL共有/tmp/.X11-unixでは抽象Unix socketにlistenすることを確認し、ready接続を実際の抽象socketへ合わせた。製品/smoke/focus/trusted-input guardは変更無し。初回はpassへ含めない。

再実行aidev smoke exit0。Node無しPATHのstandalone HTTPとnative Tauri signal-exit/window-close/early-exit/missing-assets計5case成功。SCS4caseのsteps28/22/13/22＝85steps成功、各7font candidates。WebKit2 run_javascript API deprecated警告は保持し、失敗/skipは無し。私有画面なので利用者GUIを操作しない。OS IME/clipboard/実印刷/PDFの検証ではない。

logs: /tmp/ts5250-input-t10-linux-smoke.log（初回環境不成立）、/tmp/ts5250-input-t10-linux-smoke-retry.log（成功）。
