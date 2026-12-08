/**
 * ファイルサーバー（QZLSFILE）のデータストリーム。IFS のファイルを読み書きする。
 *
 * signon 系と同じ 20 バイトヘッダーだが、**テンプレート長が要求ごとに違う**。
 * ファイル名は UTF-16BE（CCSID 1200）で送る。
 *
 * 参照: JTOpen(jtopenlite) の FileConnection に対応する。
 */
import { As400Error } from "@ts5250/base";
import type { IfsEntry } from "./ifs-types.js";
/** ファイルサーバーのサーバー ID */
export declare const FILE_SERVER_ID = 57346;
/** 要求 ID */
export declare const FILE_REQ: {
    readonly open: 2;
    readonly read: 3;
    readonly write: 4;
    readonly close: 9;
    readonly listFiles: 10;
    readonly delete: 12;
    readonly createDir: 13;
    readonly removeDir: 14;
    readonly rename: 15;
    readonly exchangeAttributes: 22;
};
/** 読み書きの意図（OPEN の access intent） */
export declare const FILE_ACCESS: {
    readonly read: 1;
    readonly write: 2;
};
/**
 * 既存ファイルの扱い（OPEN の duplicate file option）。原典 `IFSOpenReq` の
 * `OPEN_OPTION_*`（値は原典どおり）。
 *
 * 1 = 無ければ作る／有れば**開く**（中身はそのまま残る）
 * 2 = 無ければ作る／有れば**置き換える**（＝開いた時点で 0 バイトになる）
 * 8 = 無ければ失敗／有れば開く
 * 16 = 無ければ失敗／有れば置き換える
 *
 * **「開く」と「置き換える」を取り違えると静かにファイルが壊れる**——
 * 開くだけだと書き込みは先頭からの上書きになり、元の方が長いと末尾が残る。
 * 41 バイトのファイルに 19 バイト保存して 41 バイトのまま、
 * 後半が旧内容という壊れ方を実機で踏んだ（`writeFile` は必ず全文を置く経路）。
 */
export declare const FILE_DUPLICATE: {
    readonly createOrOpen: 1;
    readonly createOrReplace: 2;
    readonly openExisting: 8;
    readonly replaceExisting: 16;
};
/** 書き込みデータのコードポイント */
declare const CP_DATA = 32;
/**
 * 交換属性要求（0x0016）。
 *
 * **接続時に必ず送る**——データストリームレベルと使用する CCSID をここで合わせる。
 */
export declare function buildFileExchangeAttributes(): Uint8Array;
/**
 * 交換属性応答（0x8009）が報告するデータストリームレベル。
 *
 * **要求した値（`buildFileExchangeAttributes` は 8）以下とは限らない**——
 * PUB400 は 24 を返す（research F3）。OA2 の CCSID をどのオフセットで読むかがこれで決まるので、
 * 要求値から決め打ちにせず、応答の値を保持して使うこと（`parseContentCcsid`）。
 *
 * 参照: JTOpen `IFSExchangeAttrRep.getDataStreamLevel()`（offset 22）。
 */
