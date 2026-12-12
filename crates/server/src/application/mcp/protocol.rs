//! Native MCP JSON-RPC 2.0 protocol framing, validation, and 13-tool catalog.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub(crate) const PROTOCOL_VERSION: &str = "2025-03-26";

pub(crate) const ERR_PARSE: i32 = -32700;
pub(crate) const ERR_INVALID_REQUEST: i32 = -32600;
pub(crate) const ERR_METHOD_NOT_FOUND: i32 = -32601;
pub(crate) const ERR_INVALID_PARAMS: i32 = -32602;

/// JSON-RPC 2.0 request ID (integer or string; null/bool/object/array are rejected).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RpcId {
    Number(i64),
    String(String),
}

impl RpcId {
    pub(crate) fn into_json(self) -> Value {
        match self {
            Self::Number(n) => Value::from(n),
            Self::String(s) => Value::String(s),
        }
    }
}

/// Validated JSON-RPC 2.0 request or notification (`id == None` means omitted `id`).
pub(crate) struct RpcRequest {
    pub(crate) id: Option<RpcId>,
    pub(crate) method: String,
    pub(crate) params: Option<Value>,
}

/// Parse a raw JSON-RPC 2.0 payload strictly: rejects batch arrays, non-objects,
/// wrong `jsonrpc`, unknown top-level keys, and explicit `"id": null`.
pub(crate) fn parse_request(bytes: &[u8]) -> Result<RpcRequest, RpcResponse> {
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|_| RpcResponse::error(Value::Null, ERR_PARSE, "Parse error"))?;
    let Value::Object(mut map) = value else {
        return Err(RpcResponse::error(
            Value::Null,
            ERR_INVALID_REQUEST,
            "Invalid Request",
        ));
    };
    let version = map.remove("jsonrpc");
    if version.as_ref().and_then(Value::as_str) != Some("2.0") {
        return Err(RpcResponse::error(
            Value::Null,
            ERR_INVALID_REQUEST,
            "Invalid Request",
        ));
    }
    let id = match map.remove("id") {
        None => None,
        Some(Value::Number(n)) => match n.as_i64() {
            Some(v) => Some(RpcId::Number(v)),
            None => {
                return Err(RpcResponse::error(
                    Value::Null,
                    ERR_INVALID_REQUEST,
                    "Invalid Request",
                ));
            }
        },
        Some(Value::String(s)) => Some(RpcId::String(s)),
        // Explicit `"id": null`, bool, object, or array is rejected as Invalid Request.
        Some(_) => {
            return Err(RpcResponse::error(
                Value::Null,
                ERR_INVALID_REQUEST,
                "Invalid Request",
            ));
        }
    };
    let Some(Value::String(method)) = map.remove("method") else {
        return Err(RpcResponse::error(
            id.map(RpcId::into_json).unwrap_or(Value::Null),
            ERR_INVALID_REQUEST,
            "Invalid Request",
        ));
    };
    if method.is_empty() {
        return Err(RpcResponse::error(
            id.map(RpcId::into_json).unwrap_or(Value::Null),
            ERR_INVALID_REQUEST,
            "Invalid Request",
        ));
    }
    let params = map.remove("params");
    if !map.is_empty() {
        return Err(RpcResponse::error(
            id.map(RpcId::into_json).unwrap_or(Value::Null),
            ERR_INVALID_REQUEST,
            "Invalid Request",
        ));
    }
    Ok(RpcRequest { id, method, params })
}

#[derive(Debug, Serialize)]
pub(crate) struct RpcResponse {
    jsonrpc: &'static str,
    id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<RpcError>,
}

#[derive(Debug, Serialize)]
struct RpcError {
    code: i32,
    message: &'static str,
}

impl RpcResponse {
    pub(crate) fn ok(id: RpcId, result: Value) -> Self {
        Self {
            jsonrpc: "2.0",
            id: id.into_json(),
            result: Some(result),
            error: None,
        }
    }

