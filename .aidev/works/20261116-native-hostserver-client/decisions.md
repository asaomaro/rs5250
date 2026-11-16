# 決定記録

## D1: 親T3を新規native接続のfull×autonomous workとして進める
- 背景: H0認証コアはab83c00でdeliver済みだが実接続は未実装。ユーザーは確認事項が無ければ全taskを継続するよう指定している
- 決定: 独立workでrequirementsからresearch/design/必要architecture/tasks/coding/test/review/deliverを実施する。通信/認証/取消/秘密が跨るためlightにしない
- 理由 / 代替案: pure計算の合格は実接続を意味しない。runtime/TLSやport探索はprimaryを確認してから選び、旧Node互換を持ち込まない
- 影響: 親T3/全service/親T11は未チェックのまま。Windows GUI保留のdisplay-inputとは独立依存で進め、quietタイミングの回答時はその検証を優先する。途中push無し
