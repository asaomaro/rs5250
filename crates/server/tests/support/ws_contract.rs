//! 参照採取したJSONモデルの試験専用reader。
//! 型witnessの照合は本番WSの受理やホスト互換を証明しない。実handlerの観測は別に保持する。
use serde_json::Value;
use std::collections::BTreeSet;

/// 保存済みの原版応答を読む。原版の設定や実行環境は参照しない。
pub(super) fn fixtures() -> Value {
    serde_json::from_str(include_str!("../../../../contracts/api/fixtures.json")).unwrap()
}

fn declarations() -> Value {
    serde_json::from_str(include_str!(
        "../../../../contracts/api/ws-declarations.json"
    ))
    .unwrap()
}

fn surfaces() -> Value {
    serde_json::from_str(include_str!("../../../../contracts/api/surfaces.json")).unwrap()
}

/// JSONで表せる型モデルの範囲だけを照合する。未知fieldの本番ポリシーは定めない。
fn matches_node(nodes: &Value, id: &str, value: &Value, depth: usize) -> bool {
    assert!(
        depth <= nodes.as_object().unwrap().len(),
        "type reference cycle"
    );
    let node = nodes.get(id).expect("resolved type reference");
    match node["kind"].as_str().unwrap() {
        "string" => value.is_string(),
        "number" => value.is_number(),
        "boolean" => value.is_boolean(),
        "null" => value.is_null(),
        "undefined" => false,
        "literal" => {
            if node["value"].is_number() && value.is_number() {
                node["value"].as_f64() == value.as_f64()
            } else {
                node["value"] == *value
            }
        }
        "union" => node["members"]
            .as_array()
            .unwrap()
            .iter()
            .any(|member| matches_node(nodes, member.as_str().unwrap(), value, depth + 1)),
        "array" => value.as_array().is_some_and(|items| {
            items
                .iter()
                .all(|item| matches_node(nodes, node["element"].as_str().unwrap(), item, depth + 1))
        }),
        "object" => value.as_object().is_some_and(|object| {
            node["properties"]
                .as_array()
                .unwrap()
                .iter()
                .all(|property| {
                    // Option<Value>で存在を先に区別し、nullを不在やfalseへ補完しない。
                    match object.get(property["name"].as_str().unwrap()) {
                        Some(item) => {
                            matches_node(nodes, property["type"].as_str().unwrap(), item, depth + 1)
                        }
                        None => property["optional"].as_bool().unwrap(),
                    }
                })
        }),
        other => panic!("unsupported declaration kind: {other}"),
    }
}

