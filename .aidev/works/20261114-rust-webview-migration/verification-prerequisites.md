# T5以降の検証前提: 2026-11-14確認

## 確認した環境
- この実行環境はLinux x86_64。DISPLAYとWAYLAND_DISPLAYが設定されていることを、値を表示せず確認した
- pkg-configによるWebKitGTKは2.52.6、GTKは3.24.41。native Rust/Tauriの起動検証は先行workで実施済み
- fcitx5は実行可能。WebKitWebDriverとxdotoolはPATH上に無い。ツールの有無だけでOS IME・印刷・保存の検証結果を決めない
- Windows/macOSのnative検証環境は未確認。このLinux環境にwine/pwsh/xcrunは見つからない。これを外部の実機・CIの不存在へ一般化しない
- `/workspaces/ts5250/.env.verify` と `/workspaces/ts5250-rust/.env.verify` は存在しない。移行元の `.env.verify.example` は存在し、その識別子項目と用途を開いて確認した。秘密の `.env` は読んでいない
- ACS配布物の参照先とfingerprintは `docs/reference/acs-reference.json`。ACS原典が無いことを前提不足の理由にしない

## ユーザーへ確認したこと
1. 必須OS・CPUの確定と、Windows/macOSを含める場合の検証環境・利用方法。出所はrequirementsの「未確定事項」およびAC3/AC6/AC-I5、tasks T5
2. 実機検証用 `.env.verify` の所在、またはひな形に基づく準備。接続先や装置名を推測せず、AGENTSの実機検証規約に従うため。値や秘密を追跡資料へ転記しない

## 進捗の扱い
T5の前提確認を行ったが、OS別の実操作・印刷・保存の合格とは扱わない。T5および移行全体のcoding/test/review/deliverは未完了。今回は前提確認と継続運用の記録だけをローカルコミットし、pushしない。

## ユーザー回答後の更新
- Windowsは必須。ユーザーがWSL環境であること、macOS実機が無いことを明示した。OS releaseのWSL2表記とWindows PowerShellの実行成功で確認した
- WSLからWindows側のプロジェクトと既存Vue distに到達できる。WindowsのAMD64、MSVCの導入、WebView2の導入を実際に確認した。続いてWindows用Rustを検証用領域へ準備し、native build・Rust11テスト・実画面smoke5シナリオが通過した（`docs/reference/windows-native-verification.md`）
- 移行先にmode600のignore済み秘密設定と非秘密の `.env.verify` を用意し、実行プロセスだけへ渡した。移行元は変更していない
- ACSのJavaプローブは1回の実行でサインオン完了を確認できなかった。パスワード欄残存による判定であり、認証情報の不一致を確定する証拠にはしない
- 続くユーザー依頼により、元のts5250の `SessionManager.open` を1回実行し、平文TCP・CCSID37・自動再接続なしでサインオン、メインメニュー、サインオフを確認した。認証情報確認の依頼を取り下げた。公開可能な結果は `docs/reference/original-connection-check.json`
- 元版での成功はRust版プロトコルの成功とは区別する。その後、ACS原典を開きキーボード設定KEY_USを明示したプローブもサインオン・メインメニューに成功した。Windows GUIも上記の空画面・終了だけを検証済みとし、実端末操作／印刷／保存は未完了とする
