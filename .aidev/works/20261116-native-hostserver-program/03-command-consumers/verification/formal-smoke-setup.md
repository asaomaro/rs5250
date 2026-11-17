# 正式test: smoke前の表示環境準備失敗

製品sourceの失敗ではなく、scratch helperでaidev smokeを起動する前の失敗2件。失敗をskip/passへ変えず、既存の専用Xvfb起動手順へ戻して実際のsmokeを実行した。workspace/SCS examples buildは成功済み、これらhelper失敗で製品コードを変更していない。

```text
$ python3 /tmp/ts5250-host-program-03-formal-smoke.py
Traceback (most recent call last):
  File "/tmp/ts5250-host-program-03-formal-smoke.py", line 5, in <module>
    server=subprocess.Popen(['Xvfb','-displayfd','1','-screen','0','1440x1000x24','-nolisten','tcp'],stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/usr/lib/python3.12/subprocess.py", line 1026, in __init__
    self._execute_child(args, executable, preexec_fn, close_fds,
  File "/usr/lib/python3.12/subprocess.py", line 1955, in _execute_child
    raise child_exception_type(errno_num, err_msg, err_filename)
FileNotFoundError: [Errno 2] No such file or directory: 'Xvfb'
```

展開済み実行ファイルの明示pathへ直した後も、displayfd自動採番はreadyを通知できなかった。

```text
$ python3 /tmp/ts5250-host-program-03-formal-smoke.py
Traceback (most recent call last):
  File "/tmp/ts5250-host-program-03-formal-smoke.py", line 7, in <module>
    ready,_,_=select.select([server.stdout],[],[],10);assert ready,'no owned display announcement'
                                                             ^^^^^
AssertionError: no owned display announcement
```

read-onlyな診断で実際に得たstderr末尾（繰返し部分は省略）:

```text
_XSERVTransmkdir: Mode of /tmp/.X11-unix should be set to 1777
_XSERVTransSocketCreateListener: failed to bind listener
_XSERVTransSocketUNIXCreateListener: ...SocketCreateListener() failed
_XSERVTransMakeAllCOTSServerListeners: failed to create listener for unix
(EE) 
Fatal server error:
(EE) Failed to find a socket to listen on(EE) 
```

最終helperは前子の確認済み起動手順を再使用し、展開済みXvfbの明示path、専用display199、abstract Unix socket接続によるreadinessを使う。TCPはnolistenのまま、共有/tmp/.X11-unixの権限変更や他のdisplay/server操作はしない。終了時は自分が起動したPIDだけを停止する。通常のaidev smoke結果はtest-result.mdへそのまま保存する。
