use super::{
    Authority, Credential, Error, Grant, GrantId, GrantKind, OperationPermit, Principal, Role,
    State, allocate_generation, grants::wait_drained,
};
use crate::settings::{
    CommitStatus, Identifier, SettingsError,
    accounts::{Account, AccountDocument, PasswordRecord},
};
use zeroize::Zeroizing;

pub enum AccountChange {
    Create {
        id: Identifier,
        role: Role,
        password: Zeroizing<Vec<u8>>,
    },
    SetRole {
        id: Identifier,
        role: Role,
    },
    SetPassword {
        id: Identifier,
        password: Zeroizing<Vec<u8>>,
    },
    Delete {
        id: Identifier,
    },
    IssueBearer {
        id: Identifier,
    },
    RevokeBearer {
        id: Identifier,
    },
}

impl AccountChange {
    fn target(&self) -> &Identifier {
        match self {
            Self::Create { id, .. }
            | Self::SetRole { id, .. }
            | Self::SetPassword { id, .. }
            | Self::Delete { id }
            | Self::IssueBearer { id }
            | Self::RevokeBearer { id } => id,
        }
    }
}

pub struct AccountSummary {
    pub id: Identifier,
    pub role: Role,
    pub has_bearer: bool,
}

pub struct UpdateResult {
    pub storage: CommitStatus,
    pub bearer: Option<Credential>,
    pub retired: Vec<GrantId>,
}

pub struct AccountUpdate {
    authority: Authority,
    candidate: Option<Candidate>,
    // When administering another subject, keep the actor's admission alive
    // through persistence. Self-updates must never wait for their own permit.
    _actor: Option<OperationPermit>,
}

struct Candidate {
    document: AccountDocument,
    target: Target,
    revision: GrantId,
    bearer: Option<Credential>,
    creating: bool,
}

#[derive(Clone)]
pub(super) struct Target {
    pub(super) user: Identifier,
    effect: Effect,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Effect {
    All,
    Bearer,
}

impl Target {
    pub(super) fn includes(&self, grant: &Grant) -> bool {
        grant.user() == Some(&self.user)
            && (self.effect == Effect::All || matches!(grant.kind, GrantKind::Bearer(_)))
    }
}

impl Authority {
    pub fn list_accounts(&self, principal: &Principal) -> Result<Vec<AccountSummary>, Error> {
        let actor = self.check_owner(principal)?;
        let state = self.state()?;
        state.require_admin(actor)?;
        Ok(state
            .accounts
            .as_ref()
            .ok_or(Error::Forbidden)?
            .accounts
            .iter()
            .map(|account| AccountSummary {
                id: account.id.clone(),
                role: account.role,
                has_bearer: account.bearer_digest.is_some(),
            })
            .collect())
    }

    pub fn has_own_bearer(&self, principal: &Principal) -> Result<bool, Error> {
        let actor = self.check_owner(principal)?;
        let state = self.state()?;
        let active = state.active(actor, std::time::Instant::now())?;
        let target_id = match &active.actor {
            crate::settings::Actor::Administrator(id) | crate::settings::Actor::User(id) => id,
            crate::settings::Actor::Local => return Ok(false),
        };
        let Some(accounts) = state.accounts.as_ref() else {
            return Ok(false);
        };
        Ok(accounts
            .accounts
            .iter()
            .find(|a| a.id == *target_id)
            .is_some_and(|a| a.bearer_digest.is_some()))
    }

