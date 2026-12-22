use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

const FIXTURE_PASSWORD: &[u8] = "synthetic-bootstrap-字\r\n".as_bytes();

fn account_init(root: &Path, id: &str, password: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rs5250-server"))
        .env("PATH", root.join("empty-path"))
        .args(["account-init", "--state-dir"])
        .arg(root)
        .args(["--user", id])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // A lock or argument failure may close stdin before the writer is scheduled.
    let _ = child.stdin.take().unwrap().write_all(password);
    child.wait_with_output().unwrap()
}

#[test]
fn installed_cli_initializes_once_without_node_or_credential_output() {
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path().join("state");
    let created = account_init(&root, "first-admin", FIXTURE_PASSWORD);
    assert!(created.status.success());
    assert!(created.stdout.is_empty());
    let account_file = root.join("accounts.json");
    let stored = fs::read(&account_file).unwrap();
    let value: serde_json::Value = serde_json::from_slice(&stored).unwrap();
    assert_eq!(value["version"], 1);
    assert_eq!(value["accounts"][0]["role"], "administrator");
    assert_eq!(
        value["accounts"][0]["password"]["salt"]
            .as_array()
            .unwrap()
            .len(),
        16
    );
    assert_eq!(
        value["accounts"][0]["password"]["digest"]
            .as_array()
            .unwrap()
            .len(),
        32
    );
    let refused = account_init(&root, "other-admin", FIXTURE_PASSWORD);
    assert_eq!(refused.status.code(), Some(1));
    assert!(refused.stdout.is_empty());
    assert_eq!(fs::read(account_file).unwrap(), stored);
    for bytes in [&stored, &created.stderr, &refused.stderr] {
        let text = String::from_utf8_lossy(bytes);
        assert!(!text.contains("synthetic-bootstrap"));
    }
    assert!(!String::from_utf8_lossy(&created.stderr).contains("first-admin"));
    assert!(!String::from_utf8_lossy(&refused.stderr).contains("other-admin"));
}

#[test]
fn malformed_cli_input_rejects_without_an_account_document() {
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path().join("state");
    for (id, password, exit) in [
        ("../invalid-id", FIXTURE_PASSWORD, 2),
        ("valid-id", b"too short".as_slice(), 1),
    ] {
        let refused = account_init(&root, id, password);
        assert_eq!(refused.status.code(), Some(exit));
        assert!(refused.stdout.is_empty());
        assert!(!root.join("accounts.json").exists());
    }
}
