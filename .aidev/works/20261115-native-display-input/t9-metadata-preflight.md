# T9数値metadata事前点検

独立agentが最初の5fixture（新規4/186行＋旧roundtrip12）を読取り限定で点検し実矛盾0。path/行数/hash、152行の19×2×2×2完全組合せ、Source例外4+2とinactive199→231欠落の区別が一致。opaque saved blobは無く、saveは件数だけ。原典再実行/実装/全設計承認の代替ではなく、taskcheck/doccheck件数へ加算しない。

その後rootがF107のboundary24行を第6fixtureとして追加し、Source同条件2fresh JVM一致を確認。最終taskcheckと数値再検算へ追加分を含める。

## 追加fixture確認（別コンテキスト）

8 fixtureの存在・件数・SHA一致。F108 mode1の4行は全段master=false、F109は4cases×130=520stepsでoverwrite142byte返信/insert末尾18が記録内整合。新規単発222行、連続4cases、旧12行は別計数。Source例外6行を通常parityから分離。opaque/実環境識別子混入なし、最大配列142byteは合成130文字SRQ返信。一次資料・実装・実行結果の再検証はこのmetadata点検へ含めていない