    pub async fn begin_account_update(
        &self,
        principal: &Principal,
        change: AccountChange,
    ) -> Result<AccountUpdate, Error> {
        let actor = self.check_owner(principal)?;
        let prior_revision = {
            let state = self.state()?;
            let active = state.active(actor, std::time::Instant::now())?;
            let self_bearer = matches!(
                (&change, &active.actor),
                (
                    AccountChange::IssueBearer { id } | AccountChange::RevokeBearer { id },
                    crate::settings::Actor::User(user)
                        | crate::settings::Actor::Administrator(user)
                ) if user == id
            );
            let self_password = matches!(
                (&change, &active.actor),
                (
                    AccountChange::SetPassword { id, .. },
                    crate::settings::Actor::User(user)
                        | crate::settings::Actor::Administrator(user)
                ) if user == id
            );
            if !self_bearer && !self_password {
                state.require_admin(actor)?;
            }
            state.revisions.get(change.target()).copied()
        };
        let (user, effect, prepared) = match change {
            AccountChange::Create { id, role, password } => (
                id,
                Effect::All,
                Prepared::Create(role, self.new_password(password).await?),
            ),
            AccountChange::SetRole { id, role } => (id, Effect::All, Prepared::SetRole(role)),
            AccountChange::SetPassword { id, password } => (
                id,
                Effect::All,
                Prepared::SetPassword(self.new_password(password).await?),
            ),
            AccountChange::Delete { id } => (id, Effect::All, Prepared::Delete),
            AccountChange::IssueBearer { id } => (
                id,
                Effect::Bearer,
                Prepared::IssueBearer(Credential::generate()?),
            ),
            AccountChange::RevokeBearer { id } => (id, Effect::Bearer, Prepared::RevokeBearer),
        };
        self.begin_prepared_update(actor, Target { user, effect }, prior_revision, prepared)
    }

    fn begin_prepared_update(
        &self,
        actor_id: GrantId,
        target: Target,
        prior_revision: Option<GrantId>,
        prepared: Prepared,
    ) -> Result<AccountUpdate, Error> {
        let mut state = self.state()?;
        let actor = {
            let active = state.active(actor_id, std::time::Instant::now())?;
            let is_self_allowed = matches!(
                (&prepared, &active.actor),
                (
                    Prepared::IssueBearer(_)
                        | Prepared::RevokeBearer
                        | Prepared::SetPassword(_),
                    crate::settings::Actor::User(user)
                        | crate::settings::Actor::Administrator(user)
                ) if user == &target.user
            );
            if is_self_allowed {
                active
            } else {
                state.require_admin(actor_id)?
            }
        };
        let affects_actor = target.includes(actor);
        if affects_actor && matches!(prepared, Prepared::IssueBearer(_)) {
            return Err(Error::Forbidden);
        }
        if state.pending.is_some() || state.quarantined.contains_key(&target.user) {
            return Err(Error::Busy);
        }
        // Password derivation can yield to an account change. Reusing an ID cannot retarget it.
        if state.revisions.get(&target.user).copied() != prior_revision {
            return Err(Error::Conflict);
        }
        let mut document = state.accounts.as_ref().ok_or(Error::Forbidden)?.clone();
        let creating = matches!(&prepared, Prepared::Create(..));
        let bearer = prepared.apply(&mut document, &target.user)?;
        document.validate()?;
        let revision = allocate_generation()?;
        let actor = (!affects_actor)
            .then(|| OperationPermit::register(&self.inner, &mut state, [Some(actor_id), None]));
        state.pending = Some(target.clone());
        Ok(AccountUpdate {
            authority: self.clone(),
            candidate: Some(Candidate {
                document,
                target,
                revision,
                bearer,
                creating,
            }),
            _actor: actor,
        })
    }

