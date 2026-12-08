/**
 * SQL 実行計画のモデル——**DB モニターの記録を畳んで画面・MCP・保存に使える形にする**。
 *
 * ## この層の位置づけ
 *
 * **純関数だけ**を置く（`node:*` を触らない。AGENTS.md「ピュアロジック層は Node API 非依存」）。
 * ホストと話すのは `plan-capture.ts` / `plan-cache.ts` の役目で、ここは
 * 「記録の配列 → `QueryPlan`」の変換に閉じる。**実機なしでテストできる**ことが狙い。
 *
 * ## 階層は「文 → クエリブロック → ノード」の 3 層（実測で確定）
 *
 * DB モニターの記録は横並びで、**演算子の親子リンクは持っていない**。
 * `20260802-sql-visual-explain` の design 工程で、結合・集約・副問合せ・UNION を
 * 実機(7.3) の監視下に流して調べた結果:
 *
 * - **`QQQDTN` はクエリブロックの番号**。UNION で `1` / `2` に割れ、集合演算の記録（`3026`）が
 *   後続ブロックに付いた。副問合せ（`K IN (SELECT …)`）は平坦化されてブロックが増えなかった。
 * - **`QQQDTL` は階層に使えない**。ほぼ全て `1` で、`3019` だけ `0`。
 * - **`3000` は表ごとに 1 件**（結合で 2 件出て、対象表が `QVQTBL` に入る）。
 *
 * → **演算子木は推定で組まない**（`design.md` 判断 A1）。誤った依存関係を見せるほうが、
 *   階層が浅いことより害が大きい。
 *
 * ## 知らない記録種別に名前を付けない
 *
 * 名前を与えるのは、**IBM の文書化された名称とこちらの実測が一致した種別だけ**
 * （`PlanNodeKind` の表を参照）。それ以外は `other` として、値の入っていた列を
 * そのまま属性に載せる（`design.md` 判断 A2）。
 * 出所の無いラベルは、そのまま利用者の判断材料になってしまう。
 */
/**
 * 計画ノードの種別。
 *
 * **名前を与えるのは、IBM の文書化された名称と、こちらの実測が一致したものだけ。**
 * 出所は IBM Documentation の "Database monitor view NNNN - …"。
 * 実測は `scripts/research-visual-explain-records.mjs`（形の違う SQL を 9 通り流し、
 * 種別ごとに「どの形で出たか」と「どの列が埋まったか」を採った）。
 *
 * | QQRID | IBM の名称 | 実測での裏付け |
 * |---|---|---|
 * | 1000 | SQL Information | 文テキスト・文番号・サーバー名・所要時間 |
 * | 3000 | Table Scan | 表ごとに 1 件・`QVQTBL` に対象表 |
 * | 3001 | Index Used | `QVINAM` に索引名（`QADBILLB`）・索引を使う文でだけ出た |
 * | 3002 | Index Created | （未観測。文書のみ） |
 * | 3003 | Query Sort | `GROUP BY` / `ORDER BY` のときだけ出た |
 * | 3004 | Temp Table | （未観測。文書のみ） |
 * | 3006 | Access Plan Rebuilt | `QQC102=QAQQINI`・`QQRCOD=A0` |
 * | 3007 | Optimizer Timed Out | 索引の多い `QSYS2.SYSCOLUMNS` でだけ出た |
 * | 3008 | Subquery Processing | （未観測。文書のみ） |
 * | 3010 | Host Variable & ODP Implementation | `QQ1000` にリテラル値（`100` / `'QSYS2'`） |
 * | 3014 | Generic QQ Information | 全文で 1 件 |
 * | 3015 | Statistics Information | **7.5 でだけ出た**（7.3 では出ない） |
 * | 3019 | Rows Retrieved | 全文で 1 件（`QQQDTL=0`。ノードにせず要約へ） |
 * | 3020 | Index advised (SQE) | `QQIDXA='Y'` と助言キー列 `QQIDXD` |
 * | 3021 | Bitmap Created | 索引評価が走った文でだけ出た |
 * | 3023 | Temp Hash Table Created | 結合・集約・UNION・副問合せで出た |
 * | 3025 | Distinct Processing | **`DISTINCT` のときだけ**出た |
 * | 3026 | Set Operation | **`UNION` のときだけ**出た |
 * | 3028 | Grouping | 集約を伴う文で出た |
 *
 * **`3018` / `5002` / `5005` は名前を与えない。** 観測はしたが（`3018` は版数・PTF 群・
 * 利用者名を持ち、モニターの開始/終了で 1 件ずつ出る）、文書化された名称を確認できていない。
 * 推測でラベルを付けると、そのまま利用者の判断材料になってしまう。
 */
