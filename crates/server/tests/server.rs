use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs,
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use tempfile::TempDir;
use ts5250_server::settings::{Authentication, SettingsError, SettingsStore};
use ts5250_server::{RunningServer, ServerError, ServerOptions, arguments};

fn dist() -> TempDir {
    let root = tempfile::tempdir().unwrap();
    fs::write(
        root.path().join("index.html"),
        "<!doctype html><main id=\"foundation\"></main>",
    )
    .unwrap();
    fs::create_dir(root.path().join("assets")).unwrap();
    fs::write(
        root.path().join("assets/main.js"),
        "export const ready=true;",
    )
    .unwrap();
    fs::write(root.path().join("assets/main.css"), "body{color:inherit}").unwrap();
    fs::write(root.path().join("assets/font.woff2"), [1, 2, 3]).unwrap();
    fs::write(root.path().join("favicon.svg"), "<svg/>").unwrap();
    // 許可root外／hidden資産が自動配信されないことを合成値で確認する。
    fs::write(root.path().join(".env"), "SYNTHETIC=do-not-serve").unwrap();
    fs::write(root.path().join("config.json"), "{\"private\":true}").unwrap();
    fs::write(root.path().join("assets/.hidden"), "hidden-fixture").unwrap();
    root
}

fn start(root: &Path) -> RunningServer {
    RunningServer::start(&ServerOptions {
        web_root: root.to_owned(),
        port: 0,
        state_dir: None,
    })
    .unwrap()
}

fn address(server: &RunningServer) -> SocketAddr {
    server
        .url()
        .strip_prefix("http://")
        .unwrap()
        .trim_end_matches('/')
        .parse()
        .unwrap()
}

struct Reply {
    status: u16,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
}

