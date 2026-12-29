//! Native MCP JSON-RPC 2.0 protocol framing, validation, and 62-tool catalog.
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

/// Parsed Streamable HTTP JSON-RPC 2.0 payload (either one message or a batch).
pub(crate) enum StreamablePayload {
    Single(Result<RpcRequest, RpcResponse>),
    Batch(Vec<Result<RpcRequest, RpcResponse>>),
}

const MAX_MCP_BATCH: usize = 32;

fn parse_request_value(value: Value) -> Result<RpcRequest, RpcResponse> {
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

/// Parse a raw JSON-RPC 2.0 payload strictly: rejects batch arrays, non-objects,
/// wrong `jsonrpc`, unknown top-level keys, and explicit `"id": null`.
pub(crate) fn parse_request(bytes: &[u8]) -> Result<RpcRequest, RpcResponse> {
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|_| RpcResponse::error(Value::Null, ERR_PARSE, "Parse error"))?;
    parse_request_value(value)
}

/// Parse a Streamable HTTP `/mcp` payload supporting both single objects and JSON-RPC 2.0 batches.
pub(crate) fn parse_streamable_payload(bytes: &[u8]) -> Result<StreamablePayload, RpcResponse> {
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|_| RpcResponse::error(Value::Null, ERR_PARSE, "Parse error"))?;
    match value {
        Value::Array(items) => {
            if items.is_empty() || items.len() > MAX_MCP_BATCH {
                return Err(RpcResponse::error(
                    Value::Null,
                    ERR_INVALID_REQUEST,
                    "Invalid Request",
                ));
            }
            Ok(StreamablePayload::Batch(
                items.into_iter().map(parse_request_value).collect(),
            ))
        }
        other => Ok(StreamablePayload::Single(parse_request_value(other))),
    }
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
            "name": "rs5250-server",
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

fn spool_target_props(with_ccsid: bool) -> serde_json::Map<String, Value> {
    let mut p = host_base_props(true, true);
    p.insert("spool_name".to_owned(), json!({ "type": "string" }));
    p.insert("spool_number".to_owned(), json!({ "type": "integer" }));
    p.insert("job_name".to_owned(), json!({ "type": "string" }));
    p.insert("job_user".to_owned(), json!({ "type": "string" }));
    p.insert("job_number".to_owned(), json!({ "type": "string" }));
    p.insert("system_name".to_owned(), json!({ "type": "string" }));
    p.insert("created_date".to_owned(), json!({ "type": "string" }));
    p.insert("created_time".to_owned(), json!({ "type": "string" }));
    p.insert(
        "max_bytes".to_owned(),
        json!({ "type": "integer", "minimum": 1 }),
    );
    if with_ccsid {
        p.insert(
            "ccsid".to_owned(),
            json!({ "type": "integer", "minimum": 1, "maximum": 65535 }),
        );
    }
    p
}

fn dtaq_base_props() -> serde_json::Map<String, Value> {
    let mut p = host_base_props(true, true);
    p.insert("library".to_owned(), json!({ "type": "string" }));
    p.insert("name".to_owned(), json!({ "type": "string" }));
    p.insert(
        "ccsid".to_owned(),
        json!({ "type": "integer", "minimum": 1, "maximum": 65535 }),
    );
    p
}

