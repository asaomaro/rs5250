//! The same exchange owns every row and the terminal. Only a verified terminal publishes a page.
use super::*;
use crate::ifs::{
    IfsDirectoryPage, IfsEntry, IfsListOptions, IfsNotFound, IfsPageEnd, IfsPath, IfsStat,
    MAX_DIRECTORY_WIRE,
    wire::directory::{self as packets, DirectoryReply},
};
use ts5250_ebcdic::strict::StrictCodec;

const MIN_TERMINAL_BYTES: usize = 24;

struct PageData {
    entries: Vec<IfsEntry>,
    last_restart: Option<[u8; 4]>,
    count: u16,
}
enum DirectoryEnd {
    Continue([u8; 4]),
    Complete,
    Missing(IfsNotFound),
}
enum Selection<'a> {
    Exact,
    Contents { prior_tokens: &'a [[u8; 4]] },
}
impl Selection<'_> {
    const fn stage(&self) -> IfsStage {
        match self {
            Self::Exact => IfsStage::Stat,
            Self::Contents { .. } => IfsStage::List,
        }
    }

    fn terminal(&self, return_code: u16, page: &PageData) -> Option<DirectoryEnd> {
        match (self, return_code) {
            (Self::Exact, 18) if page.count == 1 => Some(DirectoryEnd::Complete),
            (Self::Contents { .. }, 18) => Some(DirectoryEnd::Complete),
            (Self::Contents { prior_tokens }, 0) => page
                .last_restart
                .filter(|last| !prior_tokens.contains(last))
                .map(DirectoryEnd::Continue),
            (_, 2) if page.count == 0 => Some(DirectoryEnd::Missing(IfsNotFound::Entry)),
            (_, 3) if page.count == 0 => Some(DirectoryEnd::Missing(IfsNotFound::ParentPath)),
            _ => None,
        }
    }
}

/// An exclusive directory selection and its private restart tokens on one File connection.
pub struct DirectoryCursor<'a> {
    owner: &'a mut IfsClient,
    selection: SecretBytes,
    tokens: Vec<[u8; 4]>,
    options: IfsListOptions,
    remaining: usize,
    done: bool,
}
impl fmt::Debug for DirectoryCursor<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DirectoryCursor { redacted }")
    }
}
impl DirectoryCursor<'_> {
    /// Request one page. A failed or terminal cursor has no subsequent network requests.
    pub async fn next_page(&mut self) -> Result<Option<IfsDirectoryPage>, IfsFailure> {
        if self.done {
            return Ok(None);
        }
        // Cancellation keeps this cursor finished even when the pending exchange is dropped.
        self.done = true;
        let stage = IfsStage::List;
        let deadline = Deadline::after(self.owner.metadata.operation_timeout());
        let request = packets::request(
            &self.selection,
            self.owner.metadata.path_ccsid(),
            self.options.rows(),
            self.tokens.last().copied(),
            self.owner.limits,
        )
        .map_err(|error| IfsFailure::input(stage, error))?;
        let (mut data, end) = self
            .owner
            .read_directory(
                request,
                self.options.rows(),
                Selection::Contents {
                    prior_tokens: &self.tokens,
                },
                &mut self.remaining,
                deadline,
            )
            .await?;
        data.entries
            .retain(|entry| !matches!(entry.name(), "." | ".."));
        let end = match end {
            DirectoryEnd::Continue(restart) => {
                self.tokens.push(restart);
                if self.tokens.len() == usize::from(self.options.pages()) {
                    IfsPageEnd::PageLimit
                } else {
                    self.done = false;
                    IfsPageEnd::More
                }
            }
            DirectoryEnd::Complete => IfsPageEnd::Complete,
            DirectoryEnd::Missing(reason) => IfsPageEnd::Missing(reason),
        };
        Ok(Some(IfsDirectoryPage {
            entries: data.entries,
            end,
        }))
    }
}

impl IfsClient {
    fn path_codec(&self) -> StrictCodec {
        StrictCodec::new(u32::from(self.metadata.path_ccsid())).expect("validated File encoding")
    }

    /// Retrieve the attributes of one exact path, independently of directory pagination.
    pub async fn stat(&mut self, path: &IfsPath) -> Result<IfsStat, IfsFailure> {
        let stage = IfsStage::Stat;
        let deadline = Deadline::after(self.metadata.operation_timeout());
        let selected = packets::selection(path, self.path_codec(), false)
            .map_err(|error| IfsFailure::input(stage, error))?;
        let request = packets::request(&selected, self.metadata.path_ccsid(), 2, None, self.limits)
            .map_err(|error| IfsFailure::input(stage, error))?;
        let mut remaining = MAX_DIRECTORY_WIRE;
        let (mut data, end) = self
            .read_directory(request, 2, Selection::Exact, &mut remaining, deadline)
            .await?;
        match end {
            DirectoryEnd::Missing(reason) => Ok(IfsStat::Missing(reason)),
            DirectoryEnd::Complete => Ok(IfsStat::Present(
                data.entries.pop().expect("validated exact row"),
            )),
            DirectoryEnd::Continue(_) => unreachable!("stat rejects continuation"),
        }
    }

