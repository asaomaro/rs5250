use super::{
    Actor, Appearance, Authentication, CommitStatus, Configuration, CredentialInput, Identifier,
    MacroPayload, MacroSummary, PlainSecret, PrinterPolicy, Scope, SecretKey, Session, SessionKind,
    SettingsError, System,
    accounts::AccountDocument,
    disk::{Disk, DocumentName},
    secret::{MAX_CREDENTIAL_BYTES, aad},
    shared::{
        Credential, CredentialRecord, DOCUMENT, PrinterRecord, SharedConfiguration,
        validate_provider,
    },
    state::{
        self, MAX_MACRO_BYTES, MacroRecord, PersonalStates, PlainMacroPayload, StoredMacroPayload,
    },
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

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
pub(super) enum Owner {
    Local,
    User(Identifier),
}

impl Owner {
    pub(super) fn key(&self) -> Option<&Identifier> {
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
    shared: SharedConfiguration,
    key: Option<SecretKey>,
    personal: Vec<PersonalConfiguration>,
    state: PersonalStates,
    revisions: BTreeMap<Scope, u64>,
}

impl SettingsStore {
    #[cfg(test)]
    pub(crate) fn write_fault(&mut self, fault: Option<super::WriteFault>) {
        self.disk.fault.set(fault);
    }

    pub(crate) fn load_accounts(&self) -> Result<AccountDocument, SettingsError> {
        if self.authentication != Authentication::Authenticated {
            return Err(SettingsError::Forbidden);
        }
        AccountDocument::load(&self.disk)?.ok_or(SettingsError::AccountsUninitialized)
    }

    pub(crate) fn persist_accounts(
        &self,
        candidate: &AccountDocument,
        creating: Option<&Identifier>,
    ) -> Result<CommitStatus, SettingsError> {
        if let Some(id) = creating
            && (self.personal_configuration(Some(id)).is_some()
                || self.state.entry(&Owner::User(id.clone())).is_some())
        {
            // D5: a new account must never inherit another generation's personal data.
            return Err(SettingsError::DuplicateIdentifier);
        }
        candidate.persist(&self.disk)
    }

    /// Load and validate all documents before providing any settings, including those of other owners.
    pub fn open(
        root: &Path,
        authentication: Authentication,
        key: Option<SecretKey>,
    ) -> Result<Self, SettingsError> {
        let disk = Disk::open(root)?;
        let shared: SharedConfiguration = read_document(&disk, DocumentName::Shared)?;
        shared.validate()?;
        if let (Some(key), Some(check)) = (&key, &shared.key_check) {
            key.check_document(check, DOCUMENT)?;
        }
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
        let state: PersonalStates = read_document(&disk, DocumentName::State)?;
        state.validate()?;
        if let (Some(key), Some(check)) = (&key, &state.key_check) {
            key.check_document(check, state::DOCUMENT)?;
        }
        Ok(Self {
            disk,
            authentication,
            key,
            shared,
            personal,
            state,
            revisions: BTreeMap::new(),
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
            Scope::Shared => Ok(Some(&self.shared.configuration)),
            Scope::LocalPersonal => Ok(self.personal_configuration(None)),
            Scope::Owned(id) => Ok(self.personal_configuration(Some(id))),
        }
    }

    /// Return a cloned configuration with runtime-only flags (such as `webhook.has_secret`) projected.
    pub fn projected_configuration(
        &self,
        actor: &Actor,
        scope: &Scope,
    ) -> Result<Configuration, SettingsError> {
        let mut config = self
            .configuration(actor, scope)?
            .cloned()
            .unwrap_or_default();
        let is_shared = matches!(scope, Scope::Shared);
        for session in &mut config.sessions {
            if let Some(webhook) = &mut session.webhook {
                webhook.has_secret =
                    is_shared && self.shared.webhook_secrets.contains_key(&session.id);
            }
        }
        Ok(config)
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
        let next_revision = self
            .configuration_revision(actor, scope)?
            .checked_add(1)
            .ok_or(SettingsError::StorageLimit)?;
        let outcome = self.write_configuration(scope, next)?;
        self.revisions.insert(scope.clone(), next_revision);
        Ok(outcome)
    }

    pub(crate) fn configuration_revision(
        &self,
        actor: &Actor,
        scope: &Scope,
    ) -> Result<u64, SettingsError> {
        self.authentication.authorize(actor, scope)?;
        Ok(self.revisions.get(scope).copied().unwrap_or_default())
    }

    fn write_configuration(
        &mut self,
        scope: &Scope,
        mut next: Configuration,
    ) -> Result<CommitStatus, SettingsError> {
        for session in &mut next.sessions {
            if let Some(webhook) = &mut session.webhook {
                // `has_secret` is a read-only projection from `webhook_secrets` and is never stored.
                webhook.has_secret = false;
            }
        }
        next.validate()?;
        let owner = match scope {
            Scope::Shared => {
                let mut candidate = self.shared.clone();
                candidate.configuration = next;
                return self.publish_shared(candidate);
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

    /// Update a shared system credential through the trusted scope.
    pub fn set_shared_credential(
        &mut self,
        actor: &Actor,
        id: &Identifier,
        input: CredentialInput<'_>,
    ) -> Result<CommitStatus, SettingsError> {
        self.require_shared_system(actor, id)?;
        let credential = match input {
            CredentialInput::Store(secret) => {
                let key = self.key.as_ref().ok_or(SettingsError::MissingKey)?;
                Some(Credential::Ciphertext(key.seal(
                    secret.as_bytes(),
                    &aad(b"credential", DOCUMENT, None, Some(id)),
                )?))
            }
            CredentialInput::Environment(name) => {
                validate_provider(name)?;
                Some(Credential::Environment(name.to_owned()))
            }
            CredentialInput::Remove => None,
        };
        let mut candidate = self.shared.clone();
        candidate.credentials.retain(|record| &record.system != id);
        if let Some(credential) = credential {
            candidate.credentials.push(CredentialRecord {
                system: id.clone(),
                credential,
            });
        }
        if !candidate.has_ciphertext() {
            candidate.key_check = None;
        } else if candidate.key_check.is_none() {
            let key = self.key.as_ref().ok_or(SettingsError::MissingKey)?;
            candidate.key_check = Some(key.seal_check(DOCUMENT)?);
        }
        self.publish_shared(candidate)
    }

    /// Report credential presence without revealing its provider or stored representation.
    pub fn has_shared_credential(
        &self,
        actor: &Actor,
        id: &Identifier,
    ) -> Result<bool, SettingsError> {
        self.require_shared_system(actor, id)?;
        Ok(self
            .shared
            .credentials
            .iter()
            .any(|record| &record.system == id))
    }

    /// Resolve a secret for an authorized connection; only the explicit provider sees an environment name.
    pub fn resolve_shared_credential(
        &self,
        actor: &Actor,
        id: &Identifier,
        provider: impl FnOnce(&str) -> Option<PlainSecret>,
    ) -> Result<Option<PlainSecret>, SettingsError> {
        self.require_shared_system(actor, id)?;
        let Some(record) = self
            .shared
            .credentials
            .iter()
            .find(|record| &record.system == id)
        else {
            return Ok(None);
        };
        match &record.credential {
            Credential::Environment(name) => provider(name)
                .map(Some)
                .ok_or(SettingsError::SecretUnavailable),
            Credential::Ciphertext(value) => self
                .key
                .as_ref()
                .ok_or(SettingsError::MissingKey)?
                .open(
                    value,
                    &aad(b"credential", DOCUMENT, None, Some(id)),
                    MAX_CREDENTIAL_BYTES,
                )
                .map(Some),
        }
    }

    /// Attach a printer policy only to a printer session in the shared scope.
    pub fn set_shared_printer_policy(
        &mut self,
        actor: &Actor,
        id: &Identifier,
        policy: Option<PrinterPolicy>,
    ) -> Result<CommitStatus, SettingsError> {
        self.require_shared_printer(actor, id)?;
        let mut candidate = self.shared.clone();
        candidate.printers.retain(|record| &record.session != id);
        if let Some(policy) = policy {
            candidate.printers.push(PrinterRecord {
                session: id.clone(),
                policy,
            });
        }
        self.publish_shared(candidate)
    }

    /// Borrow a shared printer policy for an authorized runtime consumer.
    pub fn shared_printer_policy(
        &self,
        actor: &Actor,
        id: &Identifier,
    ) -> Result<Option<&PrinterPolicy>, SettingsError> {
        self.require_shared_printer(actor, id)?;
        Ok(self
            .shared
            .printers
            .iter()
            .find(|record| &record.session == id)
            .map(|record| &record.policy))
    }

    /// Store or remove an encrypted webhook secret for a shared session.
    pub fn set_shared_webhook_secret(
        &mut self,
        actor: &Actor,
        id: &Identifier,
        secret: Option<&PlainSecret>,
    ) -> Result<CommitStatus, SettingsError> {
        if secret.is_some() {
            self.require_shared_webhook_session(actor, id)?;
        } else {
            self.resolve_session(actor, &Scope::Shared, id)?;
        }
        let mut candidate = self.shared.clone();
        match secret {
            Some(plain) => {
                let key = self.key.as_ref().ok_or(SettingsError::MissingKey)?;
                let sealed = key.seal(
                    plain.as_bytes(),
                    &aad(b"webhook_secret", DOCUMENT, None, Some(id)),
                )?;
                candidate.webhook_secrets.insert(id.clone(), sealed);
                if candidate.key_check.is_none() {
                    candidate.key_check = Some(key.seal_check(DOCUMENT)?);
                }
            }
            None => {
                candidate.webhook_secrets.remove(id);
                if !candidate.has_ciphertext() {
                    candidate.key_check = None;
                }
            }
        }
        self.publish_shared(candidate)
    }

    /// Report whether a shared session has a stored webhook secret without exposing its value.
    pub fn has_shared_webhook_secret(
        &self,
        actor: &Actor,
        id: &Identifier,
    ) -> Result<bool, SettingsError> {
        self.authentication.authorize(actor, &Scope::Shared)?;
        Ok(self.shared.webhook_secrets.contains_key(id))
    }

    /// Decrypt a stored shared webhook secret in memory for an authorized watch runtime.
    pub fn resolve_shared_webhook_secret(
        &self,
        actor: &Actor,
        id: &Identifier,
    ) -> Result<Option<PlainSecret>, SettingsError> {
        self.authentication.authorize(actor, &Scope::Shared)?;
        let Some(sealed) = self.shared.webhook_secrets.get(id) else {
            return Ok(None);
        };
        self.key
            .as_ref()
            .ok_or(SettingsError::MissingKey)?
            .open(
                sealed,
                &aad(b"webhook_secret", DOCUMENT, None, Some(id)),
                MAX_CREDENTIAL_BYTES,
            )
            .map(Some)
    }

    fn require_shared_webhook_session(
        &self,
        actor: &Actor,
        id: &Identifier,
    ) -> Result<(), SettingsError> {
        let (session, _) = self.resolve_session(actor, &Scope::Shared, id)?;
        if session.webhook.is_some() {
            Ok(())
        } else {
            Err(SettingsError::InvalidTrustedSetting)
        }
    }

    fn require_shared_system(&self, actor: &Actor, id: &Identifier) -> Result<(), SettingsError> {
        self.authentication.authorize(actor, &Scope::Shared)?;
        self.shared
            .configuration
            .systems
            .iter()
            .any(|system| &system.id == id)
            .then_some(())
            .ok_or(SettingsError::SettingsNotFound)
    }

    fn require_shared_printer(&self, actor: &Actor, id: &Identifier) -> Result<(), SettingsError> {
        let (session, _) = self.resolve_session(actor, &Scope::Shared, id)?;
        if session.kind == SessionKind::Printer {
            Ok(())
        } else {
            Err(SettingsError::InvalidTrustedSetting)
        }
    }

    fn publish_shared(
        &mut self,
        candidate: SharedConfiguration,
    ) -> Result<CommitStatus, SettingsError> {
        candidate.validate()?;
        let outcome = write_document(&self.disk, DocumentName::Shared, &candidate)?;
        self.shared = candidate;
        Ok(outcome)
    }

    /// Whether a master secret key is loaded for encrypting personal macros and credentials.
    pub fn has_key(&self) -> bool {
        self.key.is_some()
    }

    /// Read the requested personal appearance after checking its owner.
    pub fn appearance(&self, actor: &Actor, scope: &Scope) -> Result<Appearance, SettingsError> {
        let owner = self.personal_state_owner(actor, scope)?;
        Ok(self
            .state
            .entry(&owner)
            .map_or_else(Appearance::default, |entry| entry.appearance))
    }

    /// Save appearance independently of whether the document also contains encrypted macros.
    pub fn set_appearance(
        &mut self,
        actor: &Actor,
        scope: &Scope,
        next: Appearance,
    ) -> Result<CommitStatus, SettingsError> {
        let owner = self.personal_state_owner(actor, scope)?;
        let mut candidate = self.state.clone();
        candidate.edit(owner)?.appearance = next;
        self.publish_state(candidate)
    }

    /// Return only macro IDs and labels for an authorized scope.
    pub fn list_macros(
        &self,
        actor: &Actor,
        scope: &Scope,
    ) -> Result<Vec<&MacroSummary>, SettingsError> {
        let owner = self.personal_state_owner(actor, scope)?;
        Ok(self.state.entry(&owner).map_or_else(Vec::new, |entry| {
            entry.macros.iter().map(|record| &record.summary).collect()
        }))
    }

    /// Insert or replace a macro whose payload is sealed to its owner and ID.
    pub fn save_macro(
        &mut self,
        actor: &Actor,
        scope: &Scope,
        summary: MacroSummary,
        payload: &MacroPayload,
    ) -> Result<CommitStatus, SettingsError> {
        let owner = self.personal_state_owner(actor, scope)?;
        let key = self.key.as_ref().ok_or(SettingsError::MissingKey)?;
        let sealed = key.seal(
            payload.as_bytes(),
            &aad(b"macro", state::DOCUMENT, owner.key(), Some(&summary.id)),
        )?;
        let mut candidate = self.state.clone();
        let target = candidate.edit(owner)?;
        target
            .macros
            .retain(|current| current.summary.id != summary.id);
        target.macros.push(MacroRecord {
            summary,
            payload: StoredMacroPayload::Sealed(sealed),
        });
        if candidate.key_check.is_none() {
            candidate.key_check = Some(key.seal_check(state::DOCUMENT)?);
        }
        self.publish_state(candidate)
    }

    /// Insert or replace a macro that contains no secrets without requiring a master key.
    pub fn save_plain_macro(
        &mut self,
        actor: &Actor,
        scope: &Scope,
        summary: MacroSummary,
        payload: &MacroPayload,
    ) -> Result<CommitStatus, SettingsError> {
        let owner = self.personal_state_owner(actor, scope)?;
        let mut candidate = self.state.clone();
        let target = candidate.edit(owner)?;
        target
            .macros
            .retain(|current| current.summary.id != summary.id);
        target.macros.push(MacroRecord {
            summary,
            payload: StoredMacroPayload::Plain(PlainMacroPayload {
                plain: payload.as_bytes().to_vec(),
            }),
        });
        if !candidate.has_sealed_macros() {
            candidate.key_check = None;
        }
        self.publish_state(candidate)
    }

    /// Resolve a stored payload only for the authorized recording consumer.
    pub fn resolve_macro(
        &self,
        actor: &Actor,
        scope: &Scope,
        id: &Identifier,
    ) -> Result<MacroPayload, SettingsError> {
        let owner = self.personal_state_owner(actor, scope)?;
        let record = self
            .state
            .entry(&owner)
            .and_then(|entry| entry.macros.iter().find(|record| &record.summary.id == id))
            .ok_or(SettingsError::SettingsNotFound)?;
        match &record.payload {
            StoredMacroPayload::Sealed(sealed) => self
                .key
                .as_ref()
                .ok_or(SettingsError::MissingKey)?
                .open(
                    sealed,
                    &aad(b"macro", state::DOCUMENT, owner.key(), Some(id)),
                    MAX_MACRO_BYTES,
                )
                .map(MacroPayload),
            StoredMacroPayload::Plain(plain) => MacroPayload::new(plain.plain.clone()),
        }
    }

    /// Remove the whole macro and its payload in the same publication.
    pub fn remove_macro(
        &mut self,
        actor: &Actor,
        scope: &Scope,
        id: &Identifier,
    ) -> Result<CommitStatus, SettingsError> {
        let owner = self.personal_state_owner(actor, scope)?;
        let mut candidate = self.state.clone();
        let target = candidate.edit(owner)?;
        let length = target.macros.len();
        target.macros.retain(|record| &record.summary.id != id);
        if target.macros.len() == length {
            return Err(SettingsError::SettingsNotFound);
        }
        if !candidate.has_sealed_macros() {
            candidate.key_check = None;
        }
        self.publish_state(candidate)
    }

    fn personal_state_owner(&self, actor: &Actor, scope: &Scope) -> Result<Owner, SettingsError> {
        self.authentication.authorize(actor, scope)?;
        match scope {
            Scope::Owned(id) => Ok(Owner::User(id.clone())),
            Scope::LocalPersonal => Ok(Owner::Local),
            Scope::Shared => Err(SettingsError::Forbidden),
        }
    }

    fn publish_state(&mut self, candidate: PersonalStates) -> Result<CommitStatus, SettingsError> {
        candidate.validate()?;
        let outcome = write_document(&self.disk, DocumentName::State, &candidate)?;
        self.state = candidate;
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
                ccsid: None,
                spool_ccsid: None,
                katakana_variant: None,
                ifs_path: None,
                sql_initial: None,
                color: None,
                signon_user: None,
                auto_signon: None,
            }],
            sessions: vec![Session {
                id: id("terminal"),
                label: Label::new("Terminal").unwrap(),
                system: id("system"),
                kind: SessionKind::Display,
                display_options: None,
                printer_options: None,
                ccsid: None,
                device: None,
                keep_alive: None,
                idle_timeout: None,
                connection_hold: None,
                watermark: None,
                rescue_action: None,
                auto_start: None,
                associated_printer_timeout: None,
                close_associated_printer_with_last_session: None,
                device_name_retry: None,
                keep_alive_options: None,
                pc_command: None,
                dtaq_watch: None,
                msg_watch: None,
                webhook: None,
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
        let mut store = SettingsStore::open(&root, Authentication::Authenticated, None).unwrap();
        assert!(matches!(
            SettingsStore::open(&root, Authentication::Authenticated, None),
            Err(SettingsError::StorageBusy)
        ));
        store
            .replace_configuration(&admin, &Scope::Shared, fixture("Shared"))
            .unwrap();
        store
            .replace_configuration(&alice, &alice_scope, fixture("Personal"))
            .unwrap();
        drop(store);

        let store = SettingsStore::open(&root, Authentication::Authenticated, None).unwrap();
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
        let mut store = SettingsStore::open(&root, Authentication::Local, None).unwrap();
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
        assert!(SettingsStore::open(&root, Authentication::Local, None).is_ok());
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
        let mut store = SettingsStore::open(&root, Authentication::Local, None).unwrap();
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
            store = SettingsStore::open(&root, Authentication::Local, None).unwrap();
            assert_eq!(get_label(&store), "Before");
        }
        store.disk.fault.set(Some(WriteFault::DirectorySync));
        assert_eq!(
            store.replace_configuration(&Actor::Local, &Scope::Shared, fixture("Published")),
            Ok(CommitStatus::DirectorySyncUnconfirmed)
        );
        assert_eq!(get_label(&store), "Published");
        drop(store);
        let store = SettingsStore::open(&root, Authentication::Local, None).unwrap();
        assert_eq!(get_label(&store), "Published");
    }

    #[test]
    fn shared_credentials_are_tied_to_the_key_and_the_system() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("store");
        let admin = Actor::Administrator(id("admin"));
        let user = Actor::User(id("user"));
        let system = id("system");
        let value = PlainSecret::new(b"synthetic-secret-140".to_vec()).unwrap();
        assert!(matches!(
            SecretKey::from_hex("00"),
            Err(SettingsError::InvalidKey)
        ));
        let right_key = || Some(SecretKey::from_hex(&"03".repeat(32)).unwrap());
        let mut store =
            SettingsStore::open(&root, Authentication::Authenticated, right_key()).unwrap();
        let mut configuration = fixture("Shared");
        let mut second = configuration.systems[0].clone();
        second.id = id("second");
        configuration.systems.push(second);
        store
            .replace_configuration(&admin, &Scope::Shared, configuration)
            .unwrap();
        assert_eq!(
            store.set_shared_credential(&user, &system, CredentialInput::Store(&value)),
            Err(SettingsError::Forbidden)
        );
        store
            .set_shared_credential(&admin, &system, CredentialInput::Store(&value))
            .unwrap();
        assert!(store.has_shared_credential(&admin, &system).unwrap());
        assert!(matches!(
            store.resolve_shared_credential(&user, &system, |_| panic!()),
            Err(SettingsError::Forbidden)
        ));
        assert_eq!(
            store
                .resolve_shared_credential(&admin, &system, |_| panic!())
                .unwrap()
                .unwrap()
                .as_bytes(),
            value.as_bytes()
        );
        assert!(!format!("{value:?}").contains("synthetic"));
        drop(store);

        let path = root.join("server-settings.json");
        let saved = fs::read(&path).unwrap();
        assert!(
            !saved
                .windows(value.as_bytes().len())
                .any(|part| part == value.as_bytes())
        );
        assert!(matches!(
            SettingsStore::open(
                &root,
                Authentication::Authenticated,
                Some(SecretKey::from_bytes([4; 32]))
            ),
            Err(SettingsError::SecretAuthentication)
        ));
        let store = SettingsStore::open(&root, Authentication::Authenticated, None).unwrap();
        assert!(store.has_shared_credential(&admin, &system).unwrap());
        assert!(matches!(
            store.resolve_shared_credential(&admin, &system, |_| panic!()),
            Err(SettingsError::MissingKey)
        ));
        drop(store);
        assert_eq!(fs::read(&path).unwrap(), saved);

        let mut captured: serde_json::Value = serde_json::from_slice(&saved).unwrap();
        captured["data"]["credentials"][0]["system"] = serde_json::json!("second");
        fs::write(&path, serde_json::to_vec(&captured).unwrap()).unwrap();
        let store = SettingsStore::open(&root, Authentication::Authenticated, right_key()).unwrap();
        assert!(matches!(
            store.resolve_shared_credential(&admin, &id("second"), |_| panic!()),
            Err(SettingsError::SecretAuthentication)
        ));
    }

    #[test]
    fn trusted_policy_and_environment_use_require_shared_authority() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("store");
        let admin = Actor::Administrator(id("admin"));
        let user = Actor::User(id("user"));
        let mut store = SettingsStore::open(&root, Authentication::Authenticated, None).unwrap();
        let mut configuration = fixture("Shared");
        configuration.sessions[0].kind = SessionKind::Printer;
        store
            .replace_configuration(&admin, &Scope::Shared, configuration)
            .unwrap();
        let system = id("system");
        let session = id("terminal");
        assert_eq!(
            store.set_shared_credential(&admin, &system, CredentialInput::Environment("$SECRET")),
            Err(SettingsError::InvalidProviderName)
        );
        store
            .set_shared_credential(
                &admin,
                &system,
                CredentialInput::Environment("SYNTHETIC_PROVIDER"),
            )
            .unwrap();
        assert!(matches!(
            store.resolve_shared_credential(&user, &system, |_| panic!()),
            Err(SettingsError::Forbidden)
        ));
        assert_eq!(
            store
                .resolve_shared_credential(&admin, &system, |name| {
                    assert_eq!(name, "SYNTHETIC_PROVIDER");
                    Some(PlainSecret::new(b"provided".to_vec()).unwrap())
                })
                .unwrap()
                .unwrap()
                .as_bytes(),
            b"provided"
        );
        let policy = PrinterPolicy {
            auto_pdf_directory: Some(root.join("pdf")),
            auto_print: true,
            auto_print_printer: None,
        };
        assert_eq!(
            store.set_shared_printer_policy(&user, &session, Some(policy.clone())),
            Err(SettingsError::Forbidden)
        );
        store
            .set_shared_printer_policy(&admin, &session, Some(policy))
            .unwrap();
        assert!(
            store
                .shared_printer_policy(&admin, &session)
                .unwrap()
                .unwrap()
                .auto_print
        );
        assert!(matches!(
            store.shared_printer_policy(&user, &session),
            Err(SettingsError::Forbidden)
        ));
        assert_eq!(
            store.replace_configuration(&admin, &Scope::Shared, Configuration::default()),
            Err(SettingsError::InvalidTrustedSetting)
        );
        drop(store);
        let mut store = SettingsStore::open(&root, Authentication::Authenticated, None).unwrap();
        assert!(
            store
                .shared_printer_policy(&admin, &session)
                .unwrap()
                .is_some()
        );
        store
            .set_shared_printer_policy(&admin, &session, None)
            .unwrap();
        store
            .set_shared_credential(&admin, &system, CredentialInput::Remove)
            .unwrap();
        assert!(!store.has_shared_credential(&admin, &system).unwrap());
        store
            .replace_configuration(&admin, &Scope::Shared, Configuration::default())
            .unwrap();
    }

    #[test]
    fn personal_appearance_and_macros_persist_without_leaking_payloads() {
        use crate::settings::Theme;
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("store");
        let alice = Actor::User(id("alice"));
        let bob = Actor::User(id("bob"));
        let alice_scope = Scope::Owned(id("alice"));
        let bob_scope = Scope::Owned(id("bob"));
        let macro_id = id("action");
        let key = || Some(SecretKey::from_bytes([27; 32]));
        let mut store = SettingsStore::open(&root, Authentication::Authenticated, key()).unwrap();
        assert_eq!(
            store.appearance(&alice, &alice_scope).unwrap(),
            Appearance::default()
        );
        assert!(Appearance::new(Theme::Dark, 7).is_err());
        assert!(Appearance::new(Theme::Dark, 49).is_err());
        let appearance = Appearance::new(Theme::Dark, 48).unwrap();
        store
            .set_appearance(&alice, &alice_scope, appearance)
            .unwrap();
        assert_eq!(
            store.appearance(&bob, &alice_scope),
            Err(SettingsError::Forbidden)
        );
        let payload = MacroPayload::new(b"test-macro-private-value".to_vec()).unwrap();
        assert!(matches!(
            MacroPayload::new(vec![0; MAX_MACRO_BYTES + 1]),
            Err(SettingsError::StorageLimit)
        ));
        store
            .save_macro(
                &alice,
                &alice_scope,
                MacroSummary {
                    id: macro_id.clone(),
                    label: Label::new("Record").unwrap(),
                },
                &payload,
            )
            .unwrap();
        assert!(matches!(
            store.resolve_macro(&bob, &alice_scope, &macro_id),
            Err(SettingsError::Forbidden)
        ));
        let public =
            serde_json::to_value(store.list_macros(&alice, &alice_scope).unwrap()).unwrap();
        assert_eq!(
            public,
            serde_json::json!([{"id":"action","label":"Record"}])
        );
        drop(store);
        let path = root.join("personal-state.json");
        assert!(
            !fs::read(&path)
                .unwrap()
                .windows(payload.as_bytes().len())
                .any(|part| part == payload.as_bytes())
        );

        let mut store = SettingsStore::open(&root, Authentication::Authenticated, None).unwrap();
        assert_eq!(store.appearance(&alice, &alice_scope).unwrap(), appearance);
        assert!(matches!(
            store.resolve_macro(&alice, &alice_scope, &macro_id),
            Err(SettingsError::MissingKey)
        ));
        store
            .set_appearance(&bob, &bob_scope, Appearance::new(Theme::Light, 8).unwrap())
            .unwrap();
        drop(store);
        assert!(matches!(
            SettingsStore::open(
                &root,
                Authentication::Authenticated,
                Some(SecretKey::from_bytes([28; 32]))
            ),
            Err(SettingsError::SecretAuthentication)
        ));
        let mut store = SettingsStore::open(&root, Authentication::Authenticated, key()).unwrap();
        assert_eq!(
            store
                .resolve_macro(&alice, &alice_scope, &macro_id)
                .unwrap()
                .as_bytes(),
            payload.as_bytes()
        );
        store.remove_macro(&alice, &alice_scope, &macro_id).unwrap();
        drop(store);
        let store = SettingsStore::open(&root, Authentication::Authenticated, None).unwrap();
        assert!(store.list_macros(&alice, &alice_scope).unwrap().is_empty());
        assert_eq!(store.appearance(&bob, &bob_scope).unwrap().font_points(), 8);
    }

    #[test]
    fn plain_macros_persist_and_resolve_without_master_key() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("store");
        let alice = Actor::User(id("alice"));
        let alice_scope = Scope::Owned(id("alice"));
        let macro_id = id("plain-action");
        let payload = MacroPayload::new(br#"{"steps":[]}"#.to_vec()).unwrap();

        let mut store = SettingsStore::open(&root, Authentication::Authenticated, None).unwrap();
        assert!(!store.has_key());
        store
            .save_plain_macro(
                &alice,
                &alice_scope,
                MacroSummary {
                    id: macro_id.clone(),
                    label: Label::new("Plain").unwrap(),
                },
                &payload,
            )
            .unwrap();
        assert_eq!(
            store
                .resolve_macro(&alice, &alice_scope, &macro_id)
                .unwrap()
                .as_bytes(),
            payload.as_bytes()
        );
        drop(store);

        let mut store = SettingsStore::open(&root, Authentication::Authenticated, None).unwrap();
        assert_eq!(store.list_macros(&alice, &alice_scope).unwrap().len(), 1);
        assert_eq!(
            store
                .resolve_macro(&alice, &alice_scope, &macro_id)
                .unwrap()
                .as_bytes(),
            payload.as_bytes()
        );
        store.remove_macro(&alice, &alice_scope, &macro_id).unwrap();
        assert!(store.list_macros(&alice, &alice_scope).unwrap().is_empty());
    }

    #[test]
    fn macro_payload_cannot_be_reassigned_to_another_owner() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("store");
        let admin = Actor::Administrator(id("admin"));
        let alice = Scope::Owned(id("alice"));
        let bob = Scope::Owned(id("bob"));
        let macro_id = id("action");
        let key = || Some(SecretKey::from_bytes([39; 32]));
        let mut store = SettingsStore::open(&root, Authentication::Authenticated, key()).unwrap();
        store
            .save_macro(
                &admin,
                &alice,
                MacroSummary {
                    id: macro_id.clone(),
                    label: Label::new("Action").unwrap(),
                },
                &MacroPayload::new(b"opaque".to_vec()).unwrap(),
            )
            .unwrap();
        drop(store);
        let path = root.join("personal-state.json");
        let mut document: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        document["data"]["entries"][0]["owner"]["id"] = serde_json::json!("bob");
        fs::write(&path, serde_json::to_vec(&document).unwrap()).unwrap();
        let store = SettingsStore::open(&root, Authentication::Authenticated, key()).unwrap();
        assert!(matches!(
            store.resolve_macro(&admin, &bob, &macro_id),
            Err(SettingsError::SecretAuthentication)
        ));
    }

    #[test]
    fn bad_configuration_documents_are_not_overwritten() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("store");
        drop(SettingsStore::open(&root, Authentication::Local, None).unwrap());
        let path = root.join("server-settings.json");
        let data = serde_json::to_string(&SharedConfiguration::default()).unwrap();
        let valid = format!(r#"{{"version":1,"data":{data}}}"#);
        fs::write(&path, valid).unwrap();
        assert!(SettingsStore::open(&root, Authentication::Local, None).is_ok());
        for contents in [
            format!(r#"{{"version":2,"data":{data}}}"#),
            format!(r#"{{"version":1,"version":1,"data":{data}}}"#),
            format!(r#"{{"version":1,"unexpected":7,"data":{data}}}"#),
            r#"{"version":1"#.to_owned(),
        ] {
            fs::write(&path, &contents).unwrap();
            assert!(matches!(
                SettingsStore::open(&root, Authentication::Local, None),
                Err(SettingsError::InvalidStorage)
            ));
            assert_eq!(fs::read(&path).unwrap(), contents.as_bytes());
        }
        fs::write(&path, vec![b' '; 4 * 1024 * 1024 + 1]).unwrap();
        assert!(matches!(
            SettingsStore::open(&root, Authentication::Local, None),
            Err(SettingsError::StorageLimit)
        ));
    }

    #[test]
    fn shared_webhook_secrets_are_sealed_projected_and_bound_to_session() {
        use crate::settings::SavedWebhook;

        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("store");
        let admin = Actor::Administrator(id("admin"));
        let user = Actor::User(id("user"));
        let session_id = id("watch1");
        let secret = PlainSecret::new(b"hook-secret-value-99".to_vec()).unwrap();
        let key = || Some(SecretKey::from_bytes([11; 32]));

        let mut store = SettingsStore::open(&root, Authentication::Authenticated, key()).unwrap();
        let mut config = fixture("Shared");
        config.sessions[0].id = session_id.clone();
        config.sessions[0].kind = SessionKind::DtaqWatch;
        config.sessions[0].webhook = Some(SavedWebhook {
            url: "https://example.test/hook".to_owned(),
            secret_header: None,
            secret_env: None,
            timeout_sec: None,
            max_attempts: None,
            // Attempting to persist has_secret: true must be stripped on save.
            has_secret: true,
        });
        store
            .replace_configuration(&admin, &Scope::Shared, config.clone())
            .unwrap();

        let projected = store
            .projected_configuration(&admin, &Scope::Shared)
            .unwrap();
        assert!(!projected.sessions[0].webhook.as_ref().unwrap().has_secret);

        assert_eq!(
            store.set_shared_webhook_secret(&user, &session_id, Some(&secret)),
            Err(SettingsError::Forbidden)
        );
        store
            .set_shared_webhook_secret(&admin, &session_id, Some(&secret))
            .unwrap();
        assert!(store.has_shared_webhook_secret(&admin, &session_id).unwrap());

        let projected = store
            .projected_configuration(&admin, &Scope::Shared)
            .unwrap();
        assert!(projected.sessions[0].webhook.as_ref().unwrap().has_secret);
        assert_eq!(
            store
                .resolve_shared_webhook_secret(&admin, &session_id)
                .unwrap()
                .unwrap()
                .as_bytes(),
            secret.as_bytes()
        );
        // Removing the webhook while a sealed secret still exists is rejected.
        let mut without_webhook = config.clone();
        without_webhook.sessions[0].webhook = None;
        assert_eq!(
            store.replace_configuration(&admin, &Scope::Shared, without_webhook),
            Err(SettingsError::InvalidTrustedSetting)
        );
        drop(store);

        // Plaintext secret never appears in the persisted file.
        let path = root.join("server-settings.json");
        let saved = fs::read(&path).unwrap();
        assert!(
            !saved
                .windows(secret.as_bytes().len())
                .any(|part| part == secret.as_bytes())
        );

        let mut store = SettingsStore::open(&root, Authentication::Authenticated, key()).unwrap();
        store
            .set_shared_webhook_secret(&admin, &session_id, None)
            .unwrap();
        assert!(!store.has_shared_webhook_secret(&admin, &session_id).unwrap());
        let projected = store
            .projected_configuration(&admin, &Scope::Shared)
            .unwrap();
        assert!(!projected.sessions[0].webhook.as_ref().unwrap().has_secret);
    }

    #[test]
    fn removing_shared_webhook_secret_is_idempotent_without_webhook() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("store");
        let admin = Actor::Administrator(id("admin"));
        let session_id = id("terminal");
        let secret = PlainSecret::new(b"hook-secret-value-99".to_vec()).unwrap();
        let key = Some(SecretKey::from_bytes([12; 32]));

        let mut store = SettingsStore::open(&root, Authentication::Authenticated, key).unwrap();
        store
            .replace_configuration(&admin, &Scope::Shared, fixture("Shared"))
            .unwrap();

        // Storing a secret still requires a configured webhook.
        assert_eq!(
            store.set_shared_webhook_secret(&admin, &session_id, Some(&secret)),
            Err(SettingsError::InvalidTrustedSetting)
        );
        // Removing a secret succeeds idempotently on an existing shared session with webhook: None.
        store
            .set_shared_webhook_secret(&admin, &session_id, None)
            .unwrap();
        assert!(!store.has_shared_webhook_secret(&admin, &session_id).unwrap());
    }
}
