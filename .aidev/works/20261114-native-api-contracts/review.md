# レビュー記録

## タスク点検ログ
- [should][conv:-] T1 round1 `metadata.mjs::isolateEnvironment`: Windows Path/windirの綴りを許可しないため削除される / 対応: case非依存の許可判定へ修正。合成環境で修正前の削除と修正後の保持/秘密変数削除を確認。Windows上の参照Node実行は未検証
- T1 round2: 独立点検0件。親の独立12profile matrix、MCP50/registrar26+24、manifest16/export51+94/HF34/HRC18/dispatch22/出所未解決0を確認。新規snapshotへ親も再採取しbyte一致。上書き/原版配下出力の拒否、採取失敗時の未出力、構文検査を確認
- T2 round1: 独立点検0件。client23/server26、275nodes/unsupported0、101witness（87受理/14拒否、minimal49は全受理）。親の独立virtual source10例と境界assert、snapshot再採取byte一致、既存surfaces観測不変を確認。実装者はimport破壊変異でinfra failureを受理例へ混ぜず中止することも検証。通常witnessは整形式Unicodeの宣言専用
- T3 round1/2: 独立点検各0件。140実行例（bootstrap5/HTTP40/WS17/pure境界42/MCP6/HLLAPI30）、network0/guard69を確認。親のrole/strict/省略/cleanup/境界assert、Rust JSON読込、3JSON再採取byte一致。GUI未接続例を宣言に沿うchoiceIndex/fieldIdへ整え再採取して再点検した。MCP不正引数は例外と推測した親のassertを実際のisError resultへ訂正しSDK原典も直読（実装の観測は初めから正確）。実装者は捕捉されたTCP/listen/DNS/UDPの試行でも採取中止とguard復元を検証
- T4 round1: 独立静的点検0件（子のPATHではcargo未解決、親は絶対pathで実行）。親のserver lib1/integration15、fmt/clippy成功。compiled統合試験15件をPATH=/no-node-runtimeでも実行し成功。optional nullを不在と同一視する変異ではTypeChecker witness試験が失敗し、復旧後成功。試験専用モデルと初期5APIの照合であり全WS/全APIの本番互換ではない
- T5 round1: 独立点検0件。再採取手順、観測と宣言/実行互換の区別、後続担当、親T8のbaseline範囲を同期

## ラウンド1: 全体review
- 要件適合: coverage AC6/6、design6/6、tasks6/6、gap0。各ACの実装・試験をtest-resultと照合し充足
- 価値適合: 初期5APIから公開面全体へ追跡可能になり、未観測・後続担当と省略規則を残した。機能縮退や全互換の過大主張を避ける
- 正確性/保守性: 独立レビュー0件。主も採取/共通metadata/型reader/実HTTP比較の境界を確認。巨大JSONの再採取・整合試験を提供
- 規約適合: Nodeはreference限定、製品/通常試験から呼ばない。秘密・実機画面・IBM表現を追加せず、両OS検証とタスク別コミットを実施
- must0 / should0 / nit0。タスク点検で解消した指摘を再計上しない
- 差分が大きく観測と宣言の区別が必要なためwalkthrough.mdを作成

## 人間レビューと公開
未実施。ユーザー指示により中間push/PRはせずローカル履歴を保持。全体の残タスクへ継続する。
