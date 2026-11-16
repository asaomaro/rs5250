# Internal Rust anchors — native hostserver

2026-11-16、内部Rust現物のみの棚卸し。`requirements.md` は調査対象の索引として読み、下記の事実はRustの宣言・実装を確認した。原典／移行元／外部／秘密env／実機／Windowsにはアクセスせず、Cargo・fmt・試験・工程CLIは実行していない。この文書以外は編集していない。記載位置は作成時点のソース行。

## 1. Workspaceと所有境界

| 現物 | アンカー | 現在の意味 |
|---|---|---|
| Workspace members | `Cargo.toml:3` | base / ebcdic / scs / tn5250 / server / desktop の6crate。hostserver crateは未存在。tn3270/vtもこのworkspaceのmemberではない |
| base公開入口 | `crates/base/src/lib.rs:2` | csv/device_env/errors/evidence_fonts/identifier/log/sql/tcp_keepalive/widthを公開 |
| EBCDIC公開入口 | `crates/ebcdic/src/lib.rs:3` | catalog/katakanaと、codec・textの明示的公開関数／型。内部tablesは非公開 |
| SCS公開入口 | `crates/scs/src/lib.rs:3` | decoderは非公開moduleからScsDecoder/WarningSinkを公開。model/report_line/spool_htmlは公開module |
| TN公開入口 | `crates/tn5250/src/lib.rs:3` | wire/telnet/screen/datastreamのTN所有API。汎用に見えるbyte型もTN crateの型 |
| 依存の現状 | `crates/base/Cargo.toml:1`, `crates/ebcdic/Cargo.toml:1`, `crates/scs/Cargo.toml:8`, `crates/tn5250/Cargo.toml:8` | base/ebcdicに通常依存なし。SCSとTNは各々base/ebcdicへ直接依存。現TNはSCSへ依存していない |

hostserverとTNを同位にする要件上、TNの公開型であってもhostserverから直接利用できる共通基盤が既にある、とは扱わない。以下のTN資産は既存の処理／試験の参照アンカーであり、依存追加・再輸出・互換入口の提案ではない。

## 2. base: errors / logging / identifier / pure text / keepalive

| 公開資産 | 実装アンカー | 単位・エラー・注意 |
|---|---|---|
| `ErrorCode`, `As400Error` | `crates/base/src/errors.rs:9` (`error_codes!`), `:56` (`As400Error`), `:63` (`new`), `:71` (`with_cause`) | SqlError/CommandFailed/HostServerUnsupported/UnsupportedType等の語彙は存在。ホストservice固有の返答／SQL診断構造の実装ではない |
| エラーの出力 | `errors.rs:84` (`Display`), `:89` (`Error::source`) | Displayはmessageだけ、sourceは保持。**As400Errorはderive(Debug)でmessage/causeも出る**。任意の外部入力を安全に伏せるwrapperではない |
| socketの案内 | `errors.rs:131` (`describe_socket_error`), `:140` (`with_socket_hint`) | 既知codeの文字列案内。未知codeへ説明を発明しない。socket接続やOS error分類そのものではない |
| `LogContext`, `LogSink`, `Logger` | `crates/base/src/log.rs:16`, `:40`, `:76`; `:50` (`set_log_sink`), `:55` (`reset_log_sink`), `:81` (`child_log`) | contextはArcの不変BTreeMap<String,String>。sinkは任意・既定無し、出力先は利用者。callback/古いsinkのDropをlock外で実行。文字列の秘密自動除去は無い |
| identifier | `crates/base/src/identifier.rs:18` (`is_valid_identifier`), `:23` (`assert_identifier`) | Unicode trim→uppercase後ASCII英大文字/数字/`_$#@`、1..10 byte、先頭数字も可。assertのerrorは入力値とwhatを含む。任意のIFS path/SQL識別子一般の検証ではない |
| CSV | `crates/base/src/csv.rs:8` (`CsvParseResult`), `:14` (`parse_csv`) | 一括&str→header/rowsの所有String。BOM、引用、空行、物理行の処理あり。列数整合はcaller。明示的なbyte/行/列/Working上限やstreaming APIは無い |
| SQL分割 | `crates/base/src/sql.rs:6` (`SqlStatement`), `:32` (`split_sql_statements`) | trim済原文と元入力をsliceできるUTF-8 **byte_offset**。引用/コメント/複合文内semicolonを維持。一括Vecで、入力/文数上限は受け取らない。SQL実行・parameter marker型ではない |
| SQL要約 | `sql.rs:109` (`summarize_sql`), `:114` (`summarize_sql_with_limit`) | 既定30 Unicode scalar、ellipsis込み。要約はSQL内容を含むため秘密を消す処理ではない |
| 幅の純粋判定 | `crates/base/src/width.rs:185` (`is_full_width`), `:190` (`is_certain_wide_glyph`) | 表示上の2つの異なる判定。wire長／CCSID encoding長の代替ではない |
| keepalive | `crates/base/src/tcp_keepalive.rs:6` (`TcpKeepAliveOptions`), `:13` (`TcpKeepAliveArgs`), `:63` (`tcp_keep_alive_args`) | pure検証のみ。時間Option<f64>は有限整数・1000..32767000msかつ秒単位、回数1..127。既定60000ms/1000ms/10、enabled true。socketへの適用は実装されていない |

