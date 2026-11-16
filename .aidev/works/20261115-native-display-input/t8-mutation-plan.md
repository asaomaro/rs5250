# T8 変異検証計画

これは実行前の候補であり合格記録ではない。author freezeと正常build後、実在する分岐/契約試験へ狭い1変異ずつ適用し、compile failureを検出へ数えず、runtime assertion failureとbyte完全復帰を記録する。authorによる実際の構造に合わせて対象を決める。

- locked TestRequestの抑止を外し、Attnとの区別を壊す
- help待ちでInsert/Attnを通す、またはhelp解除Resetのsubsetを壊す
- HostError文字編集抑止を外す
- AIDのcurrent mandatory検査をprefix-only PA/Printで飛ばす
- SOH-PFでglobal helperのcursor移動も飛ばす
- 位置0のmandatory違反をNoneと混同する
- READ無し通常AIDのpending/lock、またはREAD有りのpending解除を壊す
- AttnとTestRequestのlockまたはflag1を入れ替える
- WEC ErrorTextのmessage独立寿命/short padding/IC属性除去のいずれかを壊す
- processed footerのhint clearまたはcursor-to-inputを外す
- InputAppliedの追加header資源計上、または返信/投影失敗のtransaction rollbackを壊す

必要な契約が正常回帰で直接検証されているものだけを選び、同じ条件を水増ししない。survivorは原因を確認して意味のある契約試験を足すか、未解消として正式reviewへ渡す。
