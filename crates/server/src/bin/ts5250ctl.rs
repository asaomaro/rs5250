//! Native CLI control tool (`rs5250ctl`) for the `rs5250-server` HTTP API.
//!
//! Uses only `std::net::TcpStream` and `serde_json` (no extra crate dependencies),
//! sends `Host` and `Origin` headers matching the target authority, and supports
//! optional bearer authentication via `--bearer` or `RS5250_BEARER` / `TS5250_BEARER`.

use serde_json::{Value, json};
use std::{
    env, fmt,
    io::{self, Read, Write},
    net::TcpStream,
    process::ExitCode,
    time::Duration,
};

const DEFAULT_URL: &str = "http://127.0.0.1:8080";
const IO_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_RESPONSE_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
struct CliConfig {
    url: String,
    bearer: Option<String>,
    command: Command,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Command {
    Help,
    Version,
    ServerVersion,
    Health,
    Access,
    Settings,
    Terminal(TerminalCmd),
    Printer(PrinterCmd),
    Host(HostCmd),
    Admin(AdminCmd),
    Watches(WatchesCmd),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum WatchesCmd {
    List,
    Create { json_body: Option<String> },
    Delete { id: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum AdminCmd {
    Sessions,
    Close { handle: String },
    Logs,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum TerminalCmd {
    List,
    Connect {
        session: String,
        scope: Option<String>,
    },
    Snapshot {
        handle: String,
    },
    Input {
        handle: String,
        body: String,
    },
    Disconnect {
        handle: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum PrinterCmd {
    List,
    Open {
        session: String,
        scope: Option<String>,
    },
    Jobs {
        handle: String,
    },
    Decision {
        handle: String,
        job: u64,
        choice: String,
    },
    Pdf {
        handle: String,
        job: u64,
    },
    File {
        handle: String,
        job: u64,
    },
    Close {
        handle: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct HostCmd {
    method: &'static str,
    endpoint: &'static str,
    json_body: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CliError(String);

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn usage() -> &'static str {
    "Usage: rs5250ctl [--url <http://host:port>] [--bearer <token>] <command>

Environment:
  RS5250_URL       Base URL (fallback: TS5250_URL, default: http://127.0.0.1:8080)
  RS5250_BEARER    Optional bearer token (fallback: TS5250_BEARER)

Commands:
  --help, -h                                     Show this help
  version                                        Show rs5250ctl version
  server-version                                 GET /api/version
  health                                         GET /healthz
  access                                         GET /api/access
  settings                                       GET /api/settings

  terminal list                                  GET /api/terminals
  terminal connect <session-id> [--scope personal|shared]
                                                 POST /api/terminals
  terminal snapshot <handle>                     GET /api/terminals/<handle>
  terminal input <handle> <json>                 POST /api/terminals/<handle>/input
  terminal disconnect <handle>                   DELETE /api/terminals/<handle>

  printer list                                   GET /api/printers
  printer open <session-id> [--scope personal|shared]
                                                 POST /api/printers
  printer jobs <handle>                          GET /api/printers/<handle>
  printer decision <handle> <job> <written|cancel>
                                                 POST /api/printers/<handle>/jobs/<job>/decision
  printer pdf <handle> <job>                     GET /api/printers/<handle>/jobs/<job>/pdf
  printer file <handle> <job>                    GET /api/printers/<handle>/jobs/<job>/file
  printer close <handle>                         DELETE /api/printers/<handle>

  ifs zip [--json <json>]                        POST /api/host/ifs/zip
  messages <list|send|reply|remove|clear> [--json <json>]
                                                 POST /api/host/messages/...
  upload [--json <json>]                         POST /api/host/upload
  command-template [--json <json>]               POST /api/host/command/template

  watches list                                   GET /api/watches
  watches create [--json <json>]                 POST /api/watches
  watches delete <id>                            DELETE /api/watches/<id>

  admin sessions                                 GET /api/admin/sessions
  admin close <handle>                           DELETE /api/admin/sessions/<handle>
  admin logs                                     GET /api/admin/logs

  host <subcommand> [--json <json>]              POST/GET /api/host/... (reads stdin if --json omitted)
    subcommands: attributes, signon-verify, command, command-run, command-template, sql, sql-explain, plans,
                 upload, objects, jobs, users, spools, members, action, program, service-program, pcml-parse, pcml-call,
                 dtaq-attributes, dtaq-send, dtaq-receive, dtaq-create, dtaq-clear, dtaq-delete,
                 ifs-limits, ifs-list, ifs-read, ifs-write, ifs-mkdir, ifs-rename, ifs-delete, ifs-zip,
                 spool-read, spool-html, spool-pdf, spool-delete, spool-message, spool-answer, spool-attributes,
                 messages-list, messages-send, messages-reply, messages-remove, messages-clear"
}

fn parse_args(
    args: &[String],
    env_url: Option<String>,
    env_bearer: Option<String>,
) -> Result<CliConfig, CliError> {
    let mut url = env_url
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_URL.to_owned());
    let mut bearer = env_bearer.filter(|s| !s.trim().is_empty());

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-h" => {
                return Ok(CliConfig {
                    url,
                    bearer,
                    command: Command::Help,
                });
            }
            "--url" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| CliError("--url requires a value".to_owned()))?;
                if val.trim().is_empty() {
                    return Err(CliError("--url must not be empty".to_owned()));
                }
                url = val.clone();
                i += 2;
            }
            "--bearer" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| CliError("--bearer requires a value".to_owned()))?;
                if val.trim().is_empty() {
                    return Err(CliError("--bearer must not be empty".to_owned()));
                }
                bearer = Some(val.clone());
                i += 2;
            }
            _ => break,
        }
    }

    let rest = &args[i..];
    if rest.is_empty() {
        return Ok(CliConfig {
            url,
            bearer,
            command: Command::Help,
        });
    }

    let command = match rest[0].as_str() {
        "version" => {
            if rest.len() != 1 {
                return Err(CliError("version takes no arguments".to_owned()));
            }
            Command::Version
        }
        "server-version" => {
            if rest.len() != 1 {
                return Err(CliError("server-version takes no arguments".to_owned()));
            }
            Command::ServerVersion
        }
        "health" => {
            if rest.len() != 1 {
                return Err(CliError("health takes no arguments".to_owned()));
            }
            Command::Health
        }
        "access" => {
            if rest.len() != 1 {
                return Err(CliError("access takes no arguments".to_owned()));
            }
            Command::Access
        }
        "settings" => {
            if rest.len() != 1 {
                return Err(CliError("settings takes no arguments".to_owned()));
            }
            Command::Settings
        }
        "terminal" => Command::Terminal(parse_terminal_args(&rest[1..])?),
        "printer" => Command::Printer(parse_printer_args(&rest[1..])?),
        "host" => Command::Host(parse_host_args(&rest[1..])?),
        "admin" => Command::Admin(parse_admin_args(&rest[1..])?),
        "ifs" => Command::Host(parse_ifs_args(&rest[1..])?),
        "messages" => Command::Host(parse_messages_args(&rest[1..])?),
        "upload" => Command::Host(HostCmd {
            method: "POST",
            endpoint: "/api/host/upload",
            json_body: parse_optional_json(&rest[1..], "upload")?,
        }),
        "command-template" => Command::Host(HostCmd {
            method: "POST",
            endpoint: "/api/host/command/template",
            json_body: parse_optional_json(&rest[1..], "command-template")?,
        }),
        "watches" => Command::Watches(parse_watches_args(&rest[1..])?),
        other => return Err(CliError(format!("unknown command: {other}"))),
    };

    Ok(CliConfig {
        url,
        bearer,
        command,
    })
}

fn validate_handle(handle: &str) -> Result<String, CliError> {
    if handle.is_empty()
        || handle
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '\r' | '\n' | '/' | '?' | '#'))
    {
        return Err(CliError("invalid handle".to_owned()));
    }
    Ok(handle.to_owned())
}

