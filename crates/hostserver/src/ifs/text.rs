//! IFS text has a separate output ceiling and keeps its verified bytes available (IFS D3).
use super::IfsReadOptions;
use crate::{
    error::{Error, ErrorKind as E},
    secret::SecretBytes,
};
use ts5250_ebcdic::strict::StrictError;

const MAX_TEXT_BYTES: usize = 32 * 1024 * 1024;

/// A bounded conversion of a whole stream from its start, using a tag or an explicit encoding.
#[derive(Clone, Copy, Debug)]
pub struct IfsTextOptions {
    pub(crate) read: IfsReadOptions,
    pub(crate) explicit_ccsid: Option<u16>,
    output_bytes: usize,
}
impl Default for IfsTextOptions {
    fn default() -> Self {
        Self {
            read: IfsReadOptions::default(),
            explicit_ccsid: None,
            output_bytes: MAX_TEXT_BYTES,
        }
    }
}
impl IfsTextOptions {
    /// Use a caller-selected codec even when the object's tag differs.
    pub const fn with_ccsid(mut self, ccsid: u16) -> Self {
        self.explicit_ccsid = Some(ccsid);
        self
    }

    /// Keep read limits while requiring the initial encoding state and a confirmed EOF.
    pub fn with_read_limits(mut self, read: IfsReadOptions) -> Result<Self, Error> {
        if read.offset != 0 || read.length.is_some() {
            return Err(Error::new(E::InvalidField));
        }
        self.read = read;
        Ok(self)
    }

    /// Set an independent ceiling on the decoded UTF-8 bytes.
    pub fn with_output_limit(mut self, bytes: usize) -> Result<Self, Error> {
        if !(1..=MAX_TEXT_BYTES).contains(&bytes) {
            return Err(Error::new(E::InvalidLimit));
        }
        self.output_bytes = bytes;
        Ok(self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IfsTextError {
    Incomplete,
    Timeout,
    MissingTag,
    TagUnavailable,
    UnsupportedCcsid(u16),
    InvalidEncoding(StrictError),
    OutputLimit,
    AllocationFailed,
}

/// Owned UTF-8 with a separate content codec and explicit plaintext access.
#[derive(Debug)]
pub struct IfsText {
    ccsid: u16,
    bytes: SecretBytes,
}
impl IfsText {
    pub const fn ccsid(&self) -> u16 {
        self.ccsid
    }

    pub fn expose(&self) -> &str {
        std::str::from_utf8(self.bytes.expose()).expect("strict codec produced UTF-8")
    }

    #[cfg(feature = "client")]
    pub(crate) fn decode(
        ccsid: u16,
        bytes: &[u8],
        options: IfsTextOptions,
    ) -> Result<Self, IfsTextError> {
        use ts5250_ebcdic::strict::StrictCodec;
        use zeroize::Zeroizing;
        let codec = StrictCodec::for_text(u32::from(ccsid))
            .map_err(|_| IfsTextError::UnsupportedCcsid(ccsid))?;
        let size = codec
            .decoded_len(bytes)
            .map_err(IfsTextError::InvalidEncoding)?;
        if size > options.output_bytes {
            return Err(IfsTextError::OutputLimit);
        }
        let mut text = Zeroizing::new(Vec::new());
        text.try_reserve_exact(size)
            .map_err(|_| IfsTextError::AllocationFailed)?;
        text.resize(size, 0);
        codec
            .decode_into(bytes, &mut text)
            .map_err(IfsTextError::InvalidEncoding)?;
        Ok(Self {
            ccsid,
            bytes: SecretBytes::new(std::mem::take(&mut *text)),
        })
    }
}
