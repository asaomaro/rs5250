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
