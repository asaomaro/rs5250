//! The lock file stays open across snapshot replacements and outlives every read and update.
use super::{CommitStatus, SettingsError};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    fs::{self, File, Metadata, OpenOptions, TryLockError},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

const MAX_DOCUMENT_BYTES: usize = 4 * 1024 * 1024;

pub(super) struct Disk {
    root: PathBuf,
    lock: File,
    #[cfg(test)]
    pub(super) fault: std::cell::Cell<Option<WriteFault>>,
}

#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum WriteFault {
    PartialWrite,
    Replace,
    DirectorySync,
}

#[derive(Clone, Copy)]
pub(super) enum DocumentName {
    Shared,
    Personal,
    State,
    Accounts,
}

impl DocumentName {
    fn file_name(self) -> &'static str {
        match self {
            Self::Shared => "server-settings.json",
            Self::Personal => "personal-settings.json",
            Self::State => "personal-state.json",
            Self::Accounts => "accounts.json",
        }
    }
}

impl Disk {
    pub(super) fn open(root: &Path) -> Result<Self, SettingsError> {
        let root = std::path::absolute(root).map_err(unavailable)?;
        if let Some(parent) = root.parent()
            && !parent.as_os_str().is_empty()
            && !parent.exists()
        {
            fs::create_dir_all(parent).map_err(unavailable)?;
        }
        #[cfg(unix)]
        let created = {
            use std::os::unix::fs::DirBuilderExt;
            fs::DirBuilder::new().mode(0o700).create(&root)
        };
        #[cfg(not(unix))]
        let created = fs::create_dir(&root);
        match created {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err(SettingsError::StorageUnavailable),
        }
        let metadata = fs::symlink_metadata(&root).map_err(unavailable)?;
        if !metadata.is_dir() || is_link(&metadata) {
            return Err(SettingsError::InvalidStorage);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if metadata.permissions().mode() & 0o077 != 0 {
                return Err(SettingsError::InvalidStorage);
            }
        }
        let lock_path = root.join("settings.lock");
        check_file(&lock_path)?;
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock_path)
            .map_err(unavailable)?;
        match lock.try_lock() {
            Ok(()) => Ok(Self {
                root,
                lock,
                #[cfg(test)]
                fault: std::cell::Cell::new(None),
            }),
            Err(TryLockError::WouldBlock) => Err(SettingsError::StorageBusy),
            Err(_) => Err(SettingsError::StorageUnavailable),
        }
    }

    pub(super) fn read<T: DeserializeOwned>(
        &self,
        name: DocumentName,
    ) -> Result<Option<T>, SettingsError> {
        let path = self.root.join(name.file_name());
        if !check_file(&path)? {
            return Ok(None);
        }
        let mut bytes = Vec::new();
        File::open(path)
            .map_err(unavailable)?
            .take((MAX_DOCUMENT_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(unavailable)?;
        if bytes.len() > MAX_DOCUMENT_BYTES {
            return Err(SettingsError::StorageLimit);
        }
        serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|_| SettingsError::InvalidStorage)
    }

    pub(super) fn replace(
        &self,
        name: DocumentName,
        value: &impl Serialize,
    ) -> Result<CommitStatus, SettingsError> {
        let mut buffer = LimitedOutput::default();
        serde_json::to_writer(&mut buffer, value).map_err(|_| {
            if buffer.full {
                SettingsError::StorageLimit
            } else {
                SettingsError::InvalidStorage
            }
        })?;
        let destination = self.root.join(name.file_name());
        check_file(&destination)?;
        let mut next = tempfile::Builder::new()
            .prefix(".ts5250-settings-")
            .tempfile_in(&self.root)
            .map_err(unavailable)?;
        #[cfg(test)]
        if self.fault.get() == Some(WriteFault::PartialWrite) {
            next.write_all(&buffer.bytes[..buffer.bytes.len() / 2])
                .map_err(unavailable)?;
            return Err(SettingsError::StorageUnavailable);
        }
        next.write_all(&buffer.bytes).map_err(unavailable)?;
        next.as_file().sync_all().map_err(unavailable)?;
        #[cfg(test)]
        if self.fault.get() == Some(WriteFault::Replace) {
            return Err(SettingsError::StorageUnavailable);
        }
        next.persist(&destination)
            .map_err(|_| SettingsError::StorageUnavailable)?;
        // D4: replacement is the commit point even if the following directory sync fails.
        #[cfg(test)]
        if self.fault.get() == Some(WriteFault::DirectorySync) {
            return Ok(CommitStatus::DirectorySyncUnconfirmed);
        }
        Ok(directory_status(&self.root))
    }
}

fn check_file(path: &Path) -> Result<bool, SettingsError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() && !is_link(&metadata) => Ok(true),
        Ok(_) => Err(SettingsError::InvalidStorage),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(unavailable(error)),
    }
}

fn is_link(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn directory_status(root: &Path) -> CommitStatus {
    #[cfg(unix)]
    if File::open(root)
        .and_then(|directory| directory.sync_all())
        .is_ok()
    {
        return CommitStatus::DirectorySynced;
    }
    let _ = root;
    CommitStatus::DirectorySyncUnconfirmed
}

fn unavailable(_: io::Error) -> SettingsError {
    SettingsError::StorageUnavailable
}

#[derive(Default)]
struct LimitedOutput {
    bytes: Vec<u8>,
    full: bool,
}

impl Write for LimitedOutput {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > MAX_DOCUMENT_BYTES - self.bytes.len() {
            self.full = true;
            return Err(io::Error::other("settings size exceeded"));
        }
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Drop for Disk {
    fn drop(&mut self) {
        // On Unix, closing one descriptor can leave flock held by an inherited copy.
        // Release it at the end of this owner's lifetime even if such a copy is still open.
        let _ = self.lock.unlock();
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn dropping_owner_unlocks_while_a_duplicate_descriptor_is_open() {
        let parent = tempfile::tempdir().unwrap();
        let root = parent.path().join("state");
        let owner = Disk::open(&root).unwrap();
        let duplicate = owner.lock.try_clone().unwrap();
        assert!(matches!(Disk::open(&root), Err(SettingsError::StorageBusy)));
        drop(owner);
        let next_owner = Disk::open(&root).unwrap();
        drop(duplicate);
        assert!(matches!(Disk::open(&root), Err(SettingsError::StorageBusy)));
        drop(next_owner);
        assert!(Disk::open(&root).is_ok());
    }
}
