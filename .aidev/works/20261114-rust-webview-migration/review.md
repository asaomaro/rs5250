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