再利用可能な通常試験索引: `crates/base/tests/contracts.rs:9` errors、`:30` identifier、`:58` CSV、`:74`/`:100` SQL、`:130` scalar要約、`crates/base/tests/log_contracts.rs:195` sink/lifetime、`crates/base/tests/support_contracts.rs:65` socket案内・`:79` keepalive境界。存在を確認しただけで今回実行していない。

## 3. EBCDIC / CCSID / UTF16 / strictness

| 公開入口 | 現物アンカー | 契約 |
|---|---|---|
| `codec_for_ccsid` | `crates/ebcdic/src/codec.rs:78` | 37/273/290/1027 SBCS、930/939/1399 mixed。5026→930、931/5035→939へcanonical化。不明はCodecError |
| `pure_dbcs_codec_for_ccsid` / `is_pure_dbcs_ccsid` | `codec.rs:101`, `:118` | 300/16684のみ。mixed factoryと別。1399 DBCS表と300差分を内部で所有 |
| 低位codec | `codec.rs:147` (`impl Codec`), `:159` (`decode_byte`), `:167` (`decode_dbcs_pair`), `:188` (`encode_dbcs_char`) | SBCS/pairの数値はu32 scalar。pairはBEのu16。SBCS codecのpair decodeはNone、未知DBCS pairはSome(FFFD)。pureのdecode_byteはFFFD |
| 一括decode | `codec.rs:205` (`decode`) | 入力byte→Vec<u16>、補助scalarは2units。不完全末尾pairはFFFD。mixed SO/SIはcall内state、pair後半SO/SIはdata。pureはSO/SIもdata。**chunk間stateの保持APIは無い** |
| 一括encode | `codec.rs:253` (`encode`), `:10` (`Encoded`) | UTF16 slice→bytes+置換scalar数。孤立unitも一置換として数える。SBCS/mixed未対応は3F、pureはFEFE。mixedは必要SO/SIを生成し最後に閉じる。Errでstrict拒否するAPIではない |
| codec error | `codec.rs:16` (`CodecErrorKind`), `:24` (`CodecError`) | UnsupportedCcsid / UnsupportedPureDbcsCcsid / InvalidText。保持はkind+ccsidのみ |
| catalog | `crates/ebcdic/src/catalog.rs:5` (`LineEnding`), `:17` (`TEXT_CCSIDS`), `:91` (`ccsid_label`) | 候補表示の集合で、実decode/encode可能集合全体ではない。codec表を参照しないmodule |
| native text | `crates/ebcdic/src/text.rs:17` (`can_decode_ccsid`), `:27` (`can_encode_ccsid`), `:49` (`decode_ccsid_text`), `:112` (`encode_ccsid_text`) | String入口は819、text表、1208、UTF16、IBM932/943、既存EBCDICを処理。pure300/16684はこのtext factoryの対応集合ではない |
| Unicode text | `text.rs:32` (`utf16_little_endian`), `:49` | 1200/13488/17584はBE、1202/13490はLE。合致する先頭BOM除去、byte順の自動判別なし。UTF8/UTF16/MBCS不正はInvalidText。EBCDIC decodeは低位のFFFD置換を引き継ぐ |
| 改行 | `text.rs:196` (`normalize_nel`), `:112` | EBCDIC decodeのみ、NELがLFより多い時NEL→LFとnewline=Nelを返す。encodeのEBCDIC経路は指定Nel時LF→NEL。wire上の固定長dataを保持する低位codecとは別契約 |

