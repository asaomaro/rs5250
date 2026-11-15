# TN5250 wireのnative契約と数値資料

通常試験はnative Rust APIと独立wire/状態/安全目標を使い、Node・旧repo・ACSを起動しません。新規利用者向けで、旧Node API・旧JSON shapeへの互換は要求しません。[公開範囲と手順](../../docs/reference/tn5250-wire-compatibility.md)を参照してください。

```sh
cargo build -p ts5250-tn5250 --examples --offline --locked
cargo test -p ts5250-tn5250 --all-targets --offline --locked
```

probe不在はskip/passにしません。WindowsもWindows用成果物を同じtarget-dirへ事前buildします。

`corrections.json`のうちoption/frame/SB/NVT/device/ENV/auth/mode等の有用な独立数値・状態目標は通常試験で継続使用します。option3,070・frame265・SB256・NVT3,072等はvector件数で、cargo試験件数ではありません。現在のLinux/Windows各67試験の内訳は[fresh-install T3](../../.aidev/works/20261115-native-fresh-install/task-results.md)にあります。

固定名へのsuffix追加・retry option・LegacyCleartext・JS反射map/タグ/Promise観測点との全一致は撤去済みです。固定名は同じ申告を繰り返し、生成前getterはNone、can_retryはboolです。認証はNone/Substituteで、実USER/seed/ENV escape・opaque token・closed/stale・累積予算はnative機能として保持します。

旧`fixtures.json`、scope-overrides、旧型ENV追加資料とreference採取器は履歴です。旧6,428観測やscope別件数を現在の合格数・旧API維持の根拠にしません。また`corrections.json`全familyが現在の公開APIに対応するという意味でもありません。通常試験は現仕様に該当する目標を明示して選びます。

過去の出所とACS数値根拠は[旧wire work](../../.aidev/works/20261114-native-tn5250-wire/research.md)へ残します。host replayは同一受信chunkによるpure比較で、直接TCP・ログイン・完全Session・画面・UIの成功ではありません。実資格情報・実機本文・識別子はこの資料へ入れません。
