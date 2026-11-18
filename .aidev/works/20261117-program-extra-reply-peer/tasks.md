# タスク: Program余剰返信peer

## 実装方針

単一private test moduleの閉じた補正を1taskで行う。元のT2差分はstashのまま保持し、製品srcや通常peerを変更しない。新規の外部依存/原典調査/実ホスト操作は不要。

## 作業順序と依存関係

下の依存に従う。T1でkernel/adapter/独立合成oracleを同時に揃え、適切な両OS通常/Node無し・独立点検・strict・秘密scan/local commit/clean後に正式coding承認とtest/review/deliverへ進む。並行実装とsubtask分割は行わない。

## テスト方針

literal27byte frameを元に全prefix0..全長をEOF/reset/abort/broken pipe、chunk1/3/1024で供給する。ID/correlation全byte/宣言長19/16385/余剰1byte/非閉鎖errorとclock境界を独立期待値で拒否する。読取総量は宣言長+1以下。kernel semantic変異と復元後成功を確認する。

Linux/Windowsでclient examplesを事前buildしprogram_probe全契約を実行、同compiled binaryをNode無しPATHで実行する。hostserver full packageのdefault/client回帰・clippy/fmt/docとworkspace/examples/build後のaidev smokeは正式testへ含める。失敗をskip/passへ丸めない。実ホスト/Windows GUI/SQL属性の完了を補完しない。

## リスク / 留意点

- EOFだけに狭めずreset等の閉鎖を分類し、timeoutを閉鎖にしない
- 最後の要求byteが来ただけで成功にせず、その後の閉鎖まで観測する
- 既存correlation_mismatch/PossiblySent/close非試行/no_second_acceptを維持する
- 追跡記録はmetadataとsynthetic bytesのみ。T2のWindows失敗rawログはscratchで保持する

## タスク

- [x] T1: Extra専用の有界prefix/閉鎖observerと期限adapter、独立合成oracleを実装して検証する
      対象: crates/hostserver/tests/program_probe/fault_peer.rs::{readonly,closed}と同moduleの新helper/tests、同fault_tests.rsの既存stale/extra回帰（読取のみ） — design「対象範囲」「依拠する既存の事実」
      依存: なし
      AC: AC1, AC2, AC3
