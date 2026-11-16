# テスト結果: nativeホスト認証と共通pure codec

## 実行したもの

T6で実施した全検証を、正式test工程でACと照合した。実装HEAD 8b28050以後の変更は公開文書/規約/台帳のみであり、cb875b0までのcrates/Cargo manifests・lock/toolchain/web/scripts差分は0。合格済みの同じ実装に対する全テストを、件数を増やす目的で再実行しない。詳細はintegration-verification.md/jsonとT1–T5 verification receipt。

- 両OS: `cargo fmt --all --check`、`cargo build --workspace --offline --locked`、SCS/TN5250/hostserverの`cargo build ... --examples --offline --locked`、`cargo clippy --workspace --all-targets --offline --locked -- -D warnings` — 成功
- Linux: `cargo test --workspace --all-targets --offline --locked --jobs 2` — 474 passed / 0 failed / 0 ignored、49test binary
- Windows MSVC: 同じworkspace all-targets commandをWindows target-dirで実行 — 473 passed / 0 failed / 0 ignored、49test binary
- 各OSの同compiled testをNode無しPATHで再実行 — Linux474/Windows473、各49binary、失敗/ignored0。通常件数へ再加算しない
- hostserver package/examplesをnode/npm未解決PATHかつ空の別targetでfresh build — 両OSexit0。全workspaceのcold buildという主張ではない
- hostserver単独50test（blackbox8/example私有3を含む）は上のworkspace件数に含まれる。Source fixture行数やNode無し再実行も別test数へ足さない
- coding内の意味破損はT1:7/T2:12/T3:10/T4:16/T5:17＝62種類、最終各runtime failure/compile rejection0/元Rust source byte復元。blackbox対象はadapterを毎回再buildし、復元後の通常回帰も成功

`approve test`のpassedは両OSの通常実行474+473=947。これはOSごとの実行件数で、異なる947個の機能やSource入力を意味しない。ランナーのskip/ignoredは0。

## 受け入れ基準ごとの判定

- AC1: pass — wire/handshake public API、T1 Source59frameとT3 Source53入力（wire45一致/明示拒否8）、T4の4decoderからchecked header/LL-CP/typed要求・返答を検証。Service6/CloseService4を型で閉じ、新しいnative APIだけを公開。probeはverification専用
- AC2: pass — 原典の2JVM観測と独立計算の765/600/484/all-BMP単位等を通常native API/私有helperへ結線。765は357一致/170user拒否/210password拒否/28全trim拒否、600は168一致/300user拒否/30長さ拒否/102DES拒否。正規化後超過/未知level/UTF16/alias/trim/UTF8・saltを明示扱い
- AC3: pass — expected server/reply/correlation、RCとlocal error、known singleton/optional/unknown保持、raw date/CCSID/user/job、診断の全7field/count/順序/長さ、追加factorの閾値とsupport不明の拒否を検証。Source属性6はnative4成功/2拒否、診断2region4messageのrawを照合。欠落を0/成功へ補完しない
- AC4: pass — frame/parameter/diagnosticの予算、all cuts/LL/template/幅/末尾/overflow、schema全先行/duplicate・unknown・missing・null・整数型、64operation/16KDF/1MiB/64KiBと変異を検証。probeのlate malformed/17KDFではAPI callback0。全frame受信後のpure解析であり、TCP再構成/接続時間は対象外
- AC5: pass — fixed error、non-Clone/Serialize所有型、通常Debug/Display/iteratorとprobeの許可出力だけを照合。数値Debugやseedをreceiptへ足す変異も捕捉。Zeroizing/所有transfer/失敗Drop/限定clearと固定版依存の現物をroot確認。caller/serde・暗号依存内部/stack/OS全copy消去は保証しない
- AC6: pass — Linux/Windows別成果物のbuild/test/probe・Node無し再実行とpackage fresh build、通常fixture単一owner/provenance/hash、公開手順と後続clientの費用/責務/未確認を揃えた。実接続/認証/TLS/GUI/macをpure成功へ読み替えない

## 失敗の証跡

この正式testラウンドでは失敗は発生していない。coding中のcompile/lint・検証器条件の修正、当初の未捕捉と補正はdecisions D6/D8/D10/D13/D15/D17および各task receiptに残した。意図的な意味破損のruntime failureを正常実装の失敗件数へ混ぜない。

## 起動確認（smoke）

実装HEAD 8b28050をT6の専用Xvfb/X11/software rendering上で実行した。同じRust/製品assetsのままformal testで根拠を採用する。新probeはverification専用exampleで両OSのcompiled blackboxが実起動するため、製品起動を検査するsmokeCommandsのHTTP/Tauri/SCS 2commandは維持する（integration-verification.md）。

```
smoke: 20261116-native-hostserver-auth-core
$ python3 scripts/native-smoke.py
{"scenario": "standalone", "no_node_path": true, "http_contracts": true}
{"scenario": "signal-exit", "native_gui": true, "no_node_path": true}
{"scenario": "window-close", "native_gui": true, "no_node_path": true}
{"scenario": "early-exit", "native_gui": true, "no_node_path": true}
{"scenario": "missing-assets", "native_gui": true, "no_node_path": true}
$ /usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
{"ok":true,"cases":[{"ok":true,"kind":"main","steps":28,"fontCandidates":7},{"ok":true,"kind":"raw-paint","steps":22,"fontCandidates":7},{"ok":true,"kind":"width-mismatch","steps":13,"fontCandidates":7},{"ok":true,"kind":"reading-width","steps":22,"fontCandidates":7}]}
smoke: pass (exit 0, 2 本)
```

## 未検証の穴（skip / 環境不足）

- H0範囲内のランナーskip/ignoredは0。実socket/DNS/port mapper/host認証/TLS/seed entropy/再試行/業務操作は要件の対象外で、後続clientが確認する
- seed失敗template variantと日付/期限のhost上の意味、未知の将来service/auth方式は未確認/未対応のまま保持
- 別の端末入力workのWindows GUIはScreen-saver/error5で未完了。本workのpure/Windows CLI/過去のGUI成功から完了へ変えず、親移行T10も未完了のまま
- macOS/実IME/OS clipboard/紙・PDF出力/長時間運転/配布物等は本workの成功主張に含めない
- OOM全面回復や、依存/OS/processor/callerの全secret copy消去は保証しない
