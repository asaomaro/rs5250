/**
 * SCS（SNA Character String）デコーダ。プリンターセッションでホストから届く印刷データを
 * 論理ページ（等幅グリッド）に展開する。
 *
 * **制御の表は ACS の Java 印刷（JPS）経路に合わせる**（`PrintSCS5250JPS` の `scs_proc`。`20260921-scs-controls-acs`）。
 * ACS は HPT を使わないとき、**既定で JPS 経路**で SCS を読む（`PD5250.getPrintHostDataIndex`: `jpsUse` の既定 true・
 * Windows では `usePDT` の既定 false）。~~PDT 経路（`PrintSCS5250` / `PrintSCS5250DB`）~~ に合わせた最初の版は、
 * GE・BS・TRN・HT・SGEA・2B CA / D4 の扱いが既定の経路と違った（独立点検の指摘）。
 * ~~tn5250 lib5250/scs.c の制御セット~~ はさらに違い、表に無い制御を印字文字として桁に置き、0x03 を EBCDIC の透過として
 * 読み、知らない 2B のオーダーで帳票の残りを打ち切っていた。
 *
 *   0x40 以上 … 印字文字（EBCDIC→Unicode）。DBCS は SO/SI で切り替え
 *   0x0D CR … 行頭へ / 0x25 LF・0x0B VT … 次の行（桁はそのまま。JPS の VT は LF） / 0x15 NL・0x1E IRS … 次の行の頭
 *   0x0C FF … 改ページ / 0x05 HT … 1 桁の空白（JPS の HT は空白 1 つ）
 *   0x0E SO / 0x0F SI … DBCS の切り替え。**空白を書かずに位置を進める**（SPCC。`spcc` の注記）
 *   0x34 PP … 位置決め（3 バイト） / 0x28 SA … 属性（3 バイト。読み飛ばす） / 0x04 VCS … 2 バイト（JPS は何もしない）
 *   0x08 GE … 2 バイト（JPS は何も置かない） / 0x16 BS … 何もしない（JPS）
 *   0x35 TRN … 透過（長さ＋本体。本体は 1 バイトごとに 0x40 なら空白、ほかは `-`。代替文字は未対応）
 *   0x03 ATRN … ASCII 透過（長さ＋本体。プリンターへ生で流すもので、帳票には置かない）
 *   0x2B … オーダー（下の `skip2b`）
 *   上に無い 0x40 未満（Null・RNL・RFF・BEL・IR・NBS・SBS・SPS・IT・RPT・ENP・INP・UBS・WUS・SW・SUB ほか）… 1 バイト読み飛ばす
 *   0xFF … 読み飛ばす（tn5250 由来。JPS は印字文字の範囲に入れる。未確認のまま据え置き）
 */
/** 論理ページ（1 ページ分の等幅グリッド）。lines[r] は桁詰めした 1 行。 */
export interface LogicalPage {
    rows: number;
    cols: number;
    lines: string[];
    /**
     * 桁ごとの生 EBCDIC バイト（**SBCS だけ**。全角・その継続桁・オーダー由来は `undefined`）。
     * `raw[r][c-1]` が `lines[r]` の c 桁目に対応する。
     *
     * **表示コード切替（カナ ⇄ 英）のために持つ。** 復号済みの `lines` からは、
     * CP290 と CP1027 のどちらの表で読むべきかを後から選び直せない
     * （両表はカタカナと英小文字の位置が入れ替わった鏡像で、元のバイトが要る）。
     *
     * **`lines` は 1 文字も変えない。** ここは並走する追加情報であって、
     * PDF・テキスト・検索がこれまでどおり `lines` を使い続けられるようにしてある。
     */
    raw?: (number | undefined)[][];
    /**
     * SO/SI が現れた位置（1 起点）と、占める桁の数（`ShiftMark.width`）。**占めるときはその桁の頭**、占めないときは直後に来る桁。
     *
     * **SO/SI は ACS と同じく既定で 1 桁ずつ空白として占める**（`PrintSCS5250DB.shiftOut` / `shiftIn`。
     * `20260921-scs-sosi-columns`）。ホストが `2B FD .. 03`（SPCC）で「占めない」「SI だけ 2 桁」に切り替えられる。
     * ~~SO/SI 自身は桁を占めない（この復号器は昔からシフトで桁を進めない）~~——PUB400 の帳票で桁が揃って見えることを
     * 根拠にした決定（`20260728-scs-dbcs-column-align` D1）で、ACS の描き方と違った。
     *
     * **SO/SI 表示のために持つ。** 印をどう描くかは描く側の判断なので、ここでは位置だけを渡す。
     */
    shifts?: ShiftMark[][];
    /**
     * 行ごとの飾り（重ね打ちで下になった字・半分の幅の字・罫線。`lines` と同じ添字。**無いときは持たない**）。
     * `lines` は 1 文字も変えない——PDF・テキスト・検索はこれまでどおり `lines` を使い続ける（重ね打ちで下になった字は検索に出ない）
     */
    decor?: (RowDecor | undefined)[];
}
/** SO/SI の位置（`LogicalPage.shifts`） */
export interface ShiftMark {
    /** SO/SI が占める桁の頭（占めないときは直後に来る桁。1 起点） */
    col: number;
    /** SO/SI が占める桁の数（SPCC により 0 / 1 / 2）。印を桁の中に描くか、境目に描くかの判断に使う */
    width: number;
    kind: "so" | "si";
}
/**
 * **桁の格子に載らない字**（`LogicalPage.decor` の行ごとの `glyphs`）。**格子の字の上に重ねて描く**。
 *
 * - **重ね打ちで下になった字**: ACS の JPS は 1 字ずつ `drawString` するだけで何も消さないので、CR で戻って別の字を打つと（`ABC` CR `___` の下線・二度打ちの太字・合成文字）
 *   両方が紙に残る。格子は後の字を持ち、**先の字**をここへ残す（`scale` 1）。同じ字を重ねた太字もここへ残す（重ねて描くと濃くなる）
 * - **半分の幅の字**（SFSS `2B FD .. 02` の横 0x08）: 1 字の進みが半桁なので桁の格子に置けず、**格子は空白のまま**ここで描く（`scale` 0.5。`x` は 0.5 刻み）
 * ~~重ね打ちは後の字だけ~~（`20260921-scs-blank-overprint` の時点。非空白どうしは「実帳票を 1 件採ってから」としていた）
 */