export type PlanNodeKind = "table-scan" | "index-used" | "index-created" | "sort" | "temp-table" | "temp-hash-table" | "bitmap-created" | "distinct" | "set-operation" | "grouping" | "subquery" | "index-advised" | "host-variable" | "generic-info" | "statistics" | "access-plan-rebuilt" | "optimizer-timeout" | "sql-information"
/** 名前を与えていない種別。**中身は属性で見せる** */
 | "other";
/**
 * ノードの位置づけ。**図に出すのは `step` だけ**。
 *
 * `3006`（Access Plan Rebuilt）や `3014`（Generic QQ Information）は**ほぼ全文で出る**ので、
 * 計画のステップと同じ列に並べると図が付帯情報で埋まる。分けて脇に出す。
 */
export type PlanNodeCategory = "step" | "info";
/**
 * ノード詳細パネルに出す 1 項目。
 *
 * `group` は ACS の詳細ダイアログと同じ**節見出し**。未指定は先頭の節に入る。
 * **名前を与えた項目と、生の列名のままの項目を混ぜない**ため——
 * 「モニターの記録（列名のまま）」の節に落ちているものは、**こちらが意味を
 * 確かめていない列**だと分かるようにしている（AGENTS.md「名前を与えるのは実測した種別のみ」）。
 */
export interface PlanAttribute {
    label: string;
    value: string;
    group?: string;
    /**
     * **こちらが意味を確かめていない列**（ラベルが列名そのもの）。
     *
     * 画面には出すが、**保存や MCP の応答からは落とす**ための印。
     * 全列を持つと計画 1 件で 110KB になり、履歴 20 件 × 保存 20 件で
     * localStorage の容量（おおむね 5MB）に届く。文字列の節名で判定すると
     * 表示の都合で節名を変えたときに黙って壊れるので、真偽値で持つ。
     */
    raw?: boolean;
    /**
     * 元のモニター列名。**論理名を出しても列の ID は残す**——
     * ACS の出力や IBM の資料と突き合わせるときに要る。
     */
    column?: string;
}
/** 属性の節。ACS の詳細ダイアログの区切りに合わせる */
export declare const ATTR_GROUP_TABLE = "\u8868\u30FB\u7D22\u5F15";
export declare const ATTR_GROUP_ESTIMATE = "\u898B\u7A4D\u3082\u308A";
export declare const ATTR_GROUP_JOIN = "\u7D50\u5408";
export declare const ATTR_GROUP_ADVICE = "\u7D22\u5F15\u306E\u52A9\u8A00";
/** 意味を確かめていない列。**捨てずに出すが、名前は与えない** */
export declare const ATTR_GROUP_RAW = "\u30E2\u30CB\u30BF\u30FC\u306E\u5168\u5217";
export interface PlanNode {
    /** `${ブロック番号}-${ブロック内の連番}` */
    id: string;
    kind: PlanNodeKind;
    /** 図に出すか（`step`）、脇に出すか（`info`） */
    category: PlanNodeCategory;
    /** 元の記録種別（`QQRID`）。**未知でも必ず保持する** */
    recordType: number;
    /** ノードに出す短い表示名 */
    label: string;
    table?: {
        schema: string;
        name: string;
    };
    index?: {
        schema?: string;
        name: string;
    };
    /** `QQTOTR` 総行数 */
    totalRows?: number;
    /** `QQREST` 推定行数 */
    estimatedRows?: number;
    /** `QQEPT` 推定処理時間（ms） */
    estimatedMs?: number;
    /** `QQRCOD` オプティマイザの理由コード。実測で `T1` / `T3` / `I1` / `I2` / `F7` / `A0` を確認 */
    reasonCode?: string;
    /**
     * `QQJNP` 結合の位置（ダイヤル。**1 起点**）。結合に参加する記録だけが持つ。
     * `0` は「参加していない」の意味で入るので**落とす**（`3007` が 0 を返すのを実測）。
     */
    joinPosition?: number;
    /** `QQC21` 結合方式のコード。**実測で確かめたのは `NL`（ネステッドループ）だけ** */
    joinMethod?: string;
    /**
     * `QVC14` 索引だけで足りたか。**`false` なら表から行を取り直す**
     * ＝ACS が「テーブル・プローブ」として別のオブジェクトに描くもの。
     */
    indexOnly?: boolean;
    /** **値の入っていた列だけ**を並べる。未知種別はここが情報の全て */
    attributes: PlanAttribute[];
}
/**
 * 図に描く**結合の木**。葉は 1 つのダイヤル（`QQJNP` が同じ記録のまとまり）、
 * 内部の節は結合。
 *
 * **左深（left-deep）に組む。** IBM i の結合はダイヤルを 1 から順に重ねていく形で、
 * `QQJNP` がその順位そのもの（2 表で 1・2、3 表で 1・2・3 になるのを実測）。
 * `((ダイヤル1 ⋈ ダイヤル2) ⋈ ダイヤル3)` と読む。
 *
 * **これは推定ではない**——`QQJNP` という 1 列がそのまま順位を持っている。
 * 以前「記録に親子リンクが無い」と結論したのは `QQQDTN` / `QQQDTL` しか見ていなかったため
 * （`design.md` A1 の訂正）。
 */
