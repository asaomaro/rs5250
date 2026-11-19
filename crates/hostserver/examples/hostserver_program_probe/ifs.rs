//! Read-only verification of the authenticated profile home and one bounded fixture (IFS D6).
use serde_json::{Value, json};
use std::time::Duration;
use ts5250_ebcdic::strict::StrictCodec;
use ts5250_hostserver::{
    auth::{AdditionalFactor, Credentials},
    client::{
        Client, IfsClient, IfsContentTag, IfsFailureKind, IfsFileCleanup, IfsOptions, IfsReadEnd,
    },
    handshake::Service,
    ifs::{
        IfsListOptions, IfsNotFound, IfsObjectKind, IfsPageEnd, IfsPath, IfsReadOptions, IfsStat,
        IfsTextOptions,
    },
};
use zeroize::Zeroizing;

pub(super) const RECEIPT_CAP: usize = 1024;
const MAX_FIXTURE_BYTES: u64 = 4096;
const STEPS: [&str; 11] = [
    "file_open",
    "home_directory",
    "directory_pages",
    "absent_stat",
    "absent_open",
    "fixture_scope",
    "body_eof",
    "content_ccsid",
    "text_decoded",
    "handle_closed",
    "file_closed",
];

pub(super) struct Requests {
    home: IfsPath,
    absent: IfsPath,
    parent: IfsPath,
    fixture: IfsPath,
    open: IfsOptions,
    list: IfsListOptions,
    read: IfsTextOptions,
    ccsid: u16,
}
impl Requests {
    /// Preflight even the late fixture components before constructing a runtime or connecting.
    pub(super) fn new(
        profile: &str,
        fixture: &[u8],
        ccsid: u16,
        timeout: Duration,
    ) -> Result<Self, ()> {
        let name = std::str::from_utf8(fixture).map_err(|_| ())?;
        let (parent, leaf) = name.split_once('/').ok_or(())?;
        if !owned_component(parent) || !owned_component(leaf) {
            return Err(());
        }
        StrictCodec::for_text(u32::from(ccsid)).map_err(|_| ())?;
        let home = Zeroizing::new(format!("/home/{profile}"));
        let read = IfsReadOptions::default()
            .with_limits(MAX_FIXTURE_BYTES as usize + 1, 4096, 4, 65536)
            .map_err(|_| ())?;
        Ok(Self {
            home: IfsPath::new(&home).map_err(|_| ())?,
            absent: path_under(&home, "TS5250_AIDEV_ABSENT_X7Q5V1")?,
            parent: path_under(&home, parent)?,
            fixture: path_under(&home, name)?,
            open: IfsOptions::default()
                .with_timeout(timeout)
                .map_err(|_| ())?,
            list: IfsListOptions::new(1, 2, 65536).map_err(|_| ())?,
            read: IfsTextOptions::default()
                .with_read_limits(read)
                .map_err(|_| ())?
                .with_ccsid(ccsid)
                .with_output_limit(4 * MAX_FIXTURE_BYTES as usize)
                .map_err(|_| ())?,
            ccsid,
        })
    }
}