export interface OverGlyph {
    /** 字の左端（桁の境目。0 起点。左端が 0） */
    x: number;
    /** 字（全角なら 1 文字で 2 桁ぶん） */
    text: string;
    /** 横の倍率（1 か 0.5） */
    scale: number;
    /** SBCS の生バイト（表示コード切替で読み直す用。全角・半分の幅の全角は無い） */
    raw?: number;
}
/** 罫線の種類（DGL `2B FD .. 00` の type: 0 実線・細／1 実線・太／2 実線・二重／8 点線・細／9 点線・太／10 点線・二重） */
export interface RuleStyle {
    dotted: boolean;
    weight: "thin" | "bold" | "pair";
}
/** 横の罫線: その行の**下端**に、桁の境目 `x1` から `x2` まで（0 起点。ACS `JPSHorizontalGridLine`） */
export interface HRule extends RuleStyle {
    x1: number;
    x2: number;
}
/** 縦の罫線: その行を上端から下端まで貫く、桁の境目 `x`（0 起点。ACS `JPSVerticalGridLine`）。縦線が始まった行の**下端**から引くので、始まった行の次の行から並ぶ */
export interface VRule extends RuleStyle {
    x: number;
}
/**
 * **行ごとの飾り**（`LogicalPage.decor` の要素。`lines` と同じ添字）。格子に載らないものを行の側に持つ——描く側は行ごとの箱に重ねて描けばよい
 * （SO/SI の印〔`shifts`〕と同じ流儀）。
 */
export interface RowDecor {
    glyphs?: OverGlyph[];
    /** 横罫線（この行の下端） */
    h?: HRule[];
    /** 縦罫線（この行を貫く） */
    v?: VRule[];
}
export declare class ScsDecoder {
    private readonly warn?;
    private readonly codec;
    private readonly isDbcs;
    /**
     * **SO/SI の描き方**（ACS `m_spccBehavior`。既定 1）: 0 = 桁を占めない / 1 = SO・SI とも 1 桁 /
     * 2 = SO は占めず SI が 2 桁（負の値は SO が 0・SI が 1）。ホストが `2B FD .. 03` で切り替える
     * （日本語機の帳票は `2B FD 04 03 00 01`＝1 を送ってきた）。**ジョブをまたいで残す**——ACS は印刷の
     * セッションごとに 1 回だけ初期化する（プリンターセッションは 1 つのデコーダーで全ジョブを読む）。
     */
    private spcc;
    constructor(ccsid: number, warn?: ((msg: string) => void) | undefined);
    /**
     * 1 ジョブ分の SCS バイト列を論理ページ列にデコードする。ジョブ境界（Job Complete）は
     * 呼び出し側（PrinterSession）が切って渡す。知らない 2B のオーダーは 0x2B だけ読み飛ばして続ける。
     */
    decode(scs: Uint8Array): LogicalPage[];
    /**
     * 0x2B のオーダーを読み飛ばす（ACS `PrintSCS5250JPS` の表。`20260921-scs-controls-acs`）。
     * 幾何・フォントは等幅表示では使わないので、**同期のためにバイト数だけ**正しく消費する。
     *
     * - 表にあるクラス（C1 SHF・C2 SVF・C6 SLD・C8 SGEA・CA EPMP・D1・D2・D3・D4 下線と重ね打ち・FD・FE）は
     *   **クラスの次の 1 バイトが長さ**で、2B とクラスを含めて「長さ＋2」バイトを読む。~~C8 は 5 バイト固定~~・
     *   ~~CA / D4 は表に無い~~ は PDT 経路の表だった
     * - **表に無いクラスは 0x2B の 1 バイトだけを読み飛ばす**（ACS は未定義の制御として扱い、次のバイトから読み直す）。
     *   ~~帳票の残りを打ち切る~~ と、知らないオーダーの後ろが全部消えていた
     *
     * `2B FD .. 03` は SO/SI の描き方（SPCC）で、`setSpcc` へ渡す。`read` は次の 1 バイト（EOF で -1）。
     * `2B D2 04 15 hh ll` は SSLD（行送りの幅）で、受けたら `onSsld` を呼ぶ（`20260927-scs-ssld-midline`）。
     */
    private skip2b;
}
//# sourceMappingURL=scs.d.ts.map