export declare function replyDatastreamLevel(frame: Uint8Array): number;
export interface OpenFileOptions {
    path: string;
    /** 読み取りか書き込みか */
    access: number;
    /** 無ければ作るか */
    create: boolean;
    /**
     * 既存の中身を捨てて開くか（既定 false＝残したまま開く）。
     * **全文を置き換える書き込みは必ず true にする**（さもないと元の方が長いとき末尾が残る）。
     */
    replace?: boolean;
    /** ファイル内容の CCSID。0 でサーバー既定 */
    dataCcsid?: number;
}
/** ファイルを開く要求（0x0002） */
export declare function buildOpenFileRequest(opts: OpenFileOptions): Uint8Array;
/** 読み取り要求（0x0003） */
export declare function buildReadRequest(handle: number, offset: number, length: number): Uint8Array;
/** 書き込み要求（0x0004） */
export declare function buildWriteRequest(handle: number, offset: number, data: Uint8Array): Uint8Array;
/** 閉じる要求（0x0009） */
export declare function buildCloseRequest(handle: number): Uint8Array;
export interface ListFilesOptions {
    /** 最大取得件数。既定 0xFFFF（無制限相当） */
    maxCount?: number;
    /** 属性リストレベル。既定 0x0101 */
    attributeListLevel?: number;
    /** パターン一致（0 = しない / 1 = する）。既定 1 */
    patternMatching?: number;
    /**
     * 続きから取るための Restart ID（応答の offset 77 の値）。
     *
     * 原典（`IFSListAttrsReq`）のコメントに File Server チーム由来の注意がある——
     * **QDLS と QSYS は Restart *Name* を許すが /root（EPFS）は許さない**。
     * IFS ルート配下を辿る本 UI では ID の方を使う。
     */
    restartId?: number;
}
/**
 * ディレクトリ一覧要求（0x000A）。
 *
 * **応答は 1 エントリ = 1 フレームで連鎖して返る**（ReqRep 0x8005）。
 * 最後に 0x8001 が rc=18（No more files）で来て終わる。
 * したがって `request()` ではなく `requestStream()` で受けること。
 *
 * path はワイルドカード付きで渡す（例 `/home/USER/ifsdemo/*`）。
 */
export declare function buildListFilesRequest(path: string, opts?: ListFilesOptions): Uint8Array;
/**
 * ハンドル指定の属性一覧要求（0x000A）。**ファイル内容の CCSID タグを取るための唯一の経路**。
 *
 * 原典 `IFSFileDescriptorImplRemote.listObjAttrs()` の設計メモ:
 * 「OA* 構造体を応答に含めさせるには、名前ではなく**ハンドル**でファイルを指定しなければならない」。
 * 実際、パターン指定の一覧（`buildListFilesRequest`）では OA2 が返らず、
 * 応答 offset 73 は名前の CCSID（1200）でしかない（research F1-5）。
 *
 * **応答は `request()` で受けること**——`requestStream()` は使わない。
 * パターン指定の一覧と違い、**終端フレーム（0x8001 rc=18）は来ない**。
 * 連鎖指示 0 の `0x8005` が 1 フレーム返って終わりで、次を待つと 20 秒固まる（research F2 で実測）。
 */
export declare function buildListAttrsByHandleRequest(handle: number): Uint8Array;
/**
 * OA2 応答（0x8005）から**ファイル内容の CCSID タグ**を取り出す。取れなければ `undefined`。
 *
 * 可変部（`20 + 宣言テンプレート長`。ハンドル指定の応答は 8 で、一覧応答の 93 とは違う）から
 * LL/CP を辿り、CP が `0x000F` の塊が OA2 本体（LL/CP の 6 バイトを除いた部分）。
 *
 * **CCSID の位置はサーバーが報告したデータストリームレベルで変わる**
 * （原典 `IFSObjAttrs2.determineCCSIDOffset`）。固定値を埋め込まないこと:
 *
 * - 0 → OA2: 126（コードページ）
 * - 0xF4F4 → OA2a: 142（コードページ）
 * - それ以外 → OA2b / OA2c: 134（CCSID of object）
 *
 * タグは**中身を説明しているとは限らない**（我々が書いた UTF-8 のファイルに 850 が付く。research F4）。
 * 復号の決定表では中身の推定を先に置くこと。
 */
export declare function parseContentCcsid(frame: Uint8Array, datastreamLevel: number): number | undefined;
/**
 * ディレクトリ作成要求（0x000D）。
 *
 * 参照: JTOpen `IFSCreateDirReq`。
 *
 * **コードポイントが 0x0001 で、ファイル名の 0x0002 とは違う。**
 * 形がほぼ同じ `buildDeleteRequest`（0x0002）からコピペすると、ここだけが残って壊れる。
 *
 * 応答は 0x8001（`IFSReturnCodeRep`）で返るが、**これはエラーを意味しない**——rc=0 が成功。
 */
