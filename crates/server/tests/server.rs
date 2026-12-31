use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs,
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::Path,
    process::{Command, Stdio},
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};
use tempfile::TempDir;
use ts5250_server::settings::{
    Authentication, Identifier, SettingsError, SettingsStore, initialize_accounts,
};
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
    request_with(
        server,
        method,
        path,
        &[
            ("Host", &address(server).to_string()),
            ("Origin", server.url().trim_end_matches('/')),
        ],
        &[],
    )
}

fn request_with(
    server: &RunningServer,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> Reply {
    let mut socket = TcpStream::connect_timeout(&address(server), Duration::from_secs(2)).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    write!(socket, "{method} {path} HTTP/1.0\r\nConnection: close\r\n").unwrap();
    for (name, value) in headers {
        write!(socket, "{name}: {value}\r\n").unwrap();
    }
    write!(socket, "Content-Length: {}\r\n\r\n", body.len()).unwrap();
    socket.write_all(body).unwrap();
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

const ACCOUNT_PASSWORD: &str = "synthetic-http-password";

fn strict_start(options: &ServerOptions) -> Result<RunningServer, ServerError> {
    RunningServer::start_with_access(
        options,
        Authentication::Authenticated,
        None,
        &AtomicBool::new(false),
    )
}

fn accounts_server() -> (TempDir, TempDir, RunningServer) {
    let web = dist();
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("state");
    initialize_accounts(
        &root,
        Identifier::new("root-admin").unwrap(),
        ACCOUNT_PASSWORD.as_bytes(),
    )
    .unwrap();
    let server = strict_start(&ServerOptions {
        web_root: web.path().into(),
        port: 0,
        state_dir: Some(root),
    })
    .unwrap();
    (web, data, server)
}

fn account_request(
    server: &RunningServer,
    method: &str,
    path: &str,
    origin: bool,
    extra: &[(&str, &str)],
    body: Option<Value>,
) -> Reply {
    let authority = address(server).to_string();
    let mut headers = vec![("Host", authority.as_str())];
    if origin {
        headers.push(("Origin", server.url().trim_end_matches('/')));
    }
    headers.extend_from_slice(extra);
    let bytes = body.map_or_else(Vec::new, |body| {
        headers.push(("Content-Type", "application/json"));
        serde_json::to_vec(&body).unwrap()
    });
    request_with(server, method, path, &headers, &bytes)
}

fn account_json(reply: &Reply, status: u16) -> Value {
    assert_eq!(reply.status, status);
    assert_eq!(reply.headers["cache-control"], "no-store");
    assert!(!reply.headers.contains_key("access-control-allow-origin"));
    serde_json::from_slice(&reply.body).unwrap()
}

fn sign_in(server: &RunningServer, id: &str, password: &str) -> Reply {
    account_request(
        server,
        "POST",
        "/api/access/sessions",
        true,
        &[],
        Some(json!({ "id":id, "password":password })),
    )
}

fn wire_cookie(reply: &Reply) -> &str {
    reply.headers["set-cookie"].split(';').next().unwrap()
}

#[test]
fn authenticated_startup_has_no_implicit_accounts_or_fallback() {
    let web = dist();
    let parent = tempfile::tempdir().unwrap();
    let mut options = ServerOptions {
        web_root: web.path().into(),
        port: 0,
        state_dir: None,
    };
    assert!(matches!(
        strict_start(&options),
        Err(ServerError::AccountStateRequired)
    ));
    let root = parent.path().join("state");
    options.state_dir = Some(root.clone());
    assert!(matches!(
        strict_start(&options),
        Err(ServerError::Settings(SettingsError::AccountsUninitialized))
    ));
    initialize_accounts(
        &root,
        Identifier::new("administrator").unwrap(),
        ACCOUNT_PASSWORD.as_bytes(),
    )
    .unwrap();
    let server = RunningServer::start(&options).unwrap();
    let local = account_json(&request(&server, "GET", "/api/access"), 200);
    assert_eq!(local, json!({"mode":"local","user":{"role":"local"}}));
    account_json(&request(&server, "GET", "/api/accounts"), 403);
    assert!(matches!(
        strict_start(&options),
        Err(ServerError::Settings(SettingsError::StorageBusy))
    ));
    drop(server);
    let server = strict_start(&options).unwrap();
    assert_eq!(
        account_json(&request(&server, "GET", "/api/access"), 200),
        json!({"mode":"accounts","user":null})
    );
    account_json(&request(&server, "GET", "/api/accounts"), 401);
    let parsed = arguments::parse(
        ["--web-root", "x", "--state-dir", "state", "--accounts"].map(OsString::from),
        &[],
    )
    .unwrap();
    assert!(parsed.authentication == Authentication::Authenticated);
    for input in [
        ["--web-root", "x", "--accounts"].as_slice(),
        [
            "--web-root",
            "x",
            "--state-dir",
            "state",
            "--accounts",
            "--accounts",
        ]
        .as_slice(),
    ] {
        assert!(arguments::parse(input.iter().map(OsString::from), &[]).is_err());
    }
}

#[test]
fn account_http_rejects_untrusted_hosts_origins_headers_and_body_shapes() {
    let (_web, _data, server) = accounts_server();
    let authority = address(&server).to_string();
    let origin = server.url().trim_end_matches('/');
    let normal = [
        ("Host", authority.as_str()),
        ("Origin", origin),
        ("Content-Type", "application/json"),
    ];
    let body = serde_json::to_vec(&json!({"id":"root-admin","password":ACCOUNT_PASSWORD})).unwrap();
    let path = "/api/access/sessions";
    for headers in [
        vec![],
        vec![("Host", "elsewhere.invalid"), ("Origin", origin)],
        vec![
            ("Host", authority.as_str()),
            ("Host", authority.as_str()),
            ("Origin", origin),
        ],
        vec![("Host", authority.as_str()), ("Origin", "null")],
        vec![
            ("Host", authority.as_str()),
            ("Origin", "http://elsewhere.invalid"),
        ],
        vec![
            ("Host", authority.as_str()),
            ("Origin", origin),
            ("Origin", origin),
        ],
        vec![("Host", authority.as_str())],
    ] {
        let response = request_with(&server, "POST", path, &headers, &body);
        assert!(matches!(response.status, 400 | 403));
        assert!(!response.headers.contains_key("access-control-allow-origin"));
        assert!(!response.headers.contains_key("set-cookie"));
    }
    let absolute = format!("http://elsewhere.invalid{path}");
    let spoof = request_with(&server, "POST", &absolute, &normal, &body);
    assert!(matches!(spoof.status, 400 | 403));
    assert!(!spoof.headers.contains_key("set-cookie"));
    for body in [
        b"[]".as_slice(),
        br#"{"id":"root-admin","id":"duplicate","password":"synthetic"}"#,
        br#"{"id":"root-admin","password":"synthetic","owner":"admin"}"#,
    ] {
        account_json(&request_with(&server, "POST", path, &normal, body), 400);
    }
    let huge = serde_json::to_vec(&json!({"id":"root-admin","password":"x".repeat(9000)})).unwrap();
    account_json(&request_with(&server, "POST", path, &normal, &huge), 413);
    let wrong = sign_in(&server, "root-admin", "synthetic-wrong-password");
    account_json(&wrong, 401);
    let unknown = sign_in(&server, "missing-id", ACCOUNT_PASSWORD);
    assert_eq!(wrong.body, unknown.body);
    let login = sign_in(&server, "root-admin", ACCOUNT_PASSWORD);
    account_json(&login, 201);
    let cookie = wire_cookie(&login);
    let malformed_cookie = format!("{}=bad", cookie.split_once('=').unwrap().0);
    let authorization = format!("Bearer {}", "1".repeat(64));
    for extra in [
        vec![("Cookie", cookie), ("Cookie", cookie)],
        vec![
            ("Cookie", cookie),
            ("Authorization", authorization.as_str()),
        ],
        vec![
            ("Authorization", authorization.as_str()),
            ("Authorization", authorization.as_str()),
        ],
        vec![("Cookie", malformed_cookie.as_str())],
    ] {
        account_json(
            &account_request(&server, "GET", "/api/access", false, &extra, None),
            400,
        );
    }
    account_json(
        &account_request(
            &server,
            "GET",
            "/api/access",
            false,
            &[("Authorization", &authorization)],
            None,
        ),
        401,
    );
    let unrelated = format!("another=value; {cookie}");
    let result = account_request(
        &server,
        "GET",
        "/api/access",
        false,
        &[("Cookie", &unrelated)],
        None,
    );
    assert_eq!(account_json(&result, 200)["user"]["role"], "administrator");
}

#[test]
fn native_account_routes_enforce_roles_revoke_tokens_and_keep_raw_terminal_closed() {
    let (_web, _data, server) = accounts_server();
    let administrator = sign_in(&server, "root-admin", ACCOUNT_PASSWORD);
    assert_eq!(
        account_json(&administrator, 201)["user"]["id"],
        "root-admin"
    );
    let cookie_header = &administrator.headers["set-cookie"];
    for attribute in ["HttpOnly", "SameSite=Strict", "Path=/", "Max-Age=43200"] {
        assert!(cookie_header.contains(attribute));
    }
    assert!(!cookie_header.contains("Domain="));
    let admin = [("Cookie", wire_cookie(&administrator))];
    let create = account_request(
        &server,
        "POST",
        "/api/accounts",
        true,
        &admin,
        Some(json!({
            "id":"terminal-user","role":"user","password":ACCOUNT_PASSWORD
        })),
    );
    account_json(&create, 200);
    let list = account_request(&server, "GET", "/api/accounts", false, &admin, None);
    let accounts = account_json(&list, 200);
    assert_eq!(accounts.as_array().unwrap().len(), 2);
    for account in accounts.as_array().unwrap() {
        assert_eq!(account.as_object().unwrap().len(), 3);
    }
    let user = sign_in(&server, "terminal-user", ACCOUNT_PASSWORD);
    assert_eq!(account_json(&user, 201)["user"]["role"], "user");
    let user_cookie = [("Cookie", wire_cookie(&user))];
    for (method, path) in [
        ("GET", "/api/accounts"),
        ("DELETE", "/api/accounts/root-admin"),
    ] {
        account_json(
            &account_request(&server, method, path, true, &user_cookie, None),
            403,
        );
    }
    for (method, path) in [
        ("POST", "/api/terminal"),
        ("GET", "/api/terminal"),
        ("POST", "/api/terminal/input"),
    ] {
        account_json(
            &account_request(&server, method, path, true, &admin, None),
            404,
        );
    }
    let own_token = "/api/accounts/root-admin/bearer";
    let user_token = "/api/accounts/terminal-user/bearer";
    let issued = account_request(&server, "POST", own_token, true, &admin, None);
    let issued = account_json(&issued, 200);
    let admin_bearer_value = format!("bEaReR {}", issued["bearer"].as_str().unwrap());
    let admin_bearer = [("Authorization", admin_bearer_value.as_str())];
    account_json(
        &account_request(&server, "POST", own_token, false, &admin_bearer, None),
        403,
    );
    let issued = account_json(
        &account_request(&server, "POST", user_token, false, &admin_bearer, None),
        200,
    );
    let user_bearer_value = format!("Bearer {}", issued["bearer"].as_str().unwrap());
    let user_bearer = [("Authorization", user_bearer_value.as_str())];
    assert_eq!(
        account_json(
            &account_request(&server, "GET", "/api/access", false, &user_bearer, None),
            200
        )["user"]["role"],
        "user"
    );
    assert!(
        !String::from_utf8_lossy(
            &account_request(&server, "GET", "/api/accounts", false, &admin, None).body
        )
        .contains(issued["bearer"].as_str().unwrap())
    );
    let revoked = account_request(&server, "DELETE", user_token, false, &admin_bearer, None);
    assert!(account_json(&revoked, 200).get("bearer").is_none());
    account_json(
        &account_request(&server, "GET", "/api/access", false, &user_bearer, None),
        401,
    );
    assert_eq!(
        account_json(
            &account_request(&server, "GET", "/api/access", false, &user_cookie, None),
            200
        )["user"]["role"],
        "user"
    );
    let logout = account_request(
        &server,
        "DELETE",
        "/api/access/sessions/current",
        true,
        &user_cookie,
        None,
    );
    assert_eq!(logout.status, 204);
    assert!(logout.headers["set-cookie"].contains("Max-Age=0"));
    assert_eq!(
        account_json(
            &account_request(&server, "GET", "/api/access", false, &user_cookie, None),
            200
        )["user"],
        Value::Null
    );
    account_json(
        &account_request(
            &server,
            "DELETE",
            "/api/accounts/root-admin",
            false,
            &admin_bearer,
            None,
        ),
        409,
    );
}

#[test]
fn browser_cookie_names_and_identity_are_independent_between_instances() {
    let (_one_web, _one_data, one) = accounts_server();
    let (_two_web, _two_data, two) = accounts_server();
    let one_login = sign_in(&one, "root-admin", ACCOUNT_PASSWORD);
    let two_login = sign_in(&two, "root-admin", ACCOUNT_PASSWORD);
    let first = wire_cookie(&one_login);
    let second = wire_cookie(&two_login);
    let (first_name, first_token) = first.split_once('=').unwrap();
    let (second_name, _) = second.split_once('=').unwrap();
    assert_ne!(first_name, second_name);
    let other = account_request(
        &two,
        "GET",
        "/api/access",
        false,
        &[("Cookie", first)],
        None,
    );
    assert_eq!(account_json(&other, 200)["user"], Value::Null);
    let renamed = format!("{second_name}={first_token}");
    let other = account_request(
        &two,
        "GET",
        "/api/access",
        false,
        &[("Cookie", &renamed)],
        None,
    );
    assert_eq!(account_json(&other, 200)["user"], Value::Null);
    let browser = format!("{first}; {second}");
    for server in [&one, &two] {
        let identity = account_request(
            server,
            "GET",
            "/api/access",
            false,
            &[("Cookie", &browser)],
            None,
        );
        assert_eq!(account_json(&identity, 200)["user"]["id"], "root-admin");
    }
}

#[test]
fn committed_self_password_update_acknowledges_success_without_a_credential() {
    let (_web, _data, server) = accounts_server();
    let login = sign_in(&server, "root-admin", ACCOUNT_PASSWORD);
    let cookie = [("Cookie", wire_cookie(&login))];
    let replacement = "synthetic-replacement-password";
    let response = account_request(
        &server,
        "PATCH",
        "/api/accounts/root-admin/password",
        true,
        &cookie,
        Some(json!({"password":replacement})),
    );
    assert_eq!(response.status, 204);
    assert!(response.body.is_empty());
    assert!(!response.headers.contains_key("set-cookie"));
    let stale = account_request(&server, "GET", "/api/access", false, &cookie, None);
    assert_eq!(account_json(&stale, 200)["user"], Value::Null);
    account_json(&sign_in(&server, "root-admin", ACCOUNT_PASSWORD), 401);
    account_json(&sign_in(&server, "root-admin", replacement), 201);
}

fn settings_fixture(security: &str) -> Value {
    json!({
        "systems":[{"id":"terminal-system","label":"合成接続先","endpoint":{
            "host":"127.0.0.1","port":2323,"security":security
        }}],
        "sessions":[
            {"id":"display","label":"端末","system":"terminal-system","kind":"display","ccsid":37},
            {"id":"printer","label":"プリンター","system":"terminal-system","kind":"printer"}
        ]
    })
}

fn multiprotocol_settings(security: &str) -> Value {
    let mut fixture = settings_fixture(security);
    fixture["sessions"].as_array_mut().unwrap().extend([
        json!({"id":"mainframe","label":"3270","system":"terminal-system","kind":"tn3270",
        "ccsid":37,"device":"LU123","display_options":{
            "protocol":"tn3270","model":5,"host_profile":"generic"
        }}),
        json!({"id":"shell","label":"VT","system":"terminal-system","kind":"vt",
            "display_options":{"protocol":"vt","rows":35,"columns":100,"encoding":"shift_jis"}}),
    ]);
    fixture
}

fn read_settings(server: &RunningServer, path: &str, proof: &[(&str, &str)]) -> Value {
    account_json(
        &account_request(server, "GET", path, false, proof, None),
        200,
    )
}

fn save_settings(
    server: &RunningServer,
    path: &str,
    proof: &[(&str, &str)],
    version: &Value,
    configuration: Value,
) -> Reply {
    account_request(
        server,
        "PUT",
        path,
        true,
        proof,
        Some(json!({"version":version,"configuration":configuration})),
    )
}

#[test]
fn settings_versions_are_scoped_and_across_restart_old_edits_conflict() {
    let (web, data, server) = accounts_server();
    let login = sign_in(&server, "root-admin", ACCOUNT_PASSWORD);
    let admin = [("Cookie", wire_cookie(&login))];
    let create = account_request(
        &server,
        "POST",
        "/api/accounts",
        true,
        &admin,
        Some(json!({
            "id":"owner","role":"user","password":ACCOUNT_PASSWORD
        })),
    );
    account_json(&create, 200);
    let owner_login = sign_in(&server, "owner", ACCOUNT_PASSWORD);
    let owner = [("Cookie", wire_cookie(&owner_login))];
    let personal = "/api/settings";
    let managed = "/api/settings?owner=owner";
    let shared = "/api/settings?scope=shared";
    let shared_snapshot = read_settings(&server, shared, &admin);
    let initial = read_settings(&server, personal, &owner);
    assert_eq!(
        read_settings(&server, managed, &admin)["version"],
        initial["version"]
    );
    assert_ne!(initial["version"], shared_snapshot["version"]);
    let fixture = settings_fixture("plaintext");
    for path in [
        shared,
        "/api/settings?owner=root-admin",
        "/api/settings/sessions/display?scope=shared",
    ] {
        account_json(
            &account_request(&server, "GET", path, true, &owner, None),
            403,
        );
    }
    account_json(
        &save_settings(
            &server,
            shared,
            &owner,
            &initial["version"],
            fixture.clone(),
        ),
        403,
    );
    account_json(
        &save_settings(
            &server,
            shared,
            &admin,
            &initial["version"],
            fixture.clone(),
        ),
        409,
    );
    for invalid in [
        json!([fixture["systems"], fixture["sessions"]]),
        json!({"systems":[["other","label",{"host":"127.0.0.1","port":23,"security":"plaintext"}]],"sessions":[]}),
        json!({"systems":[{"id":"x","label":"label","endpoint":["127.0.0.1",23,"plaintext"]}],"sessions":[]}),
        json!({"systems":[],"sessions":fixture["sessions"]}),
    ] {
        account_json(
            &save_settings(&server, personal, &owner, &initial["version"], invalid),
            400,
        );
    }
    let applied = account_json(
        &save_settings(
            &server,
            personal,
            &owner,
            &initial["version"],
            fixture.clone(),
        ),
        200,
    );
    let current = read_settings(&server, managed, &admin);
    assert_eq!(current["version"], applied["version"]);
    assert_ne!(current["version"], initial["version"]);
    assert_eq!(current["configuration"]["sessions"][0]["id"], "display");
    assert_eq!(
        read_settings(&server, shared, &admin)["version"],
        shared_snapshot["version"]
    );
    account_json(
        &save_settings(
            &server,
            personal,
            &owner,
            &initial["version"],
            fixture.clone(),
        ),
        409,
    );
    let selection = read_settings(&server, "/api/settings/sessions/display", &owner);
    assert_eq!(selection["readiness"], "ready");
    assert_eq!(selection["session"]["system"], "terminal-system");
    assert_eq!(
        read_settings(&server, "/api/settings/sessions/printer", &owner)["readiness"],
        "ready"
    );
    let not_found = account_request(
        &server,
        "GET",
        "/api/settings/sessions/unknown",
        true,
        &owner,
        None,
    );
    account_json(&not_found, 404);
    drop(server);
    let restarted = strict_start(&ServerOptions {
        web_root: web.path().into(),
        port: 0,
        state_dir: Some(data.path().join("state")),
    })
    .unwrap();
    let login = sign_in(&restarted, "owner", ACCOUNT_PASSWORD);
    let owner = [("Cookie", wire_cookie(&login))];
    let restarted_snapshot = read_settings(&restarted, personal, &owner);
    assert_eq!(
        restarted_snapshot["configuration"],
        current["configuration"]
    );
    assert_ne!(restarted_snapshot["version"], current["version"]);
    account_json(
        &save_settings(&restarted, personal, &owner, &current["version"], fixture),
        409,
    );
}

#[test]
fn shared_trust_is_authorized_and_secret_projections_are_presence_only() {
    let (_web, _data, server) = accounts_server();
    let login = sign_in(&server, "root-admin", ACCOUNT_PASSWORD);
    let admin = [("Cookie", wire_cookie(&login))];
    let create = account_request(
        &server,
        "POST",
        "/api/accounts",
        true,
        &admin,
        Some(json!({
            "id":"ordinary","role":"user","password":ACCOUNT_PASSWORD
        })),
    );
    account_json(&create, 200);
    let user_login = sign_in(&server, "ordinary", ACCOUNT_PASSWORD);
    let user = [("Cookie", wire_cookie(&user_login))];
    let shared = "/api/settings?scope=shared";
    let current = read_settings(&server, shared, &admin);
    account_json(
        &save_settings(
            &server,
            shared,
            &admin,
            &current["version"],
            settings_fixture("tls"),
        ),
        200,
    );
    let selection = "/api/settings/sessions/display?scope=shared";
    assert_eq!(
        read_settings(&server, selection, &admin)["readiness"],
        "trust_required"
    );
    assert_eq!(
        read_settings(
            &server,
            "/api/settings/sessions/printer?scope=shared",
            &admin
        )["readiness"],
        "trust_required"
    );
    let credential = "/api/settings/credentials/terminal-system";
    let printer = "/api/settings/printer-policy/printer";
    assert_eq!(
        read_settings(&server, credential, &admin),
        json!({"present":false})
    );
    let provider = "TS5250_HOST_CREDENTIAL_FIXTURE";
    let provided = json!({"kind":"environment","provider":provider});
    let policy = json!({"auto_print":true,"auto_pdf_directory":null});
    account_json(
        &account_request(
            &server,
            "PUT",
            &format!("{credential}?scope=personal"),
            true,
            &admin,
            Some(provided.clone()),
        ),
        400,
    );
    for (path, input) in [(credential, provided.clone()), (printer, policy.clone())] {
        account_json(
            &account_request(&server, "GET", path, false, &user, None),
            403,
        );
        account_json(
            &account_request(&server, "PUT", path, true, &user, Some(input)),
            403,
        );
        account_json(
            &account_request(&server, "DELETE", path, true, &user, None),
            403,
        );
        account_json(
            &account_request(&server, "GET", path, false, &[], None),
            401,
        );
    }
    let accepted = account_json(
        &account_request(&server, "PUT", credential, true, &admin, Some(provided)),
        200,
    );
    assert_eq!(accepted["present"], true);
    assert_eq!(
        read_settings(&server, credential, &admin),
        json!({"present":true})
    );
    assert!(
        !read_settings(&server, shared, &admin)
            .to_string()
            .contains(provider)
    );
    account_json(
        &account_request(&server, "PUT", printer, true, &admin, Some(policy.clone())),
        200,
    );
    assert_eq!(read_settings(&server, printer, &admin)["policy"], policy);
    account_json(
        &account_request(&server, "DELETE", credential, true, &admin, None),
        200,
    );
    assert_eq!(
        read_settings(&server, credential, &admin),
        json!({"present":false})
    );
    account_json(
        &account_request(&server, "DELETE", printer, true, &admin, None),
        200,
    );
    assert_eq!(
        read_settings(&server, printer, &admin)["policy"],
        Value::Null
    );
}

#[test]
fn local_settings_and_explicit_der_trust_share_the_native_startup_path() {
    let web = dist();
    let data = tempfile::tempdir().unwrap();
    let options = ServerOptions {
        web_root: web.path().into(),
        port: 0,
        state_dir: Some(data.path().join("state")),
    };
    let false_ca = data.path().join("wrong.der");
    fs::write(&false_ca, b"not a certificate").unwrap();
    let run = |ca: &Path| {
        RunningServer::start_with_access(
            &options,
            Authentication::Local,
            Some(ca),
            &AtomicBool::new(false),
        )
    };
    assert!(matches!(run(&false_ca), Err(ServerError::InvalidHostCa)));
    assert!(matches!(run(data.path()), Err(ServerError::InvalidHostCa)));
    let ca = data.path().join("fixture.der");
    fs::write(
        &ca,
        include_bytes!("../../hostserver/tests/data/client_tls/ca.der"),
    )
    .unwrap();
    let server = run(&ca).unwrap();
    let shared = "/api/settings?scope=shared";
    let current = read_settings(&server, shared, &[]);
    account_json(
        &save_settings(
            &server,
            shared,
            &[],
            &current["version"],
            multiprotocol_settings("tls"),
        ),
        200,
    );
    for id in ["display", "printer", "mainframe", "shell"] {
        let path = format!("/api/settings/sessions/{id}?scope=shared");
        assert_eq!(read_settings(&server, &path, &[])["readiness"], "ready");
    }
    account_json(
        &account_request(
            &server,
            "GET",
            "/api/settings?owner=elsewhere",
            false,
            &[],
            None,
        ),
        403,
    );
    let without_state = start(web.path());
    account_json(&request(&without_state, "GET", "/api/settings"), 404);
}

#[test]
fn saved_protocol_options_are_versioned_and_validated_before_publication() {
    let web = dist();
    let data = tempfile::tempdir().unwrap();
    let server = RunningServer::start_with_access(
        &ServerOptions {
            web_root: web.path().into(),
            port: 0,
            state_dir: Some(data.path().join("state")),
        },
        Authentication::Local,
        None,
        &AtomicBool::new(false),
    )
    .unwrap();
    let path = "/api/settings";
    let version = read_settings(&server, path, &[])["version"].clone();
    let valid = multiprotocol_settings("plaintext");
    for (position, detail) in [
        (0, json!({"protocol":"vt"})),
        (1, json!({"protocol":"tn3270"})),
        (2, json!({"protocol":"tn3270","model":6})),
        (2, json!({"protocol":"tn3270","encoding":"utf8"})),
        (2, json!({"protocol":"vt"})),
        (3, json!({"protocol":"vt","rows":256,"columns":512})),
        (3, json!({"protocol":"vt","rows":0})),
        (3, json!({"protocol":"vt","encoding":"iso2022_jp"})),
        (
            3,
            json!({"protocol":"vt","password":"synthetic-invalid-settings-field"}),
        ),
        (3, json!(["vt", 20, 80])),
    ] {
        let mut invalid = valid.clone();
        invalid["sessions"][position]["display_options"] = detail.clone();
        let rejected = save_settings(&server, path, &[], &version, invalid);
        assert_eq!(
            rejected.status, 400,
            "options at position {position}: {detail}"
        );
        assert_eq!(account_json(&rejected, 400)["code"], "INVALID_REQUEST");
        assert_eq!(read_settings(&server, path, &[])["version"], version);
    }
    for (position, key, value) in [
        (2, "ccsid", json!(65535)),
        (2, "device", json!("invalid name")),
        (3, "ccsid", json!(37)),
        (3, "device", json!("UNUSABLE")),
    ] {
        let mut invalid = valid.clone();
        invalid["sessions"][position][key] = value;
        let rejected = save_settings(&server, path, &[], &version, invalid);
        assert_eq!(rejected.status, 400, "{key} at position {position}");
        assert_eq!(account_json(&rejected, 400)["code"], "INVALID_REQUEST");
    }
    account_json(&save_settings(&server, path, &[], &version, valid), 200);
    let installed = read_settings(&server, path, &[]);
    let sessions = &installed["configuration"]["sessions"];
    assert!(sessions[0].get("display_options").is_none());
    assert_eq!(sessions[2]["display_options"]["model"], 5);
    assert_eq!(sessions[3]["display_options"]["encoding"], "shift_jis");
    for id in ["display", "mainframe", "shell"] {
        let path = format!("/api/settings/sessions/{id}");
        assert_eq!(read_settings(&server, &path, &[])["readiness"], "ready");
    }
    let version = installed["version"].clone();
    account_json(
        &save_settings(&server, path, &[], &version, multiprotocol_settings("tls")),
        200,
    );
    for id in ["display", "mainframe", "shell"] {
        let path = format!("/api/settings/sessions/{id}");
        assert_eq!(
            read_settings(&server, &path, &[])["readiness"],
            "trust_required"
        );
    }
}

#[test]
fn saved_display_association_validates_scope_name_and_transport_before_publication() {
    let (_web, _data, server) = native_terminals_server(None);
    let listener = fixed_listener();
    let mut valid = settings_fixture("plaintext");
    valid["systems"][0]["endpoint"]["port"] = json!(listener.local_addr().unwrap().port());
    let direct =
        json!({"protocol":"tn5250","associated_printer":{"kind":"device","name":"PR@_01"}});
    let linked = |id: &str| json!({"protocol":"tn5250","associated_printer":{"kind":"session","session":id}});
    let local = "/api/settings";
    let shared = "/api/settings?scope=shared";
    let mut shared_document = valid.clone();
    shared_document["sessions"][1]["id"] = json!("shared-printer");
    let shared_version = read_settings(&server, shared, &[])["version"].clone();
    account_json(
        &save_settings(&server, shared, &[], &shared_version, shared_document),
        200,
    );
    let revision = read_settings(&server, local, &[])["version"].clone();
    for (index, options) in [
        (0, json!({"protocol":"tn5250","associated_printer":[]})),
        (
            0,
            json!({"protocol":"tn5250","associated_printer":{"kind":"device","name":"lower"}}),
        ),
        (
            0,
            json!({"protocol":"tn5250","associated_printer":{"kind":"device","name":"EXCESSNAME1"}}),
        ),
        (
            0,
            json!({"protocol":"tn5250","associated_printer":{"kind":"device","name":"名前"}}),
        ),
        (
            0,
            json!({"protocol":"tn5250","associated_printer":{"kind":"device","name":"PRINT1","session":"printer"}}),
        ),
        (0, linked("missing")),
        (0, linked("display")),
        (0, linked("shared-printer")),
        (1, direct.clone()),
    ] {
        let mut invalid = valid.clone();
        invalid["sessions"][index]["display_options"] = options;
        let rejected = save_settings(&server, local, &[], &revision, invalid);
        assert_eq!(account_json(&rejected, 400)["code"], "INVALID_REQUEST");
        assert_eq!(read_settings(&server, local, &[])["version"], revision);
    }
    let mut separate_host = valid.clone();
    separate_host["systems"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "id":"different", "label":"Different printer", "endpoint":{
                "host":"127.0.0.2", "port":2323, "security":"plaintext"
            }
        }));
    separate_host["sessions"][0]["display_options"] = linked("printer");
    separate_host["sessions"][1]["system"] = json!("different");
    account_json(
        &save_settings(&server, local, &[], &revision, separate_host),
        400,
    );

    valid["sessions"][0]["display_options"] = direct.clone();
    account_json(
        &save_settings(&server, local, &[], &revision, valid.clone()),
        200,
    );
    let selected = read_settings(&server, "/api/settings/sessions/display", &[]);
    assert_eq!(selected["readiness"], "ready");
    assert_eq!(selected["session"]["display_options"], direct);
    let handle = saved_connect(&server, &[]);
    let path = format!("/api/terminals/{handle}");
    let mut peer = terminal_peer(&listener);
    expect_associated_device(&mut peer, b"PR@_01");
    configured_terminal_peer(&mut peer);
    saved_display(&server, &[], &path, |view| !view["view"].is_null());
    assert_eq!(
        read_settings(&server, &format!("{path}/printer"), &[]),
        json!({"state":"device"})
    );
    account_json(
        &account_request(&server, "DELETE", &path, true, &[], None),
        200,
    );
    peer_closed(&mut peer);

    valid["systems"].as_array_mut().unwrap().push(json!({
        "id":"tls-printer", "label":"TLS printer", "endpoint":{
            "host":"127.0.0.1", "port":992, "security":"tls"
        }
    }));
    valid["sessions"][0]["display_options"] = linked("printer");
    valid["sessions"][1]["system"] = json!("tls-printer");
    let current = read_settings(&server, local, &[])["version"].clone();
    account_json(
        &save_settings(&server, local, &[], &revision, valid.clone()),
        409,
    );
    account_json(&save_settings(&server, local, &[], &current, valid), 200);
    let selected = read_settings(&server, "/api/settings/sessions/display", &[]);
    assert_eq!(selected["readiness"], "trust_required");
    assert_eq!(selected["session"]["display_options"], linked("printer"));
}

