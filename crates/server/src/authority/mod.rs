//! The same state lock orders credential issuance, operation admission and result publication.
//! KDFs and settings I/O run outside that lock. Adapters own operations through completion.
mod grants;
#[cfg(test)]
mod tests;
mod updates;

pub use crate::settings::accounts::Role;
pub use grants::{
    CookieRevocation, Credential, CredentialKind, GrantId, Login, LoginAttempt, OperationPermit,
};
pub use updates::{AccountChange, AccountSummary, AccountUpdate, UpdateResult};

use crate::settings::{
    Actor, Identifier, SettingsError, SettingsStore,
    accounts::{
        AccountDocument, PasswordRecord, derive_password, hash_password, validate_password,
    },
};
use grants::{Grant, GrantKind};
use ring::rand::{SecureRandom, SystemRandom};
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;
use tokio::sync::{Semaphore, oneshot, watch};
use updates::Target;
use zeroize::Zeroizing;

pub(crate) const COOKIE_LIFETIME: Duration = Duration::from_secs(12 * 60 * 60);
const COOKIE_LIMIT: usize = 128;
const USER_COOKIE_LIMIT: usize = 8;
const PASSWORD_WORKERS: usize = 2;
static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    InvalidCredential,
    Forbidden,
    Busy,
    Capacity,
    Unavailable,
    AccountMissing,
    Conflict,
    Settings(SettingsError),
}

impl From<SettingsError> for Error {
    fn from(error: SettingsError) -> Self {
        Self::Settings(error)
    }
}

/// A credential bound to the creating authority instance and its current grant.
#[derive(Clone)]
pub struct Principal {
    owner: Weak<Inner>,
    grant: GrantId,
}

impl Principal {
    pub fn grant(&self) -> GrantId {
        self.grant
    }
}

#[derive(Clone)]
pub struct Authority {
    inner: Arc<Inner>,
}

struct Inner {
    state: Mutex<State>,
    settings: Option<Arc<Mutex<SettingsStore>>>,
    local_grant: Option<GrantId>,
    kdf: Arc<Semaphore>,
    changed: watch::Sender<()>,
}

struct State {
    accounts: Option<AccountDocument>,
    revisions: BTreeMap<Identifier, GrantId>,
    grants: BTreeMap<GrantId, Grant>,
    pending: Option<Target>,
    quarantined: BTreeMap<Identifier, Target>,
    dummy: PasswordRecord,
}

impl Authority {
    /// Local authority exists only when this explicit startup constructor was used.
    pub fn local() -> Result<Self, Error> {
        let mut state = State::empty();
        let id = allocate_generation()?;
        state.grants.insert(id, Grant::local());
        Ok(Self::new(state, None, Some(id)))
    }

    /// Use the settings owner's lock and fail closed if the account document is missing.
    pub fn authenticated(settings: SettingsStore) -> Result<Self, Error> {
        let accounts = settings.load_accounts()?;
        let mut state = State::empty();
        state.dummy.salt = random()?;
        state.dummy.digest = random()?;
        for account in &accounts.accounts {
            state.install_account(account)?;
        }
        state.accounts = Some(accounts);
        Ok(Self::new(state, Some(Arc::new(Mutex::new(settings))), None))
    }

