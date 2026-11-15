# design 独立点検

## Round1
- [should][conv:-] design:32 Two glyphのTrailだけhiddenになる場合にleadが残る / 対応: 両桁ORのspan-aware公開walkerを全経路へ共通化
- [should][conv:-] design:52 Unicode欄のOnly/Pureでform整合が矛盾 / 対応: 非UnicodeとUnicodeでform許容を定義し、後者はUnicode Twoを要求

## Round2
CHECK ok / FINDINGS0。両shouldの解消と内部整合を確認。
