# 決定記録

## D1: 新native画面境界をfull autonomousで設計する
- 背景: native-fresh-installをe5f986dでdeliverし、親T10の画面modelは未実装。ユーザーの新規利用者/Node排除/確認必要まで継続の指示がある
- 決定: 旧screen workを再開せず、画面・欄・参照/入力検証のnative境界を新workで確定する。共有protocol/public型と秘密境界に触れるためfullとし、autonomousを継続する
- 理由 / 代替案: 旧20型117memberの再現は新規製品の価値にならない。完全命令適用/Sessionを一度に実装せず、後続が使える意味と安全を先に確定する。ACS原典はrootが再読する
- 影響: requirements→research→design対抗点検→architecture必要判定→tasksを経て、taskごとlocal commitする。中間push/remote作成無し、個別work完了で停止しない。前提依存はCLIに記録済み

## D2: 意味文字・物理桁・rawを型で分け、公開面は秘匿済みだけにする
- 背景: ACSはhost/text/DBCS/attribute面と表示長/返却byteを分ける。既存Rustにscreen consumerは無く旧snapshotの型を維持する必要はない
- 決定: 0起点のchecked geometryとtyped cell/fieldからowned Screenを構築し、private rawを保持する。public snapshot/text/searchはhiddenを先にmaskしてrawを出さない。欄は定義順を保持し、ACSのfield lookup/FFT参照と完全Tab dispatcherを区別する
- 理由 / 代替案: Stringへsentinelや継続桁を埋める旧表現を避け、DBCS physical幅をUnicode幅から推測しない。秘密をString化してから消す案ではなく、走査時に公開可否を判定する。完全編集/命令適用は別workだが、そのためのrawを捨てない
- 影響: 新screen専用limits/error/型を作り、WireLimitsを画面の費用へ拡張しない。新規API以外のadapter/旧JSON受付や観測用全member反射は作らない

## D3: 静的な文字規則と完全editingを分ける
- 背景: F9/F10の実測でsignedとnumeric-onlyは異なり、bypass/IO、DBCS either切替/mandatory/monocase等は別の状態を使う
- 決定: 本sliceは明示した入力位置・文字・encoding形の静的規則/表現可能性を検査する。文字のtrim/host-current免除/暗黙uppercaseは行わない。mode切替/挿入・フィールド消去/鍵盤lockなど完全editingの成功は返さない
- 理由 / 代替案: 旧validateFieldContentのString wrapperを新APIへ改名してもACSのkeyboard規則にはならない。新native規則を明示して後続のediting前後に適切な段階で利用する
- 影響: signedの符号桁policyとDBCS/Unicode encoding形を明示引数へし、未確認の全keypressや貼付を合格へ混ぜない。検算はtrim無しのhost byteの下位nibbleとして別関数にする

## D4: 対抗点検でglyph-span秘匿とUnicode/DBCS複合条件を補強する
- 背景: design round1でshould2。Twoの片側だけがhiddenだとlead文字が漏れ、Unicode欄のOnly/PureがUnicode form整合とDbcs必須の両方を要求して矛盾していた
- 決定: 両桁の秘匿をORし、全公開経路で同じspan-aware walkerを使う。非UnicodeとUnicodeのform許容を別に明文化し、Unicode Only/PureはUnicode formのTwoを要求する。静的幅とwire encodingは独立に扱う
- 理由 / 代替案: 安全のためにrawを失わせず、公開文字を作る前にglyph全体をmaskする。ACSのUnicode欄とDBCS種別を構造都合で一律禁止せず、型の組合せを正しく表す
- 影響: model/公開text/searchの共通guardと境界試験を必須にする。rootもControlの有効集合と07のDEL表示を既存constants実体から補足した。実装に進む前にdesign第二roundを点検する