fn owned_component(component: &str) -> bool {
    (1..=64).contains(&component.len())
        && !matches!(component, "." | "..")
        && component
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

fn path_under(home: &str, suffix: &str) -> Result<IfsPath, ()> {
    let path = Zeroizing::new(format!("{home}/{suffix}"));
    IfsPath::new(&path).map_err(|_| ())
}

fn receipt(confirmed: usize, failure: Option<&'static str>) -> (Value, u8) {
    let ok = failure.is_none() && confirmed == STEPS.len();
    let error = failure.map(|kind| json!({"step":STEPS[confirmed],"kind":kind}));
    (
        json!({"version":1,"scenario":"ifs","ok":ok,"steps":&STEPS[..confirmed],"failure":error}),
        u8::from(!ok),
    )
}

pub(super) fn early_failure() -> Value {
    receipt(0, Some("unavailable")).0
}

pub(super) async fn run(
    client: Client,
    credentials: Credentials,
    factor: Option<AdditionalFactor>,
    requests: Requests,
) -> (Value, u8) {
    let mut confirmed = 0;
    let failure = suite(client, credentials, factor, requests, &mut confirmed)
        .await
        .err();
    receipt(confirmed, failure)
}

async fn suite(
    client: Client,
    credentials: Credentials,
    factor: Option<AdditionalFactor>,
    requests: Requests,
    confirmed: &mut usize,
) -> Result<(), &'static str> {
    let connection = client
        .connect(Service::File, credentials, factor)
        .await
        .map_err(|_| "unavailable")?;
    let mut file = IfsClient::open(connection, requests.open)
        .await
        .map_err(|_| "unavailable")?;
    *confirmed += 1;
    non_link_directory(&mut file, &requests.home).await?;
    *confirmed += 1;
    check_pages(&mut file, &requests).await?;
    *confirmed += 1;
    if !matches!(
        file.stat(&requests.absent).await,
        Ok(IfsStat::Missing(IfsNotFound::Entry))
    ) {
        return Err("absent_unconfirmed");
    }
    *confirmed += 1;
    let absent = file
        .read_file(&requests.absent, IfsReadOptions::default())
        .await;
    if !matches!(absent.end(), IfsReadEnd::Failed(error) if error.kind() == IfsFailureKind::HostRefused { return_code: 2 })
        || !matches!(absent.cleanup(), IfsFileCleanup::NotOpened)
        || !absent.body().is_empty()
        || absent.open_attributes().is_some()
        || !file.is_open()
    {
        return Err("absent_unconfirmed");
    }
    *confirmed += 1;
    non_link_directory(&mut file, &requests.parent).await?;
    let size = match file.stat(&requests.fixture).await {
        Ok(IfsStat::Present(entry))
            if entry.kind == IfsObjectKind::File
                && entry.symbolic_link == Some(false)
                && (1..=MAX_FIXTURE_BYTES).contains(&entry.size_bytes) =>
        {
            entry.size_bytes
        }
        _ => return Err("scope_unavailable"),
    };
    *confirmed += 1;
    let result = file.read_text_file(&requests.fixture, requests.read).await;
    let read = result.file();
    if !matches!(read.end(), IfsReadEnd::Eof)
        || read.body().len() as u64 != size
        || read
            .open_attributes()
            .is_none_or(|open| open.size_bytes != size)
    {
        return Err("body_unconfirmed");
    }
    *confirmed += 1;
    if !matches!(result.tag(), Some(IfsContentTag::Present(ccsid))
        if *ccsid != u16::MAX && *ccsid != file.metadata().path_ccsid())
    {
        return Err("tag_unconfirmed");
    }
    *confirmed += 1;
    if !matches!(result.text(), Ok(text) if text.ccsid() == requests.ccsid && !text.expose().is_empty())
    {
        return Err("text_unconfirmed");
    }
    *confirmed += 1;
    if !matches!(read.cleanup(), IfsFileCleanup::Acknowledged) || !file.is_open() {
        return Err("handle_close_unconfirmed");
    }
    *confirmed += 1;
    file.close().await.map_err(|_| "local_close")?;
    *confirmed += 1;
    Ok(())
}

async fn non_link_directory(file: &mut IfsClient, path: &IfsPath) -> Result<(), &'static str> {
    match file.stat(path).await {
        Ok(IfsStat::Present(entry))
            if entry.kind == IfsObjectKind::Directory && entry.symbolic_link == Some(false) =>
        {
            Ok(())
        }
        _ => Err("scope_unavailable"),
    }
}

async fn check_pages(file: &mut IfsClient, requests: &Requests) -> Result<(), &'static str> {
    let mut cursor = file
        .list_directory(&requests.home, requests.list)
        .map_err(|_| "page_unconfirmed")?;
    let first = cursor
        .next_page()
        .await
        .map_err(|_| "page_unconfirmed")?
        .ok_or("page_unconfirmed")?;
    let second = cursor
        .next_page()
        .await
        .map_err(|_| "page_unconfirmed")?
        .ok_or("page_unconfirmed")?;
    let distinct = match (first.entries.as_slice(), second.entries.as_slice()) {
        ([first], [second]) => first.name() != second.name(),
        _ => false,
    };
    if !distinct
        || first.end != IfsPageEnd::More
        || second.end != IfsPageEnd::PageLimit
        || cursor
            .next_page()
            .await
            .map_err(|_| "page_unconfirmed")?
            .is_some()
    {
        return Err("page_unconfirmed");
    }
    Ok(())
}
