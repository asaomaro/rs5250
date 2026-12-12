# Decisions — `20261212-native-save-dialog-linux`

- **D1（実 OS GTK3 ダイアログ直接利用）**: Linux `ts5250-desktop` は `Cargo.lock` 導入済みの `gtk 0.18` を使って `gtk::FileChooserDialog` (`Save`) を直接表示し、テスト専用バイパスを持たない。
- **D2（既存ファイル非破壊の書込み可能性検査）**: 書込み不可の保存先では WebKitGTK に渡す前に `OpenOptions::new().write(true)`（`truncate(false)`）または親ディレクトリの一時作成検査で拒否し、既存ファイルを 1 バイトも変更せず固定日本語メッセージを通知する。
- **D3（`blob:` オリジン検証）**: `blob:` URL は内部 URL をパースして `userinfo` 禁止かつ所有サーバーと同一オリジンのみを許可する。
- **D4（非漏洩と全経路フォーカス復帰）**: 保存成功・取消・失敗のすべての WebView 通知と stdout ログから実パス・ホスト名・秘密を排除し、GTK ウィンドウ＋WebView＋入力要素へのフォーカス復帰を統一ヘルパーで行う。
