# タスク: 新規利用者向けnative仕様

## 実装方針
design/architectureに従いcrate単位に旧表現とconsumerを同時変更する。単一work、subtask無し、直列taskごと独立点検・必要検証・local commit成功後に進む。

## 作業順序と依存関係
下の依存に従う。共有Cargo.lockと横断docsはrootが管理する。SCS coreとGUI fixtureは同一変更として検証し、旧glyphを取り除く途中状態を完成扱いにしない。

## リスク / 留意点
ACS正典のbyte/unit/auth/特殊装置名、SCS history/罫線/読みを維持する。旧Node結果に機械的に合わせない。新規設定store/UI/APIの本実装は後続。実機/秘密/旧repoはroot専管、GUIは直列。未確認領域を緑の代替指標で埋めない。

## テスト方針
各taskはnative直接期待と境界/失敗原子性、関連consumer build/test。最終で両OS workspace build/all-targets tests、fmt/clippy、compiled Nodeなし、launcher/SCS native/helperを検証。原版API型/JS癖を固定する試験は除き、実byte/印字に必要なcorpusのみ意味を明示して再利用する。最終cross独立点検とtest/review/deliverを経る。

## タスク
- [x] T1: baseのSQL・ログ・診断・空白をnative APIへ整理し通常試験を置換する
      対象: `crates/base/src/{sql,log,errors,identifier,whitespace}.rs`, `lib.rs`, `tests/`, `crates/scs/src/{text,decoder}.rs`のwhitespace呼出のみ / 根拠: research A1, base-wire-audit; coding D4
      依存: なし
      AC: AC2, AC4, AC5
- [x] T2: 819とIBM932/943をnative変換へ直しJS文字列依存・旧生成条件を除去する
      対象: `crates/ebcdic/src/{text,tables,codec,catalog}.rs`, `data/metadata.json`, Cargo manifest/lock, `scripts/generate-ebcdic-tables.py`, `tests/contracts.rs`, Unicode notice / 根拠: research A2 F4–F7
      依存: T1
      AC: AC2, AC4, AC5
- [x] T3: TNの旧retry/平文拡張/JS表記/観測adapterを除きnative wire試験へ更新する
      対象: `crates/tn5250/src/telnet/{device_name,environment,options,engine,startup}.rs`, `text.rs`, `protocol/{bytes,constants,gds}.rs`（constantsは比較map、gdsは説明のみ）, examples/tests, Cargo manifest/lock / 根拠: research A3, base-wire-audit
      依存: T2
      AC: AC2, AC4, AC5
- [x] T4: SCS旧glyph二重表現を撤去し全consumer・通常試験・両OS GUI資産を同期する
      対象: `crates/scs/src/{model,decoder,report_line,spool_html,text}.rs`, `lib.rs`, assets/examples/tests, `scripts/scs-html-native*`, Cargo manifest/lock / 根拠: research A4, scs-audit
      依存: T3
      AC: AC2, AC3, AC4, AC5
- [x] T5: 旧screen/API互換専用資産を撤去し親計画・規約・利用文書を新規ユーザー方針へ同期する
      対象: `crates/server/src/{lib.rs::handle,assets.rs}`, `crates/server/tests/{server.rs,support/ws_contract.rs}`, `crates/desktop/src/main.rs`の起動probe, `scripts/{native-smoke.py,windows-smoke.ps1,windows-smoke-checks.ps1}`, `scripts/scs-html-native.ps1`の旧Vue marker追記のみ（D14）, 新規`web/`静的assets, `contracts/tn5250-screen`, `reference/tn5250-screen-oracle`, `AGENTS.md`, `README.md`, `docs/reference/`, `.aidev/works/20261114-rust-webview-migration/{requirements,design,architecture,tasks,decisions}.md` と旧work decisions / 根拠: research A5/D1
      依存: T4
      AC: AC1, AC4, AC5
- [x] T6: 両OS全体・compiled Nodeなし・native回帰を検証し新native screen設計への引継ぎを確定する
      対象: workspace全体/tests/examples, `scripts/native-smoke.py`, SCS native wrappers/helper, 本work検証記録/公開手順と親T10後続計画 / 根拠: research A1–A5, architecture処理フロー
      依存: T5
      AC: AC1, AC2, AC3, AC4, AC5, AC6