    pub(crate) fn error(id: Value, code: i32, message: &'static str) -> Self {
        Self {
            jsonrpc: "2.0",
            id,
            result: None,
            error: Some(RpcError { code, message }),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CallToolParams {
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) arguments: Option<Value>,
}

#[derive(Serialize)]
struct TextContent {
    #[serde(rename = "type")]
    kind: &'static str,
    text: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CallToolResult {
    content: Vec<TextContent>,
    structured_content: Value,
    is_error: bool,
}

impl CallToolResult {
    pub(crate) fn from_payload(payload: Value, is_error: bool) -> Self {
        let text = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_owned());
        Self {
            content: vec![TextContent { kind: "text", text }],
            structured_content: payload,
            is_error,
        }
    }
}

pub(crate) fn initialize_result() -> Value {
    json!({
        "protocolVersion": PROTOCOL_VERSION,
        "capabilities": {
            "tools": {}
        },
        "serverInfo": {
            "name": "ts5250-server",
            "version": env!("CARGO_PKG_VERSION")
        }
    })
}

fn selection_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "scope": { "type": "string", "enum": ["personal", "shared"] },
            "owner": { "type": "string" }
        }
    })
}

fn ports_schema(allow_service: bool) -> Value {
    let mut props = serde_json::Map::new();
    props.insert(
        "mapper_port".to_owned(),
        json!({ "type": "integer", "minimum": 1, "maximum": 65535 }),
    );
    props.insert(
        "signon_port".to_owned(),
        json!({ "type": "integer", "minimum": 1, "maximum": 65535 }),
    );
    if allow_service {
        props.insert(
            "service_port".to_owned(),
            json!({ "type": "integer", "minimum": 1, "maximum": 65535 }),
        );
    }
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": Value::Object(props)
    })
}

fn credentials_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["user"],
        "properties": {
            "user": { "type": "string" },
            "password": { "type": "string" },
            "use_stored_credential": { "type": "boolean" }
        }
    })
}

fn host_base_props(allow_service: bool, with_credentials: bool) -> serde_json::Map<String, Value> {
    let mut props = serde_json::Map::new();
    props.insert("system".to_owned(), json!({ "type": "string" }));
    props.insert("selection".to_owned(), selection_schema());
    props.insert("ports".to_owned(), ports_schema(allow_service));
    props.insert(
        "timeout_ms".to_owned(),
        json!({ "type": "integer", "minimum": 1, "maximum": 60000 }),
    );
    if with_credentials {
        props.insert("credentials".to_owned(), credentials_schema());
    }
    props
}

