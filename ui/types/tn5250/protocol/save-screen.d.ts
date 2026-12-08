import { type Codec } from "@ts5250/ebcdic";
import type { ScreenBuffer } from "../screen/buffer.js";
/**
 * SAVE SCREEN（opcode 0x04 / ESC 0x02）への応答レコードを組み立てる。
 *
 * **これはホストが待っている返信である。** SAVE SCREEN は「画面を退避しろ」という
 * 一方向の指示ではなく、**端末に画面の内容を送り返させる要求**で、ホストは受け取った
 * バイト列を保管し、あとで RESTORE SCREEN としてそのまま返してくる。
 * 返信しないとホストは先へ進まない——SEU の F1 でヘルプが 30 秒返らなかったのがこれ。
 *
 * 返すのは `ESC RESTORE_SCREEN` に続けて、現在の画面を再現する WTD ストリーム。
 *
 * **DBCS の再現は不完全**（lead/tail に元のバイト対を保持していないため、
 * エンコードし直せない文字は空白になる）。表示上の実害は無い——こちらの
 * RESTORE SCREEN は**積荷を画面へ適用せず**、ローカルの退避スタックから復元するため。
 * ここで送るバイト列はホストにとって不透明な保管物にすぎない。
 *
 * （積荷そのものは**照合のために読む**——返ってきたバイト列がここで送ったものと一致することを
 * 確かめてから、その長さぶんを読み飛ばす。`wtd-applier.ts` の `restoreAndSkipPayload`）
 *
 * **opcode は受信したレコードの写し**（`replyOpcode`）。ACS も
 * `DS5250.processSaveScreen` が `WorkHeader.Opcode` をそのまま書いており、実機のワイヤでも
 * SAVE SCREEN 要求（opcode 0x04）に対して **0x04** を返していた
 * （`20260920-restore-screen-parity` research F14）。以前は `OPCODE.RESTORE_SCREEN`(0x05) 固定で、
 * ホストは受理していたが**ACS と同じではなかった**（decisions D8 で過去の決定を破棄）。
 *
 * `payload` を一緒に返すのは、**ホストが RESTORE でこれをそのまま返してくる**ため
 * ——`ScreenBuffer.attachSaveContext()` に預け、復元時に読み飛ばす長さとして使う（decisions D2）。
 */
export declare function buildSaveScreenResponse(buf: ScreenBuffer, codec: Codec, replyOpcode: number): SaveScreenResponse;
/** SAVE SCREEN / SAVE PARTIAL の応答（ホストへ送るレコードと、返ってくる積荷）。 */
export interface SaveScreenResponse {
    /** ホストへ送るレコード */
    record: Uint8Array;
    /** `ESC 0x12` の**後ろ**＝ホストが RESTORE でそのまま返してくる積荷 */
    payload: Uint8Array;
}
/**
 * SAVE PARTIAL SCREEN（ESC 0x03）への応答レコードを組み立てる。
 *
 * **これはホストが待っている返信である。**
 * 返さないとホストは次を送ってこず、**QSH が「待機中・ホストから応答がない」で固まる**。
 *
 * ## 中身は SAVE SCREEN（0x02）の応答と**同じ**にする
 *
 * ホストにとってこの中身は**不透明な保管物**で、復元時に**そのまま返ってくる**
 * （実機で実験して確かめた——応答から先頭の 7 バイトを外すと、
 * 返ってくるレコードもちょうど 7 バイト短くなり、`ESC 13` が消えた。
 * `20260730-tn5250-cross-check` research F4）。
 *
 * 以前は先頭に `ESC RESTORE_PARTIAL_SCREEN` ＋受け取った 5 バイトの写しを付けていたが、
 * **それが返ってきたものを「ホストが送ってきた 0x13」と誤解して 5 バイト読み飛ばす**
 * という自作自演になっていた。原典（tn5250）は `0x13` を**パラメータ無し**として扱う。
 *
 * 先頭の `ESC RESTORE_SCREEN` は**局所の退避を戻す目印**として残す
 * ——長く実機で動いている形で、`0x02` と同じ役割を果たす。
 *
 * **パラメータ 5 バイトは受け取らない。** ホストは使っておらず（`20260730-tn5250-cross-check`
 * research F2）、写して返すと「自分が付けたものをホストの指定と誤解する」自作自演に戻る。
 * ~~受け取るが送り返さない~~ という形は「写さない」を注記でしか担保していなかったので、
 * **引数ごと落として構造で真にした**（`20260920-restore-screen-parity` review ラウンド 2）。
 * 記録は `ApplyResult.saveRequests[].params` に残る。
 *
 * ⚠ **いまは `buildSaveScreenResponse` の完全な別名**（引数も本体も同じ）。残してあるのは
 * 呼び出し側で「どちらのコマンドに答えているか」が読めるようにするため。
 */
