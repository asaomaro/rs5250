//! Typed paths and values shared by IBM i File service consumers.
use crate::{
    error::{Error, ErrorKind},
    secret::SecretBytes,
};
use std::fmt;

#[cfg(feature = "client")]
pub(crate) mod wire;

mod directory;
mod text;
mod transfer;
mod write;
pub use directory::{
    IfsDirectoryPage, IfsEntry, IfsListOptions, IfsNotFound, IfsObjectKind, IfsPageEnd, IfsStat,
    IfsTimestamp,
};
#[cfg(feature = "client")]
pub(crate) use directory::{MAX_DIRECTORY_WIRE, MAX_PAGE_ROWS};
pub use text::{IfsText, IfsTextError, IfsTextOptions};
#[cfg(feature = "client")]
pub(crate) use transfer::MAX_CHUNK_BYTES;
pub use transfer::{IfsOpenAttributes, IfsReadLimit, IfsReadOptions};
pub use write::{IfsWriteMode, IfsWriteOptions};

const MAX_PATH_UNITS: usize = 4096;

/// An absolute IBM i path suitable for exact selection.
pub struct IfsPath(SecretBytes);
impl IfsPath {
    /// Admit exact intent before a LIST ATTRIBUTES operation can interpret pattern characters (IFS D2).
    pub fn new(path: &str) -> Result<Self, Error> {
        let tail = path
            .strip_prefix('/')
            .ok_or_else(|| Error::new(ErrorKind::InvalidField))?;
        if path.encode_utf16().take(MAX_PATH_UNITS + 1).count() > MAX_PATH_UNITS {
            return Err(Error::new(ErrorKind::InvalidLength));
        }
        if !tail.is_empty()
            && (tail.split('/').any(|part| matches!(part, "" | "." | ".."))
                || tail
                    .bytes()
                    .any(|byte| matches!(byte, 0 | b'*' | b'?' | b'[' | b']' | b'\\')))
        {
            return Err(Error::new(ErrorKind::InvalidField));
        }
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(path.len())
            .map_err(|_| Error::new(ErrorKind::AllocationFailed))?;
        bytes.extend_from_slice(path.as_bytes());
        Ok(Self(SecretBytes::new(bytes)))
    }

    /// Borrow the path with its original case and Unicode representation.
    pub fn expose(&self) -> &str {
        std::str::from_utf8(self.0.expose()).expect("validated UTF-8 path")
    }

    /// Root identifies the filesystem's directory rather than a leaf.
    pub fn is_root(&self) -> bool {
        self.0.expose() == b"/"
    }
}
impl fmt::Debug for IfsPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("IfsPath { redacted }")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_paths_preserve_unicode_and_reject_ambiguous_components() {
        for allowed in [
            "/",
            "/QSYS.LIB/TEST.LIB",
            "/cafe\u{301}/日本語/😀",
            "/dir/NAME with space",
        ] {
            let path = IfsPath::new(allowed).unwrap();
            assert_eq!(path.expose(), allowed);
            assert_eq!(path.is_root(), allowed == "/");
            assert_eq!(format!("{path:?}"), "IfsPath { redacted }");
        }
        for invalid in [
            "",
            "dir/a",
            "C:/file",
            "//a",
            "/a//b",
            "/a/",
            "/a/.",
            "/a/..",
            "/./a",
            "/../a",
            "/a\0b",
            "/file*name",
            "/[a]",
            "/file?",
            "/escaped\\name",
        ] {
            assert_eq!(
                IfsPath::new(invalid).unwrap_err().kind(),
                ErrorKind::InvalidField
            );
        }
        let bound = format!("/a{}", "😀".repeat(2047));
        assert!(IfsPath::new(&bound).is_ok());
        assert_eq!(
            IfsPath::new(&(bound + "a")).unwrap_err().kind(),
            ErrorKind::InvalidLength,
        );
    }
}