export type PlanTreeNode = {
    kind: "dial";
    id: string;
    position: number;
    nodes: PlanNode[];
} | {
    kind: "join";
    id: string;
    label: string;
    method?: string;
    left: PlanTreeNode;
    right: PlanTreeNode;
    /** 詳細パネルに出す項目。**ノードと同じように選んで中が見られる** */
    attributes: PlanAttribute[];
} | {
    kind: "op";
    id: string;
    label: string;
    op: PlanTreeOpKind;
    table?: {
        schema: string;
        name: string;
    };
    /** 通した行数（`final-select` は `3019` の `QQI7`） */
    rows?: number;
    source: PlanTreeNode;
    /** 詳細パネルに出す項目 */
    attributes: PlanAttribute[];
};
/**
 * 記録そのものではなく、**記録から導いた単項の演算**。
 *
 * - `table-probe`: 索引で当てた行を表から取り直す。`QVC14='N'`（索引だけでは足りない）から導く。
 *   ACS も同じ位置に「テーブル・プローブ」を描く（実機の Visual Explain と突き合わせた）。
 * - `final-select`: 文が返した行。`3019`（文レベルの要約）の `QQI7`。ACS の「最終選択」。
 *
 * **記録のノード（`PlanNode`）と混ぜない。** `recordType` を持たないものを `PlanNode` に
 * 入れると「記録種別は必ず持つ」という約束が崩れる。
 */
