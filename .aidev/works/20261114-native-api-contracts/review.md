# レビュー記録

## タスク点検ログ
- [should][conv:-] T1 round1 `metadata.mjs::isolateEnvironment`: Windows Path/windirの綴りを許可しないため削除される / 対応: case非依存の許可判定へ修正。合成環境で修正前の削除と修正後の保持/秘密変数削除を確認。Windows上の参照Node実行は未検証
- T1 round2: 独立点検0件。親の独立12profile matrix、MCP50/registrar26+24、manifest16/export51+94/HF34/HRC18/dispatch22/出所未解決0を確認。新規snapshotへ親も再採取しbyte一致。上書き/原版配下出力の拒否、採取失敗時の未出力、構文検査を確認
- T2 round1: 独立点検0件。client23/server26、275nodes/unsupported0、101witness（87受理/14拒否、minimal49は全受理）。親の独立virtual source10例と境界assert、snapshot再採取byte一致、既存surfaces観測不変を確認。実装者はimport破壊変異でinfra failureを受理例へ混ぜず中止することも検証。通常witnessは整形式Unicodeの宣言専用
