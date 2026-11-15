# 決定記録

## D1: 親T10の入力編集とREAD応答をfull×autonomousで調査する
- 背景: native-display-datastreamを9ba7c0cでlocal deliverし、表示更新/型付きREAD意図はあるが入力編集と完全READ返信は現物に存在しない。親T10は未完了で、ユーザーは確認事項が無い限り全taskを自律継続するよう指示している
- 決定: 本workはnative表示owner上のpure入力編集・入力検査・応答生成を対象にfull×autonomousで開始する。別のUI/transportや旧Node APIへは結び付けず、調査で対象/分割を確定してからdesignへ進む
- 理由 / 代替案: private host/wire/Unicode/欄/MDTを公開Screenから逆算すると前workの所有境界を壊す。一次コードと複数測定から新規利用者向けの契約を決める必要がありlightには該当しない。UIやSessionを先に仮実装して入力規則を重複させない
- 影響: 依存はnative-display-datastream。rootは一次/実機/外部/OS検証を専管、内部索引/独立点検だけを委譲する。taskごと検証/点検/strict/local commit成功を確認してから次へ。中間push無し


## D2: ACS入力比較のcanonical条件をNVTと5250で分ける
- 背景: 最初の比較でdispatcherと直接helperのcursor/変更が一致せず、実classを確認するとPSNVT5250で初期NVTmode=trueだった
- 決定: 原典PSNVT5250.keyDown/ECLPS setterを読み、unconnected合成5250観測はsetNVTmode(false)を明示・検査して2独立JVMで取り直す。prototypeは5250目標から除外する。各経路の戻り値だけで受理を判定せずstate/返信を調べる
- 理由 / 代替案: sourceのNVT transport経路と5250編集経路を混同すると、Source APIの見かけ上のtrueを成功stubとして移植してしまう。直接helperは外側lock gateを通らないためその差も記録する
- 影響: F1–F3/numeric artifactへcanonical条件と差を記録。Rust DisplayStateへ検証器都合のNVT bool/Java前処理を追加する理由にはしない。Session/transportのmode所有は後続で別に扱う


## D3: 実機由来画面の入力比較は送信遮断後のローカル操作で行う
- 背景: 入力/READを実画面条件で確かめたいが、今回はまだSession/認証実装を持たず、合成canaryを実ホストへ送る必要も無い
- 決定: 実接続ACSがactual host表示を得た後、proxy lock下で以後のclient→hostを遮断し、ACK後だけローカル入力を許す。同一受信を未接続ACSへRAM再生した返信と比較し、2接続で再確認する。全upstream send callをmeterしpost-gate転送0/pre-gate正byte/blocked正byteを検査する
- 理由 / 代替案: actual条件と合成だけの条件を混同せず、hostへの入力/サインオン/資産変更をせずに生成された返信を実測できる。payload/返信/hashはRAMのみで、安全metadata/一致boolだけを残す
- 影響: F18の二経路/2接続を記録。Rust比較と実host受理は未確認のまま。実装後に同じRAM検証でnativeを比較する。source Supplementary unit欠落等の新規情報保持差は事実を残しdesignで具体化する

## D4: 測定目標と内部フラグ・fixtureの訂正
内部点検の指摘に従い、F13のexit flag条件をmodifiedかつfieldExitRequiredへ限定した。F16/F20/F21のentry間一致はdispatcher専有keyProcessedを除くことをartifactにも記録した。全state一致という包括的解釈は撤回する。READ timing/保存matrixの手順とAID source key名も補足した（F33）。これは設計承認ではなくresearchの事実記録の訂正である。

## D5: 原典に存在する情報破棄を実装目標と混ぜない
F17/F23/F26–F32で補助scalar片割れ・変換不能plainの置換・snapshotのrole喪失・編集でのstale role・拒否時の既存値消去・maxReturnの欄外走査・literalFF未escapeを観測した。これらの情報破棄とraw過大長source例外は、そのままnativeの成功目標にしない。具体的なnative契約は次のdesignで定め、ACSとの一致と意図した差を試験で分ける。新規current-only製品として旧Nodeや旧native保存readerの互換を追加しない。