export type PlanTreeOpKind = "table-probe" | "final-select";
/** クエリブロック（`QQQDTN` 単位）。UNION などで複数になる */
export interface PlanBlock {
    number: number;
    nodes: PlanNode[];
    /**
     * 結合の木。**ダイヤルが 2 つ以上あるときだけ**付く。
     * 単表の計画では付かない（今までどおり縦に並べる）。
     */
    joinTree?: PlanTreeNode;
}
export interface IndexAdvice {
    table: {
        schema: string;
        name: string;
    };
    /** `QQIDXD` の助言キー列（例 `"DBIREL, DBILB2, DBILFI, DBIATR"`） */
    keyColumns: string;
    /** 生成した `CREATE INDEX` 文。**利用者に見せてから実行する** */
    createStatement: string;
    reasonCode?: string;
    /** その表の総行数（助言の重みを判断する材料） */
    totalRows?: number;
}
export interface PlanSummary {
    nodeCount: number;
    /** 計画のステップの数（図に出るノード）。`nodeCount` は付帯情報も含む総数 */
    stepCount: number;
    blockCount: number;
    /** 走査した表（`schema.name`・重複なし） */
    tables: string[];
    /** 使った索引（重複なし） */
    indexes: string[];
    adviceCount: number;
    /** 推定処理時間の最大値（ms） */
    maxEstimatedMs?: number;
    /** 実測の経過（`run` のときだけ。呼び出し側が入れる） */
    elapsedMs?: number;
}
/** どうやって採った計画か */
export type PlanCapture = "run" | "no-rows" | "plan-cache";
export interface QueryPlan {
    statement: string;
    captured: PlanCapture;
    /** 採取時刻（ISO 8601。呼び出し側が入れる＝純関数に時計を持ち込まない） */
    at: string;
    /** ホストのジョブ名（自ジョブ採取のときだけ） */
    job?: string;
    blocks: PlanBlock[];
    advice: IndexAdvice[];
    summary: PlanSummary;
    /**
     * 名前を与えられなかった記録種別（重複なし・昇順）。**版数差を黙って捨てないため**に持つ。
     * 7.5 では `3015` がここに出る（7.3 では出ない。research F17）。
     *
     * **ノードにできた種別（`other` として表示したもの）と、ブロック番号を持たず落とした種別の
     * 両方を含む。** 落とした側を除くと、`QQQDTN` を持たない版数固有の記録が黙って消える。
     */
    unknownRecordTypes: number[];
}
/**
 * モニター記録の 1 行。**`SELECT *` はしない**ので、読み出す列だけを型にする。
 *
 * ダンプ表は 282 列あり、うち 3 列（`QQJFLD` / `QQBLOB1` / `QXC43`）が CCSID 65535。
 * 列を明示すればそこを避けられるし、要らない列を運ばずに済む（`design.md` 判断 A6）。
 */
export interface MonitorRecord {
    /** 記録種別 */
    QQRID: number;
    /** 文の識別子。**同じ文の記録をまとめる鍵** */
    QQUCNT: number | null;
    /** クエリブロック番号 */
    QQQDTN: number | null;
    /** レベル。`3019` を要約として切り分けるためだけに使う */
    QQQDTL: number | null;
    /** 文テキスト */
    QQ1000: string | null;
    /** 対象表 */
    QVQTBL: string | null;
    QVQLIB: string | null;
    /** 使った索引 */
    QVINAM: string | null;
    QVILIB: string | null;
    /** 総行数 */
    QQTOTR: number | null;
    /** 推定行数 */
    QQREST: number | null;
    /** 推定処理時間 */
    QQEPT: number | null;
    /** 索引助言の有無（`Y` / `N`） */
    QQIDXA: string | null;
    /** 助言キー列 */
    QQIDXD: string | null;
    /** 理由コード */
    QQRCOD: string | null;
    /** ジョブ名 */
    QQJOB: string | null;
    /**
     * 結合の位置（ダイヤル）。**結合の木はこの 1 列で決まる**——
     * 2 表で 1・2、3 表で 1・2・3 になるのを実機 7.3 で実測した。
     * 参加しない記録は `0` か null（`3007` が 0 を返す）。
     */
    QQJNP: number | null;
    /** 結合方式。実測は `NL`（ネステッドループ）のみ。**知らないコードに名前を付けない** */
    QQC21: string | null;
    /**
     * 索引のみアクセス（`Y`/`N`）。**`N` なら表から行を取り直す**＝ACS の「テーブル・プローブ」。
     *
     * 同じ結合を `SELECT *` と「索引のキー列だけ」で流して差分を採ったところ、
     * 意味のある違いはこの 1 列だけだった（`N` → `Y`）。実機 7.3 実測。
     */
    QVC14: string | null;
    /** 索引のライブラリ。`QQ1000` の索引名と組で使う */
    QQILNM: string | null;
    /** `3019`（文レベルの要約）が返した行数。**ACS の「最終選択」の数字がこれ** */
    QQI7: number | null;
    /**
     * 読めた**全列**（列名 → 値）。値の入っていた列だけが入る。
     *
     * 上の型付きの欄は**判断に使う列**で、こちらは**見せるための全部**。
     * ACS の詳細ダイアログは 40〜60 項目を出すが、その大半は
     * `QQI3` / `QQIA` / `QVP156` のような**記録種別ごとに意味が変わる列**で、
     * ホストの catalog にも説明が入っていない（実測。名前付きの列にしか
     * `COLUMN_TEXT` が無い）。**意味を確かめていない列に名前を与えない**代わりに、
     * 列名のまま全部出す——値が見えれば ACS と突き合わせられる。
     */
    raw?: Record<string, string | number>;
}
/**
 * 採取時に `SELECT` する列。**`SELECT *` を使わないための単一の真実**。
 * `MonitorRecord` のキーとずれないこと（`plan-model.test.ts` が固定している）。
 */
