# 仕様: 余剰返信後の次要求観測

## 概要

Program fault peerのExtra枝だけで、完全request受信の代わりに有界な「次の1要求のprefix＋閉鎖」を観測する。通常成功peerの完全要求assertionを変更しない。

## 設計方針

private helperはReadを受け、TCP adapterが5秒read timeoutを設定する。fixed header20byteと固定chunkで最大16384byteの次要求を観測し、閉鎖まで読む。headerのID/correlation既知byteは部分受信でも直ちに照合する。最初はlength4byteまでにread範囲を絞る。長さ4byteが揃ったら20..16384を検査し、その後は宣言全長＋1までだけをreadし、宣言byte数を越える入力は拒否する。EOF/reset/abort/broken pipeなら受信0/partial/fullのいずれでも成功。timeout/その他errorは失敗。上限＋1byteを越えて読むことはなく、無制限のVec/待機を作らない。

TCPはExtra返信の後にしか本helperを使わない。製品側のPossiblySentは送信完了を意味しないため、read_exactで完全受信を要求する案を退ける。一般peer::request/closeを緩める案も対象外とする。

## 対象範囲

- crates/hostserver/tests/program_probe/fault_peer.rsのExtra枝、private観測helper、同module内の合成Read試験
- 製品src/公開API/通常peer/Node依存には触れない

## 依拠する既存の事実

- baseline a7edc1d tests/program_probe/fault_peer.rs::readonlyのReadFault::Extraはvalid terminal2個の後にpeer::request(1002,3)を要求する
- 同baseline peer.rs::requestはheader検査後body read_exactをunwrap。Windows compiled Node無しrunでこのbody readがConnectionResetになった（database/02-wire-formats/verification/t2-initial-windows.json、T2差分と共にstashへ保存済み）
- fault_peer.rs::closedはEOF/reset/abort/broken pipeを閉鎖とし、timeout/任意byteを拒否する。startはsignon/serviceのno_second_acceptを各150ms観測する
- fault_tests.rs::stale_and_queued_extra_replies_close_without_retry_after_the_next_explicit_send_may_have_occurredはcorrelation_mismatch/PossiblySent/close非試行をassertし、その契約を保持する

## インターフェース / データ構造

観測核はfn observe_queued_request<R: Read>(reader: &mut R, id:u16, corr:u32, before_read: impl FnMut(&mut R)->io::Result<()>)->io::Result<()>。Errorは固定message/Kindだけ、入力やOS本文を付けない。観測済みheader/総byte数だけを保持する。TCP adapterはdeadline=Instant::now()+5秒をclosureに保持する。観測核は各readの直前にbefore_read(reader)を必ず呼ぶ。closureはremaining_time(deadline, Instant::now())の正の残時間をsocket read timeoutへ設定する。

## 振る舞いの詳細

0byte閉鎖も許す。ID/correlationの各byteが来たらbig-endian期待byteと比較する。4byte未満のlength prefixはpartialとして保持し、4byteが揃った時だけ宣言範囲を検査する。宣言全長まで受けても、その次のreadが閉鎖するまで成功にしない。余剰byteは新しい要求として受けず失敗。ReadのInterruptedを含むその他errorは閉鎖に分類しない。TCP adapter全観測はbefore_read closureの5秒deadlineを使い、chunkごと残時間を設定する。remaining_time(deadline, now)は期限到達/超過ならTimedOut、前なら正Durationを返すpure helperとし、合成clockも同じhelperへ渡す。

## ドメイン固有の考慮

実ホストやprotocolの再定義ではなくtest oracleの修正。secret/実識別子を使わず、synthetic ID1002/corr3だけで検証する。no retry/no second acceptを残す。

## エラー処理 / 異常系

長さ/ID/相関/余剰byteはInvalidData、timeoutはTimedOut、非閉鎖IO kindは固定エラーにする。製品の失敗分類を変更しない。

## 受け入れ基準との対応

- AC1: 独立literal frameの全prefixとEOF/reset/abort/broken pipe、chunk1/3/1024をsynthetic Readへ与える。actual TCP helperは同じ観測核を使う
- AC2: literalの各ID/corr byte破壊、length19/16385、full＋1byte、timeout/WouldBlock/Interruptedのsynthetic終端、制限付きreaderの消費数を検査する。adapter期限も同じ関数へ明示供給して合成clockで期限前後を検査する
- AC3: 既存actual compiled probe contractをLinux/Windowsで実行し、compiled binaryをNode無しPATHでも直接実行する。既存fault_testsの出力assertionとlistener再接続観測を維持する
