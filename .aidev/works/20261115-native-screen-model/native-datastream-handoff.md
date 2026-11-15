# 次のnative datastream・editingへの引継ぎ

本workはchecked Screen、秘匿済み公開walker、FFTのpure参照、静的文字検査を提供する。現API/予算/数値目標は[公開手順](../../../docs/reference/native-screen-model.md)を参照。完全端末の操作成功を返す層はまだ無い。

## Producerと所有

- 後続の5250 datastream適用がGeometry、typed CellSpec/FieldSpec、NavigationStateを作る。意味文字はchar、物理占有はColumns、host bytesはRawGlyphに分離する。未定義文字でもrawを保持してreplacement scalarを選べる。Unicode幅・UTF8 byte位置からTwoやTrailを推測しない
- attribute/SO/SI/controlは専用variantで表し、文字列へsentinelを埋めない。未知controlを通常spaceへ勝手に変換しない。Two/Trailの形と最後のplane端を検査する
- Screenのprivate raw/cellsをpublicへ取り出す入口を作らない。新しいtext/search/snapshot consumerは共通masked walkerを通す。hiddenは重なる全欄とcellのOR、Two全spanへ閉じる
- 進行先はProgressionで存在と値を保持する。NavigationState.cursor_progressは観測したclearFFT経路の後にも残る独立状態なので、残存欄から導出せず、実命令の寿命に沿ってproducerが渡す。clear/restore自体は本work未実装
- 順序・重なり欄を一般的なソート/拒否で潰さない。FFW reserved bitや情報保持色も落とさない。古いNode型・保存ID・JSON形のadapterは追加しない

## 未実装の責務

| 領域 | 次に確定すること |
|---|---|
| DS5250命令 | 実command/orderの解釈、複数命令の原子的適用、属性伝播、欄生成/更新、DBCS/Unicode plane、clear/roll/window/save/restoreと独立stateの寿命 |
| 完全editing | Tab/Backtab dispatcher、SO lookbehind、位置0境界、鍵盤lock、mandatory/exit/selection、挿入/上書き/消去、monocase、either mode切替、貼付/複数行/continued |
| READ/返却 | 現在host buffer・MDT・属性/Unicode/DBCSの返却byteと長さ、自己検算範囲、UnicodeField.max_return_bytesの欄全体検査。静的validatorはこの上限を単一scalarにも適用していない（D9） |
| Session/transport | wire owned eventの順序dispatch、命令適用との結線、close/send failure時の残batch破棄、socket/TLS、再接続/認証計算/秘密寿命 |
| trace | 受信/画面/返却の記録形式、秘密mask、有限量、保存先/権限。private rawを診断へ自動表示しない |
| PrinterSession | printer wire/ENVとSCS decoder・spool公開の結線、終了/失敗、印刷先の信頼設定。既存SCS HTML回帰を実印刷完了と呼ばない |
| 新UI/公開API | native modelの編集規則共有、認証/所有/信頼境界、各frontendの新API。基盤webには接続機能が無く、旧Vue/旧WS型は戻さない |

Screenはimmutable owned modelであり、命令適用時のcopy-on-write/トランザクションや編集stateの公開方法は新workで設計する。既存WireLimitsは通信専用で、ScreenLimitsへ通信buffer費用を混ぜない。constructor/queryのwork preflightと失敗不変を、新しいallocation/反復処理にも維持する。

## 原典と実測の継続

次workのroot担当がignore済みACS配布物の`acsbundle.jar`内`plugins/emulator/acshod2.jar`をscratchへ展開し、対象のDS5250/PS5250/Field5250/FFT5250/Save5250等の実methodを直読する。原典のコード・コメントを移さず、名前・定数・byte配置・手順の事実だけを記録して独立に実装する。過去の要約や本handoffを一次確認の代用にしない。

本workの条件とhashはresearch/measurement-evidence、D5/D7/D8/D9にある。規則の条件順や独立stateは初回設計から実測で訂正しているため、次も現在の原典を優先する。実機で確定できる事項は複数回・別経路で測り、未確認を埋めない。秘密envや実画面を記録へ持ち帰らない。

当時の接続直後buffer metadataはGDS受信未確認（D11）。その他の現観測はpure FFT、static char-kernel、合成数値である。全host書式・実編集・認証・PS dispatcher・OS IME・macOS実機・長時間運転は未確認として残る。
