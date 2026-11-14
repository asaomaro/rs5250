# レビュー記録

## タスク点検ログ

- T1: 独立点検0件。Cargo workspace/toolchainと移行対象一覧を確認
- [should][conv:-] T2: 不正なHTTP応答が一律timeoutへ分類される / 対応: 不正データ・途中切断をhealthエラーへ分け、timeoutとの分類を試験に追加済み
- [should][conv:-] T3: Windowsのos.kill(pid,0)とterminate直後のpollでは状態を非破壊的に確認できない / 対応: Windowsではこのsmokeを明示的に未対応とし非0終了、関連プロセス試験もskipとした。Linuxの終了待ちはwaitで確認する
- [should][conv:-] T4: エラー画面のDOM更新と観測イベントが分離し、表示が失敗しても成功扱いになり得る / 対応: 要素存在・文言反映・表示寸法の確認と固定イベント送信を同一evalへ統合した。文言反映を省く変異でnative試験が失敗し、復元後の合格を確認した
- [should][conv:-] T6-1: 計測失敗時の子孫回収が無い / 対応: 起動中からPIDと生成時刻を保持し、finallyで一致する所有プロセスだけを回収する
- [should][conv:-] T6-1: 異常な終了コードでも有効なtrialにしている / 対応: 正常終了コードを検査し、非0ならtrialを無効として失敗する
- [should][conv:-] T6-1 ラウンド2: 最初のsnapshotより前に親が落ちると子を見失う / 対応: 起動時から専用session/process groupを作り、観測前の親異常死も回収する。即時終了fixtureと回収を外す変異で確認した

移行全体の正式なreview工程は未実施。上記はcoding内の各タスク点検であり、全体の承認ではない。

## T5-2: 元実装の実機検証

- 主エージェントが元のSessionManager.open／bypassSubstituteFor／closeAllと元のサインオン診断の実物を開いてから実行した。TLSなし、CCSID37、open呼出し1回、自動再接続false
- 接続・サインオン・Main Menuとコマンド欄・SIGNOFF後のサインオン画面復帰を確認。CPFエラーなし、サインオフ応答のtimeoutなし。生ログはprivate領域だけに保持し、公開可能なboolとruntime fingerprintだけを記録した
- 今回は新しい製品実装差分を作らない検証タスクであり、独立taskcheckの件数へ算入しない。原典／実機との照合は主エージェントが行い、他OSやRustプロトコルの合格へ一般化しない

## T5-1: Windowsネイティブ検証のタスク点検

- [should][conv:test-input-shape!] round1: PowerShellのRead-Propertyが配列を展開し、`enabled:[false]` や描画booleanの `[true]` をscalarとして受理する — 根拠: `scripts/windows-smoke.ps1::Read-Property` / 対応済: 配列型を保持し、形を振る独立helper試験を追加。修正前の失敗と修正後の合格を確認した
- [should][conv:-] round2: 閉鎖済みloopbackでも1秒以内にConnectionRefusedが完了せず、厳密な閉鎖確認のhelperが失敗する — 根拠: `scripts/windows-smoke.ps1::Assert-ListenerClosed` / 対応済: timeoutを成功と扱わず、拒否待ち上限を5秒へ調整。実helperとnative GUI5シナリオが通過した
- 最終確認: Windows/MSVC buildとRust11テスト・clippy、Windows helper、実Windows GUIを含む5シナリオがpass。Linux/WSL buildとRust12テスト、aidev smoke5シナリオもpass。Windows単独serverの停止は強制停止として記録し、全端末操作／印刷／保存を完了とはしない

## 作業順序更新の文書点検

- [should][conv:-] tasks round2: 冒頭に初期計画時の「コードが無い」「native-server-foundationが現在作業」という説明が残り、後続の完了済み記録と矛盾する / 対応済: 初期計画を過去形へ直し、Rust基盤完了後の残作業を現在地とした。依存・AC被覆はstrict coverageで確認した