fn parse_optional_scope(rest: &[String]) -> Result<Option<String>, CliError> {
    if rest.is_empty() {
        return Ok(None);
    }
    if rest.len() == 2 && rest[0] == "--scope" {
        match rest[1].as_str() {
            "personal" | "shared" => return Ok(Some(rest[1].clone())),
            _ => return Err(CliError("--scope must be 'personal' or 'shared'".to_owned())),
        }
    }
    Err(CliError("unexpected trailing arguments".to_owned()))
}

fn parse_terminal_args(args: &[String]) -> Result<TerminalCmd, CliError> {
    let Some(sub) = args.first().map(String::as_str) else {
        return Err(CliError(
            "terminal requires a subcommand (list|connect|snapshot|input|disconnect)".to_owned(),
        ));
    };
    match sub {
        "list" => {
            if args.len() != 1 {
                return Err(CliError("terminal list takes no arguments".to_owned()));
            }
            Ok(TerminalCmd::List)
        }
        "connect" => {
            let session = args
                .get(1)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| CliError("terminal connect requires <session-id>".to_owned()))?
                .clone();
            let scope = parse_optional_scope(&args[2..])?;
            Ok(TerminalCmd::Connect { session, scope })
        }
        "snapshot" => {
            if args.len() != 2 {
                return Err(CliError("terminal snapshot requires <handle>".to_owned()));
            }
            Ok(TerminalCmd::Snapshot {
                handle: validate_handle(&args[1])?,
            })
        }
        "input" => {
            if args.len() != 3 || args[2].is_empty() {
                return Err(CliError(
                    "terminal input requires <handle> <json>".to_owned(),
                ));
            }
            Ok(TerminalCmd::Input {
                handle: validate_handle(&args[1])?,
                body: args[2].clone(),
            })
        }
        "disconnect" => {
            if args.len() != 2 {
                return Err(CliError("terminal disconnect requires <handle>".to_owned()));
            }
            Ok(TerminalCmd::Disconnect {
                handle: validate_handle(&args[1])?,
            })
        }
        other => Err(CliError(format!("unknown terminal subcommand: {other}"))),
    }
}