    fn new(
        state: State,
        settings: Option<Arc<Mutex<SettingsStore>>>,
        local_grant: Option<GrantId>,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                state: Mutex::new(state),
                settings,
                local_grant,
                kdf: Arc::new(Semaphore::new(PASSWORD_WORKERS)),
                changed: watch::channel(()).0,
            }),
        }
    }

    pub fn is_local(&self) -> bool {
        self.inner.local_grant.is_some()
    }

    pub(crate) fn settings(&self) -> Option<Arc<Mutex<SettingsStore>>> {
        self.inner.settings.clone()
    }

    pub fn local_principal(&self) -> Option<Principal> {
        self.inner.local_grant.map(|grant| self.mint(grant))
    }

    #[cfg(test)]
    pub(crate) fn expire_test_cookie(&self, id: GrantId) {
        let mut state = self.state().unwrap();
        let GrantKind::Cookie { expires, .. } = &mut state.grants.get_mut(&id).unwrap().kind else {
            panic!("test grant must be a cookie");
        };
        *expires = Instant::now();
    }

    pub fn authenticate(
        &self,
        kind: CredentialKind,
        credential: &Credential,
    ) -> Result<Principal, Error> {
        let digest = credential.digest();
        let state = self.state()?;
        let now = Instant::now();
        state
            .grants
            .iter()
            .find_map(|(id, grant)| {
                (grant.kind.credential_matches(kind, &digest) && state.active(*id, now).is_ok())
                    .then(|| self.mint(*id))
            })
            .ok_or(Error::InvalidCredential)
    }

    pub async fn login(&self, id: Identifier, password: Zeroizing<Vec<u8>>) -> LoginAttempt {
        let mut expired = Vec::new();
        let result = self
            .verify_login(&id, password)
            .await
            .and_then(|revision| self.issue_cookie(&id, revision, Instant::now(), &mut expired));
        LoginAttempt { result, expired }
    }

    async fn verify_login(
        &self,
        id: &Identifier,
        password: Zeroizing<Vec<u8>>,
    ) -> Result<GrantId, Error> {
        validate_password(&password).map_err(|_| Error::InvalidCredential)?;
        let proof = self.password_proof(id)?;
        let correct = self
            .run_kdf(move || {
                let derived = Zeroizing::new(derive_password(&password, &proof.password.salt)?);
                Ok(bool::from(derived.ct_eq(&proof.password.digest)))
            })
            .await?;
        proof
            .revision
            .filter(|_| correct)
            .ok_or(Error::InvalidCredential)
    }

    fn password_proof(&self, id: &Identifier) -> Result<PasswordProof, Error> {
        let state = self.state()?;
        let accounts = state.accounts.as_ref().ok_or(Error::Forbidden)?;
        let account = accounts.accounts.iter().find(|account| &account.id == id);
        Ok(match account {
            Some(account) => PasswordProof {
                revision: state.revisions.get(id).copied(),
                password: account.password.clone(),
            },
            None => PasswordProof {
                revision: None,
                password: state.dummy.clone(),
            },
        })
    }

    fn issue_cookie(
        &self,
        id: &Identifier,
        revision: GrantId,
        now: Instant,
        expired: &mut Vec<GrantId>,
    ) -> Result<Login, Error> {
        let credential = Credential::generate()?;
        let digest = credential.digest();
        let mut state = self.state()?;
        if state.revisions.get(id) != Some(&revision)
            || state
                .pending
                .as_ref()
                .is_some_and(|pending| &pending.user == id)
            || state.quarantined.contains_key(id)
        {
            return Err(Error::InvalidCredential);
        }
        state.grants.retain(|id, grant| {
            let retire = !grant.retiring && grant.operations == 0 && grant.kind.expired(now);
            if retire {
                expired.push(*id);
            }
            !retire
        });
        let mut count = 0;
        let mut user_count = 0;
        for grant in state.grants.values() {
            if let GrantKind::Cookie {
                digest: existing, ..
            } = &grant.kind
            {
                if digest.ct_eq(existing).into() {
                    return Err(Error::Unavailable);
                }
                count += 1;
                user_count += usize::from(grant.user() == Some(id));
            }
        }
        if count >= COOKIE_LIMIT || user_count >= USER_COOKIE_LIMIT {
            return Err(Error::Capacity);
        }
        let account = state
            .accounts
            .as_ref()
            .and_then(|accounts| accounts.accounts.iter().find(|account| &account.id == id))
            .ok_or(Error::InvalidCredential)?;
        let grant = Grant::new(
            account,
            GrantKind::Cookie {
                digest,
                expires: now + COOKIE_LIFETIME,
            },
        );
        let grant_id = allocate_generation()?;
        state.grants.insert(grant_id, grant);
        Ok(Login {
            principal: self.mint(grant_id),
            credential,
        })
    }

    pub fn actor(&self, principal: &Principal) -> Result<Actor, Error> {
        let id = self.check_owner(principal)?;
        let state = self.state()?;
        Ok(state.active(id, Instant::now())?.actor.clone())
    }

    /// Admit at the point of execution. A terminal operation can also pin its creator.
    pub fn admit(
        &self,
        principal: &Principal,
        creator: Option<GrantId>,
    ) -> Result<OperationPermit, Error> {
        let requester = self.check_owner(principal)?;
        grants::admit(
            &self.inner,
            [Some(requester), creator.filter(|&id| id != requester)],
        )
    }

    /// Queue a prepared response while the same lock still protects the proof.
    /// Dropped receivers only discard the response, and never cancel owned operations.
    pub fn publish<T>(
        &self,
        principal: &Principal,
        creator: Option<GrantId>,
        response: T,
        sender: oneshot::Sender<T>,
    ) -> Result<(), Error> {
        self.publish_many(principal, creator.as_slice(), response, sender)
    }

    pub(crate) fn publish_many<T>(
        &self,
        principal: &Principal,
        creators: &[GrantId],
        response: T,
        sender: oneshot::Sender<T>,
    ) -> Result<(), Error> {
        let requester = self.check_owner(principal)?;
        let state = self.state()?;
        let now = Instant::now();
        state.active(requester, now)?;
        for id in creators {
            state.active(*id, now)?;
        }
        let delivery = sender.send(response);
        drop(state);
        drop(delivery);
        Ok(())
    }

    fn check_owner(&self, principal: &Principal) -> Result<GrantId, Error> {
        if Weak::ptr_eq(&principal.owner, &Arc::downgrade(&self.inner)) {
            Ok(principal.grant)
        } else {
            Err(Error::InvalidCredential)
        }
    }

    fn mint(&self, grant: GrantId) -> Principal {
        Principal {
            owner: Arc::downgrade(&self.inner),
            grant,
        }
    }

    fn state(&self) -> Result<std::sync::MutexGuard<'_, State>, Error> {
        self.inner.state.lock().map_err(|_| Error::Unavailable)
    }

    async fn run_kdf<T: Send + 'static>(
        &self,
        derive: impl FnOnce() -> Result<T, SettingsError> + Send + 'static,
    ) -> Result<T, Error> {
        let permit = self
            .inner
            .kdf
            .clone()
            .try_acquire_owned()
            .map_err(|_| Error::Busy)?;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            derive()
        })
        .await
        .map_err(|_| Error::Unavailable)?
        .map_err(Into::into)
    }

    async fn new_password(&self, password: Zeroizing<Vec<u8>>) -> Result<PasswordRecord, Error> {
        validate_password(&password)?;
        self.run_kdf(move || hash_password(&password)).await
    }
}