    /// Capture one validated directory selection and hold an exclusive borrow through its pages.
    pub fn list_directory(
        &mut self,
        path: &IfsPath,
        options: IfsListOptions,
    ) -> Result<DirectoryCursor<'_>, IfsFailure> {
        let stage = IfsStage::List;
        let selection = packets::selection(path, self.path_codec(), true)
            .map_err(|error| IfsFailure::input(stage, error))?;
        let mut tokens = Vec::new();
        tokens
            .try_reserve_exact(usize::from(options.pages()))
            .map_err(|_| IfsFailure::input(stage, Error::new(ErrorKind::AllocationFailed)))?;
        Ok(DirectoryCursor {
            owner: self,
            selection,
            tokens,
            options,
            remaining: options.wire_bytes(),
            done: false,
        })
    }

    async fn read_directory(
        &mut self,
        request: wire::Request,
        maximum_rows: u16,
        selection: Selection<'_>,
        remaining: &mut usize,
        deadline: Deadline,
    ) -> Result<(PageData, DirectoryEnd), IfsFailure> {
        let stage = selection.stage();
        let request_bytes = request.len();
        let after_send = remaining
            .checked_sub(request_bytes)
            .filter(|bytes| *bytes >= MIN_TERMINAL_BYTES)
            .ok_or_else(|| IfsFailure::work_limit(stage, Delivery::NotSent))?;
        let mut page = PageData {
            entries: Vec::new(),
            last_restart: None,
            count: 0,
        };
        page.entries
            .try_reserve_exact(usize::from(maximum_rows))
            .map_err(|_| IfsFailure::input(stage, Error::new(ErrorKind::AllocationFailed)))?;
        let codec = self.path_codec();
        let level = self.metadata.datastream_level();
        let limits = self.limits;
        let mut exchange = self
            .framed
            .begin_exchange(|correlation| Ok(request.bind(correlation)), deadline, PHASE)
            .await
            .map_err(|error| IfsFailure::transport(stage, error))?;
        *remaining = after_send;

        loop {
            let reply = exchange
                .next_bounded_frame(*remaining)
                .await
                .map_err(|error| IfsFailure::transport(stage, error))?;
            *remaining -= reply.len();
            match packets::reply(reply.expose(), exchange.correlation(), limits, codec, level)
                .map_err(|e| IfsFailure::invalid(stage, e))?
            {
                DirectoryReply::Row { entry, restart } => {
                    if page.count == maximum_rows {
                        return Err(IfsFailure::terminal(
                            stage,
                            IfsFailureKind::InvalidResponse(Error::new(ErrorKind::ParameterLimit)),
                            reply,
                        ));
                    }
                    page.count += 1;
                    page.last_restart = Some(restart);
                    page.entries.push(entry);
                    deadline
                        .check(PHASE, Delivery::ReplyReceived)
                        .map_err(|error| IfsFailure::transport(stage, error))?;
                }
                DirectoryReply::Terminal(code) => {
                    if let Some(end) = selection.terminal(code, &page) {
                        deadline
                            .check(PHASE, Delivery::ReplyReceived)
                            .map_err(|error| IfsFailure::transport(stage, error))?;
                        exchange
                            .finish()
                            .map_err(|error| IfsFailure::transport(stage, error))?;
                        return Ok((page, end));
                    }
                    if directory_refusal(code) {
                        deadline
                            .check(PHASE, Delivery::ReplyReceived)
                            .map_err(|error| IfsFailure::transport(stage, error))?;
                        if !matches!(code, 15..=17) {
                            exchange
                                .finish()
                                .map_err(|error| IfsFailure::transport(stage, error))?;
                        }
                        return Err(IfsFailure::terminal(
                            stage,
                            IfsFailureKind::HostRefused { return_code: code },
                            reply,
                        ));
                    }
                    let kind = if matches!(code, 0 | 2 | 3 | 18) {
                        IfsFailureKind::InvalidResponse(Error::new(ErrorKind::UnexpectedReply))
                    } else {
                        IfsFailureKind::UnexpectedReturnCode { return_code: code }
                    };
                    return Err(IfsFailure::terminal(stage, kind, reply));
                }
            }
        }
    }
}

fn directory_refusal(code: u16) -> bool {
    // IFSReturnCodeRep lists these failures separately from directory or data completion.
    matches!(code, 1 | 4..=17 | 19..=21 | 23..=25 | 32..=34 | 3391..=3396 | 4636 | 4692 | 4702)
}