fn expect_associated_device(peer: &mut (impl Read + Write), device: &[u8]) {
    peer.write_all(&[255, 253, 39]).unwrap();
    peer.flush().unwrap();
    let mut greeting = [0; 3];
    peer.read_exact(&mut greeting).unwrap();
    assert_eq!(greeting, [255, 251, 39]);
    let mut query = vec![255, 250, 39, 1, 3];
    query.extend_from_slice(b"IBMASSOCPRT");
    query.extend_from_slice(&[255, 240]);
    peer.write_all(&query).unwrap();
    peer.flush().unwrap();
    let mut expected = vec![255, 250, 39, 0, 3];
    expected.extend_from_slice(b"IBMASSOCPRT\x01");
    expected.extend_from_slice(device);
    expected.extend_from_slice(&[255, 240]);
    let mut received = vec![0; expected.len()];
    peer.read_exact(&mut received).unwrap();
    assert_eq!(received, expected);
}

fn expect_no_associated_device(peer: &mut (impl Read + Write)) {
    peer.write_all(&[255, 253, 39]).unwrap();
    peer.flush().unwrap();
    let mut greeting = [0; 3];
    peer.read_exact(&mut greeting).unwrap();
    assert_eq!(greeting, [255, 251, 39]);
    let mut query = vec![255, 250, 39, 1, 3];
    query.extend_from_slice(b"IBMASSOCPRT");
    query.extend_from_slice(&[255, 240]);
    peer.write_all(&query).unwrap();
    peer.flush().unwrap();
    // RFC 1572: undefined USERVAR is replied with IS USERVAR <name> SE (no VALUE byte 0x01).
    let mut expected = vec![255, 250, 39, 0, 3];
    expected.extend_from_slice(b"IBMASSOCPRT");
    expected.extend_from_slice(&[255, 240]);
    let mut received = vec![0; expected.len()];
    peer.read_exact(&mut received).unwrap();
    assert_eq!(received, expected);
}

