# 仕様: 新規利用者向けRust/Tauri製品

## 概要
2026-11-15のユーザー指示で旧Node互換と本体内移行を撤回した（decisions D34）。TauriとNode排除は採用済み（D14）。比較時のsidecar設計は `reference/node-prototype/` とGit履歴に残るが、現在の製品設計ではない。

## 設計方針と対象
Rustの同じserver libraryを独立HTTPとTauriが使う。静的UIはrepo内web/から配信し、Nodeや旧Vue distを通常build/run/testの前提にしない。Rust公開型はnative型として設計し、旧JSのUTF16配列・optional/tag・API memberを固定しない。端末wireで必要な生byte/unitは機能として保持する。

新規設定store、秘密管理、端末model/datastream/Session、transport、hostserver、TN3270、VT、各frontendの結線と配布を段階実装する。旧形式の受付、自動判別、初回移行、暗黙コピー、TS提供用adapterは作らない。将来コンバータが必要なら製品と別に設計する。

## 依拠する事実
実装済みserverの責務は `crates/server/src/lib.rs::RunningServer` とassets snapshot、Tauriの寿命はdesktop mainにある。pure領域の現行仕様・変更根拠はnative-fresh-installのresearch/design/decisions/task-results。旧repo調査と資源比較は本work researchとdocs/referenceに残る当時の記録であり、新API維持の根拠ではない。

## 起動と寿命
ServerOptionsはweb_rootとport。信頼したローカル資産を起動時snapshotとして検証し、127.0.0.1へbindする。port0はOS割当てで、所有instanceのURLを使用する。Tauriは同じprocess内でserverを所有し、終了時に停止する。別processのhealthへ再接続するfallbackは置かない。

GUIの権限は必要最小限に限定する。外部URL、任意shell、秘密をUIへ公開しない。静的配信のpath検証と応答上限、所有listener/子の終了、取消/timeoutを検証する。OS syscall自体の強制中断は保証しない。

## 新規データと認可
新規設定の保存先・schema・鍵/暗号文・更新原子性をT7で設計する。平文秘密を保存・返却・記録しない。認証オフ/admin/userと所有・信頼設定の境界をserverで担保する。旧ファイルやstorageの検出・自動移行は行わない。

## プロトコルと画面
ACS原典を直読し、実機で確定できる事実は複数経路で確定する。情報保持の例外は測定根拠を残す。新native screen workで公開model/編集/datastream境界を設計し、旧screen-primitivesの117member/JS観測契約を再開しない。複数frontendは同じRust編集規則を使う。

## 検証とAC対応
AC1は機能一覧と各work、AC2/9は採用済み構成の資源測定、AC3/5はOS別の導入・起動・直接ホスト接続と終了、AC4は新規保存の原子性、AC6はnative印刷/保存/clipboard、AC7は新APIと各caller、AC8は認可3条件と秘密、AC10はRust共有編集、AC11はACS/実測の根拠で検証する。AC-I1〜5は実WebView/OS入力/IME/DBCS/focus/ダイアログを実操作で確認する。

空画面smoke、pure replay、DOM Selection/print CSSを、実端末/OS clipboard/紙出力の合格へ拡張しない。Windows必須、LinuxはWSL環境、Mac実機は無く未確認。性能値は採用を覆すゲートにしない。タスク別local commit後は、その都度GitHubへpushし、未完了の作業へ続ける（2026-11-29ユーザー指示）。
