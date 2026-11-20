# 検証記録 — VT端末のRust移植

## T1。寸法とTelnet

全分割点、方向別の受諾と拒否、TTYPE候補、NAWSの最新寸法とエスケープ、IBM i向けの申告、非BINARYのCR、SBの上限と破棄を合成した。共有NEW-ENVIRONは明示順序・重複・未定義名・両方のエスケープ、応答側上限を確認した。行・列の上限に加えてセル積を検証した。

LinuxとWindowsネイティブでVT 12件、TN3270 client 96件、base 13件が各々通過し、失敗と無視は0件。Linuxは3クレート、WindowsはVTのClippyを通過。隔離ツリーでセル積、BINARYの受信方向、NAWSのIAC二重化、SB割当ての開放、未定義名の保持を一つずつ戻すと各1件が失敗した。

純粋なVT Telnetの入口を呼ぶLinuxの一時バイナリで、空のPATHから指定実機への平文接続を2回行った。VT220、IBM iの環境、ECHO/SGA、BINARY無し、固定ラベルを含むANSI初期画面を確認した。いずれも入力せずローカルで終了した。画面の投影、製品clientとWindowsの新規実機は後続の検証。 [結果](verification/telnet-t1.json)