fn parse_printer_args(args: &[String]) -> Result<PrinterCmd, CliError> {
    let Some(sub) = args.first().map(String::as_str) else {
        return Err(CliError(
            "printer requires a subcommand (list|open|jobs|decision|pdf|file|close)".to_owned(),
        ));
    };
    match sub {
        "list" => {
            if args.len() != 1 {
                return Err(CliError("printer list takes no arguments".to_owned()));
            }
            Ok(PrinterCmd::List)
        }
        "open" => {
            let session = args
                .get(1)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| CliError("printer open requires <session-id>".to_owned()))?
                .clone();
            let scope = parse_optional_scope(&args[2..])?;
            Ok(PrinterCmd::Open { session, scope })
        }
        "jobs" => {
            if args.len() != 2 {
                return Err(CliError("printer jobs requires <handle>".to_owned()));
            }
            Ok(PrinterCmd::Jobs {
                handle: validate_handle(&args[1])?,
            })
        }
        "decision" => {
            if args.len() != 4 {
                return Err(CliError(
                    "printer decision requires <handle> <job> <written|cancel>".to_owned(),
                ));
            }
            let handle = validate_handle(&args[1])?;
            let job: u64 = args[2]
                .parse()
                .map_err(|_| CliError("<job> must be a non-negative integer".to_owned()))?;
            let choice = match args[3].as_str() {
                "written" | "cancel" => args[3].clone(),
                _ => {
                    return Err(CliError(
                        "decision must be 'written' or 'cancel'".to_owned(),
                    ));
                }
            };
            Ok(PrinterCmd::Decision {
                handle,
                job,
                choice,
            })
        }
        "pdf" => {
            if args.len() != 3 {
                return Err(CliError("printer pdf requires <handle> <job>".to_owned()));
            }
            let handle = validate_handle(&args[1])?;
            let job: u64 = args[2]
                .parse()
                .map_err(|_| CliError("<job> must be a non-negative integer".to_owned()))?;
            Ok(PrinterCmd::Pdf { handle, job })
        }
        "file" => {
            if args.len() != 3 {
                return Err(CliError("printer file requires <handle> <job>".to_owned()));
            }
            let handle = validate_handle(&args[1])?;
            let job: u64 = args[2]
                .parse()
                .map_err(|_| CliError("<job> must be a non-negative integer".to_owned()))?;
            Ok(PrinterCmd::File { handle, job })
        }
        "close" => {
            if args.len() != 2 {
                return Err(CliError("printer close requires <handle>".to_owned()));
            }
            Ok(PrinterCmd::Close {
                handle: validate_handle(&args[1])?,
            })
        }
        other => Err(CliError(format!("unknown printer subcommand: {other}"))),
    }
}

fn parse_admin_args(args: &[String]) -> Result<AdminCmd, CliError> {
    let Some(sub) = args.first().map(String::as_str) else {
        return Err(CliError(
            "admin requires a subcommand (sessions|close|logs)".to_owned(),
        ));
    };
    match sub {
        "sessions" => {
            if args.len() != 1 {
                return Err(CliError("admin sessions takes no arguments".to_owned()));
            }
            Ok(AdminCmd::Sessions)
        }
        "close" => {
            if args.len() != 2 {
                return Err(CliError("admin close requires <handle>".to_owned()));
            }
            Ok(AdminCmd::Close {
                handle: validate_handle(&args[1])?,
            })
        }
        "logs" => {
            if args.len() != 1 {
                return Err(CliError("admin logs takes no arguments".to_owned()));
            }
            Ok(AdminCmd::Logs)
        }
        other => Err(CliError(format!("unknown admin subcommand: {other}"))),
    }
}

fn parse_optional_json(rest: &[String], cmd_name: &str) -> Result<Option<String>, CliError> {
    if rest.is_empty() {
        Ok(None)
    } else if rest.len() == 2 && rest[0] == "--json" {
        Ok(Some(rest[1].clone()))
    } else {
        Err(CliError(format!(
            "{cmd_name} accepts only optional --json <json>"
        )))
    }
}

fn parse_ifs_args(args: &[String]) -> Result<HostCmd, CliError> {
    let Some(sub) = args.first().map(String::as_str) else {
        return Err(CliError("ifs requires a subcommand (zip)".to_owned()));
    };
    match sub {
        "zip" => Ok(HostCmd {
            method: "POST",
            endpoint: "/api/host/ifs/zip",
            json_body: parse_optional_json(&args[1..], "ifs zip")?,
        }),
        other => Err(CliError(format!("unknown ifs subcommand: {other}"))),
    }
}

fn parse_messages_args(args: &[String]) -> Result<HostCmd, CliError> {
    let Some(sub) = args.first().map(String::as_str) else {
        return Err(CliError(
            "messages requires a subcommand (list|send|reply|remove|clear)".to_owned(),
        ));
    };
    let endpoint = match sub {
        "list" => "/api/host/messages/list",
        "send" => "/api/host/messages/send",
        "reply" => "/api/host/messages/reply",
        "remove" => "/api/host/messages/remove",
        "clear" => "/api/host/messages/clear",
        other => return Err(CliError(format!("unknown messages subcommand: {other}"))),
    };
    Ok(HostCmd {
        method: "POST",
        endpoint,
        json_body: parse_optional_json(&args[1..], &format!("messages {sub}"))?,
    })
}

fn parse_watches_args(args: &[String]) -> Result<WatchesCmd, CliError> {
    let Some(sub) = args.first().map(String::as_str) else {
        return Err(CliError(
            "watches requires a subcommand (list|create|delete)".to_owned(),
        ));
    };
    match sub {
        "list" => {
            if args.len() != 1 {
                return Err(CliError("watches list takes no arguments".to_owned()));
            }
            Ok(WatchesCmd::List)
        }
        "create" => Ok(WatchesCmd::Create {
            json_body: parse_optional_json(&args[1..], "watches create")?,
        }),
        "delete" => {
            if args.len() != 2 {
                return Err(CliError("watches delete requires <id>".to_owned()));
            }
            Ok(WatchesCmd::Delete {
                id: validate_handle(&args[1])?,
            })
        }
        other => Err(CliError(format!("unknown watches subcommand: {other}"))),
    }
}

