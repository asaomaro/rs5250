use super::{
    Actor, Authentication, CommitStatus, Configuration, Identifier, Scope, Session, SettingsError,
    System,
    disk::{Disk, DocumentName},
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, path::Path};

const VERSION: u16 = 1;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document<T> {
    version: u16,
    data: T,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(
    rename_all = "snake_case",
    tag = "kind",
    content = "id",
    deny_unknown_fields
)]
enum Owner {
    Local,
    User(Identifier),
}

impl Owner {
    fn key(&self) -> Option<&Identifier> {
        match self {
            Self::Local => None,
            Self::User(id) => Some(id),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PersonalConfiguration {
    owner: Owner,
    configuration: Configuration,
}

/// One process owns the settings root for the lifetime of this store.
pub struct SettingsStore {
    disk: Disk,
    authentication: Authentication,
    shared: Configuration,
    personal: Vec<PersonalConfiguration>,
}

impl SettingsStore {
    /// Load and validate all documents before providing any settings, including those of other owners.
    pub fn open(root: &Path, authentication: Authentication) -> Result<Self, SettingsError> {
        let disk = Disk::open(root)?;
        let shared: Configuration = read_document(&disk, DocumentName::Shared)?;
        shared.validate()?;
        let personal: Vec<PersonalConfiguration> = read_document(&disk, DocumentName::Personal)?;
        if personal.len() > 1024 {
            return Err(SettingsError::StorageLimit);
        }
        let mut owners = BTreeSet::new();
        for current in &personal {
            if !owners.insert(current.owner.key()) {
                return Err(SettingsError::DuplicateIdentifier);
            }
            current.configuration.validate()?;
        }
        Ok(Self {
            disk,
            authentication,
            shared,
            personal,
        })
    }

    /// Borrow the selected projection only after checking the same scope used for updates.
    pub fn configuration(
        &self,
        actor: &Actor,
        scope: &Scope,
    ) -> Result<Option<&Configuration>, SettingsError> {
        self.authentication.authorize(actor, scope)?;
        match scope {
            Scope::Shared => Ok(Some(&self.shared)),
            Scope::LocalPersonal => Ok(self.personal_configuration(None)),
            Scope::Owned(id) => Ok(self.personal_configuration(Some(id))),
        }
    }

    /// Resolve a session and its system in a single authorized scope.
    pub fn resolve_session(
        &self,
        actor: &Actor,
        scope: &Scope,
        id: &Identifier,
    ) -> Result<(&Session, &System), SettingsError> {
        let configuration = self
            .configuration(actor, scope)?
            .ok_or(SettingsError::SettingsNotFound)?;
        let session = configuration
            .sessions
            .iter()
            .find(|session| &session.id == id)
            .ok_or(SettingsError::SettingsNotFound)?;
        let system = configuration
            .systems
            .iter()
            .find(|system| system.id == session.system)
            .ok_or(SettingsError::MissingSystem)?;
        Ok((session, system))
    }

    /// Replace a single scope after validating every relationship.
    pub fn replace_configuration(
        &mut self,
        actor: &Actor,
        scope: &Scope,
        next: Configuration,
    ) -> Result<CommitStatus, SettingsError> {
        self.authentication.authorize(actor, scope)?;
        next.validate()?;
        let owner = match scope {
            Scope::Shared => {
                let outcome = write_document(&self.disk, DocumentName::Shared, &next)?;
                self.shared = next;
                return Ok(outcome);
            }
            Scope::LocalPersonal => Owner::Local,
            Scope::Owned(id) => Owner::User(id.clone()),
        };
        // Preserve the old in-memory view until the candidate has replaced its file.
        let mut candidate = self.personal.clone();
        if let Some(current) = candidate
            .iter_mut()
            .find(|item| item.owner.key() == owner.key())
        {
            current.configuration = next;
        } else {
            if candidate.len() >= 1024 {
                return Err(SettingsError::StorageLimit);
            }
            candidate.push(PersonalConfiguration {
                owner,
                configuration: next,
            });
        }
        let outcome = write_document(&self.disk, DocumentName::Personal, &candidate)?;
        self.personal = candidate;
        Ok(outcome)
    }

    fn personal_configuration(&self, key: Option<&Identifier>) -> Option<&Configuration> {
        self.personal
            .iter()
            .find(|current| current.owner.key() == key)
            .map(|current| &current.configuration)
    }
}

fn read_document<T: serde::de::DeserializeOwned + Default>(
    disk: &Disk,
    name: DocumentName,
) -> Result<T, SettingsError> {
    match disk.read::<Document<T>>(name)? {
        Some(Document {
            version: VERSION,
            data,
        }) => Ok(data),
        Some(_) => Err(SettingsError::InvalidStorage),
        None => Ok(T::default()),
    }
}

fn write_document(
    disk: &Disk,
    name: DocumentName,
    data: &impl Serialize,
) -> Result<CommitStatus, SettingsError> {
    disk.replace(
        name,
        &Document {
            version: VERSION,
            data,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::disk::WriteFault;
    use crate::settings::{Endpoint, Label, Security, SessionKind};
    use std::fs;

    fn id(value: &str) -> Identifier {
        Identifier::new(value).unwrap()
    }

    fn fixture(label: &str) -> Configuration {
        Configuration {
            systems: vec![System {
                id: id("system"),
                label: Label::new(label).unwrap(),
                endpoint: Endpoint::new("example.test", 23, Security::Plaintext).unwrap(),
            }],
            sessions: vec![Session {
                id: id("terminal"),
                label: Label::new("Terminal").unwrap(),
                system: id("system"),
                kind: SessionKind::Display,
                ccsid: None,
                device: None,
            }],
        }
    }

    #[test]
    fn restart_preserves_scoped_settings_and_rejects_competing_open() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("store");
        let alice = Actor::User(id("alice"));
        let alice_scope = Scope::Owned(id("alice"));
        let admin = Actor::Administrator(id("admin"));
        let mut store = SettingsStore::open(&root, Authentication::Authenticated).unwrap();
        assert!(matches!(
            SettingsStore::open(&root, Authentication::Authenticated),
            Err(SettingsError::StorageBusy)
        ));
        store
            .replace_configuration(&admin, &Scope::Shared, fixture("Shared"))
            .unwrap();
        store
            .replace_configuration(&alice, &alice_scope, fixture("Personal"))
            .unwrap();
        drop(store);

        let store = SettingsStore::open(&root, Authentication::Authenticated).unwrap();
        let (_, system) = store
            .resolve_session(&alice, &alice_scope, &id("terminal"))
            .unwrap();
        assert_eq!(system.label.as_str(), "Personal");
        assert!(matches!(
            store.resolve_session(&alice, &Scope::Shared, &id("terminal")),
            Err(SettingsError::Forbidden)
        ));
        assert!(matches!(
            store.configuration(&Actor::User(id("bob")), &alice_scope),
            Err(SettingsError::Forbidden)
        ));
        assert_eq!(
            store
                .resolve_session(&admin, &Scope::Shared, &id("terminal"))
                .unwrap()
                .1
                .label
                .as_str(),
            "Shared"
        );
    }

    #[test]
    fn invalid_updates_and_storage_failures_leave_the_previous_snapshot() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("store");
        let mut store = SettingsStore::open(&root, Authentication::Local).unwrap();
        store
            .replace_configuration(&Actor::Local, &Scope::Shared, fixture("Before"))
            .unwrap();
        let path = root.join("server-settings.json");
        let previous = fs::read(&path).unwrap();
        let mut invalid = fixture("Candidate");
        invalid.sessions[0].system = id("unknown");
        assert_eq!(
            store.replace_configuration(&Actor::Local, &Scope::Shared, invalid),
            Err(SettingsError::MissingSystem)
        );
        assert_eq!(fs::read(&path).unwrap(), previous);

        let backup = root.join("test-backup.json");
        fs::rename(&path, &backup).unwrap();
        fs::create_dir(&path).unwrap();
        assert_eq!(
            store.replace_configuration(&Actor::Local, &Scope::Shared, fixture("Candidate")),
            Err(SettingsError::InvalidStorage)
        );
        assert_eq!(
            store
                .resolve_session(&Actor::Local, &Scope::Shared, &id("terminal"))
                .unwrap()
                .1
                .label
                .as_str(),
            "Before"
        );
        fs::remove_dir(&path).unwrap();
        fs::rename(&backup, &path).unwrap();
        drop(store);
        assert_eq!(fs::read(&path).unwrap(), previous);
        assert!(SettingsStore::open(&root, Authentication::Local).is_ok());
    }

    #[test]
    fn injected_failures_follow_the_publication_boundary() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("store");
        let get_label = |store: &SettingsStore| {
            store
                .resolve_session(&Actor::Local, &Scope::Shared, &id("terminal"))
                .unwrap()
                .1
                .label
                .as_str()
                .to_owned()
        };
        let mut store = SettingsStore::open(&root, Authentication::Local).unwrap();
        store
            .replace_configuration(&Actor::Local, &Scope::Shared, fixture("Before"))
            .unwrap();
        let filename = root.join("server-settings.json");
        let initial = fs::read(&filename).unwrap();
        for fault in [WriteFault::PartialWrite, WriteFault::Replace] {
            store.disk.fault.set(Some(fault));
            assert_eq!(
                store.replace_configuration(&Actor::Local, &Scope::Shared, fixture("Failed")),
                Err(SettingsError::StorageUnavailable)
            );
            assert_eq!(get_label(&store), "Before");
            assert_eq!(fs::read(&filename).unwrap(), initial);
            assert_eq!(fs::read_dir(&root).unwrap().count(), 2);
            drop(store);
            store = SettingsStore::open(&root, Authentication::Local).unwrap();
            assert_eq!(get_label(&store), "Before");
        }
        store.disk.fault.set(Some(WriteFault::DirectorySync));
        assert_eq!(
            store.replace_configuration(&Actor::Local, &Scope::Shared, fixture("Published")),
            Ok(CommitStatus::DirectorySyncUnconfirmed)
        );
        assert_eq!(get_label(&store), "Published");
        drop(store);
        let store = SettingsStore::open(&root, Authentication::Local).unwrap();
        assert_eq!(get_label(&store), "Published");
    }

    #[test]
    fn bad_configuration_documents_are_not_overwritten() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("store");
        drop(SettingsStore::open(&root, Authentication::Local).unwrap());
        let path = root.join("server-settings.json");
        for contents in [
            br#"{"version":2,"data":{"systems":[],"sessions":[]}}"#.as_slice(),
            br#"{"version":1,"version":1,"data":{"systems":[],"sessions":[]}}"#,
            br#"{"version":1,"data":{"systems":[],"sessions":[],"unexpected":7}}"#,
            br#"{"version":1"#,
        ] {
            fs::write(&path, contents).unwrap();
            assert!(matches!(
                SettingsStore::open(&root, Authentication::Local),
                Err(SettingsError::InvalidStorage)
            ));
            assert_eq!(fs::read(&path).unwrap(), contents);
        }
        fs::write(&path, vec![b' '; 4 * 1024 * 1024 + 1]).unwrap();
        assert!(matches!(
            SettingsStore::open(&root, Authentication::Local),
            Err(SettingsError::StorageLimit)
        ));
    }
}
