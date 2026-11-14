//! 比較CLIとGUIの起動指定を共有し、保存先・待機時間の規則を分裂させない。
use crate::LaunchOptions;
use std::{collections::BTreeSet, ffi::OsString, path::PathBuf, time::Duration};

pub struct ParsedArguments {
    pub launch: LaunchOptions,
    pub switches: BTreeSet<String>,
}

/// 共通の起動オプションと、呼出側が宣言した値無しスイッチだけを受け付ける。
pub fn parse(
    input: impl IntoIterator<Item = OsString>,
    switches: &[&str],
) -> Result<ParsedArguments, &'static str> {
    let mut input = input.into_iter();
    let mut source = None;
    let mut data = None;
    let mut node = None;
    let mut timeout = None;
    let mut enabled = BTreeSet::new();
    while let Some(flag) = input.next() {
        match flag.to_str() {
            Some("--source-root") if source.is_none() => {
                source = Some(PathBuf::from(
                    input.next().ok_or("移行元の指定がありません")?,
                ))
            }
            Some("--data-dir") if data.is_none() => {
                data = Some(PathBuf::from(
                    input.next().ok_or("データ領域の指定がありません")?,
                ))
            }
            Some("--node") if node.is_none() => {
                node = Some(input.next().ok_or("Nodeの指定がありません")?)
            }
            Some("--startup-timeout-ms") if timeout.is_none() => {
                timeout = Some(
                    input
                        .next()
                        .and_then(|value| value.to_str()?.parse::<u64>().ok())
                        .filter(|value| (100..=120000).contains(value))
                        .ok_or("起動待ち時間は100〜120000ミリ秒で指定してください")?,
                );
            }
            Some(flag) if switches.contains(&flag) && !enabled.contains(flag) => {
                enabled.insert(flag.to_owned());
            }
            _ => return Err("不明な引数または重複した指定があります"),
        }
    }
    Ok(ParsedArguments {
        launch: LaunchOptions {
            source_root: source.ok_or("--source-rootを指定してください")?,
            data_dir: data.ok_or("--data-dirを新しいパスで指定してください")?,
            node: node.unwrap_or_else(|| OsString::from("node")),
            bootstrap: PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../scripts/node-sidecar.mjs"),
            startup_timeout: Duration::from_millis(timeout.unwrap_or(20000)),
        },
        switches: enabled,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_duplicates_and_unregistered_switches() {
        let base = ["--source-root", "source", "--data-dir", "data"];
        for extra in [
            ["--node", "node", "--node", "node"].as_slice(),
            ["--smoke-test"].as_slice(),
            ["--startup-timeout-ms", "[]"].as_slice(),
        ] {
            assert!(parse(base.iter().chain(extra).map(OsString::from), &[]).is_err());
        }
        let parsed = parse(
            base.into_iter().chain(["--smoke-test"]).map(OsString::from),
            &["--smoke-test"],
        )
        .unwrap();
        assert!(parsed.switches.contains("--smoke-test"));
    }
}