fn parse_host_args(args: &[String]) -> Result<HostCmd, CliError> {
    let Some(sub) = args.first().map(String::as_str) else {
        return Err(CliError(
            "host requires a subcommand (see --help for full list)".to_owned(),
        ));
    };
    let (method, endpoint) = match sub {
        "attributes" => ("POST", "/api/host/attributes"),
        "signon-verify" => ("POST", "/api/host/signon/verify"),
        "command" => ("POST", "/api/host/command"),
        "command-run" => ("POST", "/api/host/command/run"),
        "command-template" => ("POST", "/api/host/command/template"),
        "sql" => ("POST", "/api/host/sql/query"),
        "sql-explain" => ("POST", "/api/host/sql/explain"),
        "plans" => ("POST", "/api/host/plans"),
        "upload" => ("POST", "/api/host/upload"),
        "objects" => ("POST", "/api/host/lists/objects"),
        "jobs" => ("POST", "/api/host/lists/jobs"),
        "users" => ("POST", "/api/host/lists/users"),
        "spools" => ("POST", "/api/host/lists/spools"),
        "members" => ("POST", "/api/host/lists/members"),
        "action" => ("POST", "/api/host/action"),
        "program" => ("POST", "/api/host/program"),
        "service-program" => ("POST", "/api/host/service-program"),
        "pcml-parse" => ("POST", "/api/host/pcml/parse"),
        "pcml-call" => ("POST", "/api/host/pcml/call"),
        "dtaq-attributes" => ("POST", "/api/host/dtaq/attributes"),
        "dtaq-send" => ("POST", "/api/host/dtaq/send"),
        "dtaq-receive" => ("POST", "/api/host/dtaq/receive"),
        "dtaq-create" => ("POST", "/api/host/dtaq/create"),
        "dtaq-clear" => ("POST", "/api/host/dtaq/clear"),
        "dtaq-delete" => ("POST", "/api/host/dtaq/delete"),
        "ifs-limits" => ("GET", "/api/host/ifs/limits"),
        "ifs-list" => ("POST", "/api/host/ifs/list"),
        "ifs-read" => ("POST", "/api/host/ifs/read"),
        "ifs-write" => ("POST", "/api/host/ifs/write"),
        "ifs-mkdir" => ("POST", "/api/host/ifs/mkdir"),
        "ifs-rename" => ("POST", "/api/host/ifs/rename"),
        "ifs-delete" => ("POST", "/api/host/ifs/delete"),
        "ifs-zip" => ("POST", "/api/host/ifs/zip"),
        "spool-read" => ("POST", "/api/host/spool/read"),
        "spool-html" => ("POST", "/api/host/spool/html"),
        "spool-pdf" => ("POST", "/api/host/spool/pdf"),
        "spool-delete" => ("POST", "/api/host/spool/delete"),
        "spool-message" => ("POST", "/api/host/spool/message"),
        "spool-answer" => ("POST", "/api/host/spool/answer"),
        "spool-attributes" => ("POST", "/api/host/spool/attributes"),
        "messages-list" => ("POST", "/api/host/messages/list"),
        "messages-send" => ("POST", "/api/host/messages/send"),
        "messages-reply" => ("POST", "/api/host/messages/reply"),
        "messages-remove" => ("POST", "/api/host/messages/remove"),
        "messages-clear" => ("POST", "/api/host/messages/clear"),
        other => return Err(CliError(format!("unknown host subcommand: {other}"))),
    };
    let rest = &args[1..];
    if method == "GET" {
        if !rest.is_empty() {
            return Err(CliError(format!("host {sub} takes no arguments")));
        }
        return Ok(HostCmd {
            method,
            endpoint,
            json_body: None,
        });
    }
    let json_body = if rest.is_empty() {
        None
    } else if rest.len() == 2 && rest[0] == "--json" {
        Some(rest[1].clone())
    } else {
        return Err(CliError(
            "host subcommands accept only optional --json <json>".to_owned(),
        ));
    };
    Ok(HostCmd {
        method,
        endpoint,
        json_body,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ParsedUrl {
    host: String,
    port: u16,
    authority: String,
    origin: String,
    base_path: String,
}

fn parse_http_url(raw: &str) -> Result<ParsedUrl, CliError> {
    let stripped = raw
        .strip_prefix("http://")
        .ok_or_else(|| CliError("only http:// URLs are supported".to_owned()))?;
    let (authority_raw, path_raw) = match stripped.find('/') {
        Some(idx) => (&stripped[..idx], &stripped[idx..]),
        None => (stripped, ""),
    };
    if authority_raw.is_empty() {
        return Err(CliError("URL host is empty".to_owned()));
    }
    let (host, port) = if let Some(rest) = authority_raw.strip_prefix('[') {
        let end = rest
            .find(']')
            .ok_or_else(|| CliError("invalid IPv6 host in URL".to_owned()))?;
        let host = format!("[{}]", &rest[..end]);
        let after = &rest[end + 1..];
        let port = if let Some(port_str) = after.strip_prefix(':') {
            port_str
                .parse::<u16>()
                .map_err(|_| CliError("invalid port in URL".to_owned()))?
        } else if after.is_empty() {
            80
        } else {
            return Err(CliError("invalid URL authority".to_owned()));
        };
        (host, port)
    } else if let Some((h, p)) = authority_raw.rsplit_once(':') {
        let port = p
            .parse::<u16>()
            .map_err(|_| CliError("invalid port in URL".to_owned()))?;
        (h.to_owned(), port)
    } else {
        (authority_raw.to_owned(), 80)
    };
    if host.is_empty() {
        return Err(CliError("URL host is empty".to_owned()));
    }
    let authority = authority_raw.to_owned();
    let origin = format!("http://{authority}");
    let base_path = path_raw.trim_end_matches('/').to_owned();
    Ok(ParsedUrl {
        host,
        port,
        authority,
        origin,
        base_path,
    })
}

struct HttpResponse {
    status: u16,
    body: Vec<u8>,
}

fn send_http(
    target: &ParsedUrl,
    method: &str,
    path: &str,
    bearer: Option<&str>,
    body: Option<&[u8]>,
) -> Result<HttpResponse, CliError> {
    let connect_host = target
        .host
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(&target.host);
    let mut stream = TcpStream::connect((connect_host, target.port))
        .map_err(|e| CliError(format!("connect failed: {e}")))?;
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));

    let full_path = format!("{}{}", target.base_path, path);
    let mut req = format!(
        "{method} {full_path} HTTP/1.1\r\nHost: {}\r\nOrigin: {}\r\nConnection: close\r\nAccept: application/json\r\n",
        target.authority, target.origin
    );
    if let Some(token) = bearer {
        req.push_str(&format!("Authorization: Bearer {token}\r\n"));
    }
    if let Some(payload) = body {
        req.push_str("Content-Type: application/json\r\n");
        req.push_str(&format!("Content-Length: {}\r\n", payload.len()));
    }
    req.push_str("\r\n");

    stream
        .write_all(req.as_bytes())
        .map_err(|e| CliError(format!("write request failed: {e}")))?;
    if let Some(payload) = body {
        stream
            .write_all(payload)
            .map_err(|e| CliError(format!("write body failed: {e}")))?;
    }
    let _ = stream.flush();

    let mut raw = Vec::new();
    stream
        .take((MAX_RESPONSE_BYTES + 65_536) as u64)
        .read_to_end(&mut raw)
        .map_err(|e| CliError(format!("read response failed: {e}")))?;

    parse_http_response(&raw)
}

fn parse_http_response(raw: &[u8]) -> Result<HttpResponse, CliError> {
    let header_end = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| CliError("malformed HTTP response".to_owned()))?;
    let header_text = std::str::from_utf8(&raw[..header_end])
        .map_err(|_| CliError("invalid UTF-8 in HTTP headers".to_owned()))?;
    let mut lines = header_text.split("\r\n");
    let status_line = lines
        .next()
        .ok_or_else(|| CliError("empty HTTP status line".to_owned()))?;
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| CliError(format!("invalid HTTP status line: {status_line}")))?;

    let mut chunked = false;
    for line in lines {
        if let Some((name, value)) = line.split_once(':')
            && name.trim().eq_ignore_ascii_case("transfer-encoding")
            && value.to_ascii_lowercase().contains("chunked")
        {
            chunked = true;
        }
    }

    let raw_body = &raw[header_end + 4..];
    let body = if chunked {
        decode_chunked(raw_body)?
    } else {
        raw_body.to_vec()
    };
    Ok(HttpResponse { status, body })
}