/// URIを正規化するclientを避け、encoded traversalの原文を実HTTPへ渡す。
fn request(server: &RunningServer, method: &str, path: &str) -> Reply {
    let mut socket = TcpStream::connect_timeout(&address(server), Duration::from_secs(2)).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    write!(
        socket,
        "{method} {path} HTTP/1.0\r\nHost: localhost\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut bytes = Vec::new();
    socket.read_to_end(&mut bytes).unwrap();
    let split = bytes.windows(4).position(|v| v == b"\r\n\r\n").unwrap();
    let header = std::str::from_utf8(&bytes[..split]).unwrap();
    let mut lines = header.split("\r\n");
    let status = lines
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    let headers = lines
        .map(|line| {
            let (name, value) = line.split_once(':').unwrap();
            (name.to_ascii_lowercase(), value.trim().to_owned())
        })
        .collect();
    Reply {
        status,
        headers,
        body: bytes[split + 4..].to_vec(),
    }
}

#[test]
fn health_and_static_assets_are_real_http_without_legacy_bootstrap() {
    let root = dist();
    let server = start(root.path());
    assert!(server.url().starts_with("http://127.0.0.1:"));
    let path = "/healthz";
    let expected = json!({"status":"ok"});
    let reply = request(&server, "GET", path);
    assert_eq!(reply.status, 200, "{path}");
    assert_eq!(reply.headers["content-type"], "application/json");
    assert_eq!(reply.headers["x-content-type-options"], "nosniff");
    assert_eq!(
        serde_json::from_slice::<Value>(&reply.body).unwrap(),
        expected
    );
    let head = request(&server, "HEAD", path);
    assert_eq!(head.status, 200);
    assert!(head.body.is_empty());
    assert_eq!(
        head.headers["content-length"],
        reply.headers["content-length"]
    );
    for (path, mime) in [
        ("/", "text/html; charset=utf-8"),
        ("/index.html", "text/html; charset=utf-8"),
        ("/favicon.svg", "image/svg+xml"),
        ("/assets/main.js", "text/javascript; charset=utf-8"),
        ("/assets/main.css", "text/css; charset=utf-8"),
        ("/assets/font.woff2", "font/woff2"),
    ] {
        let reply = request(&server, "GET", path);
        assert_eq!(reply.status, 200, "{path}");
        assert_eq!(reply.headers["content-type"], mime);
        if mime.starts_with("text/html") {
            assert_eq!(reply.headers["cache-control"], "no-cache");
        }
        let head = request(&server, "HEAD", path);
        assert_eq!(
            head.headers["content-length"],
            reply.headers["content-length"]
        );
        assert!(head.body.is_empty());
    }
}

#[test]
fn unsupported_routes_and_unsafe_paths_do_not_fall_through_to_html() {
    let root = dist();
    let server = start(root.path());
    for path in [
        "/api/unknown",
        "/api/host/sql",
        "/.env",
        "/config.json",
        "/assets/.hidden",
        "/assets/missing.js",
        "/some-spa-history",
    ] {
        let reply = request(&server, "GET", path);
        assert_eq!(reply.status, 404, "{path}");
        assert_eq!(reply.headers["content-type"], "application/json");
        assert_eq!(
            serde_json::from_slice::<Value>(&reply.body).unwrap()["code"],
            "NOT_FOUND"
        );
        assert!(!String::from_utf8_lossy(&reply.body).contains("SYNTHETIC"));
    }
    for (method, path) in [("POST", "/healthz"), ("GET", "/ws"), ("POST", "/mcp")] {
        let reply = request(&server, method, path);
        assert_eq!(reply.status, 501, "{method} {path}");
        assert_eq!(
            serde_json::from_slice::<Value>(&reply.body).unwrap()["code"],
            "NOT_IMPLEMENTED"
        );
    }
    for path in [
        "/api/me",
        "/api/systems",
        "/api/sessions-config",
        "/api/version",
        "/api/systems/anything",
        "/api/sessions-config/anything",
    ] {
        for method in ["GET", "HEAD", "POST", "PUT", "DELETE"] {
            let reply = request(&server, method, path);
            assert_eq!(reply.status, 404, "{method} {path}");
            assert_eq!(reply.headers["content-type"], "application/json");
            if method == "HEAD" {
                assert!(reply.body.is_empty());
            } else {
                assert_eq!(
                    serde_json::from_slice::<Value>(&reply.body).unwrap()["code"],
                    "NOT_FOUND"
                );
            }
        }
    }
    assert_eq!(request(&server, "POST", "/assets/main.js").status, 405);
    for path in [
        "/assets/../config.json",
        "/assets/%2e%2e/config.json",
        "/assets/%2E%2E/config.json",
        "/assets%2fmain.js",
        "/assets/%5cmain.js",
        "/assets//main.js",
        "/./",
        "/assets/%00",
        "/assets/%ff",
        "/assets/%",
        "/assets/%xz",
    ] {
        let reply = request(&server, "GET", path);
        assert_eq!(reply.status, 400, "{path}");
        assert_eq!(reply.headers["x-content-type-options"], "nosniff");
    }
    assert_eq!(request(&server, "GET", "/assets/%2565nv").status, 404);
    assert_eq!(
        request(&server, "GET", "/assets/main.js?ignored=true").status,
        200
    );
}

#[test]
fn static_snapshot_does_not_follow_subsequent_disk_changes() {
    let root = dist();
    let server = start(root.path());
    fs::write(root.path().join("assets/main.js"), "changed").unwrap();
    fs::remove_file(root.path().join("index.html")).unwrap();
    assert_eq!(
        request(&server, "GET", "/assets/main.js").body,
        b"export const ready=true;"
    );
    assert_eq!(request(&server, "GET", "/").status, 200);
}

#[test]
fn invalid_assets_and_occupied_listener_are_fixed_errors() {
    let root = tempfile::tempdir().unwrap();
    let opts = ServerOptions {
        web_root: root.path().join("missing-sensitive-name"),
        port: 0,
        state_dir: None,
    };
    let error = RunningServer::start(&opts).err().unwrap();
    assert_eq!(error, ServerError::InvalidAssets);
    assert!(!error.to_string().contains("sensitive"));
    fs::write(
        root.path().join("index.html"),
        "<!-- <main id=\"foundation\"></main> -->",
    )
    .unwrap();
    assert_eq!(
        RunningServer::start(&ServerOptions {
            web_root: root.path().to_owned(),
            port: 0,
            state_dir: None,
        })
        .err()
        .unwrap(),
        ServerError::InvalidAssets
    );
    let root = dist();
    let occupied = TcpListener::bind("127.0.0.1:0").unwrap();
    assert_eq!(
        RunningServer::start(&ServerOptions {
            web_root: root.path().to_owned(),
            port: occupied.local_addr().unwrap().port(),
            state_dir: None,
        })
        .err()
        .unwrap(),
        ServerError::Bind
    );
}

#[test]
fn snapshot_limits_apply_before_unbounded_allocation() {
    let root = dist();
    let large = fs::File::create(root.path().join("assets/large.bin")).unwrap();
    large.set_len(64 * 1024 * 1024 + 1).unwrap();
    assert_eq!(
        RunningServer::start(&ServerOptions {
            web_root: root.path().to_owned(),
            port: 0,
            state_dir: None,
        })
        .err()
        .unwrap(),
        ServerError::AssetLimit
    );
    fs::remove_file(root.path().join("assets/large.bin")).unwrap();
    let mut nested = root.path().join("assets");
    for i in 0..16 {
        nested.push(format!("level{i}"));
        fs::create_dir(&nested).unwrap();
    }
    assert_eq!(
        RunningServer::start(&ServerOptions {
            web_root: root.path().to_owned(),
            port: 0,
            state_dir: None,
        })
        .err()
        .unwrap(),
        ServerError::AssetLimit
    );
    let root = dist();
    for i in 0..4096 {
        fs::write(root.path().join(format!("assets/f{i}")), []).unwrap();
    }
    assert_eq!(
        RunningServer::start(&ServerOptions {
            web_root: root.path().to_owned(),
            port: 0,
            state_dir: None,
        })
        .err()
        .unwrap(),
        ServerError::AssetLimit
    );
}

#[cfg(unix)]
#[test]
fn symlinks_and_special_files_are_rejected_in_permitted_trees() {
    use std::os::unix::{fs::symlink, net::UnixListener};
    let root = dist();
    let outside = dist();
    symlink(
        outside.path().join("assets/main.js"),
        root.path().join("assets/leak.js"),
    )
    .unwrap();
    assert_eq!(
        RunningServer::start(&ServerOptions {
            web_root: root.path().to_owned(),
            port: 0,
            state_dir: None,
        })
        .err()
        .unwrap(),
        ServerError::InvalidAssets
    );
    fs::remove_file(root.path().join("assets/leak.js")).unwrap();
    symlink(outside.path(), root.path().join("assets/.hidden-link")).unwrap();
    assert_eq!(
        RunningServer::start(&ServerOptions {
            web_root: root.path().to_owned(),
            port: 0,
            state_dir: None,
        })
        .err()
        .unwrap(),
        ServerError::InvalidAssets
    );
    fs::remove_file(root.path().join("assets/.hidden-link")).unwrap();
    let _socket = UnixListener::bind(root.path().join("assets/socket")).unwrap();
    assert_eq!(
        RunningServer::start(&ServerOptions {
            web_root: root.path().to_owned(),
            port: 0,
            state_dir: None,
        })
        .err()
        .unwrap(),
        ServerError::InvalidAssets
    );
    let parent = tempfile::tempdir().unwrap();
    symlink(outside.path(), parent.path().join("root")).unwrap();
    assert_eq!(
        RunningServer::start(&ServerOptions {
            web_root: parent.path().join("root"),
            port: 0,
            state_dir: None,
        })
        .err()
        .unwrap(),
        ServerError::InvalidAssets
    );
    let root = dist();
    fs::remove_dir_all(root.path().join("assets")).unwrap();
    symlink(outside.path().join("assets"), root.path().join("assets")).unwrap();
    assert_eq!(
        RunningServer::start(&ServerOptions {
            web_root: root.path().to_owned(),
            port: 0,
            state_dir: None,
        })
        .err()
        .unwrap(),
        ServerError::InvalidAssets
    );
}

#[test]
fn shutdown_drop_and_open_connections_release_the_owned_listener() {
    let root = dist();
    let mut server = start(root.path());
    let addr = address(&server);
    let mut slow = TcpStream::connect(addr).unwrap();
    slow.write_all(b"GET / HTTP/1.1\r\nHost:").unwrap();
    std::thread::sleep(Duration::from_millis(30));
    let now = Instant::now();
    server.shutdown();
    server.shutdown();
    assert!(server.is_finished());
    assert!(now.elapsed() < Duration::from_secs(3));
    assert!(TcpStream::connect_timeout(&addr, Duration::from_millis(200)).is_err());
    let _bound_again = TcpListener::bind(addr).unwrap();
    let server = start(root.path());
    let addr = address(&server);
    drop(server);
    assert!(TcpStream::connect_timeout(&addr, Duration::from_millis(200)).is_err());
    // 起動直後のDropでも、listenerを所有するruntimeは残らない。
    for _ in 0..3 {
        let server = start(root.path());
        let addr = address(&server);
        drop(server);
        assert!(TcpStream::connect_timeout(&addr, Duration::from_millis(200)).is_err());
    }
}

#[test]
fn lifecycle_can_be_used_from_an_existing_tokio_runtime() {
    let root = dist();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    runtime.block_on(async {
        let server = start(root.path());
        let addr = address(&server);
        drop(server);
        assert!(TcpStream::connect_timeout(&addr, Duration::from_millis(200)).is_err());
    });
}

#[test]
fn pre_cancelled_start_does_not_read_assets_or_open_a_listener() {
    use std::sync::atomic::AtomicBool;
    let cancelled = AtomicBool::new(true);
    let reserved = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = reserved.local_addr().unwrap();
    drop(reserved);
    let root = tempfile::tempdir().unwrap();
    let options = ServerOptions {
        web_root: root.path().join("missing"),
        port: address.port(),
        state_dir: None,
    };
    assert_eq!(
        RunningServer::start_cancellable(&options, &cancelled)
            .err()
            .unwrap(),
        ServerError::Cancelled
    );
    assert!(TcpStream::connect_timeout(&address, Duration::from_millis(200)).is_err());
    let _reused = TcpListener::bind(address).unwrap();
}

#[test]
fn configured_state_lock_lives_until_server_shutdown() {
    let web = dist();
    let scratch = tempfile::tempdir().unwrap();
    let state_root = scratch.path().join("state");
    let options = ServerOptions {
        web_root: web.path().to_owned(),
        port: 0,
        state_dir: Some(state_root.clone()),
    };
    let mut server = RunningServer::start(&options).unwrap();
    assert!(server.settings().is_some());
    assert_eq!(request(&server, "GET", "/healthz").status, 200);
    assert!(matches!(
        SettingsStore::open(&state_root, Authentication::Local, None),
        Err(SettingsError::StorageBusy)
    ));
    server.shutdown();
    assert!(server.settings().is_none());
    SettingsStore::open(&state_root, Authentication::Local, None)
        .unwrap_or_else(|error| panic!("state lock was not reusable after shutdown: {error:?}"));
}

#[test]
fn state_path_inside_web_root_is_refused_before_creating_any_files() {
    let web = dist();
    let mut options = ServerOptions {
        web_root: web.path().to_owned(),
        port: 0,
        state_dir: Some(web.path().join("assets/private")),
    };
    assert!(matches!(
        RunningServer::start(&options),
        Err(ServerError::Settings(SettingsError::InvalidStorage))
    ));
    assert!(!options.state_dir.as_ref().unwrap().exists());
    options.state_dir = Some(web.path().join("assets"));
    assert!(matches!(
        RunningServer::start(&options),
        Err(ServerError::Settings(SettingsError::InvalidStorage))
    ));
    assert!(!web.path().join("assets/settings.lock").exists());
}

#[test]
fn native_server_refuses_invalid_state_key_without_logging_its_input() {
    let web = dist();
    let scratch = tempfile::tempdir().unwrap();
    let root = scratch.path().join("state");
    let mut child = Command::new(env!("CARGO_BIN_EXE_ts5250-server"))
        .arg("--web-root")
        .arg(web.path())
        .arg("--state-dir")
        .arg(&root)
        .env("TS5250_STATE_KEY", "synthetic-invalid-key")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() >= deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("invalid settings key did not stop startup");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let output = child.wait_with_output().unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let diagnostic = String::from_utf8(output.stderr).unwrap();
    assert!(diagnostic.contains("invalid_key"));
    assert!(!diagnostic.contains("synthetic-invalid-key"));
    assert!(!root.exists());
}

#[test]
fn common_parser_rejects_unknown_duplicate_missing_and_invalid_options() {
    for input in [
        vec![],
        vec!["--web-root"],
        vec!["--web-root", "--port", "1"],
        vec!["--web-root", "x", "--node", "node"],
        vec!["--web-root", "x", "--port", "65536"],
        vec!["--web-root", "x", "--port", "-1"],
        vec!["--web-root", "x", "--port", "+1"],
        vec!["--web-root", "x", "--port", "1", "--port", "2"],
        vec!["--web-root", "x", "--web-root", "y"],
        vec!["--web-root", "x", "--state-dir"],
        vec!["--web-root", "x", "--state-dir", "--smoke-test"],
        vec!["--web-root", "x", "--state-dir", "a", "--state-dir", "b"],
        vec!["--web-root", "x", "--smoke-test", "--smoke-test"],
    ] {
        assert!(
            arguments::parse(input.iter().map(OsString::from), &["--smoke-test"]).is_err(),
            "{input:?}"
        );
    }
    let parsed = arguments::parse(
        [
            "--web-root",
            "x",
            "--port",
            "65535",
            "--smoke-test",
            "--state-dir",
            "owned state",
        ]
        .map(OsString::from),
        &["--smoke-test"],
    )
    .unwrap();
    assert_eq!(parsed.options.port, 65535);
    assert_eq!(
        parsed.options.state_dir.as_deref(),
        Some(Path::new("owned state"))
    );
    assert_eq!(parsed.options.web_root, Path::new("x"));
    assert!(parsed.switches.contains("--smoke-test"));
    assert_eq!(
        arguments::parse(["--web-root", "x"].map(OsString::from), &[])
            .unwrap()
            .options
            .port,
        0
    );
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        assert!(
            arguments::parse(
                [
                    OsString::from("--web-root"),
                    OsString::from("x"),
                    OsString::from("--port"),
                    OsString::from_vec(vec![255])
                ],
                &[]
            )
            .is_err()
        );
    }
}