/// Complete catalog of the 13 native MCP tools exposed by `ts5250-server`.
pub(crate) fn tool_catalog() -> Value {
    let command_props = {
        let mut p = host_base_props(true, true);
        p.insert("command".to_owned(), json!({ "type": "string" }));
        p.insert(
            "message_option".to_owned(),
            json!({ "type": "string", "enum": ["none", "last", "all"] }),
        );
        p
    };
    let list_obj_props = {
        let mut p = host_base_props(true, true);
        p.insert("library".to_owned(), json!({ "type": "string" }));
        p.insert("name".to_owned(), json!({ "type": "string" }));
        p.insert("object_type".to_owned(), json!({ "type": "string" }));
        p.insert(
            "max_entries".to_owned(),
            json!({ "type": "integer", "minimum": 1, "maximum": 1000 }),
        );
        p.insert(
            "page_size".to_owned(),
            json!({ "type": "integer", "minimum": 1, "maximum": 128 }),
        );
        p
    };
    let sql_props = {
        let mut p = host_base_props(true, true);
        p.insert("sql".to_owned(), json!({ "type": "string" }));
        p.insert(
            "max_rows".to_owned(),
            json!({ "type": "integer", "minimum": 1, "maximum": 1000 }),
        );
        p.insert(
            "ccsid".to_owned(),
            json!({ "type": "integer", "minimum": 1, "maximum": 65535 }),
        );
        p
    };
    let ifs_list_props = {
        let mut p = host_base_props(true, true);
        p.insert("path".to_owned(), json!({ "type": "string" }));
        p.insert(
            "max_entries".to_owned(),
            json!({ "type": "integer", "minimum": 1, "maximum": 1000 }),
        );
        p
    };
    let ifs_read_props = {
        let mut p = host_base_props(true, true);
        p.insert("path".to_owned(), json!({ "type": "string" }));
        p.insert(
            "mode".to_owned(),
            json!({ "type": "string", "enum": ["text", "bytes"] }),
        );
        p.insert(
            "ccsid".to_owned(),
            json!({ "type": "integer", "minimum": 1, "maximum": 65535 }),
        );
        p.insert(
            "max_bytes".to_owned(),
            json!({ "type": "integer", "minimum": 1, "maximum": 262144 }),
        );
        p
    };

    json!({
        "tools": [
            {
                "name": "settings_list_configuration",
                "description": "List saved systems and sessions in an authorized settings scope.",
                "inputSchema": selection_schema()
            },
            {
                "name": "terminal_connect",
                "description": "Connect a saved 5250, TN3270, or VT display session.",
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["session"],
                    "properties": {
                        "session": { "type": "string" },
                        "selection": selection_schema()
                    }
                }
            },
            {
                "name": "terminal_list",
                "description": "List active terminal sessions owned by the caller.",
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {}
                }
            },
            {
                "name": "terminal_snapshot",
                "description": "Fetch the masked, versioned screen snapshot of an active terminal.",
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["handle"],
                    "properties": {
                        "handle": { "type": "string" }
                    }
                }
            },
            {
                "name": "terminal_input",
                "description": "Send a native input action to an active terminal.",
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["handle", "version", "action"],
                    "properties": {
                        "handle": { "type": "string" },
                        "version": { "type": "string" },
                        "action": { "type": "object" }
                    }
                }
            },
            {
                "name": "terminal_disconnect",
                "description": "Disconnect an active terminal session.",
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["handle"],
                    "properties": {
                        "handle": { "type": "string" }
                    }
                }
            },
            {
                "name": "host_attributes",
                "description": "Fetch anonymous IBM i Host Server signon attributes for a saved system.",
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["system"],
                    "properties": Value::Object(host_base_props(false, false))
                }
            },
            {
                "name": "host_signon_verify",
                "description": "Verify IBM i sign-on credentials against a saved system.",
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["system", "credentials"],
                    "properties": Value::Object(host_base_props(false, true))
                }
            },
            {
                "name": "host_command",
                "description": "Execute a CL command on a saved IBM i system.",
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["system", "credentials", "command"],
                    "properties": Value::Object(command_props)
                }
            },
            {
                "name": "host_list_objects",
                "description": "List IBM i objects via QGY on a saved system.",
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["system", "credentials", "library"],
                    "properties": Value::Object(list_obj_props)
                }
            },
            {
                "name": "host_sql_query",
                "description": "Execute a bounded SQL query on a saved IBM i system.",
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["system", "credentials", "sql"],
                    "properties": Value::Object(sql_props)
                }
            },
            {
                "name": "host_ifs_list",
                "description": "List an IFS directory on a saved IBM i system.",
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["system", "credentials", "path"],
                    "properties": Value::Object(ifs_list_props)
                }
            },
            {
                "name": "host_ifs_read",
                "description": "Read a bounded IFS file on a saved IBM i system.",
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["system", "credentials", "path"],
                    "properties": Value::Object(ifs_read_props)
                }
            }
        ]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_request_distinguishes_omitted_id_from_null_and_rejects_batches() {
        let notif =
            parse_request(br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).unwrap();
        assert!(notif.id.is_none());
        assert_eq!(notif.method, "notifications/initialized");

        let null_id = parse_request(br#"{"jsonrpc":"2.0","id":null,"method":"ping"}"#);
        assert!(null_id.is_err());

        let batch = parse_request(br#"[{"jsonrpc":"2.0","id":1,"method":"ping"}]"#);
        assert!(batch.is_err());

        let unknown_field = parse_request(br#"{"jsonrpc":"2.0","id":1,"method":"ping","extra":1}"#);
        assert!(unknown_field.is_err());
    }
}