struct PasswordProof {
    revision: Option<GrantId>,
    password: PasswordRecord,
}

impl State {
    fn empty() -> Self {
        Self {
            accounts: None,
            revisions: BTreeMap::new(),
            grants: BTreeMap::new(),
            pending: None,
            quarantined: BTreeMap::new(),
            dummy: PasswordRecord {
                salt: [0; 16],
                digest: [0; 32],
            },
        }
    }

    fn install_account(
        &mut self,
        account: &crate::settings::accounts::Account,
    ) -> Result<(), Error> {
        let generation = allocate_generation()?;
        self.revisions.insert(account.id.clone(), generation);
        if let Some(digest) = account.bearer_digest {
            self.grants
                .insert(generation, Grant::new(account, GrantKind::Bearer(digest)));
        }
        Ok(())
    }

    fn active(&self, id: GrantId, now: Instant) -> Result<&Grant, Error> {
        let grant = self.grants.get(&id).ok_or(Error::InvalidCredential)?;
        if grant.retiring
            || grant.kind.expired(now)
            || self
                .pending
                .as_ref()
                .is_some_and(|pending| pending.includes(grant))
            || grant
                .user()
                .and_then(|id| self.quarantined.get(id))
                .is_some_and(|target| target.includes(grant))
        {
            return Err(Error::InvalidCredential);
        }
        Ok(grant)
    }

    fn require_admin(&self, grant: GrantId) -> Result<&Grant, Error> {
        let grant = self.active(grant, Instant::now())?;
        if matches!(grant.actor, Actor::Administrator(_)) {
            Ok(grant)
        } else {
            Err(Error::Forbidden)
        }
    }
}

fn random<const N: usize>() -> Result<[u8; N], Error> {
    let mut bytes = [0; N];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| Error::Unavailable)?;
    Ok(bytes)
}

fn allocate_generation() -> Result<GrantId, Error> {
    NEXT_GENERATION
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
        .map(GrantId)
        .map_err(|_| Error::Capacity)
}
