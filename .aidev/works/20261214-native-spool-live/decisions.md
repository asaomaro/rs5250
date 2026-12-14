# Decisions: 20261214-native-spool-live

- D1: 既存スプールに一切触れないため、`OVRPRTF FILE(QPRTLIBL) USRDTA('RS5250SP') OVRSCOPE(*JOB)` と `DSPLIBL OUTPUT(*PRINT)` で毎回検証専用スプールを新規生成し、本文取得・SCS 復号後に当該スプールのみを削除・不在確認する。
- D2: 実機 PUB400 には対話型印刷ライター上の `MSGW` 状態スプールが存在しないため、実機では `retrieve_waiting_message` の正常応答（`None`）を確認し、`MSGW` 返信応答（`SpoolWaitingMessage::answer`）は固定対向試験（`client::print::tests::message`）の検証範囲として未確認範囲へ明記する。