export declare const MONITOR_COLUMNS: readonly ["QQRID", "QQUCNT", "QQQDTN", "QQQDTL", "QQ1000", "QVQTBL", "QVQLIB", "QVINAM", "QVILIB", "QQTOTR", "QQREST", "QQEPT", "QQIDXA", "QQIDXD", "QQRCOD", "QQJOB", "QQJNP", "QQC21", "QVC14", "QQILNM", "QQI7"];
/**
 * 助言から `CREATE INDEX` 文を組み立てる。
 *
 * **索引名は決め打ちで生成する**（ホストは名前を要求するが、助言は名前を持たない）。
 * 利用者が画面で編集できる前提の叩き台で、**そのまま実行させない**
 * （`spec.md`「索引の作成」: 文を見せて確認を取ってから既存の SQL 経路へ送る）。
 */
export declare function buildCreateIndexStatement(table: {
    schema: string;
    name: string;
}, keyColumns: string, seq: number): string;
/**
 * ダイヤル（`QQJNP`）から**左深の結合の木**を組む。
 *
 * ダイヤルが 1 つ以下なら木にしない（`undefined` を返す）——結合していない計画で
 * 「結合」の節を出すのは嘘になるし、単表の見え方も変えたくない。
 *
 * **結合方式は「右側のダイヤル」から採る**。IBM i の記録では、そのダイヤルを
 * どう繋いだかがそのダイヤルの記録に載る（両側 `NL` で一致するのを実測しているが、
 * 意味として正しいのは右側）。
 *
 * ⚠ **結合種別（内部/外部）は載せない。** `LEFT OUTER JOIN` を流しても `QQC22` は
 * `IN` のままだった（実測）。書き換えられたのか別の意味なのか確かめられていないので、
 * 「内部結合」と名乗らせると嘘になる。
 */
export declare function buildJoinTree(nodes: PlanNode[], blockNumber: number,
/** `3019` が返した行数（`QQI7`）。あれば「最終選択」を根に載せる */
rowsReturned?: number,
/** 文レベルの属性（`3019` ＋ `3014`）。**ACS の「最終選択」の中身** */
statementAttributes?: PlanAttribute[]): PlanTreeNode | undefined;
/**
 * モニター記録を 1 つの実行計画に畳む。
 *
 * @param records 1 つの文（同じ `QQUCNT`）に属する記録。**呼び出し側で絞ってから渡す**
 * @param meta 記録からは決まらないもの（採取方法・時刻）。**純関数に時計を持ち込まない**
 */
