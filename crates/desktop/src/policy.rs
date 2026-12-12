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

/// ダウンロード元を所有サーバーの同一オリジンまたは同一オリジン `blob:` に限定する。
pub fn allowed_download(url: &Url, server: Option<&Url>) -> bool {
    let Some(server) = server else {
        return false;
    };
    if url.scheme() == "blob" {
        let Ok(inner) = Url::parse(url.path()) else {
            return false;
        };
        if !matches!(inner.scheme(), "http" | "https")
            || !inner.username().is_empty()
            || inner.password().is_some()
        {
            return false;
        }
        return inner.scheme() == server.scheme() && inner.origin() == server.origin();
    }
    if !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    url.origin() == server.origin()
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

    #[test]
    fn only_owned_origin_and_same_origin_blob_can_download() {
        let server = Url::parse("http://127.0.0.1:1234/").unwrap();
        assert!(allowed_download(
            &Url::parse("http://127.0.0.1:1234/api/printers/1/file").unwrap(),
            Some(&server)
        ));
        assert!(allowed_download(
            &Url::parse("blob:http://127.0.0.1:1234/00000000-0000-0000-0000-000000000001").unwrap(),
            Some(&server)
        ));
        for raw in [
            "http://127.0.0.1:1235/file",
            "https://example.org/file",
            "blob:https://example.org/uuid",
            "blob:blob:http://127.0.0.1:1234/uuid",
            "blob:http://user@127.0.0.1:1234/uuid",
            "http://user@127.0.0.1:1234/file",
            "file:///tmp/a",
            "data:text/plain,hello",
            "javascript:alert(1)",
        ] {
            assert!(
                !allowed_download(&Url::parse(raw).unwrap(), Some(&server)),
                "{raw}"
            );
        }
        assert!(!allowed_download(
            &Url::parse("blob:http://127.0.0.1:1234/uuid").unwrap(),
            None
        ));
    }
}