#[test]
fn saved_printer_options_are_scoped_validated_and_committed_as_one_snapshot() {
    let web = dist();
    let data = tempfile::tempdir().unwrap();
    let server = RunningServer::start_with_access(
        &ServerOptions {
            web_root: web.path().into(),
            port: 0,
            state_dir: Some(data.path().join("state")),
        },
        Authentication::Local,
        None,
        &AtomicBool::new(false),
    )
    .unwrap();
    let path = "/api/settings";
    let version = read_settings(&server, path, &[])["version"].clone();
    let mut fixture = settings_fixture("plaintext");
    for (session, options) in [
        (0, json!({})),
        (1, json!([])),
        (1, json!("confirm")),
        (1, json!({"output_mode":"automatic"})),
        (1, json!({"transform_to":"*HP4_suffix"})),
        (1, json!({"transform_to":"*"})),
        (1, json!({"transform_to":"../synthetic"})),
        (1, json!({"auto_pdf_directory":"synthetic-directory"})),
        (1, json!({"printer_queue":"synthetic-queue"})),
        (1, json!({"password":"synthetic-invalid-settings-field"})),
    ] {
        let mut invalid = fixture.clone();
        invalid["sessions"][session]["printer_options"] = options;
        let rejected = save_settings(&server, path, &[], &version, invalid);
        assert_eq!(account_json(&rejected, 400)["code"], "INVALID_REQUEST");
        assert_eq!(read_settings(&server, path, &[])["version"], version);
    }
    let mut invalid = fixture.clone();
    invalid["sessions"][1]["ccsid"] = json!(65535);
    account_json(&save_settings(&server, path, &[], &version, invalid), 400);
    let mut invalid = fixture.clone();
    invalid["sessions"][1]["device"] = json!("PR==");
    account_json(&save_settings(&server, path, &[], &version, invalid), 400);
    assert_eq!(read_settings(&server, path, &[])["version"], version);
    fixture["sessions"][1]["device"] = json!("PRINT1");
    fixture["sessions"][1]["ccsid"] = json!(939);
    let printer_options = json!({"output_mode":"confirm","transform_to":"*HP4"});
    fixture["sessions"][1]["printer_options"] = printer_options.clone();
    account_json(
        &save_settings(&server, path, &[], &version, fixture.clone()),
        200,
    );
    account_json(&save_settings(&server, path, &[], &version, fixture), 409);
    let saved = read_settings(&server, "/api/settings/sessions/printer", &[]);
    assert_eq!(saved["readiness"], "ready");
    assert_eq!(saved["session"]["printer_options"], printer_options);
    assert_eq!(saved["session"]["ccsid"], 939);
    assert_eq!(saved["session"]["device"], "PRINT1");
    account_json(
        &account_request(
            &server,
            "GET",
            "/api/settings/sessions/printer?scope=shared",
            false,
            &[],
            None,
        ),
        404,
    );
}