export declare function buildQueryPlan(records: MonitorRecord[], meta: {
    captured: PlanCapture;
    at: string;
    statement?: string;
    elapsedMs?: number;
    /** モニター列 → 論理名（ホストの catalog 由来）。無ければ列名のまま出る */
    columnLabels?: ReadonlyMap<string, string>;
}): QueryPlan;
/**
 * ダンプ表から**対象の文の記録だけ**を選ぶ。
 *
 * DB モニターは**ジョブ全体**を採るので、`STRDBMON` / `ENDDBMON` の `CALL` など
 * 対象外の記録が必ず混ざる。そこで 2 段で選ぶ:
 *
 * 1. `QQ1000` が対象の文と一致し、**かつ計画記録を持つ** `QQUCNT`
 * 2. 一致が無ければ、**計画記録（`QQQDTN` を持つもの）が最も多い `QQUCNT`**
 *
 * 2 段目が要るのは、**長い文で `QQ1000` が切り詰められる**ことがあるため
 * （列幅の上限に当たる）。前方一致も見て、それでも駄目なら件数で決める。
 *
 * ## 1 段目で「計画記録を持つ群」に限る理由（実機 7.3 で実測）
 *
 * 同じ文のテキストが **`QQUCNT` の違う 2 つの群**に現れる。`STRDBMON` 直後の
 * `QQUCNT=0` は**モニター自身の目印（`3018`）と、これから実行する文の要約（`1000`）**
 * を持つ受け皿で、**計画記録を 1 件も持たない**。実行の記録は別の `QQUCNT`
 * （実測で 3・5・7…）に付く。
 *
 * ```
 * #0 QQUCNT=0 QQRID=3018                     ← STRDBMON の目印
 * #1 QQUCNT=0 QQRID=1000 QQ1000="SELECT …"   ← 文のテキストだけ（計画は無い）
 * #2 QQUCNT=3 QQRID=3000 QQQDTN=1            ← ここからが本体
 * …
 * #8 QQUCNT=3 QQRID=1000 QQ1000="SELECT …"
 * ```
 *
 * 群は**現れた順**に並ぶので `QQUCNT=0` が先に当たる。件数を見ずに「先に一致した群」を
 * 返していたため、**リテラルを含まない文はことごとく空の計画になっていた**
 * （`SELECT * FROM TESTLIB.M_MENUTR T1 INNER JOIN …` で再現）。
 * リテラルを含む文が無事だったのは、ホストが `WHERE X = 'QSYS2'` を `?` に置き換えて
 * 記録する（値は `3010` に入る）ので**テキストが一致せず 2 段目に落ちていた**だけ
 * ——つまり偶然で、`QSYS2` を対象にした検証文ばかり試していて気づけなかった。
 *
 * 計画記録を持たない群を飛ばしても**他人の計画を掴むことにはならない**——
 * `capturePlan` はモニターの窓の中で対象の文と `ENDDBMON` の `CALL` しか流さず、
 * 計画記録が付くのは対象の文だけだから（`QQUCNT=0` の受け皿と 2 群だけになるのを実測）。
 *
 * **どれも選べなければ空配列を返す**——空の計画を「成功」として返さないため、
 * 呼び出し側がそうと分かるようにする。
 */
export declare function pickStatementRecords(records: MonitorRecord[], sql: string): MonitorRecord[];
/**
 * 同じダンプ表に複数の文が入っているとき、`QQUCNT` ごとに分ける。
 * 一覧（プランキャッシュ）で使う——**2 段目の `DUMP_PLAN_CACHE` を呼ばずに済ませる**ため
 * （`design.md` 判断 A5）。
 */
/**
 * 計画記録を持つ**すべての**文の組を、実行順（`QQUCNT` の昇順）で返す。
 *
 * **手続きの `CALL` は中のカーソルごとに別の組になる。** 実機で `DYNAMIC RESULT SETS 2`
 * の手続きを採ったときの実測:
 *
 * ```
 * QQUCNT=0 計画記録 0 件  CALL TESTLIB.SQLDEMORS2()          ← 受け皿（計画は無い）
 * QQUCNT=3 計画記録 7 件  DECLARE C1 CURSOR … ORDER BY ID
 * QQUCNT=4 計画記録 4 件  DECLARE C2 CURSOR … COUNT(*)
 * ```
 *
 * `pickStatementRecords` は 1 組しか返さないので、**2 本目以降が見えない**。
 * 画面で選ばせるにはここで全部返す。
 *
 * **計画記録を持たない組は落とす**（`pickStatementRecords` と同じ規則）——
 * `QQUCNT=0` の受け皿を「中身の無い計画」として並べても選ぶ意味が無い。
 */
export declare function pickAllStatements(records: MonitorRecord[]): MonitorRecord[][];
export declare function groupByStatement(records: MonitorRecord[]): Map<number, MonitorRecord[]>;
//# sourceMappingURL=plan-model.d.ts.map