export declare function buildCreateDirRequest(path: string): Uint8Array;
/** listFiles の 1 エントリ応答の ReqRep ID */
export declare const REPLY_LIST_ENTRY = 32773;
/**
 * 一覧応答の種類。
 *
 * **終端は連鎖指示では判定できない**——実機（PUB400）では最後のエントリでも
 * 連鎖指示が `0x0001` のままで 0 に落ちない。連鎖ビットで抜けようとすると、
 * 来ないフレームを待ち続けてハングする。`0x8001` の受信で終端とすること。
 */
export type ListReplyKind = "entry" | "end" | "truncated" | "error";
/**
 * 続きを取りに行ってよいか。**Restart ID が前へ進むときだけ true**。
 *
 * 実機の `/QSYS.LIB` は全エントリの Restart ID を 0 で返す。これを次の要求に渡すと
 * 毎回先頭の数件が返り、**無限ループになる**（実際に踏んだ。decisions D6）。
 * `/home` では 6 → 1401 → 2157 と単調に増えるので、単調増加を条件にすれば
 * 「0 が返る」「同じ値が返る」「後戻りする」をまとめて弾ける。
 *
 * 接続クラスの中ではなくここに置いてあるのは、**接続を張らずに単体テストするため**。
 * 中に埋めるとテスト側に式を写すことになり、本体を壊しても気づけないテストになる。
 */
export declare function canRestartFrom(last: number | undefined, requested?: number): boolean;
export declare function listReplyKind(frame: Uint8Array): ListReplyKind;
/**
 * ファイルサーバーの戻りコードを、**呼び出し側が区別できる** `As400Error` に変換する。
 *
 * まとめて `PROTOCOL_ERROR` にすると server 側で 502（＝上流の通信失敗）に落ち、
 * 「ホストが落ちている」と「指定が間違っている」を利用者が区別できなくなる。
 *
 * `replyId` を受け取るのは、**`0x8001` 以外の応答で rc を語らないため**——
 * `replyReturnCode()` は非 `0x8001` に対して 0 を返す仕様なので、
 * その 0 を戻りコードとして文言にすると「error 0」という無意味な表示になる。
 */
/** OPEN の成功応答。テンプレート先頭がファイルハンドル（戻りコードではない） */
export declare const REPLY_OPEN = 32770;
/** WRITE の成功応答。**0x8001 ではない**（実機で確認） */
export declare const REPLY_WRITE = 32779;
/**
 * 応答が成功か検査し、失敗なら区別できるエラーを投げる。
 *
 * **成功応答の ReqRep ID は要求ごとに違う**（実機で確認）:
 * mkdir と delete は `0x8001` で rc=0、**WRITE は `0x800B`**、OPEN は `0x8002`。
 * 揃っていると思い込んで一律に `0x8001` を期待すると、書き込みが
 * `unexpected reply 0x800b` で全部落ちる（実際に踏んだ）。
 *
 * 個別に書くと、`replyReturnCode()` が非 `0x8001` に対して 0 を返す仕様を踏んで
 * **想定外の応答を成功と誤認する**。判定をここに集めて、片方だけ直す事故を防ぐ。
 *
 * @param successReplyId この ID なら成功とみなす（`0x8001` rc=0 は常に成功扱い）
 */
