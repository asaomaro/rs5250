# テスト結果 — TN5250プリンターセッション

## T1. プリンターGDSと生ジョブ境界

LinuxとWindowsネイティブMSVCで、TN5250の既定feature 383件、client feature 413件がそれぞれ通過しました（各29ターゲット、失敗・ignored 0件）。両OSでclient Clippyが通過し、Linuxでfmtを確認しました。

ACSの合成結果に基づく新規6件で、変動ヘッダー幅4・5・6・10、固定位置の開始診断、正常応答2種のTelnet終端、0x40、CLEARの部分ジョブ、空EOJ/CLEAR、厳密な0x08、0x18、保持上限と拒否後の先行データを確認しました。0x18に本文0x00を持つ場合も、ACSの二つの経路でデータとして扱われることを追加観測しました。

診断を変動ヘッダー基準へ戻す、EOJをビットマスクだけで判定する、未変更レコード後の応答を失う変異がそれぞれ対象試験で失敗し、変異を戻した6件は通過しました。`verification/t1-mutations.json`。このタスクは純粋なGDS処理です。TCP/TLS、実機出力、SCSの復号と後続ジョブは以降で確認します。

## T2. SCSの途中末尾とHPT

LinuxとWindowsネイティブMSVCでSCS・TN5250のclient＋printer全36ターゲット各438件が通過しました。失敗・ignoredは0件。両OSのClippy、Linuxのfmtも通過しました。

従来のSCS復号が返すページを保ったまま、命令10形態とDBCSペアの途中末尾を新しい結果から識別しました。完全なジョブは全6分割位置で同じページと生データ、CLEARは途中末尾の明示と既読ページ、HPTはそのままのバイト列になります。同じSCS decoderはSPCCを後続ジョブへ保持し、別のdecoderには引き継がれません。GDSと別個にSCS入力の上限を検査しました。`printer` のみの通常依存にはSCSが加わり、ネットワーク依存は現れません。

SCS途中末尾の状態を捨てる変異と、途中のSCSを通常EOJとして受理する変異は対象試験で失敗し、元に戻した13件は合格しました。`verification/t2-mutations.json`。