    /// Reopen admission only after the operation owner has proved its work is retired.
    pub fn resume_drained_quarantines(&self) -> Result<(), Error> {
        let mut state = self.state()?;
        let State {
            grants,
            quarantined,
            ..
        } = &mut *state;
        quarantined.retain(|_, target| !drained(grants.values(), target));
        Ok(())
    }
}

enum Prepared {
    Create(Role, PasswordRecord),
    SetRole(Role),
    SetPassword(PasswordRecord),
    Delete,
    IssueBearer(Credential),
    RevokeBearer,
}

impl Prepared {
    fn apply(
        self,
        document: &mut AccountDocument,
        id: &Identifier,
    ) -> Result<Option<Credential>, Error> {
        let existing = document
            .accounts
            .iter()
            .position(|account| &account.id == id);
        if let Self::Create(role, password) = self {
            if existing.is_some() {
                return Err(SettingsError::DuplicateIdentifier.into());
            }
            document.accounts.push(Account {
                id: id.clone(),
                role,
                password,
                bearer_digest: None,
            });
            return Ok(None);
        }
        let index = existing.ok_or(Error::AccountMissing)?;
        let account = &mut document.accounts[index];
        match self {
            Self::SetRole(role) => {
                account.role = role;
                account.bearer_digest = None;
            }
            Self::SetPassword(password) => {
                account.password = password;
                account.bearer_digest = None;
            }
            Self::Delete => {
                document.accounts.remove(index);
            }
            Self::IssueBearer(credential) => {
                account.bearer_digest = Some(credential.digest());
                return Ok(Some(credential));
            }
            Self::RevokeBearer => account.bearer_digest = None,
            Self::Create(..) => unreachable!("handled creation"),
        }
        Ok(None)
    }
}

impl AccountUpdate {
    pub fn affected_grants(&self) -> Result<Vec<GrantId>, Error> {
        let state = self.authority.state()?;
        let target = &self.candidate.as_ref().expect("pending update").target;
        Ok(state
            .grants
            .iter()
            .filter_map(|(id, grant)| target.includes(grant).then_some(*id))
            .collect())
    }

    pub async fn wait_drained(&self, deadline: tokio::time::Instant) -> Result<(), Error> {
        let target = &self.candidate.as_ref().expect("pending update").target;
        wait_drained(&self.authority, deadline, |state| is_drained(state, target)).await
    }

    /// Abandon this update and release its writer slot without reopening its grants.
    pub fn quarantine(mut self) -> Result<(), Error> {
        let mut state = self.authority.state()?;
        let candidate = self.candidate.take().expect("pending update");
        let id = candidate.target.user.clone();
        state.quarantined.insert(id, candidate.target);
        state.pending = None;
        Ok(())
    }

    /// Run on the same owned blocking task through storage and RAM publication.
    pub fn commit(mut self) -> Result<UpdateResult, Error> {
        let candidate = self.candidate.as_ref().expect("pending update");
        if !is_drained(&*self.authority.state()?, &candidate.target) {
            return Err(Error::Busy);
        }
        let settings = self
            .authority
            .inner
            .settings
            .as_ref()
            .ok_or(Error::Forbidden)?;
        let storage = settings
            .lock()
            .map_err(|_| Error::Unavailable)?
            .persist_accounts(
                &candidate.document,
                candidate.creating.then_some(&candidate.target.user),
            )?;
        let candidate = self.candidate.take().expect("persisted update");
        let mut state = self.authority.state()?;
        let mut retired = Vec::new();
        state.grants.retain(|id, grant| {
            let keep = !candidate.target.includes(grant);
            if !keep {
                retired.push(*id);
            }
            keep
        });
        let id = candidate.target.user;
        if let Some(account) = candidate
            .document
            .accounts
            .iter()
            .find(|account| account.id == id)
        {
            state.revisions.insert(id, candidate.revision);
            if let Some(digest) = account.bearer_digest {
                state.grants.insert(
                    candidate.revision,
                    Grant::new(account, GrantKind::Bearer(digest)),
                );
            }
        } else {
            state.revisions.remove(&id);
        }
        state.accounts = Some(candidate.document);
        state.pending = None;
        Ok(UpdateResult {
            storage,
            bearer: candidate.bearer,
            retired,
        })
    }
}

fn is_drained(state: &State, target: &Target) -> bool {
    drained(state.grants.values(), target)
}

fn drained<'a>(mut grants: impl Iterator<Item = &'a Grant>, target: &Target) -> bool {
    grants.all(|grant| !target.includes(grant) || grant.operations == 0)
}

impl Drop for AccountUpdate {
    fn drop(&mut self) {
        if self.candidate.is_some()
            && let Ok(mut state) = self.authority.state()
        {
            state.pending = None;
        }
    }
}
