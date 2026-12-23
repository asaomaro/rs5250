//! GUIとstandaloneの入力を共有し、Node起動オプションが製品へ戻るのを防ぐ。
use crate::{ServerOptions, settings::Authentication};
use std::{collections::BTreeSet, ffi::OsString, path::PathBuf};

pub struct ParsedArguments {
    pub options: ServerOptions,
    pub authentication: Authentication,
    pub host_ca_der: Option<PathBuf>,
    pub switches: BTreeSet<String>,
}

/// 必須の静的資産とport、呼出側が宣言した値無しswitchだけを受理する。
pub fn parse(
    input: impl IntoIterator<Item = OsString>,
    switches: &[&str],
) -> Result<ParsedArguments, &'static str> {
    let mut input = input.into_iter();
    let mut web_root = None;
    let mut state_dir = None;
    let mut host_ca_der = None;
    let mut port = None;
    let mut accounts = false;
    let mut enabled = BTreeSet::new();
    while let Some(flag) = input.next() {
        match flag.to_str() {
            Some("--web-root") if web_root.is_none() => {
                let value = input.next().ok_or("静的資産の指定がありません")?;
                if value.is_empty() || value.to_str().is_some_and(|s| s.starts_with("--")) {
                    return Err("静的資産の指定がありません");
                }
                web_root = Some(PathBuf::from(value));
            }
            Some("--state-dir") if state_dir.is_none() => {
                let value = input.next().ok_or("設定の保存先を指定してください")?;
                if value.is_empty() || value.to_str().is_some_and(|s| s.starts_with("--")) {
                    return Err("設定の保存先を指定してください");
                }
                state_dir = Some(PathBuf::from(value));
            }
            Some("--host-ca-der") if host_ca_der.is_none() => {
                let value = input.next().ok_or("ホストCAのファイルを指定してください")?;
                if value.is_empty() || value.to_str().is_some_and(|s| s.starts_with("--")) {
                    return Err("ホストCAのファイルを指定してください");
                }
                host_ca_der = Some(PathBuf::from(value));
            }
            Some("--port") if port.is_none() => {
                let value = input.next().ok_or("ポートの指定がありません")?;
                let text = value.to_str().ok_or("ポートは0〜65535で指定してください")?;
                if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
                    return Err("ポートは0〜65535で指定してください");
                }
                port = Some(
                    text.parse::<u16>()
                        .map_err(|_| "ポートは0〜65535で指定してください")?,
                );
            }
            Some("--accounts") if !accounts => accounts = true,
            Some(flag) if switches.contains(&flag) && !enabled.contains(flag) => {
                enabled.insert(flag.to_owned());
            }
            _ => return Err("不明な引数または重複した指定があります"),
        }
    }
    if accounts && state_dir.is_none() {
        return Err("--accountsには--state-dirを指定してください");
    }
    Ok(ParsedArguments {
        options: ServerOptions {
            web_root: web_root.unwrap_or_default(),
            port: port.unwrap_or(0),
            state_dir,
        },
        authentication: if accounts {
            Authentication::Authenticated
        } else {
            Authentication::Local
        },
        host_ca_der,
        switches: enabled,
    })
}

/// Resolve the OS-standard per-user state directory when `--state-dir` is omitted.
/// Allows launching `rs5250-desktop` / `rs5250-server` directly without CLI flags.
pub fn default_state_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA")
            .filter(|v| !v.is_empty())
            .map(|p| PathBuf::from(p).join("rs5250"))
            .or_else(|| {
                std::env::var_os("APPDATA")
                    .filter(|v| !v.is_empty())
                    .map(|p| PathBuf::from(p).join("rs5250"))
            })
            .or_else(|| {
                std::env::var_os("USERPROFILE")
                    .filter(|v| !v.is_empty())
                    .map(|p| PathBuf::from(p).join(".rs5250"))
            })
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(|p| PathBuf::from(p).join("Library/Application Support/rs5250"))
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(|p| PathBuf::from(p).join("rs5250"))
            .or_else(|| {
                std::env::var_os("HOME")
                    .filter(|v| !v.is_empty())
                    .map(|p| PathBuf::from(p).join(".local/share/rs5250"))
            })
    }
}
