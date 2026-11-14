//! 主画面の遷移先を、内蔵statusと所有するRustサーバーのoriginに限定する。
use tauri::Url;

/// userinfoや別portを同一接続先に見せない。外部サイトは主画面へ読み込まない。
pub fn allowed(url: &Url, server: Option<&Url>) -> bool {
    if !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    if (url.scheme() == "tauri" && url.host_str() == Some("localhost") && url.port().is_none())
        || (url.scheme() == "http"
            && url.host_str() == Some("tauri.localhost")
            && url.port().is_none())
    {
        return true;
    }
    server.is_some_and(|server| url.origin() == server.origin())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_owned_origin_can_replace_the_main_document() {
        let server = Url::parse("http://127.0.0.1:1234/").unwrap();
        assert!(allowed(&server, Some(&server)));
        for raw in [
            "http://127.0.0.1:1235/",
            "http://localhost:1234/",
            "https://example.org/",
            "file:///tmp/a",
            "javascript:alert(1)",
            "http://user@127.0.0.1:1234/",
        ] {
            assert!(!allowed(&Url::parse(raw).unwrap(), Some(&server)), "{raw}");
        }
        assert!(allowed(
            &Url::parse("tauri://localhost/index.html").unwrap(),
            None
        ));
    }
}