低位codec/text APIにはcaller指定予算、count-only/exact-emission入口、strict roundtrip判定の共通公開APIはない。`Encoded.substituted == 0`だけから全ての元scalarとの往復一致を推測しない。UTF16 units、Unicode scalar数、encoded byte数は別単位。`Encoded`と`CcsidText`はderive(Debug)で本文を出すので、秘密ownerの診断へそのまま含められる型ではない。

内部tablesは `crates/ebcdic/src/tables.rs:5` (`Mapping`), `:35` (`SbcsTable`), `:51` (`DbcsTable`), `:121` (`text_table`), `:146` (`mbcs_table`)。いずれもcrate内限定で、他crateが直接表を借用する公開入口はない。表の出所の索引は `crates/ebcdic/src/data/metadata.json` / `metadata-mbcs.json`、通知は`crates/ebcdic/Cargo.toml:7`のApache-2.0 AND Unicode-3.0。この調査では外部ライセンス原文の確認はしていない。

通常試験索引: `crates/ebcdic/tests/contracts.rs:44` factories、`:106` 全DBCS pair/独立encode、`:167` supplementary、`:203` shifts/不完全pair、`:236` substitution、`:284` catalog、`:347` UTF/BOM、`:400` NEL、`:428` 932/943差。

## 4. SCS: spool本文の後段処理

`crates/scs/src/decoder.rs:12` ScsDecoderはCodec、pair codec、SPCC、ScsLimits、任意warning sinkを所有。`:21` new / `:25` with_limits / `:43` set_warning_sink / `:47` decode。decodeは**全job一括**、chunk連結とjob境界はcaller。新jobごとに予算/一時stateを作り、SPCCのみjob間に残る（`:51` start_job）。warning callbackのpanicをcatchする契約ではない。

出力は `crates/scs/src/model.rs:7` LogicalPage（rows/cols u32、String本文、raw/shift/decor/paint任意）。`:91` PaintGlyphはchar scalarと物理座標/幅/倍率を分ける。これはspool一覧／属性／本文取得プロトコルではなく、取得済SCS→論理ページの入口。

`model.rs:162` Resource / `:173` ScsError / `:205` ScsLimits。既定（`:215`）はinput64MiB、pages4096、materialized cells4194304、recorded glyphs1048576、decor records1048576、row slots262144、output text16MiB、HTML32MiB。内部 `crates/scs/src/budget.rs:8` Budgetはcrate内限定でhostserver向け共通ledgerではない。

HTMLは `crates/scs/src/spool_html.rs:68` render_spool_html / `:76` render_spool_html_with_limits。pagesをborrowしUTF8 HTML Stringを返す。外部資産/時計/JSなし。meta/styleは`:10` SpoolHtmlMeta / `:30` SpoolHtmlStyle。`:41` Writer::pushがHTML byte増分を先検査、`:47` escがescape展開長を先検査、`:225` preflightが入力model検査。本文/HTML/メタデータは実データを含む所有値で、secret-redacted receiptではない。

試験索引: `crates/scs/tests/decoder_contracts.rs:154` 累積予算、`:291` warning失敗/SPCC寿命、`:330` scalar/raw、`html_contracts.rs:168` UTF8/escape上限、`:279` 不正raw shape、`report_contracts.rs:4` scalar単位。

## 5. TNにある汎用的外観の資産と利用不可境界

