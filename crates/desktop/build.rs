/// bundle無効でもWindowsの実行ファイル資産は必要なため、OS用アイコンも埋め込む。
fn main() {
    tauri_build::build();
}
