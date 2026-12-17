# レビュー記録: 20261217-native-macos-ci

## 独立最終レビュー（サブエージェント `3d36ce95-fa1d-4de2-b275-227968ee23f4`）
- 対象差分: `main..HEAD`（`00cd0a8..3aab246`）および `.aidev/works/20261217-native-macos-ci/*`
- 判定: **CHECK: ok / FINDINGS: 0**（must: 0, should: 0, nit: 2）

### 確認項目
1. **AC1〜AC3 網羅性**:
   - `scripts/package-linux.py`: `verify_sha256()` が POSIX `sh` 準拠で `sha256sum` → `shasum -a 256` フォールバック・双方不在時 fail-closed であることを確認。
   - `scripts/macos-ci-smoke.py`: Python 3 標準ライブラリのみで v1/v2 パッケージ生成・新規導入・Node 無し起動・Vue `ui/dist` 配信・合成 5250 接続/入力/切断・v2 更新データ保全・改ざん拒否・削除データ保全を一貫検証していることを確認。
   - `docs/reference/macos-distribution.md`: macOS arm64 CI 対象範囲と対象外・未検証範囲（GUI WebView、OS IME、OS 印刷、Apple 公証/`.dmg`、`x86_64`、IBM i 実機）の明記を確認。
   - `.github/workflows/macos-ci.yml`: `permissions: contents: read`、Rust `1.100.0`・Bun `1.4.5` 固定、Node 無し Vue ビルド/テスト、`ts5250-server`/`ts5250-desktop` ビルド、静的配信/symlink 拒否試験、`macos-ci-smoke.py` 実行を確認。
2. **セキュリティ境界（`crates/server/src/assets.rs`）**:
   - `is_macos_system_root_symlink` は `#[cfg(target_os = "macos")]` のみで `/var -> private/var`・`/tmp -> private/tmp`・`/etc -> private/etc` を `fs::read_link` 完全一致照合する場合に限定。Linux/Windows は無条件 `false`。`root` 自体および内部・ユーザー作成 symlink の拒否維持を確認。
3. **証跡の真正性と秘密管理**:
   - `gh run view 50171263579` で Job `154729325631`（commit `d055e8c2a69ba0f3a5517ab7d7930ce8d9a92140`、`conclusion: success`、6m27s）の実在と一致、および秘密・実機識別子の非漏洩を確認。
4. **AC4 台帳更新の妥当性**:
   - `T14.macos` 受入加点・`T5.macos-scope` の `remaining`（`unverified`）維持が利用者決定 B と整合し、過大主張がないことを確認。

### 参考メモ（nit・差し戻し不要）
- `scripts/macos-ci-smoke.py:179`: 将来の Python 3.14 以降では `tf.extractall(dest, filter="data")` の明示を検討可能。
- `.github/workflows/macos-ci.yml:7`: `on.push.branches` の作業ブランチ名はマージ後不要なら整理可能。