export declare function assertOk(reply: Uint8Array, what: string, successReplyId?: number): void;
export declare function fileFailure(what: string, rc: number, replyId: number): As400Error;
/**
 * 一覧エントリ応答（0x8005）を解く。
 *
 * 参照: JTOpen の `IFSListAttrsRep`（フィールド位置）と `IFSFileImplRemote`（種別の判定方法）。
 * 配置は**実機のダンプで確かめた**（research F1-3）。原典と食い違う点が 2 つある:
 *
 * - jtopenlite は offset 73 を「ファイル内容の CCSID」として読むが、**実機では常に 1200**（名前の CCSID）で、
 *   内容の CCSID は応答に載っていない。JTOpen 本体の `NAME_CCSID_OFFSET` の方が正しい
 * - 原典の読み方は templateLength >= 92 を暗黙に仮定するが、**実機は 93 を返す**。
 *   固定値を埋め込むと LL を 1 バイトずれて読み、名前が空になる。宣言値を使うこと
 */
export declare function parseListEntry(frame: Uint8Array): IfsEntry;
/** 削除要求（0x000C） */
export declare function buildDeleteRequest(path: string): Uint8Array;
/**
 * リネーム要求（0x000F）。**元も先もフルパスで送る**（同じ要求で別フォルダへ移動もできる）。
 *
 * 参照: JTOpen `IFSRenameReq`。テンプレート長 16 で、可変部に
 * 元の名前（CP `0x0003`）→ 先の名前（CP `0x0004`）の順に 2 つ並べる。
 *
 * `replace` は既定 false。**既存の名前を黙って上書きしない**——
 * 上書きしたい場面が来るまで許さない方が、事故が起きたときに戻せる（rc=4 で失敗する）。
 */
export declare function buildRenameRequest(from: string, to: string, opts?: {
    replace?: boolean;
}): Uint8Array;
/**
 * ディレクトリ削除要求（0x000E）。
 *
 * **ファイル削除（0x000C）と形が違う**（原典 `IFSDeleteDirReq`）——
 * テンプレート長が 10 で、名前 LL の前に**フラグ 2 バイト**が入る。
 * `buildDeleteRequest` をコピーしてコードポイントだけ差し替えると、そこで 2 バイトずれる。
 *
 * 中身が残っていると rc=9（`NOT_EMPTY`）で失敗する。再帰的に消すのは呼び出し側の責任。
 */
export declare function buildRemoveDirRequest(path: string): Uint8Array;
/**
 * エラー応答の ReqRep ID。
 *
 * **応答は ReqRep ID で意味が変わる**——`0x8001` はエラーで、テンプレート先頭が戻りコード。
 * 成功応答（`0x8002` = OPEN 等）は戻りコードを持たず、テンプレート先頭が結果そのもの。
 * ここを取り違えると、ハンドルを戻りコードとして読んでしまう。
 */
export declare const REPLY_ERROR = 32769;
/** 応答の ReqRep ID */
export declare function replyId(frame: Uint8Array): number;
/**
 * エラー応答なら戻りコードを返す。成功応答なら 0。
 *
 * **テンプレートの先頭 2 バイトは連鎖指示**で、戻りコードはその次（オフセット 22）。
 * 20 を読むと常に 0 に見えて、失敗を成功と誤認する。
 */
export declare function replyReturnCode(frame: Uint8Array): number;
/** 戻りコードの意味（原典 FileConstants） */
export declare function fileErrorText(rc: number): string;
/**
 * OPEN 応答（0x8002）のファイルハンドル。
 * 連鎖指示(2) の次から 4 バイト。
 */
export declare function replyFileHandle(frame: Uint8Array): number;
/** READ 成功応答の ReqRep ID */
export declare const REPLY_READ = 32771;
/**
 * READ 応答からデータを取り出す。
 *
 * **LL/CP 形式ではない**——連鎖指示(2) ＋ CCSID(2) ＋ データ長(4) の後に実データが続き、
 * 実データの長さは「データ長 − 6」。ここを LL/CP と誤解すると 0 バイトになる。
 */
export declare function readReplyData(frame: Uint8Array): Uint8Array | undefined;
export { CP_DATA as FILE_CP_DATA };
//# sourceMappingURL=ifs-datastream.d.ts.map