export declare function buildSavePartialScreenResponse(buf: ScreenBuffer, codec: Codec, replyOpcode: number): SaveScreenResponse;
/**
 * READ SCREEN（opcode 0x08 / ESC 0x62）への応答レコードを組み立てる。
 *
 * **これはホストが待っている返信である。** READ SCREEN は「今表示している画面の内容を
 * 送り返せ」という要求で、ASSUME 付き WINDOW（別の表示ファイルが描いた全画面の上に
 * ウィンドウを重ねる）で、ホストが「既にあると仮定している画面」を取得するために送ってくる。
 * 返信しないとホストは先へ進まず、後続のウィンドウ描画を送ってこない。
 *
 * 形式は**画面全域を先頭位置から末尾位置まで 1 桁 1 バイトで並べたイメージだけ**
 * （属性桁は属性バイト、文字桁は EBCDIC）。SBA 等のオーダーは付けない（フラットなスキャン）。
 *
 * **ACS の実測に合わせてある**（`20260920-restore-screen-parity` の実機計測。DSM の
 * `QsnPutInpCmd(0x66)` でホストに出させ、`scripts/tap-proxy.mjs` で ACS の応答を採った）:
 *
 * - **カーソル位置を前置しない**（~~「カーソル行(1) 桁(1)」に続けて~~）。ACS は 1,920 バイト
 *   ちょうど（24×80）を返す。
 * - **opcode は受信したレコードの写し**（~~PUT_GET(0x03) 固定~~）。実機は 0x66 を opcode 0x08 で
 *   送ってきて、ACS は 0x08 で返していた。
 * - **未書き込み桁は `0x00`**（~~空白 0x40~~）。ACS は `HostPlane` をそのまま返すので、
 *   何も書かれていない桁は 0x00 のまま（実測では 1,920 バイト中 1,388 が 0x00 だった）。
 *
 * ACS 側の実装は `DS5250.processReadScreen()`——`ps.getBuffer()`（＝`HostPlane` の写し）を
 * 画面サイズぶん 1 バイトずつ書き、ヘッダの opcode に `WorkHeader.Opcode` を置く。
 *
 * **実測は 0x66 で採ったが、0x62 にも同じ形が当たる**——ACS のコマンド振り分けは
 * `case 98:`（0x62）と `case 102:`（0x66）を**同じ `processReadScreen(bl)` へ落とす**
 * （`bl = (受信コマンド != 98)`）。前置の有無・opcode・未書き込み桁の扱いは `bl` に依らない。
 * `bl` が分けているのは**上位バイトの立った桁の加工だけ**で、0x62 のときに 8 ビット右へ送り
 * `0x11→0x13` / `0x10→0x12` / `0x07→0x08` に写す——これは ACS の `HostPlane` に拡張属性を
 * 畳み込む内部表現の話で、**当 PJ にはその表現が無いので対応物も無い**（未確認ではなく該当なし）。
 */
export declare function buildReadScreenResponse(buf: ScreenBuffer, codec: Codec, replyOpcode: number): Uint8Array;
/**
 * READ SCREEN EXTENDED（opcode 0x08 / ESC 0x64）への応答レコードを組み立てる。
 *
 * 拡張 5250 を申告した端末には、ホストは READ SCREEN（0x62）ではなくこちらを送ってくる。
 * **形式は 0x62 とはまったく別物**で、ACS 実機（IBM i 日本語機）の応答を実測して次と判明した:
 *
 * - カーソル位置の前置は **無い**（いきなり画面 1 行目 1 桁目から始まる）
 * - 1 行ぶんのバイト列を並べ、行末に区切りバイト `0xFF` を置く。これを行数ぶん繰り返す
 * - 行末の **NUL（未書き込み桁）は切り詰める**。行全体が NUL なら長さ 0（区切りだけ）。
 *   ブランク（0x40）は切り詰めない——実測で末尾 0x40 のまま 80 バイト送っている行がある
 * - レコードヘッダは**受信したレコードの opcode の写し**・フラグ 2 バイト目 0x80。
 *   実測した ACS の応答は 0x08 で、実機が送ってくる 0x64 のレコードも opcode 0x08 だった
 *   ——**0x62 / 0x66 と同じ規則**（`20260920-restore-screen-parity` research F14・実機計測）。
 *   ⚠ **当 PJ で写しに変えたのは SAVE / READ SCREEN / READ SCREEN EXTENDED の 3 経路だけ**。
 *   `buildReadImmediateResponse`(0x72) と `buildReadMdtImmediateAltResponse`(0x83) は
 *   `PUT_GET` 固定のまま——**実機で測っていないので変えていない**（同 review ラウンド 5）
 *
 * 形式が違うと、ホストは応答の中身を見ずに「適用業務ヘルプ中に機能チェックが起こった」を
 * 返してヘルプを送ってこない（日本語実機で 9 通りの誤った形式を試して確認）。
 */
export declare function buildReadScreenExtendedResponse(buf: ScreenBuffer, codec: Codec, replyOpcode: number): Uint8Array;
//# sourceMappingURL=save-screen.d.ts.map