fn decode_chunked(mut input: &[u8]) -> Result<Vec<u8>, CliError> {
    let mut out = Vec::new();
    loop {
        let crlf = input
            .windows(2)
            .position(|w| w == b"\r\n")
            .ok_or_else(|| CliError("truncated chunk header".to_owned()))?;
        let size_str = std::str::from_utf8(&input[..crlf])
            .map_err(|_| CliError("invalid chunk size".to_owned()))?
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        let size = usize::from_str_radix(size_str, 16)
            .map_err(|_| CliError("invalid hex chunk size".to_owned()))?;
        input = &input[crlf + 2..];
        if size == 0 {
            break;
        }
        if input.len() < size + 2 {
            return Err(CliError("truncated chunk body".to_owned()));
        }
        out.extend_from_slice(&input[..size]);
        if out.len() > MAX_RESPONSE_BYTES {
            return Err(CliError("response exceeds maximum size".to_owned()));
        }
        input = &input[size + 2..];
    }
    Ok(out)
}

fn read_json_stdin() -> Result<String, CliError> {
    let mut buf = String::new();
    io::stdin()
        .read_to_string(&mut buf)
        .map_err(|e| CliError(format!("failed to read stdin: {e}")))?;
    if buf.trim().is_empty() {
        return Err(CliError("expected JSON body via --json or stdin".to_owned()));
    }
    Ok(buf)
}

fn validate_json_object(raw: &str) -> Result<Vec<u8>, CliError> {
    let val: Value =
        serde_json::from_str(raw).map_err(|e| CliError(format!("invalid JSON body: {e}")))?;
    if !val.is_object() {
        return Err(CliError("JSON body must be an object".to_owned()));
    }
    serde_json::to_vec(&val).map_err(|e| CliError(format!("JSON encode failed: {e}")))
}

fn build_session_body(session: &str, scope: Option<&str>) -> Vec<u8> {
    let val = match scope {
        Some(scope) => json!({ "session": session, "selection": { "scope": scope } }),
        None => json!({ "session": session }),
    };
    serde_json::to_vec(&val).unwrap_or_default()
}

