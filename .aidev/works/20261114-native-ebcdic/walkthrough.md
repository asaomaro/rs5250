# レビューガイド: EBCDICのRust移植

## 問題と結果
後続の端末/SCS/ホストサービスへ、同じ変換表と原版の置換・入力境界をNodeなしで提供する。原版の303補助文字切詰めはACSの2経路とUnicode表を照合して修正し、旧出力も契約へ保持した。

## 読む順序
1. requirements/designと `docs/reference/ebcdic-compatibility.md` で対応集合・未確認を確認する
2. `reference/ebcdic-oracle/generate.mjs` は旧版pure関数/公開表の観測、`scripts/generate-ebcdic-tables.py` は独立UCM解析と明示819snapshotの検証を行う。通常build/testはどちらも起動しない
3. `src/data/metadata.json` が26binの形式・出所・hash、skipped25、819の入力hash/runtimeを示す。UCM decode/encodeは独立したflag、OEM/819はfirst-byte逆表
4. `tables.rs` がLEの固定recordを読む。`codec.rs` はSBCS/Mixed/Pureの状態と300の局所補正、`katakana.rs` / `catalog.rs` は表示と候補を担当する
5. `text.rs` はUTF16生unit・UTF8 USV化・fatal/BOM・NEL・ShiftJIS D6補正を担当する。`tests/contracts.rs` の15試験が保存済み実結果と明示した303差分を比較する

## 主な判断
- 完全なcode pointとUTF16 unitを分ける。SBCS encodeはunit、混在/純DBCS encodeは有効な対をまとめる。孤立unitは原版の置換判定を維持する
- 300の5/10差分はlookup前の局所補正にし、1399/16684の共有元を変えない
- 819の環境依存結果を固定し、ShiftJISは原版ICUとの差を全pair実測で補正する。library候補の標準準拠だけを互換の根拠にしない
- 補助文字303はACS JIS2004有効の2経路で完全CPに一致。raw converterの不正shift処理や設定の違いを端末全体へ拡張しない

## 検証と残り
Linux39/Windows38、各OS native smoke5とWindows helper成功。NodeなしPATHのcompiled ebcdic15も成功。変異検証と一次資料の記録はtest-result/research/acs-evidenceを参照する。

原版未対応25合成行、実端末/全ACS設定、macOS、TS提供形態、base残り/SCS、フロントエンドNode排除、配布は残る。親T9-2は完了、T9全体は未完了。人間レビュー/中間push/PRは実施していない。