#[test]
fn generic_utf8_html_needs_no_framework_marker_and_invalid_roots_are_rejected() {
    let root = tempfile::tempdir().unwrap();
    let html = "<!DOCTYPE html><html lang=\"ja\"><body><p>独立したHTML</p></body></html>";
    fs::write(root.path().join("index.html"), html).unwrap();
    let server = start(root.path());
    assert_eq!(request(&server, "GET", "/").body, html.as_bytes());
    drop(server);
    for invalid in [
        vec![],
        vec![255],
        b"   \n".to_vec(),
        b"<!-- comment only -->".to_vec(),
    ] {
        fs::write(root.path().join("index.html"), invalid).unwrap();
        assert_eq!(
            RunningServer::start(&ServerOptions {
                web_root: root.path().to_owned(),
                port: 0,
                state_dir: None,
            })
            .err()
            .unwrap(),
            ServerError::InvalidAssets
        );
    }
}

#[test]
fn repo_foundation_assets_are_served_directly_without_a_frontend_build() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web");
    let server = start(&root);
    let index = request(&server, "GET", "/");
    let html = String::from_utf8(index.body).unwrap();
    assert!(html.contains("id=\"foundation\"") && html.contains("id=\"foundation-note\""));
    for asset in ["/assets/app.js", "/assets/app.css"] {
        let reply = request(&server, "GET", asset);
        assert_eq!(reply.status, 200);
        assert!(!reply.body.is_empty());
    }
    assert_eq!(
        serde_json::from_slice::<Value>(&request(&server, "GET", "/healthz").body).unwrap(),
        json!({"status":"ok"})
    );
}
