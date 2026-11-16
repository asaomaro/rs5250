# T4 検証

属性/seed/sign-on/startの4decoderと所有replyを追加した。元SecretBytesを1つだけ保持し、safe Header/status/countと検査済みrange/小さい診断descriptorを保存する。user/job/seed/date/unknown/diagnostic本文は明示borrowのみで取得し、一般Debug/Displayに出さない。再借用のexpectは検証済みimmutable ownerを外から変更できない不変条件に限る。

Linux/Windows MSVCで各39test（T4新規integration11、既存28）が成功、失敗0/ignored0。fmt/clippy警告拒否、Windows buildも成功。各OS compiled test binary5本をNode無しPATHから再実行し、同じ39caseが成功した。cloneから一要素sliceを作る2箇所のlintはfrom_refへ修正した。再実行・fixture内の行数は追加test数へ加算しない。

Source属性6入力はnative4decode/duplicate拒否1/missing拒否1。並替えでfixed offsetを誤読するSource、欠落password-levelの0補完、重複先勝ち、empty成功の配列例外はD2のnative契約へ置換した。追加診断2parameter region/4messageはD12のSource単体/一覧・独立Python目標と各7raw field/CCSID/severity/unknown CPを照合する。regionを完全replyとして観測したとは主張しない。

通常回帰は4decoderの全cut/header server・reply・correlation不一致/template/末尾/予算、全known singletonの重複・幅、host非zero RCとlocal errorの分離、optional/raw password-level255、全6一般serviceのseed成功12byte/失敗4または12byte、raw日付・負warning・CCSID・user/job、原allocationの借用を確認した。seed failure variant/日付のhost意味は未確認で、暦正規化やseed/pwdの自動補完を行わない。

診断は全7length/cut/overflow/type2byte/末尾一致、count absent/0/64/上限超過・重複・不一致、frame/param/diagのzero/exact/one-lessを検査する。全body/known field/countをborrow走査してからdescriptorをtry_reserveし、unknownの順序/重複や別reply種だけに既知なCPを保持する。rawを復号/trimしない。

rootの16意味破損は全件runtime failure/compile rejection0/source bytes復元。expected correlation、host status、singleton、必須属性、成功seed、unknown scope、user幅、欠落pwdの0補完、diag count/limit/末尾/type/range、diag/identifierの数値Debug、MFA不正値を対象にした。当初のsentinel試験を数値Debug漏えいが通過した事実と、固定出力へ補強後の捕捉はD13へ記録した。許可されたmetadata以外の表示を完全一致で拒否する。

安全な件数と対象source hashはt4-verification.json。実資格情報/実wire/実seed/derived digestは追跡していない。Drop/依存内部copy消去の限界はD3/D7のまま。本taskはpure parserで、実接続/認証/TLS/GUI/mac成功ではない。probe/全workspace統合と正式test/review/deliverは後続で実施する。