#[test]
fn recreating_an_id_never_inherits_retained_personal_settings() {
    let (web, data, server) = accounts_server();
    let login = sign_in(&server, "root-admin", ACCOUNT_PASSWORD);
    let admin = [("Cookie", wire_cookie(&login))];
    let account = || json!({"id":"former-owner","role":"user","password":ACCOUNT_PASSWORD});
    account_json(
        &account_request(
            &server,
            "POST",
            "/api/accounts",
            true,
            &admin,
            Some(account()),
        ),
        200,
    );
    let login = sign_in(&server, "former-owner", ACCOUNT_PASSWORD);
    let user = [("Cookie", wire_cookie(&login))];
    let baseline = read_settings(&server, "/api/settings", &user);
    account_json(
        &save_settings(
            &server,
            "/api/settings",
            &user,
            &baseline["version"],
            settings_fixture("plaintext"),
        ),
        200,
    );
    account_json(
        &account_request(
            &server,
            "DELETE",
            "/api/accounts/former-owner",
            true,
            &admin,
            None,
        ),
        200,
    );
    account_json(
        &account_request(
            &server,
            "POST",
            "/api/accounts",
            true,
            &admin,
            Some(account()),
        ),
        409,
    );
    account_json(&sign_in(&server, "former-owner", ACCOUNT_PASSWORD), 401);
    drop(server);
    let restored = strict_start(&ServerOptions {
        web_root: web.path().into(),
        port: 0,
        state_dir: Some(data.path().join("state")),
    })
    .unwrap();
    let login = sign_in(&restored, "root-admin", ACCOUNT_PASSWORD);
    let admin = [("Cookie", wire_cookie(&login))];
    account_json(
        &account_request(
            &restored,
            "POST",
            "/api/accounts",
            true,
            &admin,
            Some(account()),
        ),
        409,
    );
    account_json(&sign_in(&restored, "former-owner", ACCOUNT_PASSWORD), 401);
    let old = read_settings(&restored, "/api/settings?owner=former-owner", &admin);
    assert_eq!(old["configuration"]["sessions"][0]["id"], "display");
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
    for (method, path) in [("POST", "/healthz"), ("GET", "/ws")] {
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
    let mut child = Command::new(env!("CARGO_BIN_EXE_rs5250-server"))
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
fn embedded_vue_assets_are_served_without_web_root() {
    let mut server = RunningServer::start(&ServerOptions {
        web_root: std::path::PathBuf::new(),
        port: 0,
        state_dir: None,
    })
    .unwrap();
    let health = request(&server, "GET", "/healthz");
    assert_eq!(health.status, 200);
    let root = request(&server, "GET", "/");
    assert_eq!(root.status, 200);
    let html = String::from_utf8(root.body).unwrap();
    assert!(html.trim_start().to_ascii_lowercase().starts_with("<!doctype html>"));
    assert!(html.contains("/assets/"));
    server.shutdown();
}

#[test]
fn common_parser_rejects_unknown_duplicate_missing_and_invalid_options() {
    for input in [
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
        arguments::parse(Vec::<OsString>::new(), &[])
            .unwrap()
            .options
            .web_root,
        Path::new("")
    );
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
fn built_vue_shaped_static_assets_are_served_with_healthz() {
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join("assets")).unwrap();
    fs::write(
        dir.path().join("index.html"),
        "<!doctype html><div id=\"app\"></div><script type=\"module\" src=\"/assets/main.js\"></script><link rel=\"stylesheet\" href=\"/assets/main.css\">",
    )
    .unwrap();
    fs::write(dir.path().join("assets/main.js"), "console.log('ok');").unwrap();
    fs::write(dir.path().join("assets/main.css"), "body{}").unwrap();
    let server = start(dir.path());
    let index = request(&server, "GET", "/");
    let html = String::from_utf8(index.body).unwrap();
    assert!(html.contains("id=\"app\""));
    for asset in ["/assets/main.js", "/assets/main.css"] {
        let reply = request(&server, "GET", asset);
        assert_eq!(reply.status, 200);
        assert!(!reply.body.is_empty());
    }
    assert_eq!(
        serde_json::from_slice::<Value>(&request(&server, "GET", "/healthz").body).unwrap(),
        json!({"status":"ok"})
    );
}

fn terminal_request(
    server: &RunningServer,
    method: &str,
    suffix: &str,
    handle: Option<&str>,
    body: Option<Value>,
) -> Reply {
    let authority = address(server).to_string();
    let origin = server.url().trim_end_matches('/');
    let mut headers = vec![("Host", authority.as_str()), ("Origin", origin)];
    if let Some(handle) = handle {
        headers.push(("X-Ts5250-Connection", handle));
    }
    let json = body.map_or_else(Vec::new, |body| {
        headers.push(("Content-Type", "application/json"));
        serde_json::to_vec(&body).unwrap()
    });
    request_with(
        server,
        method,
        &format!("/api/terminal{suffix}"),
        &headers,
        &json,
    )
}

fn terminal_json(reply: &Reply, status: u16) -> Value {
    assert_eq!(reply.status, status);
    assert_eq!(reply.headers["cache-control"], "no-store");
    serde_json::from_slice(&reply.body).unwrap()
}

fn terminal_view(
    server: &RunningServer,
    handle: &str,
    predicate: impl Fn(&Value) -> bool,
) -> Value {
    let until = Instant::now() + Duration::from_secs(3);
    loop {
        let reply = terminal_request(server, "GET", "", Some(handle), None);
        let display = terminal_json(&reply, 200);
        assert_ne!(display["state"], "failed");
        if predicate(&display["view"]) {
            return display["view"].clone();
        }
        assert!(Instant::now() <= until, "display did not publish");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn terminal_peer(listener: &TcpListener) -> TcpStream {
    let until = Instant::now() + Duration::from_secs(3);
    loop {
        match listener.accept() {
            Ok((peer, _)) => {
                peer.set_nonblocking(false).unwrap();
                peer.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
                return peer;
            }
            Err(error)
                if error.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < until =>
            {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(error) => panic!("terminal peer did not connect: {error}"),
        }
    }
}

fn terminal_host_record(peer: &mut impl Write, body: &[u8]) {
    use ts5250_tn5250::protocol::gds::{RecordOptions, build_record};
    let mut data = Vec::new();
    for byte in build_record(2, body, RecordOptions::default()).unwrap() {
        data.push(byte);
        if byte == 255 {
            data.push(byte);
        }
    }
    data.extend([255, 239]);
    peer.write_all(&data).unwrap();
}

fn terminal_host_reply(peer: &mut impl Read) -> Vec<u8> {
    let mut data = Vec::new();
    loop {
        let mut byte = [0];
        peer.read_exact(&mut byte).unwrap();
        if byte == [255] {
            peer.read_exact(&mut byte).unwrap();
            if byte == [239] {
                return data;
            }
            assert_eq!(byte, [255]);
        }
        data.push(byte[0]);
        assert!(data.len() <= usize::from(u16::MAX));
    }
}

fn configured_terminal_peer(peer: &mut (impl Read + Write)) {
    peer.write_all(&[255, 253, 0, 255, 251, 0]).unwrap();
    let mut bytes = [0; 6];
    peer.read_exact(&mut bytes).unwrap();
    assert_eq!(bytes, [255, 251, 0, 255, 253, 0]);
    terminal_host_record(
        peer,
        &[
            4, 0x11, 0, 8, 0x11, 1, 1, 0xc1, 0x11, 4, 9, 0x1d, 0x48, 0, 0x20, 0, 6, 0x13, 4, 10,
        ],
    );
    peer.flush().unwrap();
}

fn saved_connect(server: &RunningServer, proof: &[(&str, &str)]) -> String {
    account_json(&start_saved(server, proof, "display"), 202)["handle"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn start_saved(server: &RunningServer, proof: &[(&str, &str)], session: &str) -> Reply {
    account_request(
        server,
        "POST",
        "/api/terminals",
        true,
        proof,
        Some(json!({"session": session})),
    )
}

#[track_caller]
fn saved_display(
    server: &RunningServer,
    proof: &[(&str, &str)],
    path: &str,
    ready: impl Fn(&Value) -> bool,
) -> Value {
    let deadline = Instant::now()
        + if cfg!(windows) {
            Duration::from_secs(10)
        } else {
            Duration::from_secs(3)
        };
    loop {
        let current = read_settings(server, path, proof);
        if ready(&current) {
            return current;
        }
        assert!(
            Instant::now() < deadline,
            "saved terminal did not publish the expected state"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn peer_closed(peer: &mut TcpStream) {
    match peer.read(&mut [0]) {
        Ok(0) => {}
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::ConnectionAborted
            ) => {}
        _ => panic!("terminal socket was not released without sending an extra byte"),
    }
}

fn tls_host(cert: Vec<u8>, key: Vec<u8>) -> std::sync::Arc<rustls::ServerConfig> {
    use rustls::{
        ServerConfig,
        pki_types::{CertificateDer, PrivatePkcs8KeyDer},
    };
    let config = ServerConfig::builder_with_provider(std::sync::Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(
        vec![CertificateDer::from(cert)],
        PrivatePkcs8KeyDer::from(key).into(),
    )
    .unwrap();
    std::sync::Arc::new(config)
}

fn host_3270_frame(peer: &mut impl Write, body: &[u8]) {
    let mut encoded = Vec::new();
    for &byte in body {
        encoded.push(byte);
        if byte == 255 {
            encoded.push(byte);
        }
    }
    encoded.extend([255, 239]);
    peer.write_all(&encoded).unwrap();
    peer.flush().unwrap();
}

fn host_3270_screen(peer: &mut (impl Read + Write)) {
    peer.write_all(&[255, 253, 25, 255, 251, 25, 255, 253, 0, 255, 251, 0])
        .unwrap();
    peer.flush().unwrap();
    let mut negotiation = [0; 12];
    peer.read_exact(&mut negotiation).unwrap();
    assert_eq!(
        negotiation,
        [255, 251, 25, 255, 253, 25, 255, 251, 0, 255, 253, 0]
    );
    // Alternate write. A protected label, two editable fields including a
    // hidden field, and a final protected field share the first row.
    host_3270_frame(
        peer,
        &[
            0x7e, 0xc2, 0x1d, 0xe0, 0x28, 0x42, 0xf6, 0xc1, 0x11, 0x40, 0x4a, 0x1d, 0xc0, 0x13,
            0x11, 0x40, 0x50, 0x1d, 0xcc, 0xe2, 0xc5, 0xc3, 0xd9, 0xc5, 0xe3, 0x11, 0x40, 0x5e,
            0x1d, 0xe0,
        ],
    );
}

fn native_terminals_server(ca: Option<&Path>) -> (TempDir, TempDir, RunningServer) {
    let web = dist();
    let data = tempfile::tempdir().unwrap();
    let server = RunningServer::start_with_access(
        &ServerOptions {
            web_root: web.path().into(),
            port: 0,
            state_dir: Some(data.path().join("state")),
        },
        Authentication::Local,
        ca,
        &AtomicBool::new(false),
    )
    .unwrap();
    (web, data, server)
}

fn install_native_terminals(server: &RunningServer, listener: &TcpListener, security: &str) {
    let version = read_settings(server, "/api/settings", &[])["version"].clone();
    let mut fixture = multiprotocol_settings(security);
    fixture["systems"][0]["endpoint"]["port"] = json!(listener.local_addr().unwrap().port());
    fixture["sessions"][3]["display_options"] =
        json!({"protocol":"vt","rows":25,"columns":81,"encoding":"utf8"});
    account_json(
        &save_settings(server, "/api/settings", &[], &version, fixture),
        200,
    );
}

fn native_terminal_path(server: &RunningServer, session: &str) -> String {
    let started = account_json(&start_saved(server, &[], session), 202);
    format!("/api/terminals/{}", started["handle"].as_str().unwrap())
}

fn native_terminal_input(
    server: &RunningServer,
    path: &str,
    version: &Value,
    action: Value,
) -> Reply {
    account_request(
        server,
        "POST",
        &format!("{path}/input"),
        true,
        &[],
        Some(json!({"version":version, "action":action})),
    )
}

fn fixed_listener() -> TcpListener {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    listener
}

#[test]
fn saved_tn3270_projects_fields_and_uses_native_edit_and_aid() {
    let (_web, _data, server) = native_terminals_server(None);
    let listener = fixed_listener();
    install_native_terminals(&server, &listener, "plaintext");
    let path = native_terminal_path(&server, "mainframe");
    let mut peer = terminal_peer(&listener);
    host_3270_screen(&mut peer);
    let open = saved_display(&server, &[], &path, |state| state["view"]["rows"] == 27);
    assert_eq!(open["protocol"], "tn3270");
    let screen = &open["view"];
    assert_eq!(screen["cols"], 132);
    assert_eq!(screen["cursor"], 11);
    assert_eq!(screen["locked"], false);
    assert_eq!(screen["cells"][1], json!(["A", 1, 3, null, 128]));
    for cell in &screen["cells"].as_array().unwrap()[17..23] {
        assert_eq!(cell, &json!([null, 1, null, null, 256]));
    }
    let start = &screen["version"];
    let edit = account_json(
        &native_terminal_input(&server, &path, start, json!({"type":"text","text":"B"})),
        200,
    );
    assert_eq!(edit["aid"], "none");
    assert_eq!(edit["next"]["view"]["cells"][11][0], "B");
    let stale = native_terminal_input(&server, &path, start, json!({"type":"key","key":"tab"}));
    assert_eq!(account_json(&stale, 409)["code"], "STALE_DISPLAY");
    let tab = account_json(
        &native_terminal_input(
            &server,
            &path,
            &edit["next"]["view"]["version"],
            json!({"type":"key","key":"tab"}),
        ),
        200,
    );
    assert_eq!(tab["next"]["view"]["input_masked"], true);
    let typed = account_json(
        &native_terminal_input(
            &server,
            &path,
            &tab["next"]["view"]["version"],
            json!({"type":"text","text":"D"}),
        ),
        200,
    );
    assert_eq!(typed["next"]["view"]["cells"][17][0], Value::Null);
    let aid = account_json(
        &native_terminal_input(
            &server,
            &path,
            &typed["next"]["view"]["version"],
            json!({"type":"aid","key":"Enter"}),
        ),
        200,
    );
    assert_eq!(aid["aid"], "flushed");
    assert_eq!(aid["next"]["view"]["locked"], true);
    let wire = terminal_host_reply(&mut peer);
    assert_eq!(wire[0], 0x7d);
    assert!(
        wire.windows(4)
            .any(|field| field == [0x11, 0x40, 0x4b, 0xc2])
    );
    assert!(
        wire.windows(4)
            .any(|field| field == [0x11, 0x40, 0xd1, 0xc4])
    );
    let locked = account_json(
        &native_terminal_input(
            &server,
            &path,
            &aid["next"]["view"]["version"],
            json!({"type":"key","key":"tab"}),
        ),
        200,
    );
    assert_eq!(locked["outcome"], "rejected");
    account_json(
        &account_request(&server, "DELETE", &path, true, &[], None),
        200,
    );
    peer_closed(&mut peer);
}

#[test]
fn saved_vt_keeps_stream_input_order_and_fences_confirmed_mode_changes() {
    let (_web, _data, server) = native_terminals_server(None);
    let listener = fixed_listener();
    install_native_terminals(&server, &listener, "plaintext");
    let path = native_terminal_path(&server, "shell");
    let mut peer = terminal_peer(&listener);
    peer.write_all("\x1b[31;48;2;1;2;3mX\x1b[0m界\x1b[8mZ\x1b[0m\r\nB".as_bytes())
        .unwrap();
    let open = saved_display(&server, &[], &path, |state| {
        state["view"]["cells"][0][0] == "X"
    });
    assert_eq!(open["protocol"], "vt");
    let view = &open["view"];
    assert_eq!(
        (view["rows"].as_u64(), view["cols"].as_u64()),
        (Some(25), Some(81))
    );
    assert_eq!(view["cells"][0], json!(["X", 1, 1, [1, 2, 3], 0]));
    assert_eq!(view["cells"][1][0], "界");
    assert_eq!(view["cells"][1][1], 2);
    assert_eq!(view["cells"][2][1], 0);
    assert_eq!(view["cells"][3][0], Value::Null);
    assert_eq!(view["cells"][81][0], "B");
    let original_token = view["input_version"].clone();
    peer.write_all(b"Q").unwrap();
    let newer = saved_display(&server, &[], &path, |state| {
        state["view"]["cells"][82][0] == "Q"
    });
    assert_ne!(newer["view"]["version"], view["version"]);
    assert_eq!(newer["view"]["input_version"], original_token);
    let text = native_terminal_input(
        &server,
        &path,
        &original_token,
        json!({"type":"text","text":"hi"}),
    );
    assert_eq!(account_json(&text, 200)["aid"], "flushed");
    let key = native_terminal_input(
        &server,
        &path,
        &original_token,
        json!({"type":"key","key":"F2"}),
    );
    assert_eq!(account_json(&key, 200)["aid"], "flushed");
    let mut input = [0; 5];
    peer.read_exact(&mut input).unwrap();
    assert_eq!(&input, b"hi\x1bOQ");

    peer.write_all(&[255, 253, 31]).unwrap();
    let mut window = [0; 12];
    peer.read_exact(&mut window).unwrap();
    assert_eq!(window, [255, 251, 31, 255, 250, 31, 0, 81, 0, 25, 255, 240]);
    let negotiated = saved_display(&server, &[], &path, |state| {
        state["view"]["input_version"] != original_token
    });
    assert_ne!(negotiated["view"]["version"], newer["view"]["version"]);
    let stale = native_terminal_input(
        &server,
        &path,
        &original_token,
        json!({"type":"key","key":"enter"}),
    );
    assert_eq!(account_json(&stale, 409)["code"], "STALE_DISPLAY");
    peer.write_all(b"\x1b[?1049h\x1b[?2004h\x1b[?25l\x1b[HA")
        .unwrap();
    let alternate = saved_display(&server, &[], &path, |state| {
        state["view"]["cells"][0][0] == "A"
    });
    assert_eq!(alternate["view"]["alternate"], true);
    assert_eq!(alternate["view"]["cursor"], Value::Null);
    let token = &alternate["view"]["input_version"];
    let paste = native_terminal_input(&server, &path, token, json!({"type":"paste","text":"CD"}));
    let paste = account_json(&paste, 200);
    assert_eq!(paste["aid"], "flushed");
    let mut wire = [0; 14];
    peer.read_exact(&mut wire).unwrap();
    assert_eq!(&wire, b"\x1b[200~CD\x1b[201~");
    let resize = native_terminal_input(
        &server,
        &path,
        &paste["next"]["view"]["version"],
        json!({"type":"resize","rows":128,"columns":512}),
    );
    let resized = account_json(&resize, 200);
    assert_eq!(resized["aid"], "flushed");
    let screen = &resized["next"]["view"];
    assert_eq!(screen["cells"].as_array().unwrap().len(), 65_536);
    assert_ne!(screen["input_version"], *token);
    let mut wire = [0; 9];
    peer.read_exact(&mut wire).unwrap();
    assert_eq!(wire, [255, 250, 31, 2, 0, 0, 128, 255, 240]);
    account_json(
        &account_request(&server, "DELETE", &path, true, &[], None),
        200,
    );
    peer_closed(&mut peer);
}

#[test]
fn saved_terminal_owner_limit_is_shared_by_all_three_protocols() {
    let (_web, _data, server) = native_terminals_server(None);
    let listener = fixed_listener();
    install_native_terminals(&server, &listener, "plaintext");
    let mut live = Vec::new();
    for session in ["display", "mainframe", "shell", "shell"] {
        let path = native_terminal_path(&server, session);
        let mut peer = terminal_peer(&listener);
        match session {
            "display" => configured_terminal_peer(&mut peer),
            "mainframe" => host_3270_screen(&mut peer),
            _ => peer.write_all(b"VT").unwrap(),
        }
        saved_display(&server, &[], &path, |state| !state["view"].is_null());
        live.push((path, peer));
    }
    assert_eq!(
        account_json(&start_saved(&server, &[], "mainframe"), 409)["code"],
        "BUSY"
    );
    let list = read_settings(&server, "/api/terminals", &[]);
    let mut protocols: Vec<_> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["protocol"].as_str().unwrap())
        .collect();
    protocols.sort_unstable();
    assert_eq!(protocols, ["tn3270", "tn5250", "vt", "vt"]);
    for (path, mut peer) in live {
        account_json(
            &account_request(&server, "DELETE", &path, true, &[], None),
            200,
        );
        peer_closed(&mut peer);
    }
}

#[test]
fn saved_tn3270_and_vt_verify_tls_identity_without_plaintext_fallback() {
    const CA: &[u8] = include_bytes!("../../hostserver/tests/data/client_tls/ca.der");
    const OTHER_CA: &[u8] = include_bytes!("../../hostserver/tests/data/client_tls/other-ca.der");
    const CERT: &[u8] = include_bytes!("../../hostserver/tests/data/client_tls/server.der");
    const KEY: &[u8] = include_bytes!("../../hostserver/tests/data/client_tls/server-key.der");
    const WRONG_NAME: &[u8] =
        include_bytes!("../../hostserver/tests/data/client_tls/wrong-name.der");
    const WRONG_KEY: &[u8] =
        include_bytes!("../../hostserver/tests/data/client_tls/wrong-name-key.der");
    let certs = tempfile::tempdir().unwrap();
    let trust = certs.path().join("ca.der");
    for (ca, cert, key, valid) in [
        (CA, CERT, KEY, true),
        (CA, WRONG_NAME, WRONG_KEY, false),
        (OTHER_CA, CERT, KEY, false),
    ] {
        fs::write(&trust, ca).unwrap();
        for session in ["mainframe", "shell"] {
            let (_web, _data, server) = native_terminals_server(Some(&trust));
            let listener = fixed_listener();
            let config = tls_host(cert.to_vec(), key.to_vec());
            install_native_terminals(&server, &listener, "tls");
            let path = native_terminal_path(&server, session);
            let mut peer = terminal_peer(&listener);
            if valid {
                let peer = std::thread::spawn(move || {
                    let connection = rustls::ServerConnection::new(config).unwrap();
                    let mut stream = rustls::StreamOwned::new(connection, peer);
                    if session == "mainframe" {
                        host_3270_screen(&mut stream);
                    } else {
                        stream.write_all(b"VT").unwrap();
                        stream.flush().unwrap();
                    }
                    match stream.read(&mut [0]) {
                        Ok(0) => {}
                        Err(error)
                            if matches!(
                                error.kind(),
                                std::io::ErrorKind::UnexpectedEof
                                    | std::io::ErrorKind::ConnectionReset
                            ) => {}
                        _ => panic!("native TLS did not close"),
                    }
                });
                saved_display(&server, &[], &path, |state| {
                    state["view"]["cells"][usize::from(session == "mainframe")][0].as_str()
                        == Some(if session == "mainframe" { "A" } else { "V" })
                });
                account_json(
                    &account_request(&server, "DELETE", &path, true, &[], None),
                    200,
                );
                peer.join().unwrap();
            } else {
                let mut tls = rustls::ServerConnection::new(config).unwrap();
                assert!(tls.complete_io(&mut peer).is_err());
                let failed = saved_display(&server, &[], &path, |state| state["state"] == "failed");
                assert_eq!(failed, json!({"state":"failed","reason":"tls"}));
                assert_eq!(
                    listener.accept().unwrap_err().kind(),
                    std::io::ErrorKind::WouldBlock
                );
            }
        }
    }
}

#[test]
fn saved_tn3270_protocol_failure_replaces_its_previous_view() {
    let (_web, _data, server) = native_terminals_server(None);
    let listener = fixed_listener();
    install_native_terminals(&server, &listener, "plaintext");
    let path = native_terminal_path(&server, "mainframe");
    let mut peer = terminal_peer(&listener);
    host_3270_screen(&mut peer);
    saved_display(&server, &[], &path, |state| state["view"]["rows"] == 27);
    host_3270_frame(&mut peer, &[0xf5, 0xc2, 0x11]);
    let failed = saved_display(&server, &[], &path, |state| state["state"] == "failed");
    assert_eq!(failed, json!({"state":"failed","reason":"protocol"}));
    peer_closed(&mut peer);
}

#[test]
fn saved_tls_uses_verified_transport_and_does_not_retry_in_plaintext() {
    const CA: &[u8] = include_bytes!("../../hostserver/tests/data/client_tls/ca.der");
    let web = dist();
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("state");
    let ca = data.path().join("fixture-ca.der");
    fs::write(&ca, CA).unwrap();
    let options = ServerOptions {
        web_root: web.path().into(),
        port: 0,
        state_dir: Some(root),
    };
    let mut server = RunningServer::start_with_access(
        &options,
        Authentication::Local,
        Some(&ca),
        &AtomicBool::new(false),
    )
    .unwrap();
    let path = "/api/settings";
    for (valid, cert, key) in [
        (
            true,
            include_bytes!("../../hostserver/tests/data/client_tls/server.der").as_slice(),
            include_bytes!("../../hostserver/tests/data/client_tls/server-key.der").as_slice(),
        ),
        (
            false,
            include_bytes!("../../hostserver/tests/data/client_tls/wrong-name.der").as_slice(),
            include_bytes!("../../hostserver/tests/data/client_tls/wrong-name-key.der").as_slice(),
        ),
    ] {
        let socket = TcpListener::bind("127.0.0.1:0").unwrap();
        socket.set_nonblocking(true).unwrap();
        let config = tls_host(cert.to_vec(), key.to_vec());
        let mut saved = settings_fixture("tls");
        saved["systems"][0]["endpoint"]["port"] = json!(socket.local_addr().unwrap().port());
        let settings = read_settings(&server, path, &[]);
        account_json(
            &save_settings(&server, path, &[], &settings["version"], saved),
            200,
        );
        let handle = saved_connect(&server, &[]);
        let session = format!("/api/terminals/{handle}");
        let mut peer = terminal_peer(&socket);
        if valid {
            let peer = std::thread::spawn(move || {
                let connection = rustls::ServerConnection::new(config).unwrap();
                let mut stream = rustls::StreamOwned::new(connection, peer);
                configured_terminal_peer(&mut stream);
                match stream.read(&mut [0]) {
                    Ok(0) => {}
                    Err(error)
                        if matches!(
                            error.kind(),
                            std::io::ErrorKind::UnexpectedEof | std::io::ErrorKind::ConnectionReset
                        ) => {}
                    _ => panic!("native TLS connection did not close"),
                }
            });
            let view = saved_display(&server, &[], &session, |state| !state["view"].is_null());
            assert_eq!(view["view"]["cells"][0][0], "A");
            let closed = account_request(&server, "DELETE", &session, true, &[], None);
            assert_eq!(account_json(&closed, 200)["state"], "closed");
            peer.join().unwrap();
        } else {
            let mut tls = rustls::ServerConnection::new(config).unwrap();
            assert!(tls.complete_io(&mut peer).is_err());
            assert_eq!(
                saved_display(&server, &[], &session, |state| state["state"] == "failed")["state"],
                "failed"
            );
            assert_eq!(
                socket.accept().unwrap_err().kind(),
                std::io::ErrorKind::WouldBlock
            );
        }
    }
    server.shutdown();
}

#[test]
fn ended_saved_terminals_release_the_owner_capacity_without_manual_disconnect() {
    let web = dist();
    let root = tempfile::tempdir().unwrap();
    let server = RunningServer::start(&ServerOptions {
        web_root: web.path().into(),
        port: 0,
        state_dir: Some(root.path().join("state")),
    })
    .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let mut fixture = settings_fixture("plaintext");
    fixture["systems"][0]["endpoint"]["port"] = json!(listener.local_addr().unwrap().port());
    let path = "/api/settings";
    let version = read_settings(&server, path, &[]);
    account_json(
        &save_settings(&server, path, &[], &version["version"], fixture),
        200,
    );
    let mut history = Vec::new();
    for _ in 0..6 {
        let handle = saved_connect(&server, &[]);
        let mut peer = terminal_peer(&listener);
        configured_terminal_peer(&mut peer);
        let path = format!("/api/terminals/{handle}");
        saved_display(&server, &[], &path, |snapshot| !snapshot["view"].is_null());
        drop(peer);
        saved_display(&server, &[], &path, |snapshot| {
            snapshot["state"] == "closed"
        });
        history.push(handle);
    }
    let list = read_settings(&server, "/api/terminals", &[]);
    assert!(
        list.as_array()
            .unwrap()
            .iter()
            .all(|entry| entry["state"] == "closed")
    );
    assert_eq!(list.as_array().unwrap().len(), history.len());
    let goodbye = format!("/api/terminals/{}", history[0]);
    account_json(
        &account_request(&server, "DELETE", &goodbye, true, &[], None),
        200,
    );
    terminal_json(
        &account_request(&server, "GET", &goodbye, false, &[], None),
        404,
    );
}

#[test]
fn abandoned_saved_connect_releases_the_host_and_the_unclaimed_slot() {
    let web = dist();
    let data = tempfile::tempdir().unwrap();
    let server = RunningServer::start(&ServerOptions {
        web_root: web.path().into(),
        port: 0,
        state_dir: Some(data.path().join("state")),
    })
    .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let path = "/api/settings";
    let mut config = settings_fixture("plaintext");
    config["systems"][0]["endpoint"]["port"] = json!(listener.local_addr().unwrap().port());
    let version = read_settings(&server, path, &[])["version"].clone();
    account_json(&save_settings(&server, path, &[], &version, config), 200);
    let mut opening = TcpStream::connect(address(&server)).unwrap();
    let body = br#"{"session":"display"}"#;
    write!(opening,
        "POST /api/terminals HTTP/1.0\r\nHost: {}\r\nOrigin: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
        address(&server), server.url().trim_end_matches('/'), body.len()
    ).unwrap();
    opening.write_all(body).unwrap();
    let mut host = terminal_peer(&listener);
    // The View abandoned the POST without acquiring its response handle.
    drop(opening);
    host.set_read_timeout(Some(Duration::from_secs(14)))
        .unwrap();
    peer_closed(&mut host);
    saved_display(&server, &[], "/api/terminals", |list| list == &json!([]));
    let replacement = saved_connect(&server, &[]);
    let path = format!("/api/terminals/{replacement}");
    let mut host = terminal_peer(&listener);
    configured_terminal_peer(&mut host);
    saved_display(&server, &[], &path, |snapshot| !snapshot["view"].is_null());
    account_json(
        &account_request(&server, "DELETE", &path, true, &[], None),
        200,
    );
    peer_closed(&mut host);
}

#[test]
fn saved_terminal_registry_enforces_ownership_and_retires_only_the_revoked_grant() {
    let (_web, _data, server) = accounts_server();
    let admin_login = sign_in(&server, "root-admin", ACCOUNT_PASSWORD);
    let admin = [("Cookie", wire_cookie(&admin_login))];
    for id in ["owner", "visitor"] {
        let reply = account_request(
            &server,
            "POST",
            "/api/accounts",
            true,
            &admin,
            Some(json!({"id":id,"role":"user","password":ACCOUNT_PASSWORD})),
        );
        account_json(&reply, 200);
    }
    let owner_login = sign_in(&server, "owner", ACCOUNT_PASSWORD);
    let owner = [("Cookie", wire_cookie(&owner_login))];
    let visitor_login = sign_in(&server, "visitor", ACCOUNT_PASSWORD);
    let visitor = [("Cookie", wire_cookie(&visitor_login))];
    let issue = account_request(
        &server,
        "POST",
        "/api/accounts/owner/bearer",
        true,
        &admin,
        None,
    );
    let token = account_json(&issue, 200);
    let authorization = format!("Bearer {}", token["bearer"].as_str().unwrap());
    let alternate = [("Authorization", authorization.as_str())];
    let peer = TcpListener::bind("127.0.0.1:0").unwrap();
    peer.set_nonblocking(true).unwrap();
    let mut config = settings_fixture("plaintext");
    config["systems"][0]["endpoint"]["port"] = json!(peer.local_addr().unwrap().port());
    let current = read_settings(&server, "/api/settings", &owner);
    account_json(
        &save_settings(
            &server,
            "/api/settings",
            &owner,
            &current["version"],
            config,
        ),
        200,
    );
    let wrong = account_request(
        &server,
        "POST",
        "/api/terminals",
        true,
        &visitor,
        Some(json!({
            "session":"display","selection":{"owner":"owner"}
        })),
    );
    account_json(&wrong, 403);
    let first = saved_connect(&server, &owner);
    let mut first_peer = terminal_peer(&peer);
    configured_terminal_peer(&mut first_peer);
    let second = saved_connect(&server, &alternate);
    let mut second_peer = terminal_peer(&peer);
    configured_terminal_peer(&mut second_peer);
    let first_path = format!("/api/terminals/{first}");
    let second_path = format!("/api/terminals/{second}");
    let first_view = saved_display(&server, &owner, &first_path, |state| {
        !state["view"].is_null()
    });
    let second_view = saved_display(&server, &alternate, &second_path, |state| {
        !state["view"].is_null()
    });
    assert_eq!(first_view["view"]["cells"][0][0], "A");
    assert_eq!(second_view["view"]["cells"][0][0], "A");
    assert_eq!(
        read_settings(&server, "/api/terminals", &visitor),
        json!([])
    );
    assert_eq!(
        read_settings(&server, "/api/terminals", &admin)
            .as_array()
            .unwrap()
            .len(),
        0
    );
    assert_eq!(
        read_settings(&server, "/api/admin/sessions", &admin)
            .as_array()
            .unwrap()
            .len(),
        2
    );
    for (method, path) in [
        ("GET", first_path.clone()),
        ("DELETE", first_path.clone()),
        ("POST", format!("{first_path}/input")),
    ] {
        account_json(
            &account_request(&server, method, &path, true, &visitor, None),
            403,
        );
    }
    let input = format!("{first_path}/input");
    let text =
        json!({"version": first_view["view"]["version"], "action":{"type":"text","text":"Q"}});
    let applied = account_json(
        &account_request(&server, "POST", &input, true, &admin, Some(text.clone())),
        200,
    );
    assert_eq!(applied["applied"], 1);
    let stale = account_request(&server, "POST", &input, true, &owner, Some(text));
    assert_eq!(terminal_json(&stale, 409)["code"], "STALE_DISPLAY");
    let logged_out = account_request(
        &server,
        "DELETE",
        "/api/access/sessions/current",
        true,
        &owner,
        None,
    );
    assert_eq!(logged_out.status, 204);
    peer_closed(&mut first_peer);
    let gone = account_request(&server, "GET", &first_path, false, &admin, None);
    assert!(matches!(gone.status, 401 | 404));
    assert_eq!(
        read_settings(&server, &second_path, &alternate)["state"],
        "open"
    );
    assert_eq!(
        read_settings(&server, "/api/terminals", &admin)
            .as_array()
            .unwrap()
            .len(),
        0
    );
    assert_eq!(
        read_settings(&server, "/api/admin/sessions", &admin)
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let disconnected = account_request(&server, "DELETE", &second_path, false, &alternate, None);
    assert_eq!(account_json(&disconnected, 200)["state"], "closed");
    peer_closed(&mut second_peer);
}

fn printer_host_record(peer: &mut impl Write, opcode: u8, flags: u8, body: &[u8]) {
    use ts5250_tn5250::protocol::gds::{RecordOptions, build_record};
    let mut record = build_record(opcode, body, RecordOptions::default()).unwrap();
    record[7] = flags;
    if opcode == 0 {
        record[4] = 0x90;
    }
    let mut escaped = Vec::new();
    for byte in record {
        escaped.push(byte);
        if byte == 255 {
            escaped.push(255);
        }
    }
    escaped.extend([255, 239]);
    peer.write_all(&escaped).unwrap();
}

fn configured_printer(peer: &mut (impl Read + Write)) {
    configure_named_printer(peer, &[]);
}

fn configure_named_printer(peer: &mut (impl Read + Write), name: &[u8]) {
    peer.write_all(&[255, 253, 0, 255, 251, 0]).unwrap();
    peer.flush().unwrap();
    let mut greeting = [0; 6];
    peer.read_exact(&mut greeting).unwrap();
    assert_eq!(greeting, [255, 251, 0, 255, 253, 0]);
    let mut status = [0x40; 62];
    status[6..10].copy_from_slice(&[0xc9, 0xf9, 0xf0, 0xf2]);
    status[18..][..name.len()].copy_from_slice(name);
    printer_host_record(peer, 0, 0, &status);
    peer.flush().unwrap();
}

fn start_saved_printer(server: &RunningServer, proof: &[(&str, &str)], session: &str) -> Reply {
    account_request(
        server,
        "POST",
        "/api/printers",
        true,
        proof,
        Some(json!({"session": session})),
    )
}

fn printer_path(started: &Reply) -> String {
    let reply = account_json(started, 202);
    format!("/api/printers/{}", reply["handle"].as_str().unwrap())
}

fn save_printer_fixture(server: &RunningServer, proof: &[(&str, &str)], peer: &TcpListener) {
    let mut saved = settings_fixture("plaintext");
    saved["systems"][0]["endpoint"]["port"] = json!(peer.local_addr().unwrap().port());
    let path = "/api/settings";
    let version = read_settings(server, path, proof)["version"].clone();
    account_json(&save_settings(server, path, proof, &version, saved), 200);
}

fn associated_settings(display: &TcpListener, printer: &TcpListener) -> Value {
    let mut saved = settings_fixture("plaintext");
    saved["systems"][0]["endpoint"]["port"] = json!(display.local_addr().unwrap().port());
    saved["systems"].as_array_mut().unwrap().push(json!({
        "id":"printer-system","label":"Printer endpoint","endpoint":{
            "host":"127.0.0.1","port":printer.local_addr().unwrap().port(),"security":"plaintext"
        }
    }));
    saved["sessions"][1]["system"] = json!("printer-system");
    saved["sessions"][1]["device"] = json!("REQUESTED");
    saved["sessions"][0]["display_options"] = json!({
        "protocol":"tn5250","associated_printer":{"kind":"session","session":"printer"}
    });
    saved
}

fn save_associated_fixture(server: &RunningServer, display: &TcpListener, printer: &TcpListener) {
    let path = "/api/settings";
    let version = read_settings(server, path, &[])["version"].clone();
    let response = save_settings(
        server,
        path,
        &[],
        &version,
        associated_settings(display, printer),
    );
    account_json(&response, 200);
}

const ACTUAL_PRINTER_DEVICE: &[u8] = &[0xc1, 0xc3, 0xe3, 0xe4, 0xc1, 0xd3, 0xf1];

#[test]
fn association_respects_tls_on_either_connection_without_fallback() {
    const CA: &[u8] = include_bytes!("../../hostserver/tests/data/client_tls/ca.der");
    const OTHER_CA: &[u8] = include_bytes!("../../hostserver/tests/data/client_tls/other-ca.der");
    const VALID: &[u8] = include_bytes!("../../hostserver/tests/data/client_tls/server.der");
    const VALID_KEY: &[u8] =
        include_bytes!("../../hostserver/tests/data/client_tls/server-key.der");
    const WRONG_NAME: &[u8] =
        include_bytes!("../../hostserver/tests/data/client_tls/wrong-name.der");
    const WRONG_KEY: &[u8] =
        include_bytes!("../../hostserver/tests/data/client_tls/wrong-name-key.der");

    for (ca, certificate, key, accepted, printer_tls) in [
        (CA, VALID, VALID_KEY, true, true),
        (CA, WRONG_NAME, WRONG_KEY, false, true),
        (OTHER_CA, VALID, VALID_KEY, false, true),
        (CA, VALID, VALID_KEY, true, false),
        (CA, WRONG_NAME, WRONG_KEY, false, false),
    ] {
        let trust_dir = tempfile::tempdir().unwrap();
        let trust = trust_dir.path().join("association-fixture-ca.der");
        fs::write(&trust, ca).unwrap();
        let (_web, _data, server) = native_terminals_server(Some(&trust));
        let display_listener = fixed_listener();
        let printer_listener = fixed_listener();
        let mut fixture = associated_settings(&display_listener, &printer_listener);
        let tls_system = usize::from(printer_tls);
        fixture["systems"][tls_system]["endpoint"]["security"] = json!("tls");
        let settings = "/api/settings";
        let version = read_settings(&server, settings, &[])["version"].clone();
        account_json(
            &save_settings(&server, settings, &[], &version, fixture),
            200,
        );
        let path = format!("/api/terminals/{}", saved_connect(&server, &[]));
        read_settings(&server, &path, &[]);
        let mut printer = terminal_peer(&printer_listener);
        let mut tls =
            rustls::ServerConnection::new(tls_host(certificate.to_vec(), key.to_vec())).unwrap();
        assert_eq!(
            display_listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        let settle_ready = || {
            saved_display(&server, &[], &path, |item| !item["view"].is_null());
            assert_eq!(
                read_settings(&server, &format!("{path}/printer"), &[])["state"],
                "ready"
            );
            account_json(
                &account_request(&server, "DELETE", &path, true, &[], None),
                200,
            );
        };
        let settle_failed = || {
            let failed = saved_display(&server, &[], &path, |item| item["state"] == "failed");
            assert_eq!(
                read_settings(&server, &format!("{path}/printer"), &[]),
                json!({"state":"unavailable"})
            );
            failed
        };
        if printer_tls {
            if accepted {
                let mut printer = rustls::StreamOwned::new(tls, printer);
                configure_named_printer(&mut printer, ACTUAL_PRINTER_DEVICE);
                let mut display = terminal_peer(&display_listener);
                expect_associated_device(&mut display, b"ACTUAL1");
                configured_terminal_peer(&mut display);
                settle_ready();
                peer_closed(&mut display);
                tls_peer_closed(&mut printer);
            } else {
                assert!(tls.complete_io(&mut printer).is_err());
                let mut display = terminal_peer(&display_listener);
                expect_no_associated_device(&mut display);
                configured_terminal_peer(&mut display);
                saved_display(&server, &[], &path, |item| !item["view"].is_null());
                assert_eq!(
                    read_settings(&server, &format!("{path}/printer"), &[]),
                    json!({"state":"unavailable","reason":"failed"})
                );
                account_json(
                    &account_request(&server, "DELETE", &path, true, &[], None),
                    200,
                );
                peer_closed(&mut display);
            }
        } else {
            configure_named_printer(&mut printer, ACTUAL_PRINTER_DEVICE);
            let mut display = terminal_peer(&display_listener);
            if accepted {
                let mut display = rustls::StreamOwned::new(tls, display);
                expect_associated_device(&mut display, b"ACTUAL1");
                configured_terminal_peer(&mut display);
                settle_ready();
                tls_peer_closed(&mut display);
            } else {
                assert!(tls.complete_io(&mut display).is_err());
                settle_failed();
            }
            peer_closed(&mut printer);
        }
        for listener in [&display_listener, &printer_listener] {
            assert_eq!(
                listener.accept().unwrap_err().kind(),
                std::io::ErrorKind::WouldBlock
            );
        }
    }
}

fn tls_peer_closed(peer: &mut impl Read) {
    match peer.read(&mut [0]) {
        Ok(0) => {}
        Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => {}
        _ => panic!("verified TLS stream was not released"),
    }
}

fn open_associated_display(
    server: &RunningServer,
    listener: &TcpListener,
    path: &str,
) -> TcpStream {
    let mut display = terminal_peer(listener);
    expect_associated_device(&mut display, b"ACTUAL1");
    configured_terminal_peer(&mut display);
    saved_display(server, &[], path, |snapshot| !snapshot["view"].is_null());
    display
}

#[test]
fn associated_displays_wait_for_host_name_and_release_one_shared_printer() {
    let (_web, _data, server) = native_terminals_server(None);
    let display_listener = fixed_listener();
    let printer_listener = fixed_listener();
    save_associated_fixture(&server, &display_listener, &printer_listener);

    let first = format!("/api/terminals/{}", saved_connect(&server, &[]));
    let mut printer = terminal_peer(&printer_listener);
    let first_link = format!("{first}/printer");
    assert_eq!(read_settings(&server, "/api/printers", &[]), json!([]));
    assert_eq!(
        account_request(&server, "GET", &first_link, false, &[], None).status,
        404
    );
    assert_eq!(read_settings(&server, &first, &[])["state"], "connecting");
    assert_eq!(
        read_settings(&server, &first_link, &[]),
        json!({"state":"connecting"})
    );
    let second = format!("/api/terminals/{}", saved_connect(&server, &[]));
    let second_link = format!("{second}/printer");
    assert_eq!(read_settings(&server, &second, &[])["state"], "connecting");
    assert_eq!(
        display_listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    configure_named_printer(&mut printer, ACTUAL_PRINTER_DEVICE);
    let mut displays = [
        terminal_peer(&display_listener),
        terminal_peer(&display_listener),
    ];
    for display in &mut displays {
        expect_associated_device(display, b"ACTUAL1");
        configured_terminal_peer(display);
    }
    for path in [&first, &second] {
        saved_display(&server, &[], path, |snapshot| !snapshot["view"].is_null());
    }
    assert_eq!(
        printer_listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    assert_eq!(read_settings(&server, "/api/printers", &[]), json!([]));
    let linked = read_settings(&server, &first_link, &[]);
    let printers = read_settings(&server, "/api/printers", &[]);
    let printers = printers.as_array().unwrap();
    assert_eq!(printers.len(), 1);
    let path = format!("/api/printers/{}", printers[0]["handle"].as_str().unwrap());
    assert_eq!(
        linked,
        json!({"state":"ready","handle":printers[0]["handle"],"label":"プリンター"})
    );
    assert_eq!(read_settings(&server, &second_link, &[]), linked);
    account_json(
        &account_request(&server, "DELETE", &path, true, &[], None),
        409,
    );
    account_json(
        &account_request(&server, "DELETE", &first, true, &[], None),
        200,
    );
    assert_eq!(
        account_request(&server, "GET", &first_link, false, &[], None).status,
        404
    );
    assert_eq!(read_settings(&server, &second_link, &[]), linked);
    assert_eq!(read_settings(&server, &second, &[])["state"], "open");
    printer_host_record(&mut printer, 1, 0, &[0xc1]);
    assert_eq!(
        terminal_host_reply(&mut printer),
        ts5250_tn5250::printer::core::PrinterReply::NoError.record()
    );
    printer_host_record(&mut printer, 1, 8, &[]);
    assert_eq!(
        terminal_host_reply(&mut printer),
        ts5250_tn5250::printer::core::PrinterReply::NoError.record()
    );
    saved_display(&server, &[], &path, |item| {
        item["jobs"][0]["available"] == true
    });
    let preview = format!("{path}/jobs/1/preview");
    assert_eq!(
        account_request(&server, "GET", &preview, false, &[], None).status,
        200
    );
    account_json(
        &account_request(&server, "DELETE", &second, true, &[], None),
        200,
    );
    peer_closed(&mut printer);
    assert_eq!(
        account_request(&server, "GET", &preview, false, &[], None).status,
        404
    );
    for display in &mut displays {
        peer_closed(display);
    }
}

#[test]
fn associated_display_requires_a_name_and_keeps_manual_printer_ownership() {
    let (_web, _data, server) = native_terminals_server(None);
    let display_listener = fixed_listener();
    let printer_listener = fixed_listener();
    save_associated_fixture(&server, &display_listener, &printer_listener);

    let unnamed = format!("/api/terminals/{}", saved_connect(&server, &[]));
    let mut printer = terminal_peer(&printer_listener);
    read_settings(&server, &unnamed, &[]);
    configured_printer(&mut printer);
    peer_closed(&mut printer);
    let mut display = terminal_peer(&display_listener);
    expect_no_associated_device(&mut display);
    configured_terminal_peer(&mut display);
    let opened = saved_display(&server, &[], &unnamed, |snapshot| {
        snapshot["state"] == "open" && !snapshot["view"].is_null()
    });
    assert_eq!(opened["state"], "open");
    assert_eq!(
        read_settings(&server, &format!("{unnamed}/printer"), &[]),
        json!({"state":"unavailable","reason":"failed"})
    );
    account_json(
        &account_request(&server, "DELETE", &unnamed, true, &[], None),
        200,
    );
    peer_closed(&mut display);

    let path = printer_path(&start_saved_printer(&server, &[], "printer"));
    let mut printer = terminal_peer(&printer_listener);
    configure_named_printer(&mut printer, ACTUAL_PRINTER_DEVICE);
    saved_display(&server, &[], &path, |snapshot| snapshot["state"] == "ready");
    let first = format!("/api/terminals/{}", saved_connect(&server, &[]));
    let mut display = open_associated_display(&server, &display_listener, &first);
    account_json(
        &account_request(&server, "DELETE", &first, true, &[], None),
        200,
    );
    peer_closed(&mut display);
    assert_eq!(read_settings(&server, &path, &[])["state"], "ready");

    let next = format!("/api/terminals/{}", saved_connect(&server, &[]));
    let mut display = open_associated_display(&server, &display_listener, &next);
    let link = format!("{next}/printer");
    assert_eq!(read_settings(&server, &link, &[])["state"], "ready");
    assert_eq!(
        printer_listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    account_json(
        &account_request(&server, "DELETE", &path, true, &[], None),
        200,
    );
    peer_closed(&mut printer);
    assert_eq!(read_settings(&server, &next, &[])["state"], "open");
    assert_eq!(
        read_settings(&server, &link, &[]),
        json!({"state":"unavailable"})
    );
    account_json(
        &account_request(&server, "DELETE", &next, true, &[], None),
        200,
    );
    peer_closed(&mut display);
}

#[test]
fn associated_display_falls_back_on_timeout_and_distinguishes_display_failure_and_cancel() {
    let (_web, _data, server) = native_terminals_server(None);
    let display_listener = fixed_listener();

    // 1. Printer connection refused -> display opens without IBMASSOCPRT and reports reason=failed.
    let closed_port_listener = fixed_listener();
    save_associated_fixture(&server, &display_listener, &closed_port_listener);
    drop(closed_port_listener);
    let refused = format!("/api/terminals/{}", saved_connect(&server, &[]));
    read_settings(&server, &refused, &[]);
    let mut display = terminal_peer(&display_listener);
    expect_no_associated_device(&mut display);
    configured_terminal_peer(&mut display);
    saved_display(&server, &[], &refused, |s| {
        s["state"] == "open" && !s["view"].is_null()
    });
    assert_eq!(
        read_settings(&server, &format!("{refused}/printer"), &[]),
        json!({"state":"unavailable","reason":"failed"})
    );
    account_json(
        &account_request(&server, "DELETE", &refused, true, &[], None),
        200,
    );
    peer_closed(&mut display);

    // 2. Printer attach failure (printer capacity saturated) -> display still opens with reason=failed.
    let printer_listener = fixed_listener();
    save_associated_fixture(&server, &display_listener, &printer_listener);
    let mut blockers = Vec::new();
    let mut blocker_peers = Vec::new();
    loop {
        let reply = start_saved_printer(&server, &[], "printer");
        if reply.status != 202 {
            assert_eq!(reply.status, 409);
            break;
        }
        let p = printer_path(&reply);
        read_settings(&server, &p, &[]);
        let mut peer = terminal_peer(&printer_listener);
        configured_printer(&mut peer);
        saved_display(&server, &[], &p, |s| s["state"] == "ready");
        blockers.push(p);
        blocker_peers.push(peer);
    }
    let saturated = format!("/api/terminals/{}", saved_connect(&server, &[]));
    read_settings(&server, &saturated, &[]);
    let mut display = terminal_peer(&display_listener);
    expect_no_associated_device(&mut display);
    configured_terminal_peer(&mut display);
    saved_display(&server, &[], &saturated, |s| {
        s["state"] == "open" && !s["view"].is_null()
    });
    assert_eq!(
        read_settings(&server, &format!("{saturated}/printer"), &[]),
        json!({"state":"unavailable","reason":"failed"})
    );
    account_json(
        &account_request(&server, "DELETE", &saturated, true, &[], None),
        200,
    );
    peer_closed(&mut display);
    for (p, mut peer) in blockers.into_iter().zip(blocker_peers) {
        account_json(
            &account_request(&server, "DELETE", &p, true, &[], None),
            200,
        );
        peer_closed(&mut peer);
    }

    // 3. Printer device-wait timeout (10s) -> silent printer closed, display opens without IBMASSOCPRT, reason=timeout.
    let timed = format!("/api/terminals/{}", saved_connect(&server, &[]));
    read_settings(&server, &timed, &[]);
    let mut silent_printer = terminal_peer(&printer_listener);
    silent_printer
        .set_read_timeout(Some(Duration::from_secs(15)))
        .unwrap();
    peer_closed(&mut silent_printer);
    let mut display = terminal_peer(&display_listener);
    expect_no_associated_device(&mut display);
    configured_terminal_peer(&mut display);
    saved_display(&server, &[], &timed, |s| {
        s["state"] == "open" && !s["view"].is_null()
    });
    assert_eq!(
        read_settings(&server, &format!("{timed}/printer"), &[]),
        json!({"state":"unavailable","reason":"timeout"})
    );
    account_json(
        &account_request(&server, "DELETE", &timed, true, &[], None),
        200,
    );
    peer_closed(&mut display);

    // 4. Stopping (DELETE) while waiting for printer device -> printer closed, display never dialed.
    let cancelled = format!("/api/terminals/{}", saved_connect(&server, &[]));
    read_settings(&server, &cancelled, &[]);
    let mut waiting_printer = terminal_peer(&printer_listener);
    account_json(
        &account_request(&server, "DELETE", &cancelled, true, &[], None),
        200,
    );
    peer_closed(&mut waiting_printer);
    assert_eq!(
        display_listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );

    // 5. Display's own connection failure is distinguished from association failure.
    let dead_display = fixed_listener();
    let dead_printer = fixed_listener();
    save_associated_fixture(&server, &dead_display, &dead_printer);
    drop(dead_display);
    drop(dead_printer);
    let both_dead = format!("/api/terminals/{}", saved_connect(&server, &[]));
    read_settings(&server, &both_dead, &[]);
    let failed = saved_display(&server, &[], &both_dead, |s| s["state"] == "failed");
    assert_ne!(failed["reason"], "associated_printer");
}

#[test]
fn associated_display_prefers_a_named_manual_printer_and_aborts_before_its_first_screen() {
    let (_web, _data, server) = native_terminals_server(None);
    let display_listener = fixed_listener();
    let printer_listener = fixed_listener();
    save_associated_fixture(&server, &display_listener, &printer_listener);
    let first = printer_path(&start_saved_printer(&server, &[], "printer"));
    let first_peer = terminal_peer(&printer_listener);
    let second = printer_path(&start_saved_printer(&server, &[], "printer"));
    let second_peer = terminal_peer(&printer_listener);
    // A handle-ordered implementation would choose the unnamed station.
    let ((unnamed, mut unnamed_peer), (named, mut named_peer)) = if first < second {
        ((first, first_peer), (second, second_peer))
    } else {
        ((second, second_peer), (first, first_peer))
    };
    configured_printer(&mut unnamed_peer);
    configure_named_printer(&mut named_peer, ACTUAL_PRINTER_DEVICE);
    for path in [&unnamed, &named] {
        saved_display(&server, &[], path, |snapshot| snapshot["state"] == "ready");
    }
    let path = format!("/api/terminals/{}", saved_connect(&server, &[]));
    assert_eq!(read_settings(&server, &path, &[])["state"], "connecting");
    let mut display = terminal_peer(&display_listener);
    expect_associated_device(&mut display, b"ACTUAL1");

    account_json(
        &account_request(&server, "DELETE", &named, true, &[], None),
        200,
    );
    peer_closed(&mut named_peer);
    peer_closed(&mut display);
    let view = saved_display(&server, &[], &path, |item| item["state"] == "failed");
    assert_eq!(view["reason"], "associated_printer");
    assert_eq!(read_settings(&server, &unnamed, &[])["state"], "ready");
    account_json(
        &account_request(&server, "DELETE", &unnamed, true, &[], None),
        200,
    );
    peer_closed(&mut unnamed_peer);
}

#[test]
fn unclaimed_associated_display_releases_both_native_connections() {
    let (_web, _data, server) = native_terminals_server(None);
    let display_listener = fixed_listener();
    let printer_listener = fixed_listener();
    save_associated_fixture(&server, &display_listener, &printer_listener);

    let handle = saved_connect(&server, &[]);
    let mut printer = terminal_peer(&printer_listener);
    configure_named_printer(&mut printer, ACTUAL_PRINTER_DEVICE);
    let mut display = terminal_peer(&display_listener);
    expect_associated_device(&mut display, b"ACTUAL1");
    configured_terminal_peer(&mut display);
    for socket in [&display, &printer] {
        socket
            .set_read_timeout(Some(Duration::from_secs(13)))
            .unwrap();
    }
    peer_closed(&mut display);
    peer_closed(&mut printer);
    let path = format!("/api/terminals/{handle}");
    account_json(
        &account_request(&server, "GET", &path, false, &[], None),
        404,
    );
    let replacement = format!("/api/terminals/{}", saved_connect(&server, &[]));
    let mut printer = terminal_peer(&printer_listener);
    configure_named_printer(&mut printer, ACTUAL_PRINTER_DEVICE);
    let mut display = open_associated_display(&server, &display_listener, &replacement);
    account_json(
        &account_request(&server, "DELETE", &replacement, true, &[], None),
        200,
    );
    peer_closed(&mut display);
    peer_closed(&mut printer);
}

#[test]
fn associated_printers_share_neither_grants_nor_revisions_and_respect_native_capacity() {
    let (_web, _data, server) = accounts_server();
    let first_login = sign_in(&server, "root-admin", ACCOUNT_PASSWORD);
    let first = [("Cookie", wire_cookie(&first_login))];
    let second_login = sign_in(&server, "root-admin", ACCOUNT_PASSWORD);
    let second = [("Cookie", wire_cookie(&second_login))];
    account_json(
        &account_request(
            &server,
            "POST",
            "/api/accounts",
            true,
            &first,
            Some(json!({"id":"other-user","role":"user","password":ACCOUNT_PASSWORD})),
        ),
        200,
    );
    let other_login = sign_in(&server, "other-user", ACCOUNT_PASSWORD);
    let other = [("Cookie", wire_cookie(&other_login))];
    let display_listener = fixed_listener();
    let printer_listener = fixed_listener();
    let settings = "/api/settings";
    let revision = read_settings(&server, settings, &first)["version"].clone();
    let mut fixture = associated_settings(&display_listener, &printer_listener);
    account_json(
        &save_settings(&server, settings, &first, &revision, fixture.clone()),
        200,
    );

    let open = |principal: &[(&str, &str)]| {
        let path = format!("/api/terminals/{}", saved_connect(&server, principal));
        read_settings(&server, &path, principal);
        let mut printer = terminal_peer(&printer_listener);
        configure_named_printer(&mut printer, ACTUAL_PRINTER_DEVICE);
        let mut display = terminal_peer(&display_listener);
        expect_associated_device(&mut display, b"ACTUAL1");
        configured_terminal_peer(&mut display);
        saved_display(&server, principal, &path, |item| !item["view"].is_null());
        (path, display, printer)
    };
    let (display_one_path, mut display_one, mut printer_one) = open(&first);
    let (display_two_path, mut display_two, mut printer_two) = open(&second);
    let first_link = format!("{display_one_path}/printer");
    let second_link = format!("{display_two_path}/printer");
    let first_associated = read_settings(&server, &first_link, &first);
    let second_associated = read_settings(&server, &second_link, &second);
    assert_ne!(first_associated["handle"], second_associated["handle"]);
    assert_eq!(
        account_request(&server, "GET", &first_link, false, &second, None).status,
        403
    );
    let visible = read_settings(&server, "/api/printers", &second);
    assert_eq!(visible.as_array().unwrap().len(), 1);
    assert_eq!(visible[0]["handle"], second_associated["handle"]);
    let private_printer = format!(
        "/api/printers/{}",
        first_associated["handle"].as_str().unwrap()
    );
    let reply = ts5250_tn5250::printer::core::PrinterReply::NoError.record();
    printer_host_record(&mut printer_one, 1, 0, &[0xc1]);
    assert_eq!(terminal_host_reply(&mut printer_one), reply);
    printer_host_record(&mut printer_one, 1, 8, &[]);
    assert_eq!(terminal_host_reply(&mut printer_one), reply);
    saved_display(&server, &first, &private_printer, |item| {
        item["jobs"][0]["available"] == true
    });
    let job = format!("{private_printer}/jobs/1");
    assert_eq!(
        account_request(
            &server,
            "GET",
            &format!("{job}/preview"),
            false,
            &first,
            None
        )
        .status,
        200
    );
    for suffix in ["preview", "file"] {
        assert_eq!(
            account_request(
                &server,
                "GET",
                &format!("{job}/{suffix}"),
                false,
                &second,
                None
            )
            .status,
            403
        );
    }
    assert_eq!(
        account_request(
            &server,
            "POST",
            &format!("{job}/decision"),
            true,
            &second,
            Some(json!({"decision":"cancel"}))
        )
        .status,
        403
    );
    assert_eq!(
        account_request(&server, "GET", &first_link, false, &other, None).status,
        403
    );
    assert_eq!(
        account_request(&server, "GET", &first_link, false, &[], None).status,
        401
    );
    let revision = read_settings(&server, settings, &second)["version"].clone();
    fixture["sessions"][1]["label"] = json!("Next revision");
    account_json(
        &save_settings(&server, settings, &second, &revision, fixture),
        200,
    );
    let saturated = format!("/api/terminals/{}", saved_connect(&server, &second));
    read_settings(&server, &saturated, &second);
    let mut saturated_display = terminal_peer(&display_listener);
    expect_no_associated_device(&mut saturated_display);
    configured_terminal_peer(&mut saturated_display);
    saved_display(&server, &second, &saturated, |item| {
        item["state"] == "open" && !item["view"].is_null()
    });
    assert_eq!(
        read_settings(&server, &format!("{saturated}/printer"), &second),
        json!({"state":"unavailable","reason":"failed"})
    );
    assert_eq!(
        printer_listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    account_json(
        &account_request(&server, "DELETE", &saturated, true, &second, None),
        200,
    );
    peer_closed(&mut saturated_display);

    let logout = account_request(
        &server,
        "DELETE",
        "/api/access/sessions/current",
        true,
        &first,
        None,
    );
    assert_eq!(logout.status, 204);
    peer_closed(&mut display_one);
    peer_closed(&mut printer_one);
    assert!(matches!(
        account_request(&server, "GET", &first_link, false, &second, None).status,
        401 | 403 | 404
    ));
    assert_eq!(
        read_settings(&server, &display_two_path, &second)["state"],
        "open"
    );
    assert_eq!(
        read_settings(&server, &second_link, &second),
        second_associated
    );
    let (replacement, mut display_three, mut printer_three) = open(&second);
    for path in [&display_two_path, &replacement] {
        account_json(
            &account_request(&server, "DELETE", path, true, &second, None),
            200,
        );
    }
    for socket in [
        &mut display_two,
        &mut printer_two,
        &mut display_three,
        &mut printer_three,
    ] {
        peer_closed(socket);
    }
}

#[test]
fn printer_retention_publishes_the_eviction_boundary_and_clears_protected_jobs_on_close() {
    use ts5250_tn5250::printer::core::PrinterReply;
    let web = dist();
    let data = tempfile::tempdir().unwrap();
    let mut server = RunningServer::start(&ServerOptions {
        web_root: web.path().into(),
        port: 0,
        state_dir: Some(data.path().join("state")),
    })
    .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    save_printer_fixture(&server, &[], &listener);
    account_json(&start_saved_printer(&server, &[], "display"), 409);
    let printer = printer_path(&start_saved_printer(&server, &[], "printer"));
    let mut peer = terminal_peer(&listener);
    configured_printer(&mut peer);
    assert_eq!(read_settings(&server, "/api/printers", &[]), json!([]));
    saved_display(&server, &[], &printer, |view| view["state"] == "ready");
    let no_error = PrinterReply::NoError.record();
    for id in 1..=6 {
        printer_host_record(&mut peer, 1, 0, &[0xc1, 0x0c, 0xc2]);
        assert_eq!(terminal_host_reply(&mut peer), no_error);
        let clear = id == 6;
        printer_host_record(
            &mut peer,
            if clear { 2 } else { 1 },
            if clear { 0 } else { 8 },
            &[],
        );
        let expected = if clear {
            PrinterReply::ClearProcessed.record()
        } else {
            no_error
        };
        assert_eq!(terminal_host_reply(&mut peer), expected);
        saved_display(&server, &[], &printer, |view| {
            view["jobs"]
                .as_array()
                .unwrap()
                .last()
                .is_some_and(|job| job["id"] == id)
        });
    }
    let current = read_settings(&server, &printer, &[]);
    assert_eq!(current["evicted_jobs"], 2);
    assert_eq!(current["last_evicted_job"], 2);
    let jobs = current["jobs"].as_array().unwrap();
    assert_eq!(
        jobs.iter()
            .map(|job| job["id"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        [3, 4, 5, 6]
    );
    assert_eq!(jobs[0]["format"], "scs");
    assert_eq!(jobs[0]["pages"], 2);
    assert_eq!(jobs[0]["available"], true);
    assert_eq!(jobs[3]["boundary"], "clear");
    assert_eq!(jobs[3]["judgment"], "flushed");
    let second = printer_path(&start_saved_printer(&server, &[], "printer"));
    let mut second_peer = terminal_peer(&listener);
    configured_printer(&mut second_peer);
    saved_display(&server, &[], &second, |view| view["state"] == "ready");
    account_json(&start_saved_printer(&server, &[], "printer"), 409);
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    account_json(
        &account_request(&server, "DELETE", &printer, true, &[], None),
        200,
    );
    peer_closed(&mut peer);
    let end = read_settings(&server, &printer, &[]);
    assert_eq!(end["state"], "closed");
    assert_eq!(end["jobs"], json!([]));
    assert_eq!(end["evicted_jobs"], 2);
    let replacement = printer_path(&start_saved_printer(&server, &[], "printer"));
    let mut replacement_peer = terminal_peer(&listener);
    configured_printer(&mut replacement_peer);
    saved_display(&server, &[], &replacement, |view| view["state"] == "ready");
    server.shutdown();
    peer_closed(&mut replacement_peer);
    peer_closed(&mut second_peer);
}

#[test]
fn printer_scope_and_logout_fence_one_grant_and_allow_a_separate_grant_of_its_owner() {
    use ts5250_tn5250::printer::core::PrinterReply;
    let (_web, _data, server) = accounts_server();
    let login = sign_in(&server, "root-admin", ACCOUNT_PASSWORD);
    let admin = [("Cookie", wire_cookie(&login))];
    for id in ["printer-owner", "printer-visitor"] {
        account_json(
            &account_request(
                &server,
                "POST",
                "/api/accounts",
                true,
                &admin,
                Some(json!({"id":id,"role":"user","password":ACCOUNT_PASSWORD})),
            ),
            200,
        );
    }
    let login = sign_in(&server, "printer-owner", ACCOUNT_PASSWORD);
    let owner = [("Cookie", wire_cookie(&login))];
    let login = sign_in(&server, "printer-visitor", ACCOUNT_PASSWORD);
    let visitor = [("Cookie", wire_cookie(&login))];
    let issue = account_request(
        &server,
        "POST",
        "/api/accounts/printer-owner/bearer",
        true,
        &admin,
        None,
    );
    let bearer = format!(
        "Bearer {}",
        account_json(&issue, 200)["bearer"].as_str().unwrap()
    );
    let alternate = [("Authorization", bearer.as_str())];
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    save_printer_fixture(&server, &owner, &listener);

    let first = printer_path(&start_saved_printer(&server, &owner, "printer"));
    let mut first_peer = terminal_peer(&listener);
    configured_printer(&mut first_peer);
    saved_display(&server, &owner, &first, |view| view["state"] == "ready");
    let second = printer_path(&start_saved_printer(&server, &alternate, "printer"));
    let mut second_peer = terminal_peer(&listener);
    configured_printer(&mut second_peer);
    saved_display(&server, &alternate, &second, |view| {
        view["state"] == "ready"
    });

    printer_host_record(&mut first_peer, 1, 0, &[0xc1]);
    assert_eq!(
        terminal_host_reply(&mut first_peer),
        PrinterReply::NoError.record()
    );
    printer_host_record(&mut first_peer, 1, 8, &[]);
    assert_eq!(
        terminal_host_reply(&mut first_peer),
        PrinterReply::NoError.record()
    );
    saved_display(&server, &owner, &first, |view| {
        view["jobs"][0]["available"] == true
    });
    let artifact = format!("{first}/jobs/1/preview");
    for proof in [&owner, &alternate, &admin] {
        assert_eq!(
            account_request(&server, "GET", &artifact, false, proof, None).status,
            200
        );
    }
    assert_eq!(
        account_request(&server, "GET", &artifact, false, &visitor, None).status,
        403
    );

    assert_eq!(read_settings(&server, "/api/printers", &visitor), json!([]));
    assert_eq!(
        read_settings(&server, "/api/printers", &admin)
            .as_array()
            .unwrap()
            .len(),
        2
    );
    for method in ["GET", "DELETE"] {
        account_json(
            &account_request(&server, method, &first, true, &visitor, None),
            403,
        );
    }
    let forbidden = account_request(
        &server,
        "POST",
        "/api/printers",
        true,
        &visitor,
        Some(json!({
            "session":"printer", "selection":{"owner":"printer-owner"}
        })),
    );
    account_json(&forbidden, 403);
    let logged_out = account_request(
        &server,
        "DELETE",
        "/api/access/sessions/current",
        true,
        &owner,
        None,
    );
    assert_eq!(logged_out.status, 204);
    peer_closed(&mut first_peer);
    assert!(matches!(
        account_request(&server, "GET", &artifact, false, &admin, None).status,
        401 | 404
    ));
    assert!(matches!(
        account_request(&server, "GET", &first, false, &admin, None).status,
        401 | 404
    ));
    assert_eq!(
        read_settings(&server, &second, &alternate)["state"],
        "ready"
    );
    account_json(
        &account_request(&server, "DELETE", &second, false, &alternate, None),
        200,
    );
    peer_closed(&mut second_peer);
}

#[test]
fn unclaimed_printer_never_enters_visible_history_and_releases_its_socket() {
    let web = dist();
    let data = tempfile::tempdir().unwrap();
    let server = RunningServer::start(&ServerOptions {
        web_root: web.path().into(),
        port: 0,
        state_dir: Some(data.path().join("state")),
    })
    .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    save_printer_fixture(&server, &[], &listener);
    let printer = printer_path(&start_saved_printer(&server, &[], "printer"));
    let mut peer = terminal_peer(&listener);
    configured_printer(&mut peer);
    assert_eq!(read_settings(&server, "/api/printers", &[]), json!([]));
    peer.set_read_timeout(Some(Duration::from_secs(14)))
        .unwrap();
    peer_closed(&mut peer);
    assert_eq!(read_settings(&server, "/api/printers", &[]), json!([]));
    account_json(
        &account_request(&server, "GET", &printer, false, &[], None),
        404,
    );
    let replacement = printer_path(&start_saved_printer(&server, &[], "printer"));
    let mut replacement_peer = terminal_peer(&listener);
    configured_printer(&mut replacement_peer);
    saved_display(&server, &[], &replacement, |view| view["state"] == "ready");
    account_json(
        &account_request(&server, "DELETE", &replacement, true, &[], None),
        200,
    );
    peer_closed(&mut replacement_peer);
}

#[test]
fn unclaimed_printer_failures_do_not_evict_a_claimed_terminal_summary() {
    let web = dist();
    let data = tempfile::tempdir().unwrap();
    let server = RunningServer::start(&ServerOptions {
        web_root: web.path().into(),
        port: 0,
        state_dir: Some(data.path().join("state")),
    })
    .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    save_printer_fixture(&server, &[], &listener);
    let claimed = printer_path(&start_saved_printer(&server, &[], "printer"));
    let mut peer = terminal_peer(&listener);
    configured_printer(&mut peer);
    saved_display(&server, &[], &claimed, |view| view["state"] == "ready");
    account_json(
        &account_request(&server, "DELETE", &claimed, true, &[], None),
        200,
    );
    peer_closed(&mut peer);

    let mut failed = Vec::new();
    for _ in 0..10 {
        let deadline = Instant::now()
        + if cfg!(windows) {
            Duration::from_secs(10)
        } else {
            Duration::from_secs(3)
        };
        let path = loop {
            let reply = start_saved_printer(&server, &[], "printer");
            if reply.status == 202 {
                break printer_path(&reply);
            }
            assert_eq!(reply.status, 409);
            assert!(
                Instant::now() < deadline,
                "failed native printer did not retire"
            );
            std::thread::sleep(Duration::from_millis(10));
        };
        let mut peer = terminal_peer(&listener);
        peer.write_all(&[255, 253, 0, 255, 251, 0]).unwrap();
        let mut bytes = [0; 6];
        peer.read_exact(&mut bytes).unwrap();
        let mut rejected = [0x40; 62];
        rejected[6..10].copy_from_slice(&[0xc9, 0xf9, 0xf0, 0xf3]);
        printer_host_record(&mut peer, 0, 0, &rejected);
        peer_closed(&mut peer);
        failed.push(path);
    }
    assert_eq!(read_settings(&server, &claimed, &[])["state"], "closed");
    assert_eq!(
        read_settings(&server, "/api/printers", &[])
            .as_array()
            .unwrap()
            .len(),
        1
    );
    account_json(
        &account_request(&server, "GET", &failed[0], false, &[], None),
        404,
    );
    assert_eq!(
        read_settings(&server, failed.last().unwrap(), &[])["state"],
        "failed"
    );
}

#[test]
fn printer_jobs_expose_sandboxed_scs_and_gate_each_confirmation_to_one_eoj() {
    use ts5250_tn5250::printer::core::PrinterReply;
    let web = dist();
    let data = tempfile::tempdir().unwrap();
    let server = RunningServer::start(&ServerOptions {
        web_root: web.path().into(),
        port: 0,
        state_dir: Some(data.path().join("state")),
    })
    .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let mut settings = settings_fixture("plaintext");
    settings["systems"][0]["endpoint"]["port"] = json!(listener.local_addr().unwrap().port());
    settings["sessions"][1]["ccsid"] = json!(939);
    settings["sessions"][1]["printer_options"] = json!({"output_mode":"confirm"});
    let version = read_settings(&server, "/api/settings", &[])["version"].clone();
    account_json(
        &save_settings(&server, "/api/settings", &[], &version, settings),
        200,
    );
    let printer = printer_path(&start_saved_printer(&server, &[], "printer"));
    let mut host = terminal_peer(&listener);
    configured_printer(&mut host);
    saved_display(&server, &[], &printer, |view| view["state"] == "ready");
    let accepted = PrinterReply::NoError.record();
    for (id, action) in [(1, "written"), (2, "cancel")] {
        // CCSID 939 mixed-SBCS/DBCS prints '<一' on page 1 and B on page 2.
        printer_host_record(&mut host, 1, 0, &[0x4c, 0x0e, 0x45, 0x41, 0x0f, 0x0c, 0xc2]);
        assert_eq!(terminal_host_reply(&mut host), accepted);
        printer_host_record(&mut host, 1, 8, &[]);
        let ready = saved_display(&server, &[], &printer, |view| {
            view["jobs"]
                .as_array()
                .unwrap()
                .last()
                .is_some_and(|job| job["id"] == id)
        });
        let job = ready["jobs"].as_array().unwrap().last().unwrap();
        assert_eq!(job["judgment"], "awaiting");
        assert_eq!(job["pages"], 2);
        let root = format!("{printer}/jobs/{id}");
        let preview = request(&server, "GET", &format!("{root}/preview"));
        assert_eq!(preview.status, 200);
        assert_eq!(preview.headers["content-type"], "text/html; charset=utf-8");
        assert_eq!(preview.headers["cache-control"], "no-store");
        assert_eq!(preview.headers["x-content-type-options"], "nosniff");
        assert_eq!(preview.headers["referrer-policy"], "no-referrer");
        assert_eq!(preview.headers["content-disposition"], "inline");
        assert_eq!(
            preview.headers["content-security-policy"],
            "default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'self' vscode-webview: vscode-file: https://*.vscode-cdn.net http://127.0.0.1:* http://localhost:*; base-uri 'none'; form-action 'none'; sandbox allow-same-origin allow-modals"
        );
        let html = std::str::from_utf8(&preview.body).unwrap();
        assert!(html.contains("一"));
        assert!(html.contains("&lt;"));
        assert!(html.contains("id=\"pg1\""));
        assert!(!html.contains("<script"));
        let download = request(&server, "GET", &format!("{root}/file"));
        assert_eq!(download.status, 200);
        assert_eq!(
            download.headers["content-disposition"],
            format!("attachment; filename=\"rs5250-report-{id}.html\"")
        );
        assert_eq!(download.body, preview.body);

        if id == 2 {
            let stale = account_request(
                &server,
                "POST",
                &format!("{printer}/jobs/1/decision"),
                true,
                &[],
                Some(json!({"decision":"written"})),
            );
            assert_eq!(account_json(&stale, 409)["code"], "STALE_JOB");
        }
        let invalid = account_request(
            &server,
            "POST",
            &format!("{root}/decision"),
            true,
            &[],
            Some(json!({"decision":action,"job":100})),
        );
        assert_eq!(invalid.status, 400);
        host.set_read_timeout(Some(Duration::from_millis(50)))
            .unwrap();
        assert!(
            matches!(host.read(&mut [0]), Err(error) if matches!(error.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock))
        );
        host.set_read_timeout(Some(Duration::from_secs(3))).unwrap();

        let operated = account_request(
            &server,
            "POST",
            &format!("{root}/decision"),
            true,
            &[],
            Some(json!({"decision":action})),
        );
        let expected = json!({"job":id,"decision":action,"accepted":true,"delivery":"flushed"});
        assert_eq!(account_json(&operated, 200), expected);
        assert_eq!(terminal_host_reply(&mut host), accepted);
        let current = read_settings(&server, &printer, &[]);
        assert_eq!(current["last_decision"], expected);
        assert_eq!(
            current["jobs"].as_array().unwrap().last().unwrap()["available"],
            id == 1
        );
        if id == 2 {
            assert_eq!(request(&server, "GET", &format!("{root}/file")).status, 404);
        }
    }
    let duplicate = account_request(
        &server,
        "POST",
        &format!("{printer}/jobs/2/decision"),
        true,
        &[],
        Some(json!({"decision":"cancel"})),
    );
    assert_eq!(account_json(&duplicate, 409)["code"], "STALE_JOB");
    printer_host_record(&mut host, 1, 0, &[0xc3]);
    assert_eq!(terminal_host_reply(&mut host), accepted);
    printer_host_record(&mut host, 1, 8, &[]);
    saved_display(&server, &[], &printer, |view| {
        view["jobs"]
            .as_array()
            .unwrap()
            .last()
            .is_some_and(|job| job["id"] == 3)
    });
    account_json(
        &account_request(&server, "DELETE", &printer, true, &[], None),
        200,
    );
    peer_closed(&mut host);
    let terminal = read_settings(&server, &printer, &[]);
    assert_eq!(
        terminal["last_decision"],
        json!({
            "job":2, "decision":"cancel", "accepted":true, "delivery":"flushed",
        })
    );
    assert_eq!(
        terminal["abandoned_decision"],
        json!({
            "job":3, "decision":null, "accepted":false, "delivery":"not_sent",
        })
    );
    assert_eq!(
        request(&server, "GET", &format!("{printer}/jobs/1/preview")).status,
        404
    );
}

#[test]
fn saved_printer_global_capacity_counts_native_sessions_across_owners() {
    let (_web, _data, server) = accounts_server();
    let login = sign_in(&server, "root-admin", ACCOUNT_PASSWORD);
    let administrator = [("Cookie", wire_cookie(&login))];
    let listener = fixed_listener();
    let mut sessions: Vec<(String, TcpStream)> = Vec::new();
    for number in 0..5 {
        let id = format!("print-fixture-{number}");
        account_json(
            &account_request(
                &server,
                "POST",
                "/api/accounts",
                true,
                &administrator,
                Some(json!({"id":id, "role":"user", "password":ACCOUNT_PASSWORD})),
            ),
            200,
        );
        let login = sign_in(&server, &id, ACCOUNT_PASSWORD);
        let owner = [("Cookie", wire_cookie(&login))];
        save_printer_fixture(&server, &owner, &listener);
        if number == 4 {
            let blocked = start_saved_printer(&server, &owner, "printer");
            assert_eq!(account_json(&blocked, 409)["code"], "PRINTER_BUSY");
            assert_eq!(
                listener.accept().unwrap_err().kind(),
                std::io::ErrorKind::WouldBlock
            );
            let (path, mut socket) = sessions.pop().unwrap();
            account_json(
                &account_request(&server, "DELETE", &path, true, &administrator, None),
                200,
            );
            peer_closed(&mut socket);

            let replacement = printer_path(&start_saved_printer(&server, &owner, "printer"));
            let mut socket = terminal_peer(&listener);
            configured_printer(&mut socket);
            saved_display(&server, &owner, &replacement, |view| {
                view["state"] == "ready"
            });
            sessions.push((replacement, socket));
        } else {
            for _ in 0..2 {
                let path = printer_path(&start_saved_printer(&server, &owner, "printer"));
                let mut socket = terminal_peer(&listener);
                configured_printer(&mut socket);
                saved_display(&server, &owner, &path, |view| view["state"] == "ready");
                sessions.push((path, socket));
            }
        }
    }
    for (path, mut socket) in sessions {
        account_json(
            &account_request(&server, "DELETE", &path, true, &administrator, None),
            200,
        );
        peer_closed(&mut socket);
    }
}

#[test]
fn saved_printer_tls_verifies_name_and_ca_without_a_plaintext_retry() {
    use ts5250_tn5250::printer::core::PrinterReply;
    const CA: &[u8] = include_bytes!("../../hostserver/tests/data/client_tls/ca.der");
    const OTHER_CA: &[u8] = include_bytes!("../../hostserver/tests/data/client_tls/other-ca.der");
    const VALID: &[u8] = include_bytes!("../../hostserver/tests/data/client_tls/server.der");
    const VALID_KEY: &[u8] =
        include_bytes!("../../hostserver/tests/data/client_tls/server-key.der");
    const WRONG_NAME: &[u8] =
        include_bytes!("../../hostserver/tests/data/client_tls/wrong-name.der");
    const WRONG_KEY: &[u8] =
        include_bytes!("../../hostserver/tests/data/client_tls/wrong-name-key.der");

    for (ca, certificate, key, accepted) in [
        (CA, VALID, VALID_KEY, true),
        (CA, WRONG_NAME, WRONG_KEY, false),
        (OTHER_CA, VALID, VALID_KEY, false),
    ] {
        let trust_dir = tempfile::tempdir().unwrap();
        let trust = trust_dir.path().join("printer-fixture-ca.der");
        fs::write(&trust, ca).unwrap();
        let (_web, _data, server) = native_terminals_server(Some(&trust));
        let listener = fixed_listener();
        let mut settings = settings_fixture("tls");
        settings["systems"][0]["endpoint"]["port"] = json!(listener.local_addr().unwrap().port());
        let version = read_settings(&server, "/api/settings", &[])["version"].clone();
        account_json(
            &save_settings(&server, "/api/settings", &[], &version, settings),
            200,
        );
        let printer = printer_path(&start_saved_printer(&server, &[], "printer"));
        let mut socket = terminal_peer(&listener);
        let mut tls =
            rustls::ServerConnection::new(tls_host(certificate.to_vec(), key.to_vec())).unwrap();
        if !accepted {
            assert!(tls.complete_io(&mut socket).is_err());
            let failure = saved_display(&server, &[], &printer, |view| view["state"] == "failed");
            assert_eq!(failure["failure"], "connection");
            assert_eq!(failure["jobs"], json!([]));
            assert_eq!(
                listener.accept().unwrap_err().kind(),
                std::io::ErrorKind::WouldBlock
            );
            continue;
        }
        let host = std::thread::spawn(move || {
            let mut peer = rustls::StreamOwned::new(tls, socket);
            configured_printer(&mut peer);
            printer_host_record(&mut peer, 1, 0, &[0xc1]);
            peer.flush().unwrap();
            assert_eq!(
                terminal_host_reply(&mut peer),
                PrinterReply::NoError.record()
            );
            printer_host_record(&mut peer, 1, 8, &[]);
            peer.flush().unwrap();
            assert_eq!(
                terminal_host_reply(&mut peer),
                PrinterReply::NoError.record()
            );
            match peer.read(&mut [0]) {
                Ok(0) => {}
                Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => {}
                _ => panic!("verified printer stream was not released"),
            }
        });
        saved_display(&server, &[], &printer, |view| {
            view["jobs"][0]["available"] == true
        });
        assert_eq!(
            request(&server, "GET", &format!("{printer}/jobs/1/preview")).status,
            200
        );
        account_json(
            &account_request(&server, "DELETE", &printer, true, &[], None),
            200,
        );
        host.join().unwrap();
    }
}

#[test]
fn printer_host_transformed_download_preserves_opaque_bytes_and_has_no_preview() {
    use ts5250_tn5250::printer::core::PrinterReply;
    let web = dist();
    let data = tempfile::tempdir().unwrap();
    let server = RunningServer::start(&ServerOptions {
        web_root: web.path().into(),
        port: 0,
        state_dir: Some(data.path().join("state")),
    })
    .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let mut settings = settings_fixture("plaintext");
    settings["systems"][0]["endpoint"]["port"] = json!(listener.local_addr().unwrap().port());
    settings["sessions"][1]["printer_options"] = json!({"transform_to":"*HP4"});
    let version = read_settings(&server, "/api/settings", &[])["version"].clone();
    account_json(
        &save_settings(&server, "/api/settings", &[], &version, settings),
        200,
    );
    let printer = printer_path(&start_saved_printer(&server, &[], "printer"));
    let mut host = terminal_peer(&listener);
    configured_printer(&mut host);
    saved_display(&server, &[], &printer, |view| view["state"] == "ready");
    let bytes = [0x1b, 0x25, 0xff, 0, 0xfe, 0x3c, 0x42, 0x3e];
    printer_host_record(&mut host, 1, 0, &bytes);
    assert_eq!(
        terminal_host_reply(&mut host),
        PrinterReply::NoError.record()
    );
    printer_host_record(&mut host, 1, 8, &[]);
    assert_eq!(
        terminal_host_reply(&mut host),
        PrinterReply::NoError.record()
    );
    let view = saved_display(&server, &[], &printer, |view| view["jobs"][0]["id"] == 1);
    assert_eq!(view["jobs"][0]["format"], "host_transformed");
    assert!(view["jobs"][0]["pages"].is_null());
    let root = format!("{printer}/jobs/1");
    assert_eq!(
        request(&server, "GET", &format!("{root}/preview")).status,
        404
    );
    let download = request(&server, "GET", &format!("{root}/file"));
    assert_eq!(download.status, 200);
    assert_eq!(download.headers["content-type"], "application/octet-stream");
    assert_eq!(
        download.headers["content-disposition"],
        "attachment; filename=\"rs5250-report-1.prn\""
    );
    assert_eq!(download.body, bytes);
    let skipped_get = request_with(
        &server,
        "GET",
        &format!("{root}/file"),
        &[
            ("Host", &address(&server).to_string()),
            ("Origin", "http://synthetic.invalid"),
        ],
        &[],
    );
    assert_eq!(skipped_get.status, 403);
    account_json(
        &account_request(&server, "DELETE", &printer, true, &[], None),
        200,
    );
    peer_closed(&mut host);
}

#[test]
fn terminal_api_bounds_its_origin_and_exposes_only_the_masked_versioned_screen() {
    use ts5250_tn5250::protocol::gds::parse_record;

    let root = dist();
    let mut server = start(root.path());
    let host = TcpListener::bind("127.0.0.1:0").unwrap();
    host.set_nonblocking(true).unwrap();
    let port = host.local_addr().unwrap().port();
    let config = json!({
        "host":"127.0.0.1", "port":port, "ccsid":37, "size":"normal", "profile":"enhanced",
    });
    let raw = serde_json::to_vec(&config).unwrap();
    let authority = address(&server).to_string();
    let origin = server.url().trim_end_matches('/');
    let path = "/api/terminal";
    for headers in [
        vec![
            ("Host", authority.as_str()),
            ("Origin", "http://other.invalid"),
            ("Content-Type", "application/json"),
        ],
        vec![
            ("Host", "other.invalid"),
            ("Origin", origin),
            ("Content-Type", "application/json"),
        ],
        vec![
            ("Host", authority.as_str()),
            ("Content-Type", "application/json"),
        ],
        vec![
            ("Host", authority.as_str()),
            ("Origin", origin),
            ("Origin", origin),
            ("Content-Type", "application/json"),
        ],
    ] {
        let reply = request_with(&server, "POST", path, &headers, &raw);
        assert_eq!(terminal_json(&reply, 403)["code"], "FORBIDDEN");
        assert!(!reply.headers.contains_key("access-control-allow-origin"));
        assert_eq!(
            host.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
    }
    let reply = request_with(
        &server,
        "POST",
        path,
        &[
            ("Host", authority.as_str()),
            ("Origin", origin),
            ("Content-Type", "application/json"),
        ],
        &[b' '; 4097],
    );
    assert_eq!(terminal_json(&reply, 400)["code"], "INVALID_INPUT");
    let mut invalid = config.clone();
    invalid["password"] = json!("SYNTHETIC-REJECTED");
    let denied = terminal_request(&server, "POST", "", None, Some(invalid));
    assert_eq!(terminal_json(&denied, 400)["code"], "INVALID_INPUT");
    assert!(!String::from_utf8_lossy(&denied.body).contains("SYNTHETIC-REJECTED"));

    let connected = terminal_request(&server, "POST", "", None, Some(config.clone()));
    let handle = terminal_json(&connected, 202)["handle"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(handle.len(), 32);
    let busy = terminal_request(&server, "POST", "", None, Some(config.clone()));
    assert_eq!(terminal_json(&busy, 409)["code"], "BUSY");
    let unknown = terminal_request(&server, "GET", "", Some("unowned-handle"), None);
    assert_eq!(
        terminal_json(&unknown, 404)["code"],
        "CONNECTION_NOT_FOUND"
    );

    let mut peer = terminal_peer(&host);
    peer.write_all(&[255, 253, 0, 255, 251, 0]).unwrap();
    let mut reply = [0; 6];
    peer.read_exact(&mut reply).unwrap();
    assert_eq!(reply, [255, 251, 0, 255, 253, 0]);
    terminal_host_record(&mut peer, &[4, 0xf3, 0, 5, 0xd9, 0x70, 0]);
    let raw = terminal_host_reply(&mut peer);
    assert_eq!(&parse_record(&raw).unwrap().data[53..55], &[0x0f, 0xc8]);

    terminal_host_record(
        &mut peer,
        &[
            4, 0x11, 0, 8, 0x11, 1, 1, 0xc1, 0x11, 4, 9, 0x1d, 0x48, 0, 0x20, 0, 6, 0x11, 6, 9,
            0x1d, 0x48, 0, 0x27, 0, 6, 0xe2, 0xc5, 0xc3, 0xd9, 0xc5, 0xe3, 0x13, 4, 10,
        ],
    );
    let initial = terminal_view(&server, &handle, |view| view["cursor"] == 249);
    let page = terminal_request(&server, "GET", "", Some(&handle), None);
    let unchanged = request_with(
        &server,
        "GET",
        path,
        &[
            ("Host", authority.as_str()),
            ("X-Ts5250-Connection", &handle),
            ("If-None-Match", &page.headers["etag"]),
        ],
        &[],
    );
    assert_eq!(unchanged.status, 304);
    assert!(unchanged.body.is_empty());
    assert_eq!(
        (initial["rows"].as_u64(), initial["cols"].as_u64()),
        (Some(24), Some(80))
    );
    assert_eq!(initial["cells"][0][0], "A");
    let hidden = |view: &Value| {
        assert!((409..415).all(|at| view["cells"][at][0] == " "));
    };
    hidden(&initial);
    let send = |version: &Value, action: Value| {
        terminal_request(
            &server,
            "POST",
            "/input",
            Some(&handle),
            Some(json!({ "version": version, "action": action })),
        )
    };
    let bad = send(
        &initial["version"],
        json!({"type":"text","text":"A".repeat(65)}),
    );
    assert_eq!(terminal_json(&bad, 400)["code"], "INVALID_INPUT");
    let first = send(&initial["version"], json!({"type":"text","text":"XY"}));
    let first = terminal_json(&first, 200);
    assert_eq!(first["applied"], 2);
    assert_eq!(first["outcome"], "accepted");
    let visible = &first["next"]["view"];
    assert_eq!(
        (
            visible["cells"][249][0].as_str(),
            visible["cells"][250][0].as_str()
        ),
        (Some("X"), Some("Y"))
    );
    hidden(visible);
    let stale = send(&initial["version"], json!({"type":"text","text":"Q"}));
    assert_eq!(terminal_json(&stale, 409)["code"], "STALE_DISPLAY");

    let tab = send(&visible["version"], json!({"type":"key","key":"tab"}));
    let tab = terminal_json(&tab, 200);
    let private = &tab["next"]["view"];
    assert_eq!(private["cursor"], 409);
    assert_eq!(private["caret_position"], 409);
    assert_eq!(private["input_masked"], true);
    let private = send(&private["version"], json!({"type":"text","text":"QZ"}));
    let private = terminal_json(&private, 200);
    assert_eq!(private["applied"], 2);
    hidden(&private["next"]["view"]);
    terminal_host_record(&mut peer, &[4, 0x62]);
    let read = terminal_host_reply(&mut peer);
    assert_eq!(&parse_record(&read).unwrap().data[409..411], &[0xd8, 0xe9]);

    terminal_host_record(
        &mut peer,
        &[
            4, 0x11, 0, 8, 0x11, 8, 14, 0x15, 0, 28, 0xd9, 0x50, 0, 0, 0, 0x41, 0x20, 0, 0, 0, 0,
            5, 1, 1, 0, 0, 0, 0, 8, 0x10, 0, 0, 0x80, 0xc1, 0xc2, 0xc3,
        ],
    );
    let enhanced = terminal_view(&server, &handle, |view| {
        view["selections"][0]["kind"] == "button"
    });
    assert!(
        enhanced["grid"]
            .as_array()
            .unwrap()
            .iter()
            .any(|edge| edge == &json!([574, "top", null]))
    );
    hidden(&enhanced);
    let changed = request_with(
        &server,
        "GET",
        path,
        &[
            ("Host", authority.as_str()),
            ("X-Ts5250-Connection", &handle),
            ("If-None-Match", &page.headers["etag"]),
        ],
        &[],
    );
    assert_ne!(changed.headers["etag"], page.headers["etag"]);
    assert_eq!(
        terminal_json(&changed, 200)["view"]["selections"][0]["kind"],
        "button"
    );

    let closed = terminal_request(&server, "DELETE", "", Some(&handle), None);
    assert_eq!(terminal_json(&closed, 200)["state"], "closed");
    assert_eq!(peer.read(&mut reply).unwrap(), 0);
    let gone = terminal_request(&server, "GET", "", Some(&handle), None);
    assert_eq!(terminal_json(&gone, 404)["code"], "CONNECTION_NOT_FOUND");
    let next = terminal_request(&server, "POST", "", None, Some(config));
    let next = terminal_json(&next, 202);
    assert_ne!(next["handle"], handle);
    let expired = terminal_request(&server, "DELETE", "", Some(&handle), None);
    assert_eq!(
        terminal_json(&expired, 404)["code"],
        "CONNECTION_NOT_FOUND"
    );
    let mut second = terminal_peer(&host);
    server.shutdown();
    assert_eq!(second.read(&mut reply).unwrap(), 0);
}
