//! Application accounts share the settings owner's lock but have their own document.
use super::{
    CommitStatus, Identifier, SettingsError,
    disk::{Disk, DocumentName},
};
use argon2::{Algorithm, Argon2, Block, Params, Version};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{DeserializeSeed, Error, MapAccess, SeqAccess, Visitor, value::MapAccessDeserializer},
};
use std::{collections::BTreeSet, fmt, io::BufRead, marker::PhantomData, path::Path};
use zeroize::Zeroizing;

const DOCUMENT_VERSION: u16 = 1;
const MAX_ACCOUNTS: usize = 256;
const MAX_PASSWORD_BYTES: usize = 1024;
const MIN_PASSWORD_CHARS: usize = 15;

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Administrator,
    User,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PasswordRecord {
    pub(crate) salt: [u8; 16],
    pub(crate) digest: [u8; 32],
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Account {
    pub(crate) id: Identifier,
    pub(crate) role: Role,
    #[serde(deserialize_with = "deserialize_object")]
    pub(crate) password: PasswordRecord,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) bearer_digest: Option<[u8; 32]>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AccountDocument {
    version: u16,
    #[serde(deserialize_with = "deserialize_accounts")]
    pub(crate) accounts: Vec<Account>,
}

impl AccountDocument {
    pub(super) fn load(disk: &Disk) -> Result<Option<Self>, SettingsError> {
        let document = disk.read::<JsonObject<Self>>(DocumentName::Accounts)?;
        document
            .map(|JsonObject(document)| {
                document.validate()?;
                Ok(document)
            })
            .transpose()
    }

    pub(crate) fn validate(&self) -> Result<(), SettingsError> {
        if self.version != DOCUMENT_VERSION {
            return Err(SettingsError::InvalidStorage);
        }
        if self.accounts.len() > MAX_ACCOUNTS {
            return Err(SettingsError::StorageLimit);
        }
        if !self
            .accounts
            .iter()
            .any(|account| account.role == Role::Administrator)
        {
            return Err(SettingsError::InvalidStorage);
        }
        let mut ids = BTreeSet::new();
        let mut bearer_digests = BTreeSet::new();
        for account in &self.accounts {
            if !ids.insert(&account.id) {
                return Err(SettingsError::DuplicateIdentifier);
            }
            if let Some(digest) = account.bearer_digest
                && !bearer_digests.insert(digest)
            {
                return Err(SettingsError::InvalidStorage);
            }
        }
        Ok(())
    }

    pub(super) fn persist(&self, disk: &Disk) -> Result<CommitStatus, SettingsError> {
        self.validate()?;
        disk.replace(DocumentName::Accounts, self)
    }
}

/// Initialize a private state directory from one bounded UTF-8 line.
/// The existing settings lock also serializes initializers against server ownership.
pub fn initialize_accounts(
    root: &Path,
    id: Identifier,
    input: impl BufRead,
) -> Result<CommitStatus, SettingsError> {
    let disk = Disk::open(root)?;
    initialize(&disk, id, input)
}

fn initialize(
    disk: &Disk,
    id: Identifier,
    input: impl BufRead,
) -> Result<CommitStatus, SettingsError> {
    if AccountDocument::load(disk)?.is_some() {
        return Err(SettingsError::AccountsAlreadyInitialized);
    }
    let password = hash_password(&password_line(input)?)?;
    let document = AccountDocument {
        version: DOCUMENT_VERSION,
        accounts: vec![Account {
            id,
            role: Role::Administrator,
            password,
            bearer_digest: None,
        }],
    };
    document.persist(disk)
}

pub(crate) fn hash_password(password: &[u8]) -> Result<PasswordRecord, SettingsError> {
    validate_password(password)?;
    let mut salt = [0; 16];
    SystemRandom::new()
        .fill(&mut salt)
        .map_err(|_| SettingsError::SecretUnavailable)?;
    Ok(PasswordRecord {
        salt,
        digest: derive_password(password, &salt)?,
    })
}

fn password_line(input: impl BufRead) -> Result<Zeroizing<Vec<u8>>, SettingsError> {
    // D2: reserve the bounded buffer up front so reallocating cannot leave password copies.
    let mut password = Zeroizing::new(Vec::with_capacity(MAX_PASSWORD_BYTES + 3));
    input
        .take((MAX_PASSWORD_BYTES + 3) as u64)
        .read_until(b'\n', &mut password)
        .map_err(|_| SettingsError::InvalidPassword)?;
    let line = match password.strip_suffix(b"\n") {
        Some(line) => line.strip_suffix(b"\r").unwrap_or(line),
        None => &password,
    };
    let length = line.len();
    validate_password(&password[..length])?;
    password.truncate(length);
    Ok(password)
}

pub(crate) fn validate_password(password: &[u8]) -> Result<(), SettingsError> {
    let text = std::str::from_utf8(password).map_err(|_| SettingsError::InvalidPassword)?;
    if password.len() > MAX_PASSWORD_BYTES
        || text.chars().take(MIN_PASSWORD_CHARS).count() < MIN_PASSWORD_CHARS
    {
        return Err(SettingsError::InvalidPassword);
    }
    Ok(())
}

pub(crate) fn derive_password(password: &[u8], salt: &[u8; 16]) -> Result<[u8; 32], SettingsError> {
    // D2 fixes the KDF per document version. Zeroize work memory on every return path.
    let params = Params::new(19 * 1024, 2, 1, Some(32)).expect("valid v1 password parameters");
    let mut memory = Zeroizing::new(vec![Block::default(); params.block_count()]);
    let mut digest = [0; 32];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into_with_memory(password, salt, &mut digest, &mut *memory)
        .map_err(|_| SettingsError::SecretUnavailable)?;
    Ok(digest)
}

// serde's derived struct deserializer also accepts positional arrays. A versioned
// authority document requires named keys, while still rejecting duplicate fields.
struct JsonObject<T>(T);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for JsonObject<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserialize_object(deserializer).map(Self)
    }
}