fn run(config: CliConfig) -> Result<ExitCode, CliError> {
    match config.command {
        Command::Help => {
            println!("{}", usage());
            return Ok(ExitCode::SUCCESS);
        }
        Command::Version => {
            println!("rs5250ctl {}", env!("CARGO_PKG_VERSION"));
            return Ok(ExitCode::SUCCESS);
        }
        _ => {}
    }

    let target = parse_http_url(&config.url)?;
    let bearer = config.bearer.as_deref();
    let raw_binary = matches!(
        config.command,
        Command::Printer(PrinterCmd::Pdf { .. } | PrinterCmd::File { .. })
    );

    let (method, path, body): (&str, String, Option<Vec<u8>>) = match config.command {
        Command::Help | Command::Version => unreachable!(),
        Command::ServerVersion => ("GET", "/api/version".to_owned(), None),
        Command::Health => ("GET", "/healthz".to_owned(), None),
        Command::Access => ("GET", "/api/access".to_owned(), None),
        Command::Settings => ("GET", "/api/settings".to_owned(), None),
        Command::Terminal(cmd) => match cmd {
            TerminalCmd::List => ("GET", "/api/terminals".to_owned(), None),
            TerminalCmd::Connect { session, scope } => (
                "POST",
                "/api/terminals".to_owned(),
                Some(build_session_body(&session, scope.as_deref())),
            ),
            TerminalCmd::Snapshot { handle } => ("GET", format!("/api/terminals/{handle}"), None),
            TerminalCmd::Input { handle, body } => (
                "POST",
                format!("/api/terminals/{handle}/input"),
                Some(validate_json_object(&body)?),
            ),
            TerminalCmd::Disconnect { handle } => {
                ("DELETE", format!("/api/terminals/{handle}"), None)
            }
        },
        Command::Printer(cmd) => match cmd {
            PrinterCmd::List => ("GET", "/api/printers".to_owned(), None),
            PrinterCmd::Open { session, scope } => (
                "POST",
                "/api/printers".to_owned(),
                Some(build_session_body(&session, scope.as_deref())),
            ),
            PrinterCmd::Jobs { handle } => ("GET", format!("/api/printers/{handle}"), None),
            PrinterCmd::Decision {
                handle,
                job,
                choice,
            } => (
                "POST",
                format!("/api/printers/{handle}/jobs/{job}/decision"),
                Some(
                    serde_json::to_vec(&json!({ "decision": choice }))
                        .map_err(|e| CliError(format!("JSON encode failed: {e}")))?,
                ),
            ),
            PrinterCmd::Pdf { handle, job } => {
                ("GET", format!("/api/printers/{handle}/jobs/{job}/pdf"), None)
            }
            PrinterCmd::File { handle, job } => (
                "GET",
                format!("/api/printers/{handle}/jobs/{job}/file"),
                None,
            ),
            PrinterCmd::Close { handle } => ("DELETE", format!("/api/printers/{handle}"), None),
        },
        Command::Admin(cmd) => match cmd {
            AdminCmd::Sessions => ("GET", "/api/admin/sessions".to_owned(), None),
            AdminCmd::Close { handle } => {
                ("DELETE", format!("/api/admin/sessions/{handle}"), None)
            }
            AdminCmd::Logs => ("GET", "/api/admin/logs".to_owned(), None),
        },
        Command::Watches(cmd) => match cmd {
            WatchesCmd::List => ("GET", "/api/watches".to_owned(), None),
            WatchesCmd::Create { json_body } => {
                let raw = match json_body {
                    Some(text) => text,
                    None => read_json_stdin()?,
                };
                (
                    "POST",
                    "/api/watches".to_owned(),
                    Some(validate_json_object(&raw)?),
                )
            }
            WatchesCmd::Delete { id } => ("DELETE", format!("/api/watches/{id}"), None),
        },
        Command::Host(cmd) => {
            if cmd.method == "GET" {
                (cmd.method, cmd.endpoint.to_owned(), None)
            } else {
                let raw = match cmd.json_body {
                    Some(text) => text,
                    None => read_json_stdin()?,
                };
                (
                    cmd.method,
                    cmd.endpoint.to_owned(),
                    Some(validate_json_object(&raw)?),
                )
            }
        }
    };

    let resp = send_http(&target, method, &path, bearer, body.as_deref())?;
    if !resp.body.is_empty() {
        if raw_binary && resp.status < 400 {
            let _ = io::stdout().write_all(&resp.body);
        } else if let Ok(parsed) = serde_json::from_slice::<Value>(&resp.body) {
            if let Ok(pretty) = serde_json::to_string_pretty(&parsed) {
                println!("{pretty}");
            } else {
                let _ = io::stdout().write_all(&resp.body);
            }
        } else {
            let _ = io::stdout().write_all(&resp.body);
            if !resp.body.ends_with(b"\n") {
                println!();
            }
        }
    }

    if resp.status >= 400 {
        eprintln!("HTTP {}", resp.status);
        Ok(ExitCode::FAILURE)
    } else {
        Ok(ExitCode::SUCCESS)
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let env_url = env::var("RS5250_URL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| env::var("TS5250_URL").ok());
    let env_bearer = env::var("RS5250_BEARER")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| env::var("TS5250_BEARER").ok());
    match parse_args(&args, env_url, env_bearer).and_then(run) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("rs5250ctl: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|v| (*v).to_owned()).collect()
    }

    #[test]
    fn parse_global_options_and_top_level_commands() {
        let cfg = parse_args(&s(&["--help"]), None, None).unwrap();
        assert_eq!(cfg.command, Command::Help);

        let cfg = parse_args(
            &s(&["version"]),
            Some("http://127.0.0.1:9999".to_owned()),
            Some("tok".to_owned()),
        )
        .unwrap();
        assert_eq!(cfg.url, "http://127.0.0.1:9999");
        assert_eq!(cfg.bearer.as_deref(), Some("tok"));
        assert_eq!(cfg.command, Command::Version);

        let cfg = parse_args(
            &s(&["--url", "http://127.0.0.1:4321", "--bearer", "abc", "health"]),
            None,
            None,
        )
        .unwrap();
        assert_eq!(cfg.url, "http://127.0.0.1:4321");
        assert_eq!(cfg.bearer.as_deref(), Some("abc"));
        assert_eq!(cfg.command, Command::Health);

        assert_eq!(
            parse_args(&s(&["access"]), None, None).unwrap().command,
            Command::Access
        );
        assert_eq!(
            parse_args(&s(&["settings"]), None, None).unwrap().command,
            Command::Settings
        );
    }

    #[test]
    fn parse_terminal_commands() {
        assert_eq!(
            parse_args(&s(&["terminal", "list"]), None, None)
                .unwrap()
                .command,
            Command::Terminal(TerminalCmd::List)
        );
        assert_eq!(
            parse_args(
                &s(&["terminal", "connect", "disp1", "--scope", "shared"]),
                None,
                None
            )
            .unwrap()
            .command,
            Command::Terminal(TerminalCmd::Connect {
                session: "disp1".to_owned(),
                scope: Some("shared".to_owned()),
            })
        );
        assert_eq!(
            parse_args(&s(&["terminal", "snapshot", "deadbeef"]), None, None)
                .unwrap()
                .command,
            Command::Terminal(TerminalCmd::Snapshot {
                handle: "deadbeef".to_owned(),
            })
        );
        assert_eq!(
            parse_args(
                &s(&["terminal", "input", "deadbeef", r#"{"version":"1"}"#]),
                None,
                None
            )
            .unwrap()
            .command,
            Command::Terminal(TerminalCmd::Input {
                handle: "deadbeef".to_owned(),
                body: r#"{"version":"1"}"#.to_owned(),
            })
        );
        assert_eq!(
            parse_args(&s(&["terminal", "disconnect", "deadbeef"]), None, None)
                .unwrap()
                .command,
            Command::Terminal(TerminalCmd::Disconnect {
                handle: "deadbeef".to_owned(),
            })
        );
    }

    #[test]
    fn parse_printer_commands() {
        assert_eq!(
            parse_args(&s(&["printer", "list"]), None, None)
                .unwrap()
                .command,
            Command::Printer(PrinterCmd::List)
        );
        assert_eq!(
            parse_args(&s(&["printer", "open", "prt1"]), None, None)
                .unwrap()
                .command,
            Command::Printer(PrinterCmd::Open {
                session: "prt1".to_owned(),
                scope: None,
            })
        );
        assert_eq!(
            parse_args(&s(&["printer", "jobs", "h1"]), None, None)
                .unwrap()
                .command,
            Command::Printer(PrinterCmd::Jobs {
                handle: "h1".to_owned(),
            })
        );
        assert_eq!(
            parse_args(&s(&["printer", "decision", "h1", "42", "written"]), None, None)
                .unwrap()
                .command,
            Command::Printer(PrinterCmd::Decision {
                handle: "h1".to_owned(),
                job: 42,
                choice: "written".to_owned(),
            })
        );
        assert!(parse_args(&s(&["printer", "decision", "h1", "42", "bogus"]), None, None).is_err());
        assert_eq!(
            parse_args(&s(&["printer", "close", "h1"]), None, None)
                .unwrap()
                .command,
            Command::Printer(PrinterCmd::Close {
                handle: "h1".to_owned(),
            })
        );
        let missing_err = parse_args(&s(&["printer"]), None, None).unwrap_err();
        assert!(missing_err.to_string().contains("pdf|file"));
    }

    #[test]
    fn parse_host_commands_and_endpoints() {
        let post_cases = [
            ("attributes", "/api/host/attributes"),
            ("signon-verify", "/api/host/signon/verify"),
            ("command", "/api/host/command"),
            ("command-run", "/api/host/command/run"),
            ("sql", "/api/host/sql/query"),
            ("sql-explain", "/api/host/sql/explain"),
            ("plans", "/api/host/plans"),
            ("objects", "/api/host/lists/objects"),
            ("jobs", "/api/host/lists/jobs"),
            ("users", "/api/host/lists/users"),
            ("spools", "/api/host/lists/spools"),
            ("members", "/api/host/lists/members"),
            ("action", "/api/host/action"),
            ("program", "/api/host/program"),
            ("service-program", "/api/host/service-program"),
            ("pcml-parse", "/api/host/pcml/parse"),
            ("pcml-call", "/api/host/pcml/call"),
            ("dtaq-attributes", "/api/host/dtaq/attributes"),
            ("dtaq-send", "/api/host/dtaq/send"),
            ("dtaq-receive", "/api/host/dtaq/receive"),
            ("dtaq-create", "/api/host/dtaq/create"),
            ("dtaq-clear", "/api/host/dtaq/clear"),
            ("dtaq-delete", "/api/host/dtaq/delete"),
            ("ifs-list", "/api/host/ifs/list"),
            ("ifs-read", "/api/host/ifs/read"),
            ("ifs-write", "/api/host/ifs/write"),
            ("ifs-mkdir", "/api/host/ifs/mkdir"),
            ("ifs-rename", "/api/host/ifs/rename"),
            ("ifs-delete", "/api/host/ifs/delete"),
            ("spool-read", "/api/host/spool/read"),
            ("spool-html", "/api/host/spool/html"),
            ("spool-pdf", "/api/host/spool/pdf"),
            ("spool-delete", "/api/host/spool/delete"),
            ("spool-message", "/api/host/spool/message"),
            ("spool-answer", "/api/host/spool/answer"),
            ("spool-attributes", "/api/host/spool/attributes"),
        ];
        for (sub, expected_path) in post_cases {
            let cfg = parse_args(&s(&["host", sub, "--json", "{}"]), None, None).unwrap();
            assert_eq!(
                cfg.command,
                Command::Host(HostCmd {
                    method: "POST",
                    endpoint: expected_path,
                    json_body: Some("{}".to_owned()),
                })
            );
            let stdin_cfg = parse_args(&s(&["host", sub]), None, None).unwrap();
            assert_eq!(
                stdin_cfg.command,
                Command::Host(HostCmd {
                    method: "POST",
                    endpoint: expected_path,
                    json_body: None,
                })
            );
        }
        let limits_cfg = parse_args(&s(&["host", "ifs-limits"]), None, None).unwrap();
        assert_eq!(
            limits_cfg.command,
            Command::Host(HostCmd {
                method: "GET",
                endpoint: "/api/host/ifs/limits",
                json_body: None,
            })
        );
        assert!(parse_args(&s(&["host", "ifs-limits", "--json", "{}"]), None, None).is_err());
        assert!(parse_args(&s(&["host", "unknown"]), None, None).is_err());
    }

    #[test]
    fn parse_admin_server_version_and_handle_validation() {
        assert_eq!(
            parse_args(&s(&["server-version"]), None, None)
                .unwrap()
                .command,
            Command::ServerVersion
        );
        assert_eq!(
            parse_args(&s(&["admin", "sessions"]), None, None)
                .unwrap()
                .command,
            Command::Admin(AdminCmd::Sessions)
        );
        assert_eq!(
            parse_args(&s(&["admin", "close", "abc123"]), None, None)
                .unwrap()
                .command,
            Command::Admin(AdminCmd::Close {
                handle: "abc123".to_owned(),
            })
        );
        assert_eq!(
            parse_args(&s(&["admin", "logs"]), None, None)
                .unwrap()
                .command,
            Command::Admin(AdminCmd::Logs)
        );

        for bad in ["", "a b", "a/b", "a?b", "a#b", "a\rb", "a\nb"] {
            assert!(parse_args(&s(&["terminal", "snapshot", bad]), None, None).is_err());
            assert!(parse_args(&s(&["printer", "jobs", bad]), None, None).is_err());
            assert!(parse_args(&s(&["admin", "close", bad]), None, None).is_err());
        }
    }

    #[test]
    fn parse_url_and_chunked_response_decoding() {
        let u = parse_http_url("http://127.0.0.1:8085/").unwrap();
        assert_eq!(u.host, "127.0.0.1");
        assert_eq!(u.port, 8085);
        assert_eq!(u.authority, "127.0.0.1:8085");
        assert_eq!(u.origin, "http://127.0.0.1:8085");
        assert_eq!(u.base_path, "");

        assert!(parse_http_url("https://127.0.0.1:8085").is_err());

        let raw = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n";
        let resp = parse_http_response(raw).unwrap();
        assert_eq!(resp.status, 200);
        assert_eq!(resp.body, b"hello world");
    }

    #[test]
    fn parse_parity_subcommands_ifs_messages_upload_template_watches_printer() {
        assert_eq!(
            parse_args(&s(&["ifs", "zip", "--json", "{}"]), None, None)
                .unwrap()
                .command,
            Command::Host(HostCmd {
                method: "POST",
                endpoint: "/api/host/ifs/zip",
                json_body: Some("{}".to_owned()),
            })
        );
        for (sub, ep) in [
            ("list", "/api/host/messages/list"),
            ("send", "/api/host/messages/send"),
            ("reply", "/api/host/messages/reply"),
            ("remove", "/api/host/messages/remove"),
        ] {
            assert_eq!(
                parse_args(&s(&["messages", sub, "--json", "{}"]), None, None)
                    .unwrap()
                    .command,
                Command::Host(HostCmd {
                    method: "POST",
                    endpoint: ep,
                    json_body: Some("{}".to_owned()),
                })
            );
        }
        assert_eq!(
            parse_args(&s(&["upload", "--json", "{}"]), None, None)
                .unwrap()
                .command,
            Command::Host(HostCmd {
                method: "POST",
                endpoint: "/api/host/upload",
                json_body: Some("{}".to_owned()),
            })
        );
        assert_eq!(
            parse_args(&s(&["command-template", "--json", "{}"]), None, None)
                .unwrap()
                .command,
            Command::Host(HostCmd {
                method: "POST",
                endpoint: "/api/host/command/template",
                json_body: Some("{}".to_owned()),
            })
        );
        assert_eq!(
            parse_args(&s(&["watches", "list"]), None, None)
                .unwrap()
                .command,
            Command::Watches(WatchesCmd::List)
        );
        assert_eq!(
            parse_args(&s(&["watches", "create", "--json", "{}"]), None, None)
                .unwrap()
                .command,
            Command::Watches(WatchesCmd::Create {
                json_body: Some("{}".to_owned()),
            })
        );
        assert_eq!(
            parse_args(&s(&["watches", "delete", "w123"]), None, None)
                .unwrap()
                .command,
            Command::Watches(WatchesCmd::Delete {
                id: "w123".to_owned(),
            })
        );
        assert_eq!(
            parse_args(&s(&["printer", "pdf", "h1", "7"]), None, None)
                .unwrap()
                .command,
            Command::Printer(PrinterCmd::Pdf {
                handle: "h1".to_owned(),
                job: 7,
            })
        );
        assert_eq!(
            parse_args(&s(&["printer", "file", "h1", "7"]), None, None)
                .unwrap()
                .command,
            Command::Printer(PrinterCmd::File {
                handle: "h1".to_owned(),
                job: 7,
            })
        );
    }
}