| 資産 | アンカー | hostserverへの境界 |
|---|---|---|
| `ByteReader` | `crates/tn5250/src/protocol/bytes.rs:14`, `:51` u8 / `:61` u16 / `:66` bytes | borrow reader、BE16、範囲失敗時offset不変。u32/u64/LEの公開readerは無い。WireError/base診断Stringを構成するTN所有実装 |
| `ByteWriter` | `protocol/bytes.rs:92`, `:107` with_limit / `:114` ensure | 論理byte上限、既定65535、u8/u16BE/bytesは全幅preflight。allocator capacity上限やservice frame lengthの契約ではない |
| `Bytes`, `Utf16` | `crates/tn5250/src/model.rs:7`, `:11` | BytesはVec move/borrow/into_vec、Debugはlenのみ。Utf16は孤立unitを保持するVec<u16> alias。いずれもTN所有 |
| `WireLimits`, `Budget` | `crates/tn5250/src/limits.rs:8`, `:94` | zero有効、checked add/product、charge_allは全資源成功後commit。資源集合はtelnet/NEW-ENVIRON/NVT等TN固有（`model.rs:57`）。hostserverへ直接共用する依存は不可 |
| GDS | `crates/tn5250/src/protocol/gds.rs:105` parse_record_core / `:142` parse_record / `:168` build_record | coreはcrate内noalloc分類、公開parseはWireError診断、borrowed ParsedRecord。**5250 GDS**の型/長さ/flagsの真実で、hostserver共通frameとの同一性は未調査 |
| Display ledger | `crates/tn5250/src/datastream/limits.rs:7` DisplayLimits / `:97` Ledger | limitsは公開、Ledgerは`pub(super)`。Working/Retained/Reply/Commands等はdisplay owner固有。screen Budget (`crates/tn5250/src/screen/limits.rs:83`) もScreenResourceに結合。generic resource ownerはbaseに無い |
| Telnet認証境界 | `crates/tn5250/src/telnet/engine.rs:33` WireEvent::AuthRequest / `:202` complete_auth、`crates/tn5250/src/model.rs:149` AuthOutcome | seed/substituteの受渡しだけ。秘密計算を実装していない。AuthTokenはconnection/generation照合。hostserver signonの実装ではない |
| 認証設定 | `crates/tn5250/src/telnet/options.rs:13` AuthMode / `:150` PreparedOptions | None/Substituteのみ、PreparedOptionsはpasswordを保持しない。新しいcredentials汎用ownerではない |

TN通常試験の参照索引は `crates/tn5250/tests/protocol_contracts.rs`（reader/writer/GDS）、`engine_safety.rs`（bounded/state）、`wire_probe_contracts.rs`（compiled JSON boundary）。実行済みという主張はしない。

## 6. 現在存在しない／まだ特定していない境界

- 上記workspaceのRust source/manifestsを検索した範囲に、hostserver service dispatcher/client、port mapper、signon暗号、SQL statement/結果/marker/decimal/LOB、program/service-program/PCML、IFS/DTAQ/QGY/DDMの公開ownerはない。baseのエラー名やSQL分割器は実装済serviceの証拠ではない。
- base/ebcdic/scs/tn5250にTCP client／TLS client／証明書検証／keepalive実socket適用のownerはない。serverのtokio/axumはHTTPアプリ側依存（`crates/server/Cargo.toml:9`）、desktopはTauri→server依存（`crates/desktop/Cargo.toml:10`）。これらをhostserverのclient transport実装済みとは扱わない。
- Rust src/manifestsの暗号関連検索ではTN example/test用sha2使用とdev-dependency（`crates/tn5250/Cargo.toml:14`）を確認した。通常libraryのDES/SHA/HMAC/password-substitute計算ownerは見つからない。Cargo.lock中の推移依存の存在を提供APIの根拠にはしていない。
- 共通の可変長応答ledger、service response continuation/cancel、deadline、部分副作用結果、streaming LOB、精度保存decimal、host date/time値のownerは未存在。必要な型・wire手順・数値上限はrootの原典research/design待ちであり、本棚卸しから推測しない。
- strict encoding/DBCS streaming/unit長と各serviceの採用規則、暗号入力/出力の単位、SCS job境界と取得本文の対応、transport依存選択は未確定。既存ownerの位置は上記で示したが、新API/共有化の設計判断はこの文書では行っていない。

追加内部探索は既存所有元の実物確認に限定。原典・プロトコル上の支持主張、旧TS API互換／再輸出の提案、実装変更は無し。