pub(crate) fn deserialize_object<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<T, D::Error> {
    struct ObjectVisitor<T>(PhantomData<T>);

    impl<'de, T: Deserialize<'de>> Visitor<'de> for ObjectVisitor<T> {
        type Value = T;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("an object with named fields")
        }

        fn visit_map<M: MapAccess<'de>>(self, map: M) -> Result<T, M::Error> {
            T::deserialize(MapAccessDeserializer::new(map))
        }
    }

    deserializer.deserialize_map(ObjectVisitor(PhantomData))
}

pub(crate) fn deserialize_objects<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Vec<T>, D::Error> {
    Vec::<JsonObject<T>>::deserialize(deserializer)
        .map(|objects| objects.into_iter().map(|JsonObject(value)| value).collect())
}

pub(super) fn deserialize_optional_object<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    Option::<JsonObject<T>>::deserialize(deserializer)
        .map(|object| object.map(|JsonObject(value)| value))
}

fn deserialize_accounts<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<Account>, D::Error> {
    struct Accounts;
    impl<'de> Visitor<'de> for Accounts {
        type Value = Vec<Account>;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("a bounded account list")
        }

        fn visit_seq<S: SeqAccess<'de>>(self, mut sequence: S) -> Result<Self::Value, S::Error> {
            let mut accounts = Vec::new();
            for _ in 0..MAX_ACCOUNTS {
                let Some(JsonObject(account)) = sequence.next_element()? else {
                    return Ok(accounts);
                };
                accounts.push(account);
            }
            // Refuse the extra element before deserializing any of its fields.
            sequence.next_element_seed(RejectAdditionalAccount)?;
            Ok(accounts)
        }
    }
    struct RejectAdditionalAccount;
    impl<'de> DeserializeSeed<'de> for RejectAdditionalAccount {
        type Value = ();

        fn deserialize<D: Deserializer<'de>>(self, _: D) -> Result<(), D::Error> {
            Err(D::Error::custom("account limit"))
        }
    }
    deserializer.deserialize_seq(Accounts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::disk::WriteFault;
    use serde_json::json;

    const FIXTURE: &str = "fixture-password-字";

    fn admin(id: &str) -> Account {
        Account {
            id: Identifier::new(id).unwrap(),
            role: Role::Administrator,
            password: PasswordRecord {
                salt: [1; 16],
                digest: [2; 32],
            },
            bearer_digest: None,
        }
    }

    #[test]
    fn password_matches_reference_argon2id_vector() {
        // Independent libargon2 result, with v19 and the D2 parameters.
        let expected = [
            0x74, 0x92, 0xfb, 0x5a, 0x76, 0xc9, 0xba, 0x66, 0x53, 0x01, 0xfd, 0x7b, 0x44, 0xb9,
            0x11, 0xe4, 0x5b, 0x1c, 0x44, 0x0b, 0x91, 0x07, 0x60, 0xf3, 0x6b, 0x18, 0xfb, 0xe6,
            0x7c, 0x96, 0xb3, 0x10,
        ];
        let salt = std::array::from_fn(|index| index as u8);
        assert_eq!(
            derive_password(FIXTURE.as_bytes(), &salt).unwrap(),
            expected
        );
    }

    #[test]
    fn password_reads_only_bounded_utf8_with_scalar_minimum() {
        let unicode = "字".repeat(MIN_PASSWORD_CHARS);
        for suffix in ["", "\n", "\r\n", "\nunused input"] {
            let input = format!("{unicode}{suffix}");
            assert_eq!(
                &**password_line(input.as_bytes()).unwrap(),
                unicode.as_bytes()
            );
        }
        let too_short = "字".repeat(MIN_PASSWORD_CHARS - 1);
        let max_length = "x".repeat(MAX_PASSWORD_BYTES);
        let accepted = format!("{max_length}\r\n");
        let too_long = format!("{max_length}x\n");
        assert_eq!(
            password_line(accepted.as_bytes()).unwrap().len(),
            MAX_PASSWORD_BYTES
        );
        for input in [
            b"".as_slice(),
            b"\n",
            b"\r\n",
            b"\xff\n",
            too_short.as_bytes(),
            too_long.as_bytes(),
        ] {
            assert!(matches!(
                password_line(input),
                Err(SettingsError::InvalidPassword)
            ));
        }
    }

    #[test]
    fn account_document_rejects_bad_schema_without_bootstrap_replacing_it() {
        let parent = tempfile::tempdir().unwrap();
        let disk = Disk::open(&parent.path().join("state")).unwrap();
        let valid_account = serde_json::to_value(admin("first-admin")).unwrap();
        let bad_documents = [
            json!([1, [valid_account]]),
            json!({"version":2,"accounts":[valid_account]}),
            json!({"accounts":[valid_account]}),
            json!({"version":1,"accounts":[]}),
            json!({"version":1,"accounts":[["first-admin","administrator",valid_account["password"],null]]}),
            json!({"version":1,"accounts":[{"id":"first-admin","role":"administrator","password":[valid_account["password"]["salt"],valid_account["password"]["digest"]]}]}),
            json!({"version":1,"accounts":[{"id":"first-admin","role":"user","password":valid_account["password"]}]}),
            json!({"version":1,"accounts":[{"id":"first-admin","role":"administrator","password":valid_account["password"],"plaintext":"ignored"}]}),
        ];
        for document in bad_documents {
            disk.replace(DocumentName::Accounts, &document).unwrap();
            assert!(matches!(
                AccountDocument::load(&disk),
                Err(SettingsError::InvalidStorage)
            ));
            assert!(matches!(
                initialize(&disk, Identifier::new("other").unwrap(), FIXTURE.as_bytes()),
                Err(SettingsError::InvalidStorage)
            ));
            assert_eq!(
                disk.read::<serde_json::Value>(DocumentName::Accounts)
                    .unwrap(),
                Some(document)
            );
        }
    }

    #[test]
    fn account_directory_enforces_owner_and_bearer_uniqueness_and_capacity() {
        let mut document = AccountDocument {
            version: DOCUMENT_VERSION,
            accounts: (0..MAX_ACCOUNTS)
                .map(|index| admin(&format!("user-{index}")))
                .collect(),
        };
        assert_eq!(document.validate(), Ok(()));
        let parent = tempfile::tempdir().unwrap();
        let disk = Disk::open(&parent.path().join("state")).unwrap();
        document.persist(&disk).unwrap();
        assert_eq!(
            AccountDocument::load(&disk)
                .unwrap()
                .unwrap()
                .accounts
                .len(),
            MAX_ACCOUNTS
        );
        document.accounts.push(admin("one-too-many"));
        disk.replace(DocumentName::Accounts, &document).unwrap();
        assert!(matches!(
            AccountDocument::load(&disk),
            Err(SettingsError::InvalidStorage)
        ));
        assert_eq!(document.validate(), Err(SettingsError::StorageLimit));
        document.accounts.pop();
        document.accounts[1].id = document.accounts[0].id.clone();
        assert_eq!(document.validate(), Err(SettingsError::DuplicateIdentifier));
        document.accounts[1].id = Identifier::new("User-0").unwrap();
        assert_eq!(document.validate(), Ok(()));
        document.accounts[0].bearer_digest = Some([1; 32]);
        document.accounts[1].bearer_digest = Some([1; 32]);
        assert_eq!(document.validate(), Err(SettingsError::InvalidStorage));
        document.accounts[1].bearer_digest = Some([2; 32]);
        assert_eq!(document.validate(), Ok(()));
    }

    #[test]
    fn initializer_shared_lock_and_commit_point() {
        let parent = tempfile::tempdir().unwrap();
        let root = parent.path().join("state");
        let disk = Disk::open(&root).unwrap();
        assert_eq!(
            initialize_accounts(&root, Identifier::new("first").unwrap(), FIXTURE.as_bytes()),
            Err(SettingsError::StorageBusy)
        );
        for fault in [WriteFault::PartialWrite, WriteFault::Replace] {
            disk.fault.set(Some(fault));
            assert_eq!(
                initialize(&disk, Identifier::new("first").unwrap(), FIXTURE.as_bytes()),
                Err(SettingsError::StorageUnavailable)
            );
            assert!(AccountDocument::load(&disk).unwrap().is_none());
        }
        disk.fault.set(Some(WriteFault::DirectorySync));
        assert_eq!(
            initialize(&disk, Identifier::new("first").unwrap(), FIXTURE.as_bytes()),
            Ok(CommitStatus::DirectorySyncUnconfirmed)
        );
        assert_eq!(
            initialize(&disk, Identifier::new("other").unwrap(), b"".as_slice()),
            Err(SettingsError::AccountsAlreadyInitialized)
        );
        drop(disk);
        let disk = Disk::open(&root).unwrap();
        let persisted = AccountDocument::load(&disk).unwrap().unwrap();
        let admin = &persisted.accounts[0];
        assert_eq!(admin.id.as_str(), "first");
        assert_eq!(
            admin.password.digest,
            derive_password(FIXTURE.as_bytes(), &admin.password.salt).unwrap()
        );
    }
}