/// Complete catalog of the 62 native MCP tools exposed by `rs5250-server`.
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
            "offset".to_owned(),
            json!({ "type": "integer", "minimum": 0 }),
        );
        p.insert(
            "ccsid".to_owned(),
            json!({ "type": "integer", "minimum": 1, "maximum": 65535 }),
        );
        p.insert("fetch_lob".to_owned(), json!({ "type": "boolean" }));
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

    let mut tools = Vec::with_capacity(62);
    tools.extend([
            json!({
                "name": "settings_list_configuration",
                "description": "List saved systems and sessions in an authorized settings scope.",
                "inputSchema": selection_schema()
            }),
            json!({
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
            }),
            json!({
                "name": "terminal_list",
                "description": "List active terminal sessions owned by the caller.",
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {}
                }
            }),
            json!({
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
            }),
            json!({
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
            }),
            json!({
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
            }),
            json!({
                "name": "host_attributes",
                "description": "Fetch anonymous IBM i Host Server signon attributes for a saved system.",
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["system"],
                    "properties": Value::Object(host_base_props(false, false))
                }
            }),
            json!({
                "name": "host_signon_verify",
                "description": "Verify IBM i sign-on credentials against a saved system.",
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["system", "credentials"],
                    "properties": Value::Object(host_base_props(false, true))
                }
            }),
            json!({
                "name": "host_command",
                "description": "Execute a CL command on a saved IBM i system.",
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["system", "credentials", "command"],
                    "properties": Value::Object(command_props)
                }
            }),
            json!({
                "name": "host_list_objects",
                "description": "List IBM i objects via QGY on a saved system.",
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["system", "credentials", "library"],
                    "properties": Value::Object(list_obj_props)
                }
            }),
            json!({
                "name": "host_sql_query",
                "description": "Execute a bounded SQL query on a saved IBM i system.",
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["system", "credentials", "sql"],
                    "properties": Value::Object(sql_props)
                }
            }),
            json!({
                "name": "host_ifs_list",
                "description": "List an IFS directory on a saved IBM i system.",
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["system", "credentials", "path"],
                    "properties": Value::Object(ifs_list_props)
                }
            }),
            json!({
                "name": "host_ifs_read",
                "description": "Read a bounded IFS file on a saved IBM i system.",
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["system", "credentials", "path"],
                    "properties": Value::Object(ifs_read_props)
                }
            }),
    ]);
    tools.extend([
            json!({
                "name": "terminal_send_key",
                "description": "Fetch current screen version and send a single key or text input to a terminal session.",
                "inputSchema": {
                    "type": "object",
                    "required": ["handle", "action"],
                    "properties": {
                        "handle": { "type": "string" },
                        "action": { "type": "object" }
                    }
                }
            }),
            json!({
                "name": "terminal_wait_screen",
                "description": "Wait until a terminal session screen contains the given text substring or timeout expires.",
                "inputSchema": {
                    "type": "object",
                    "required": ["handle", "text"],
                    "properties": {
                        "handle": { "type": "string" },
                        "text": { "type": "string" },
                        "timeout_ms": { "type": "integer", "minimum": 100, "maximum": 30000 }
                    }
                }
            }),
            json!({
                "name": "terminal_set_fields",
                "description": "Send a sequence of terminal input actions (text/keys) in order against a terminal session.",
                "inputSchema": {
                    "type": "object",
                    "required": ["handle", "actions"],
                    "properties": {
                        "handle": { "type": "string" },
                        "actions": { "type": "array", "items": { "type": "object" } }
                    }
                }
            }),
            json!({
                "name": "printer_list",
                "description": "List active virtual printer sessions owned by the current principal.",
                "inputSchema": { "type": "object", "additionalProperties": false, "properties": {} }
            }),
            json!({
                "name": "printer_connect",
                "description": "Start a saved virtual printer session.",
                "inputSchema": {
                    "type": "object",
                    "required": ["session"],
                    "properties": {
                        "session": { "type": "string" },
                        "selection": selection_schema()
                    }
                }
            }),
            json!({
                "name": "printer_snapshot",
                "description": "Retrieve current status and captured print jobs for a virtual printer session.",
                "inputSchema": {
                    "type": "object",
                    "required": ["handle"],
                    "properties": { "handle": { "type": "string" } }
                }
            }),
            json!({
                "name": "printer_disconnect",
                "description": "Disconnect and close a virtual printer session.",
                "inputSchema": {
                    "type": "object",
                    "required": ["handle"],
                    "properties": { "handle": { "type": "string" } }
                }
            }),
            json!({
                "name": "host_list_users",
                "description": "List IBM i user profiles via QGY on a saved system.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials"],
                    "properties": Value::Object({
                        let mut p = host_base_props(true, true);
                        p.insert("name".to_owned(), json!({ "type": "string" }));
                        p.insert("kind".to_owned(), json!({ "type": "string" }));
                        p.insert("group".to_owned(), json!({ "type": "string" }));
                        p.insert("max_entries".to_owned(), json!({ "type": "integer", "minimum": 1, "maximum": 1000 }));
                        p.insert("page_size".to_owned(), json!({ "type": "integer", "minimum": 1, "maximum": 128 }));
                        p
                    })
                }
            }),
            json!({
                "name": "host_list_jobs",
                "description": "List IBM i jobs via QGY on a saved system.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials"],
                    "properties": Value::Object({
                        let mut p = host_base_props(true, true);
                        p.insert("current".to_owned(), json!({ "type": "boolean" }));
                        p.insert("name".to_owned(), json!({ "type": "string" }));
                        p.insert("user".to_owned(), json!({ "type": "string" }));
                        p.insert("number".to_owned(), json!({ "type": "string" }));
                        p.insert("job_type".to_owned(), json!({ "type": "string" }));
                        p.insert("max_entries".to_owned(), json!({ "type": "integer", "minimum": 1, "maximum": 1000 }));
                        p.insert("page_size".to_owned(), json!({ "type": "integer", "minimum": 1, "maximum": 128 }));
                        p
                    })
                }
            }),
            json!({
                "name": "host_list_spools",
                "description": "List IBM i spooled files via QGY on a saved system.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials"],
                    "properties": Value::Object({
                        let mut p = host_base_props(true, true);
                        p.insert("user".to_owned(), json!({ "type": "string" }));
                        p.insert("output_queue".to_owned(), json!({ "type": "string" }));
                        p.insert("output_queue_library".to_owned(), json!({ "type": "string" }));
                        p.insert("status".to_owned(), json!({ "type": "string" }));
                        p.insert("form_type".to_owned(), json!({ "type": "string" }));
                        p.insert("user_data".to_owned(), json!({ "type": "string" }));
                        p.insert("max_entries".to_owned(), json!({ "type": "integer", "minimum": 1, "maximum": 1000 }));
                        p.insert("page_size".to_owned(), json!({ "type": "integer", "minimum": 1, "maximum": 128 }));
                        p
                    })
                }
            }),
            json!({
                "name": "host_list_members",
                "description": "List source or physical file members via QSYS2.SYSPARTITIONSTAT.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials", "library", "file"],
                    "properties": Value::Object({
                        let mut p = host_base_props(true, true);
                        p.insert("library".to_owned(), json!({ "type": "string" }));
                        p.insert("file".to_owned(), json!({ "type": "string" }));
                        p.insert("max_entries".to_owned(), json!({ "type": "integer", "minimum": 1, "maximum": 500 }));
                        p
                    })
                }
            }),
    ]);
    tools.extend([
            json!({
                "name": "host_spool_read",
                "description": "Read raw bytes of a spooled file via NetPrint.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials", "spool_name", "spool_number", "job_name", "job_user", "job_number", "system_name", "created_date", "created_time"],
                    "properties": Value::Object(spool_target_props(false))
                }
            }),
            json!({
                "name": "host_spool_html",
                "description": "Read and render a spooled SCS file as HTML.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials", "spool_name", "spool_number", "job_name", "job_user", "job_number", "system_name", "created_date", "created_time"],
                    "properties": Value::Object(spool_target_props(true))
                }
            }),
            json!({
                "name": "host_spool_pdf",
                "description": "Read and render a spooled SCS file as PDF (base64).",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials", "spool_name", "spool_number", "job_name", "job_user", "job_number", "system_name", "created_date", "created_time"],
                    "properties": Value::Object({
                        let mut p = spool_target_props(true);
                        p.insert(
                            "page_size".to_owned(),
                            json!({ "type": "string", "enum": ["auto", "a4", "a3", "b4", "b5", "letter", "legal"] }),
                        );
                        p.insert(
                            "font_size".to_owned(),
                            json!({ "type": "number", "minimum": 4, "maximum": 36 }),
                        );
                        p
                    })
                }
            }),
            json!({
                "name": "host_spool_delete",
                "description": "Delete a spooled file via NetPrint.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials", "spool_name", "spool_number", "job_name", "job_user", "job_number", "system_name", "created_date", "created_time"],
                    "properties": Value::Object(spool_target_props(true))
                }
            }),
            json!({
                "name": "host_dtaq_attributes",
                "description": "Query attributes of an IBM i Data Queue.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials", "library", "name"],
                    "properties": Value::Object(dtaq_base_props())
                }
            }),
            json!({
                "name": "host_dtaq_send",
                "description": "Send an entry to an IBM i Data Queue.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials", "library", "name"],
                    "properties": Value::Object({
                        let mut p = dtaq_base_props();
                        p.insert("data_base64".to_owned(), json!({ "type": "string" }));
                        p.insert("text".to_owned(), json!({ "type": "string" }));
                        p.insert("text_ccsid".to_owned(), json!({ "type": "integer", "minimum": 1, "maximum": 65535 }));
                        p.insert("key_base64".to_owned(), json!({ "type": "string" }));
                        p.insert("key_text".to_owned(), json!({ "type": "string" }));
                        p
                    })
                }
            }),
            json!({
                "name": "host_dtaq_receive",
                "description": "Receive or peek an entry from an IBM i Data Queue.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials", "library", "name"],
                    "properties": Value::Object({
                        let mut p = dtaq_base_props();
                        p.insert("peek".to_owned(), json!({ "type": "boolean" }));
                        p.insert("wait_seconds".to_owned(), json!({ "type": "integer", "minimum": 0, "maximum": 30 }));
                        p.insert("key_order".to_owned(), json!({ "type": "string" }));
                        p.insert("key_base64".to_owned(), json!({ "type": "string" }));
                        p.insert("decode_ccsid".to_owned(), json!({ "type": "integer", "minimum": 1, "maximum": 65535 }));
                        p
                    })
                }
            }),
            json!({
                "name": "host_dtaq_create",
                "description": "Create an IBM i Data Queue.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials", "library", "name", "max_entry_length"],
                    "properties": Value::Object({
                        let mut p = dtaq_base_props();
                        p.insert("max_entry_length".to_owned(), json!({ "type": "integer", "minimum": 1, "maximum": 65536 }));
                        p.insert("sequence".to_owned(), json!({ "type": "string", "enum": ["fifo", "lifo", "keyed"] }));
                        p.insert("key_length".to_owned(), json!({ "type": "integer", "minimum": 1, "maximum": 256 }));
                        p.insert("authority".to_owned(), json!({ "type": "string", "enum": ["all", "change", "exclude", "use", "libcrtaut"] }));
                        p.insert("sender_id".to_owned(), json!({ "type": "boolean" }));
                        p.insert("force_storage".to_owned(), json!({ "type": "boolean" }));
                        p.insert("description".to_owned(), json!({ "type": "string" }));
                        p
                    })
                }
            }),
            json!({
                "name": "host_dtaq_clear",
                "description": "Clear all or keyed entries of an IBM i Data Queue.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials", "library", "name"],
                    "properties": Value::Object({
                        let mut p = dtaq_base_props();
                        p.insert("key_base64".to_owned(), json!({ "type": "string" }));
                        p
                    })
                }
            }),
            json!({
                "name": "host_dtaq_delete",
                "description": "Delete an IBM i Data Queue.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials", "library", "name"],
                    "properties": Value::Object(dtaq_base_props())
                }
            }),
            json!({
                "name": "host_ifs_limits",
                "description": "Return configured IFS transfer byte limits.",
                "inputSchema": { "type": "object", "additionalProperties": false, "properties": {} }
            }),
            json!({
                "name": "host_ifs_write",
                "description": "Create or write an IFS file on a saved IBM i system.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials", "path"],
                    "properties": Value::Object({
                        let mut p = host_base_props(true, true);
                        p.insert("path".to_owned(), json!({ "type": "string" }));
                        p.insert("mode".to_owned(), json!({ "type": "string" }));
                        p.insert("offset".to_owned(), json!({ "type": "integer", "minimum": 0 }));
                        p.insert("bytes_base64".to_owned(), json!({ "type": "string" }));
                        p.insert("text".to_owned(), json!({ "type": "string" }));
                        p.insert("ccsid".to_owned(), json!({ "type": "integer", "minimum": 1, "maximum": 65535 }));
                        p.insert("force_to_storage".to_owned(), json!({ "type": "boolean" }));
                        p
                    })
                }
            }),
            json!({
                "name": "host_ifs_mkdir",
                "description": "Create an IFS directory on a saved IBM i system.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials", "path"],
                    "properties": Value::Object({
                        let mut p = host_base_props(true, true);
                        p.insert("path".to_owned(), json!({ "type": "string" }));
                        p
                    })
                }
            }),
            json!({
                "name": "host_ifs_rename",
                "description": "Rename or move an IFS file or directory.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials", "source", "destination"],
                    "properties": Value::Object({
                        let mut p = host_base_props(true, true);
                        p.insert("source".to_owned(), json!({ "type": "string" }));
                        p.insert("destination".to_owned(), json!({ "type": "string" }));
                        p.insert("replace".to_owned(), json!({ "type": "boolean" }));
                        p
                    })
                }
            }),
            json!({
                "name": "host_ifs_delete",
                "description": "Delete an IFS file or directory (optionally recursive).",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials", "path"],
                    "properties": Value::Object({
                        let mut p = host_base_props(true, true);
                        p.insert("path".to_owned(), json!({ "type": "string" }));
                        p.insert("directory".to_owned(), json!({ "type": "boolean" }));
                        p.insert("recursive".to_owned(), json!({ "type": "boolean" }));
                        p
                    })
                }
            }),
            json!({
                "name": "host_action",
                "description": "Run a validated IBM i job, spool, or object lifecycle action (hold/release/end/delete).",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials", "action"],
                    "properties": Value::Object({
                        let mut p = host_base_props(true, true);
                        p.insert("action".to_owned(), json!({ "type": "string" }));
                        p.insert("job_name".to_owned(), json!({ "type": "string" }));
                        p.insert("job_user".to_owned(), json!({ "type": "string" }));
                        p.insert("job_number".to_owned(), json!({ "type": "string" }));
                        p.insert("spool_name".to_owned(), json!({ "type": "string" }));
                        p.insert("spool_number".to_owned(), json!({ "type": "integer" }));
                        p.insert("end_option".to_owned(), json!({ "type": "string" }));
                        p.insert("object_library".to_owned(), json!({ "type": "string" }));
                        p.insert("object_name".to_owned(), json!({ "type": "string" }));
                        p.insert("object_type".to_owned(), json!({ "type": "string" }));
                        p
                    })
                }
            }),
            json!({
                "name": "host_program_call",
                "description": "Invoke an IBM i *PGM with raw base64 parameters.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials", "library", "program"],
                    "properties": Value::Object({
                        let mut p = host_base_props(true, true);
                        p.insert("library".to_owned(), json!({ "type": "string" }));
                        p.insert("program".to_owned(), json!({ "type": "string" }));
                        p.insert("parameters".to_owned(), json!({ "type": "array", "items": { "type": "object" } }));
                        p.insert("message_option".to_owned(), json!({ "type": "string", "enum": ["none", "last", "all"] }));
                        p
                    })
                }
            }),
            json!({
                "name": "host_pcml_parse",
                "description": "Parse and compile a PCML XML document and return its program/field metadata.",
                "inputSchema": { "type": "object", "required": ["xml"], "properties": { "xml": { "type": "string" } } }
            }),
            json!({
                "name": "host_pcml_call",
                "description": "Execute an IBM i program using a PCML XML definition and JSON inputs.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials", "xml", "program"],
                    "properties": Value::Object({
                        let mut p = host_base_props(true, true);
                        p.insert("xml".to_owned(), json!({ "type": "string" }));
                        p.insert("program".to_owned(), json!({ "type": "string" }));
                        p.insert("inputs".to_owned(), json!({ "type": "object" }));
                        p.insert("message_option".to_owned(), json!({ "type": "string", "enum": ["none", "last", "all"] }));
                        p
                    })
                }
            }),
            json!({
                "name": "host_sql_explain",
                "description": "Capture the SQL execution plan for a query via self-job DBMON.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials", "sql"],
                    "properties": Value::Object({
                        let mut p = host_base_props(true, true);
                        p.insert("sql".to_owned(), json!({ "type": "string" }));
                        p.insert(
                            "mode".to_owned(),
                            json!({ "type": "string", "enum": ["run", "no-rows"] }),
                        );
                        p.insert("max_rows".to_owned(), json!({ "type": "integer", "minimum": 1, "maximum": 1000 }));
                        p
                    })
                }
            }),
            json!({
                "name": "host_sql_plans",
                "description": "Dump and summarize the IBM i SQL plan cache.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials"],
                    "properties": Value::Object({
                        let mut p = host_base_props(true, true);
                        p.insert("top_n".to_owned(), json!({ "type": "integer", "minimum": 1 }));
                        p.insert("max_rows".to_owned(), json!({ "type": "integer", "minimum": 1, "maximum": 200 }));
                        p
                    })
                }
            }),
            json!({
                "name": "ifs_zip",
                "description": "Download an IFS directory or file subtree as a bounded base64 ZIP archive.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials", "path"],
                    "properties": Value::Object({
                        let mut p = host_base_props(true, true);
                        p.insert("path".to_owned(), json!({ "type": "string" }));
                        p.insert("max_files".to_owned(), json!({ "type": "integer", "minimum": 1 }));
                        p.insert("max_bytes".to_owned(), json!({ "type": "integer", "minimum": 1 }));
                        p
                    })
                }
            }),
            json!({
                "name": "messages_list",
                "description": "List messages in an IBM i message queue via QSYS2.MESSAGE_QUEUE_INFO.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials"],
                    "properties": Value::Object({
                        let mut p = host_base_props(true, true);
                        p.insert("library".to_owned(), json!({ "type": "string" }));
                        p.insert("queue".to_owned(), json!({ "type": "string" }));
                        p.insert("max_entries".to_owned(), json!({ "type": "integer", "minimum": 1, "maximum": 500 }));
                        p
                    })
                }
            }),
            json!({
                "name": "messages_send",
                "description": "Send an informational or inquiry message to an IBM i message queue.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials", "queue", "text"],
                    "properties": Value::Object({
                        let mut p = host_base_props(true, true);
                        p.insert("library".to_owned(), json!({ "type": "string" }));
                        p.insert("queue".to_owned(), json!({ "type": "string" }));
                        p.insert("text".to_owned(), json!({ "type": "string" }));
                        p.insert("inquiry".to_owned(), json!({ "type": "boolean" }));
                        p
                    })
                }
            }),
            json!({
                "name": "messages_reply",
                "description": "Reply to an inquiry message in an IBM i message queue.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials", "library", "queue", "message_key_hex", "reply"],
                    "properties": Value::Object({
                        let mut p = host_base_props(true, true);
                        p.insert("library".to_owned(), json!({ "type": "string" }));
                        p.insert("queue".to_owned(), json!({ "type": "string" }));
                        p.insert("message_key_hex".to_owned(), json!({ "type": "string" }));
                        p.insert("reply".to_owned(), json!({ "type": "string" }));
                        p
                    })
                }
            }),
            json!({
                "name": "messages_remove",
                "description": "Remove a message by key from an IBM i message queue.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials", "library", "queue", "message_key_hex"],
                    "properties": Value::Object({
                        let mut p = host_base_props(true, true);
                        p.insert("library".to_owned(), json!({ "type": "string" }));
                        p.insert("queue".to_owned(), json!({ "type": "string" }));
                        p.insert("message_key_hex".to_owned(), json!({ "type": "string" }));
                        p
                    })
                }
            }),
            json!({
                "name": "messages_wait",
                "description": "Poll an IBM i message queue until a matching message appears or timeout expires.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials"],
                    "properties": Value::Object({
                        let mut p = host_base_props(true, true);
                        p.insert("library".to_owned(), json!({ "type": "string" }));
                        p.insert("queue".to_owned(), json!({ "type": "string" }));
                        p.insert("max_entries".to_owned(), json!({ "type": "integer", "minimum": 1, "maximum": 500 }));
                        p.insert("message_id".to_owned(), json!({ "type": "string" }));
                        p.insert("text_contains".to_owned(), json!({ "type": "string" }));
                        p.insert("min_severity".to_owned(), json!({ "type": "integer", "minimum": 0, "maximum": 99 }));
                        p.insert("poll_interval_ms".to_owned(), json!({ "type": "integer", "minimum": 100, "maximum": 10000 }));
                        p
                    })
                }
            }),
            json!({
                "name": "upload_csv",
                "description": "Batch-insert bounded CSV/TSV rows into an IBM i database table.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials", "library", "table", "csv"],
                    "properties": Value::Object({
                        let mut p = host_base_props(true, true);
                        p.insert("library".to_owned(), json!({ "type": "string" }));
                        p.insert("table".to_owned(), json!({ "type": "string" }));
                        p.insert("csv".to_owned(), json!({ "type": "string" }));
                        p.insert("delimiter".to_owned(), json!({ "type": "string" }));
                        p
                    })
                }
            }),
            json!({
                "name": "command_template",
                "description": "Retrieve CL command parameter metadata for prompting and template generation.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials", "command"],
                    "properties": Value::Object({
                        let mut p = host_base_props(true, true);
                        p.insert("library".to_owned(), json!({ "type": "string" }));
                        p.insert("command".to_owned(), json!({ "type": "string" }));
                        p
                    })
                }
            }),
            json!({
                "name": "watches_list",
                "description": "List active DTAQ and message queue watches owned by the caller.",
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {}
                }
            }),
            json!({
                "name": "watches_create",
                "description": "Create a managed background watch for a DTAQ or message queue.",
                "inputSchema": {
                    "type": "object",
                    "required": ["kind", "system", "library", "name"],
                    "properties": {
                        "kind": { "type": "string", "enum": ["dtaq", "msgq"] },
                        "system": { "type": "string" },
                        "library": { "type": "string" },
                        "name": { "type": "string" },
                        "label": { "type": "string" },
                        "interval_ms": { "type": "integer", "minimum": 1000, "maximum": 60000 }
                    }
                }
            }),
            json!({
                "name": "watches_delete",
                "description": "Delete a managed background watch by ID.",
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["id"],
                    "properties": {
                        "id": { "type": "string" }
                    }
                }
            }),
    ]);
    tools.extend([
            json!({
                "name": "host_command_run",
                "description": "Build and execute a structured CL command with typed keyword arguments.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials", "command"],
                    "properties": Value::Object({
                        let mut p = host_base_props(true, true);
                        p.insert("command".to_owned(), json!({ "type": "string" }));
                        p.insert("library".to_owned(), json!({ "type": "string" }));
                        p.insert("arguments".to_owned(), json!({ "type": "array", "items": { "type": "object" } }));
                        p.insert("message_option".to_owned(), json!({ "type": "string", "enum": ["none", "last", "all"] }));
                        p
                    })
                }
            }),
            json!({
                "name": "host_service_program",
                "description": "Invoke an exported procedure of an IBM i *SRVPGM.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials", "library", "service_program", "procedure"],
                    "properties": Value::Object({
                        let mut p = host_base_props(true, true);
                        p.insert("library".to_owned(), json!({ "type": "string" }));
                        p.insert("service_program".to_owned(), json!({ "type": "string" }));
                        p.insert("procedure".to_owned(), json!({ "type": "string" }));
                        p.insert("procedure_ccsid".to_owned(), json!({ "type": "integer", "minimum": 1, "maximum": 65535 }));
                        p.insert("return_type".to_owned(), json!({ "type": "string", "enum": ["void", "integer_with_errno", "int"] }));
                        p.insert("align".to_owned(), json!({ "type": "boolean" }));
                        p.insert("parameters".to_owned(), json!({ "type": "array", "items": { "type": "object" } }));
                        p.insert("message_option".to_owned(), json!({ "type": "string", "enum": ["none", "last", "all"] }));
                        p
                    })
                }
            }),
            json!({
                "name": "host_spool_message",
                "description": "Retrieve a waiting inquiry message for a spooled file via NetPrint.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials", "spool_name", "spool_number", "job_name", "job_user", "job_number", "system_name", "created_date", "created_time"],
                    "properties": Value::Object(spool_target_props(false))
                }
            }),
            json!({
                "name": "host_spool_answer",
                "description": "Answer a waiting inquiry message for a spooled file via NetPrint.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials", "spool_name", "spool_number", "job_name", "job_user", "job_number", "system_name", "created_date", "created_time", "reply"],
                    "properties": Value::Object({
                        let mut p = host_base_props(true, true);
                        p.insert("spool_name".to_owned(), json!({ "type": "string" }));
                        p.insert("spool_number".to_owned(), json!({ "type": "integer" }));
                        p.insert("job_name".to_owned(), json!({ "type": "string" }));
                        p.insert("job_user".to_owned(), json!({ "type": "string" }));
                        p.insert("job_number".to_owned(), json!({ "type": "string" }));
                        p.insert("system_name".to_owned(), json!({ "type": "string" }));
                        p.insert("created_date".to_owned(), json!({ "type": "string" }));
                        p.insert("created_time".to_owned(), json!({ "type": "string" }));
                        p.insert("reply".to_owned(), json!({ "type": "string" }));
                        p
                    })
                }
            }),
            json!({
                "name": "host_spool_attributes",
                "description": "Retrieve NetPrint attributes (format, available bytes, job CCSID) of a spooled file.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials", "spool_name", "spool_number", "job_name", "job_user", "job_number", "system_name", "created_date", "created_time"],
                    "properties": Value::Object(spool_target_props(false))
                }
            }),
            json!({
                "name": "host_messages_clear",
                "description": "Clear all messages from an IBM i message queue.",
                "inputSchema": {
                    "type": "object",
                    "required": ["system", "credentials", "library", "queue"],
                    "properties": Value::Object({
                        let mut p = host_base_props(true, true);
                        p.insert("library".to_owned(), json!({ "type": "string" }));
                        p.insert("queue".to_owned(), json!({ "type": "string" }));
                        p
                    })
                }
            }),
    ]);
    json!({ "tools": tools })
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

    #[test]
    fn every_tool_schema_defines_explicit_properties_object() {
        let catalog = tool_catalog();
        let tools = catalog["tools"].as_array().expect("tools array");
        assert_eq!(tools.len(), 62);
        for tool in tools {
            let name = tool["name"].as_str().expect("tool name");
            let props = tool["inputSchema"].get("properties");
            assert!(
                props.is_some_and(Value::is_object),
                "tool {name} must define inputSchema.properties object"
            );
        }
    }
}