fn ids(items: &Value, field: &str) -> BTreeSet<String> {
    let array = items.as_array().unwrap();
    let set: BTreeSet<_> = array
        .iter()
        .map(|item| item[field].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(set.len(), array.len(), "unique {field}");
    set
}

#[test]
fn saved_ws_witnesses_match_original_typechecker() {
    let ws = declarations();
    assert!(ws["unsupported"].as_array().unwrap().is_empty());
    assert_eq!(ws["compiler_options"]["strict"], true);
    assert_eq!(
        ws["compiler_options"]["exact_optional_property_types"],
        true
    );
    assert_eq!(ws["nodes"].as_object().unwrap().len(), 275);
    for (direction, count) in [("client", 23), ("server", 26)] {
        let descriptor = &ws["directions"][direction];
        assert_eq!(descriptor["variants"].as_array().unwrap().len(), count);
        ids(&descriptor["variants"], "type");
        for variant in descriptor["variants"].as_array().unwrap() {
            assert!(ws["nodes"].get(variant["node"].as_str().unwrap()).is_some());
        }
    }
    let cases = ws["witnesses"].as_array().unwrap();
    assert_eq!(cases.len(), 101);
    ids(&ws["witnesses"], "id");
    let mut minimal = 0;
    for case in cases {
        assert_eq!(case["observation"], "typescript_assignment");
        assert_eq!(case["synthesis_status"], "generated");
        let direction = case["direction"].as_str().unwrap();
        let root = ws["directions"][direction]["node"].as_str().unwrap();
        assert_eq!(
            matches_node(&ws["nodes"], root, &case["payload"], 0),
            case["accepted"].as_bool().unwrap(),
            "{}",
            case["id"]
        );
        if case["kind"] == "minimal" {
            minimal += 1;
            assert_eq!(case["accepted"], true);
        }
    }
    assert_eq!(minimal, 49);
    // 別採取の実応答も宣言に収まるかを見る。未観測のpush全種類へは拡張しない。
    let root = ws["directions"]["server"]["node"].as_str().unwrap();
    for case in fixtures()["ws"].as_array().unwrap() {
        for message in case["messages"].as_array().unwrap() {
            assert!(
                matches_node(&ws["nodes"], root, message, 0),
                "{}",
                case["id"]
            );
        }
    }
}

#[test]
fn saved_catalog_and_coverage_keep_all_public_entries() {
    let catalog = surfaces();
    let ws = declarations();
    let fixture = fixtures();
    for key in [
        "schema_version",
        "source_commit",
        "oracle_runtime",
        "sources",
    ] {
        assert_eq!(catalog[key], ws[key], "{key}");
        assert_eq!(catalog[key], fixture[key], "{key}");
    }
    for (path, hash) in catalog["sources"].as_object().unwrap() {
        assert!(!path.contains('\\') && !path.contains(':') && !path.starts_with('/'));
        assert!(
            path.split('/')
                .all(|part| part != ".." && !part.starts_with(".env"))
        );
        let hash = hash.as_str().unwrap();
        assert_eq!(hash.len(), 64);
        assert!(hash.bytes().all(|b| b.is_ascii_hexdigit()));
    }
    assert!(!catalog["sources"].as_object().unwrap().is_empty());
    assert_eq!(
        catalog["registration_profiles"].as_array().unwrap().len(),
        12
    );
    let route_ids = ids(&catalog["routes"], "id");
    assert_eq!(route_ids.len(), 86);
    let mut registered = BTreeSet::new();
    for profile in catalog["registration_profiles"].as_array().unwrap() {
        let registrations = profile["registrations"].as_array().unwrap();
        assert_eq!(
            registrations.len() as u64,
            profile["registration_count"].as_u64().unwrap()
        );
        let mut unique = BTreeSet::new();
        for (order, entry) in registrations.iter().enumerate() {
            assert_eq!(entry["order"], order);
            let id = format!(
                "{} {}",
                entry["method"].as_str().unwrap(),
                entry["path"].as_str().unwrap()
            );
            assert!(route_ids.contains(&id));
            unique.insert(id.clone());
            registered.insert(id);
        }
        assert_eq!(
            unique.len() as u64,
            profile["unique_method_path_count"].as_u64().unwrap()
        );
    }
    assert_eq!(registered, route_ids);
    assert_eq!(ids(&fixture["coverage"]["routes"], "id"), route_ids);
    let tools = ids(&catalog["mcp_tools"], "name");
    assert_eq!(tools.len(), 50);
    assert!(tools.contains("retry_printer_output") && tools.contains("cancel_printer_output"));
    let registrar_names: BTreeSet<_> = catalog["mcp_registrars"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|r| {
            r["observed_names"]
                .as_array()
                .unwrap()
                .iter()
                .map(|n| n.as_str().unwrap().to_owned())
        })
        .collect();
    assert_eq!(registrar_names, tools);
    assert_eq!(ids(&fixture["coverage"]["mcp_tools"], "name"), tools);
    assert_eq!(
        catalog["mcp_tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| t.get("outputSchema").is_some())
            .count(),
        46
    );
    assert!(
        catalog["mcp_tools"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t["inputSchema"]["type"] == "object")
    );
    assert_eq!(
        catalog["packages"]["manifests"].as_array().unwrap().len(),
        16
    );
    let exports = catalog["packages"]["server_named_exports"]
        .as_array()
        .unwrap();
    assert_eq!(exports.iter().filter(|e| e["kind"] == "value").count(), 51);
    assert_eq!(
        exports.iter().filter(|e| e["kind"] == "type_only").count(),
        94
    );
    assert!(
        catalog["packages"]["unresolved_exports"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(catalog["hllapi"]["HF"].as_object().unwrap().len(), 34);
    assert_eq!(
        catalog["hllapi"]["dispatch_cases"]
            .as_array()
            .unwrap()
            .len(),
        22
    );
    let variants: BTreeSet<_> = ["client", "server"]
        .iter()
        .flat_map(|d| {
            ws["directions"][*d]["variants"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v["id"].as_str().unwrap().to_owned())
        })
        .collect();
    assert_eq!(ids(&fixture["coverage"]["ws_variants"], "id"), variants);
    let cases: BTreeSet<_> = fixture["bootstrap"]
        .as_array()
        .unwrap()
        .iter()
        .chain(fixture["http"]["cases"].as_array().unwrap())
        .chain(fixture["hllapi"].as_array().unwrap())
        .chain(fixture["ws"].as_array().unwrap())
        .chain(fixture["mcp"]["cases"].as_array().unwrap())
        .chain(fixture["ws_boundaries"]["cases"].as_array().unwrap())
        .map(|c| c["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(cases.len(), 140);
    for group in [
        "routes",
        "mcp_tools",
        "ws_variants",
        "ws_boundary_functions",
    ] {
        for row in fixture["coverage"][group].as_array().unwrap() {
            for id in row["case_ids"].as_array().unwrap() {
                assert!(cases.contains(id.as_str().unwrap()));
            }
        }
    }
}

/// 応答で許さない秘密の置き場を、schemaや合成入力と混ぜずに検査する。
fn no_secret_fields(value: &Value) {
    match value {
        Value::Object(object) => {
            for (key, child) in object {
                assert!(!matches!(
                    key.as_str(),
                    "signon"
                        | "password"
                        | "passwordEnv"
                        | "passwordEnc"
                        | "secretEnc"
                        | "passwordHash"
                        | "token"
                        | "tokenHashes"
                        | "authorization"
                        | "cookie"
                ));
                no_secret_fields(child);
            }
        }
        Value::Array(array) => {
            for child in array {
                no_secret_fields(child);
            }
        }
        _ => {}
    }
}

#[test]
fn saved_runtime_observations_preserve_roles_and_presence() {
    let fixture = fixtures();
    let http = fixture["http"]["cases"].as_array().unwrap();
    for (role, expected) in [
        ("off", 201),
        ("admin", 201),
        ("user", 403),
        ("unauthenticated", 401),
    ] {
        let id = format!("http:{role}:create-server-system");
        let case = http.iter().find(|c| c["id"] == id).unwrap();
        assert_eq!(case["response"]["status"], expected);
    }
    for case in http {
        no_secret_fields(&case["response"]["body"]);
    }
    let body = &http
        .iter()
        .find(|c| c["id"] == "http:user:systems")
        .unwrap()["response"]["body"];
    assert!(body["systems"].as_array().unwrap().is_empty());
    assert_eq!(body["editable"], false);
    let ws = fixture["ws"].as_array().unwrap();
    for id in ["ws:activity", "ws:pong"] {
        assert!(
            ws.iter().find(|c| c["id"] == id).unwrap()["messages"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }
    let closed = &ws.iter().find(|c| c["id"] == "ws:close").unwrap()["messages"][0];
    assert_eq!(closed["type"], "closed");
    assert!(closed.get("ended").is_none());
    let boundary = fixture["ws_boundaries"]["cases"].as_array().unwrap();
    let null_value = boundary
        .iter()
        .find(|c| c["id"] == "ws-boundary:parseKeyFieldShape:null-value-has-value")
        .unwrap();
    assert_eq!(null_value["outcome"]["ok"]["hasValue"], true);
    assert!(
        boundary
            .iter()
            .find(|c| c["id"] == "ws-boundary:parseFieldRef:fractional")
            .unwrap()["outcome"]
            .get("error")
            .is_some()
    );
    for case in fixture["mcp"]["cases"].as_array().unwrap() {
        let outcome = &case["outcome"];
        assert_eq!(outcome["kind"], "result");
        let body = &outcome["body"];
        no_secret_fields(body);
        assert_eq!(
            outcome["has_structured_content"],
            body.get("structuredContent").is_some()
        );
        if body["isError"] == true {
            assert!(body.get("structuredContent").is_none());
        }
    }
    let hllapi = fixture["hllapi"].as_array().unwrap();
    let omitted = &hllapi
        .iter()
        .find(|c| c["id"] == "hllapi:omitted-optionals")
        .unwrap()["response"];
    let explicit = &hllapi
        .iter()
        .find(|c| c["id"] == "hllapi:empty-optionals")
        .unwrap()["response"];
    assert_eq!(omitted, explicit);
    for (id, rc) in [
        ("unknown-unconnected", 8),
        ("function-null", 2),
        ("length-above", 2),
        ("pos-above", 2),
    ] {
        let id = format!("hllapi:{id}");
        let reply = &hllapi.iter().find(|c| c["id"] == id).unwrap()["response"];
        assert_eq!(reply["status"], 200);
        assert_eq!(reply["body"]["rc"], rc);
    }
    assert_eq!(fixture["safety"]["network_guard"]["attempt_count"], 0);
}

#[test]
fn raw_surrogate_difference_stays_explicit() {
    let fixture = fixtures();
    let gap = &fixture["representation_gaps"][0];
    assert_eq!(gap["node_observation"]["json_parse_accepted"], true);
    assert_eq!(
        gap["node_observation"]["utf16_code_units"],
        serde_json::json!([55357])
    );
    let case = fixture["ws"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == gap["case_id"])
        .unwrap();
    let raw = case["raw_json"].as_str().unwrap();
    assert!(raw.is_ascii() && raw.contains("\\ud83d"));
    // このreaderは未対応wireを修復しない。対応は本番WS移植の別課題として残す。
    assert!(serde_json::from_str::<Value>(raw).is_err());
    assert_eq!(case["messages"][0]["code"], "SESSION_NOT_FOUND");
}
