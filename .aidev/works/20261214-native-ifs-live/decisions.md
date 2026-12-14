# Decisions: 20261214-native-ifs-live

- D1: 認証プロフィールのホーム配下 `/home/<profile>/ts5250_ifs_live` のみを使用し、毎回作成→一覧→読書き→更新→改名→削除→不在確認→閉鎖まで完結させる。
- D2: テキスト CCSID は UTF-8 (1208) とし、`IfsClient::write_text_file` / `read_text_file` の実機エンコード・デコードおよびタグ処理を一貫検証する。
