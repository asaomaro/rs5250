# 調査 — VT端末のRust移植

## 調査の問い

配布ACSのVTの範囲、TelnetとIBM iの実際の開始、単体の文字変換と端末制御の境界、画面・入力の提供機能と、ネイティブで検証できる範囲を確定する。

## F1。ACSの提供物と比較元

移行元の調査時点は `c4b69ea4`。配布ACSの `ECLSession::loadPS` はVTの接続種別3に対して `com.ibm.eNetwork.ECL.vt.PSVT`、双方向用とタイ語用の派生型を選ぶ。配布bundleのプラグイン内jarにそのVTプレゼンテーション空間は見つからなかった。同梱jarのクラスロードを2回試し、対照の3270は成功、VTは不在を確認した。共通 `Telnet::process_SB` と `Process_SB_TERMINAL_TYPE_SEND` は実ファイルを確認した。既知オプションの分岐、固定端末型の申告、IACの区切りが存在する。3270の `NVT3270` はIBM 3270セッションの状態を持つため、単独VTの画面動作を確認する資料にはできない。単独VTの比較元として移行元の公開入口、Digitalの端末資料、xtermの制御列と独立した端末を用いる。 [ACS調査の確認結果](verification/reference-observations.json) [Digital VT220 Programmer Reference Manual](https://www.zx.net.nz/computers/dec/vt220/doc/ek-vt220-rm-001.pdf) [XTerm Control Sequences](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html)

## F2。Telnetと接続

移行元 `packages/vt/src/telnet/telnet.ts` の `receive`、`negotiate`、`subnegotiate` は方向別の合意、相手のECHO/SGA、BINARY、TTYPE、NAWS、TSPEED、NEW-ENVIRONとIACを処理する。TTYPEは候補末尾を繰り返し、NAWSは列・行を受諾直後と変更時に申告する。旧実装は受信途中のSBを上限なしに残し、申告値を要求外でも送る。RFC 1091では末尾の同名を二度返して候補の終端を示す。NAWSの0xffはSB内でもエスケープする。IBM iの申告には `crates/base/src/device_env.rs` の対応表を使える。 [RFC 854](https://www.rfc-editor.org/info/rfc854/) [RFC 1091](https://datatracker.ietf.org/doc/html/rfc1091) [RFC 1073](https://www.rfc-editor.org/info/rfc1073/) [RFC 1572](https://datatracker.ietf.org/doc/html/rfc1572) [IBM RFC 4777](https://datatracker.ietf.org/doc/html/rfc4777)

Linuxの独立Pythonソケットから平文で新規接続を2組、各2回実行し、固定のVT220、CCSID 37に対応する環境、相手のECHO/SGA、ANSIの初期画面と固定ラベルを確認した。2組目は受信側・送信側のBINARY要求も数え、いずれも無かった。各回ともアプリケーションの入力を送る前にローカルで終了した。移行元の `.aidev/works/20260821-vt-terminal-core/research.md` ではVT220の端末タイプ要求は1回、未知のxtermは次候補を要求した。IBM i向けペーシングは、元の実機で一括入力すると欄移動に失敗したことに由来する。現行 `VtSession::writeDelay` の既定は20msで、1バイトの呼出しはキューを迂回する。これらは条件付きの当時値であり、新規Rustの実機入力は未確認。NEW-ENVIRONは汎用Telnetにも存在するため、要求だけで相手の種別を確定できない。 [実機観測](verification/reference-observations.json) [RFC 1572](https://datatracker.ietf.org/doc/html/rfc1572)

`packages/vt/README.md`、移行元 `.aidev/backlog/hostserver.md` と `.aidev/works/20260822-printer-idle-keepalive` には30分の旧反復でVTだけが7回中6回切れ、TCP keepaliveとTelnet NOPで改善しなかった記録がある。新規の長時間比較はT6で残す。 `crates/base/src/native_dns.rs` は期限付き名前解決と有界な結果、`crates/tn3270/src/client/{config,io}.rs` は検証付きTCP/TLSと送信取消・期限の動作例を持つ。VTのセッション所有は別で、通信クレートを相互依存させる必要はない。

## F3。符号化と独立した端末パーサ

移行元 `packages/vt/src/text/codec.ts` はUTF-8、Shift_JIS、EUC-JPの双方向と、単体ISO-2022-JPの受信を公開する。変換不能文字を疑問符へ置換し、置換した文字を追跡する。EUC-JPの逆引きはJIS X 0212の3バイトも列挙する。Linuxの `encoding_rs` 0.8.44で4種の独立した復号を全分割点で確認した。JIS X 0212は同ライブラリの標準EUC-JPエンコーダーの対象外で、デコーダーから長さ3の逆引きを構築できる。ISO-2022-JPのESCと端末のESCは同じバイトを使うため、往復する端末の設定と独立デコーダーの入口を区別する必要がある。 [WHATWG Encoding](https://encoding.spec.whatwg.org/) [合成の結果](verification/reference-observations.json)

固定したencoding_rsのShift_JISとEUC-JPで全Unicodeスカラーを符号化し、成功値の復号結果を照合する検査を各2回行った。Shift_JISで7,521件、EUC-JPで7,520件の成功値を確認した。往復値が異なったのは両方でU+00A5・U+203E・U+2212の3文字。新しい送信入口では元の文字に再現できるJIS X 0212があれば使用し、他は疑問符と置換数で通知する。EUC-JPの合成 `8f a2 c2` はiconvとRustの別経路でともにU+00A1だった。 全バイト候補から厳密に1文字へ復号できる値を起点にする別検査を各2回行った。Shift_JISの9,398文字のうち標準エンコーダーの逆写像に欠けた1,880文字はU+E000〜U+E757の外字だった。EUC-JPの13,303文字のうち欠けた5,786文字はJIS X 0212の3バイトだった。標準のShift_JISが別バイトを選んでも同じ文字へ復号する値は373件。 [符号化の検証](verification/codec-t2.json)

移行元 `packages/vt/src/protocol/parser.ts` はデコードの前にC0、ESC、CSI、OSC、DCS、SOS/PM/APCを識別する。C1は明示設定で既定無効。CAN/SUBやSTで終了できる。文字列は8,192バイトを上限とする一方、パラメータと中間バイトは累積する。CSIのコロン付きSGRは入れ子のパラメータとして渡す。古い生データの切れ目や誤りの経路は `test/parser.test.ts` と `test/codec.test.ts` にある。 [Digital VT220 Programmer Reference Manual](https://www.zx.net.nz/computers/dec/vt220/doc/ek-vt220-rm-001.pdf) [XTerm Control Sequences](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html)

## F4。画面と入力の機能表

| 範囲 | 移行元の境界と試験 |
|---|---|
| 純粋画面 | `screen/buffer.ts` の遅延折り返し、幅2の対、直前への結合文字、カーソルと余白、挿入・削除・消去、リサイズ、主画面だけの履歴。既定1,000行、延べ行数も公開 |
| 基本制御 | `screen/terminal.ts` の C0、ESC、CUP/HVP、CUU/CUD/CUF/CUB、CNL/CPL、CHA/HPA/VPA、CHT/CBT/TBC、ED/EL/ECH、ICH/IL/DL/DCH、SU/SD、DECSTBM、RIS/DECSTR、DSR/CPR、DA1/DA2、DECALN、G0/G1 |
| 属性 | `screen/sgr.ts` の既定・16色・256色・RGB、太字・淡色・斜体・下線・点滅・反転・隠蔽・取り消し線、個別解除。BCEは消去時の意味を持つ背景のみ |
| モード | DEC 1/3/5/6/7/25、47/1047/1048/1049、1000/1002/1003/1006、2004、ANSI 4/20、キーパッドのESC =/>。DECCOLMは申告と消去を行い、実寸法は利用側の変更を待つ。OSC 0/2でタイトル、BELで通知。未対応制御は画面外の操作を起こさず消費 |
| 送信 | `input/keys.ts` のEnter/Tab/Backspace/Escape、矢印、Home/End、ページ操作、Insert/Delete、F1〜F20、数値とアプリケーションキーパッド、制御と修飾、bracketed paste、X10/SGRマウスと範囲、行列更新 |
| 記録 | `trace/{trace,replay}.ts` の明示的な双方向記録・再生。本製品の記録は有界な新規契約とし、日常のログに混ぜない |

本環境のtmux 3.4で新規セッションを2回起こし、SGRの前景色と1049による2画面の切替、元画面の復帰を捕捉した。移行元のLinux PTY記録にはvi、less、bashの制御とNAWSで設定した寸法がある。元の実機画面とトレースはリポジトリへ複写しない。 [tmux合成確認](verification/reference-observations.json) [Digital VT220の制御](https://www.zx.net.nz/computers/dec/vt220/doc/vt220-rm/chapter4.html) [XTerm Control Sequences](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html)

## 実装アンカーと残る実測

- 移行元のTelnet、文字変換、パーサ、画面、入力、セッション、トレースはF2〜F4のファイル。移植先は `crates/vt`。共通の `base::device_env`、`base::width`、任意の `base::native_dns` を利用できる。
- 指定実機に新規バイナリで接続する試験は実装後に実施する。今回の観測はLinuxの独立検査まで。ログイン、本番の画面やマウス、TLS実機、OS IME、長時間の定量比較は未確認。

### F4補測。物理桁、余白と端末属性

合成対向のtmux 3.4を新規に起動し、G0とG1の罫線1文字とASCII 1文字が2桁進むこと、3〜6行の余白の内側からのCUUとCUDが各境界に止まること、余白の外側から外へ動く場合は画面縁で止まることを各2回確認した。同じ行または逆転した余白指定は既存余白を保ち、画面を超える下端は最下行へ揃った。VTE 0.76でCJK曖昧幅を2にした場合は同じDEC罫線3文字が6桁となった。採用する動作はDECが固定桁の文字へ置換する契約とtmux観測に従う。通常入力のUnicode幅には既存の日本語幅規則を適用する。 [DEC VT220 Technical Manual](https://zx.net.nz/computers/dec/vt220/doc/ek-vt220-tm-001.pdf) [DEC Special Graphicsの1桁の例](https://www.zx.net.nz/mirror/h30266.www3.hp.com/odl/i64os/opsys/vmsos84/6020/6020pro_034.html) [VT220 §4.7と§4.17](https://www.zx.net.nz/computers/dec/vt220/doc/vt220-rm/chapter4.html)

DA1はサービスクラス2とANSI色、DA2はVT220を返す。実際の寸法切替は所有側のリサイズに従うため、申告はANSI色に限定する。 [XTerm Device Attributes](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html) [xtermの上下余白の範囲処理](https://github.com/ThomasDickey/xterm-snapshots/blob/master/charproc.c#L1255)
