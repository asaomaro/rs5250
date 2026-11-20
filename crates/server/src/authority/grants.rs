use super::{Authority, Error, Inner, Principal, State, random};
use crate::settings::{Actor, Identifier, accounts::Account};
use ring::digest::{SHA256, digest};
use std::{sync::Arc, time::Instant};
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

/// Unique for the lifetime of one authority instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GrantId(pub(super) u64);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CredentialKind {
    Cookie,
    Bearer,
}

/// Wire credentials are opaque, fixed-length and absent from Debug and state snapshots.
pub struct Credential(Zeroizing<[u8; 32]>);

impl Credential {
    pub fn parse(value: &str) -> Result<Self, Error> {
        fn nibble(byte: u8) -> Result<u8, Error> {
            match byte {
                b'0'..=b'9' => Ok(byte - b'0'),
                b'a'..=b'f' => Ok(byte - b'a' + 10),
                _ => Err(Error::InvalidCredential),
            }
        }

        if value.len() != 64 {
            return Err(Error::InvalidCredential);
        }
        let mut bytes = Zeroizing::new([0; 32]);
        let (pairs, _) = value.as_bytes().as_chunks::<2>();
        for (decoded, pair) in bytes.iter_mut().zip(pairs) {
            *decoded = (nibble(pair[0])? << 4) | nibble(pair[1])?;
        }
        Ok(Self(bytes))
    }

    pub fn to_hex(&self) -> Zeroizing<String> {
        let alphabet = b"0123456789abcdef";
        let mut text = Zeroizing::new(String::with_capacity(64));
        for byte in self.0.iter() {
            text.push(char::from(alphabet[(byte >> 4) as usize]));
            text.push(char::from(alphabet[(byte & 15) as usize]));
        }
        text
    }

    pub(super) fn generate() -> Result<Self, Error> {
        Ok(Self(Zeroizing::new(random()?)))
    }

    pub(super) fn digest(&self) -> [u8; 32] {
        digest(&SHA256, &*self.0)
            .as_ref()
            .try_into()
            .expect("SHA-256 output")
    }
}

pub struct Login {
    pub principal: Principal,
    pub credential: Credential,
}

/// Even a capacity failure returns the idle expired grants that must be closed.
pub struct LoginAttempt {
    pub result: Result<Login, Error>,
    pub expired: Vec<GrantId>,
}

pub(super) enum GrantKind {
    Local,
    Cookie { digest: [u8; 32], expires: Instant },
    Bearer([u8; 32]),
}

impl GrantKind {
    pub(super) fn expired(&self, now: Instant) -> bool {
        matches!(self, Self::Cookie { expires, .. } if *expires <= now)
    }

    pub(super) fn credential_matches(&self, kind: CredentialKind, proof: &[u8; 32]) -> bool {
        match (self, kind) {
            (Self::Cookie { digest, .. }, CredentialKind::Cookie)
            | (Self::Bearer(digest), CredentialKind::Bearer) => digest.ct_eq(proof).into(),
            _ => false,
        }
    }
}

pub(super) struct Grant {
    pub(super) actor: Actor,
    pub(super) kind: GrantKind,
    pub(super) operations: usize,
    pub(super) retiring: bool,
}

impl Grant {
    pub(super) fn local() -> Self {
        Self {
            actor: Actor::Local,
            kind: GrantKind::Local,
            operations: 0,
            retiring: false,
        }
    }

    pub(super) fn new(account: &Account, kind: GrantKind) -> Self {
        let actor = match account.role {
            super::Role::Administrator => Actor::Administrator(account.id.clone()),
            super::Role::User => Actor::User(account.id.clone()),
        };
        Self {
            actor,
            kind,
            operations: 0,
            retiring: false,
        }
    }

    pub(super) fn user(&self) -> Option<&Identifier> {
        match &self.actor {
            Actor::Administrator(id) | Actor::User(id) => Some(id),
            Actor::Local => None,
        }
    }
}

/// The owned effect retains this until it finishes or its owner is proven retired.
pub struct OperationPermit {
    inner: Arc<Inner>,
    ids: [Option<GrantId>; 2],
}

impl OperationPermit {
    pub(super) fn register(
        inner: &Arc<Inner>,
        state: &mut State,
        ids: [Option<GrantId>; 2],
    ) -> Self {
        for id in ids.into_iter().flatten() {
            state
                .grants
                .get_mut(&id)
                .expect("admitted grant")
                .operations += 1;
        }
        Self {
            inner: inner.clone(),
            ids,
        }
    }
}

pub(super) fn admit(
    inner: &Arc<Inner>,
    ids: [Option<GrantId>; 2],
) -> Result<OperationPermit, Error> {
    let mut state = inner.state.lock().map_err(|_| Error::Unavailable)?;
    let now = Instant::now();
    for id in ids.into_iter().flatten() {
        state.active(id, now)?;
    }
    Ok(OperationPermit::register(inner, &mut state, ids))
}

impl Drop for OperationPermit {
    fn drop(&mut self) {
        if let Ok(mut state) = self.inner.state.lock() {
            for id in self.ids.into_iter().flatten() {
                state
                    .grants
                    .get_mut(&id)
                    .expect("permit pins grant")
                    .operations -= 1;
            }
            self.inner.changed.send_replace(());
        }
    }
}

pub struct CookieRevocation {
    authority: Authority,
    pending: Option<GrantId>,
}

impl Authority {
    pub fn begin_logout(&self, principal: &Principal) -> Result<CookieRevocation, Error> {
        let id = self.check_owner(principal)?;
        let mut state = self.state()?;
        if !matches!(
            state.active(id, Instant::now())?.kind,
            GrantKind::Cookie { .. }
        ) {
            return Err(Error::Forbidden);
        }
        Ok(self.retire_cookie(&mut state, id))
    }

    pub fn begin_expirations(&self) -> Result<Vec<CookieRevocation>, Error> {
        self.begin_expirations_at(Instant::now())
    }

    pub(super) fn begin_expirations_at(
        &self,
        now: Instant,
    ) -> Result<Vec<CookieRevocation>, Error> {
        let mut state = self.state()?;
        let expired: Vec<_> = state
            .grants
            .iter()
            .filter_map(|(id, grant)| (!grant.retiring && grant.kind.expired(now)).then_some(*id))
            .collect();
        Ok(expired
            .into_iter()
            .map(|id| self.retire_cookie(&mut state, id))
            .collect())
    }

    fn retire_cookie(&self, state: &mut State, id: GrantId) -> CookieRevocation {
        state
            .grants
            .get_mut(&id)
            .expect("identified cookie")
            .retiring = true;
        CookieRevocation {
            authority: self.clone(),
            pending: Some(id),
        }
    }
}

impl CookieRevocation {
    pub fn grant(&self) -> GrantId {
        self.pending.expect("uncommitted cookie")
    }

    pub async fn wait_drained(&self, deadline: tokio::time::Instant) -> Result<(), Error> {
        wait_drained(&self.authority, deadline, |state| {
            state
                .grants
                .get(&self.grant())
                .is_none_or(|grant| grant.operations == 0)
        })
        .await
    }

    pub fn commit(mut self) -> Result<(), Error> {
        let mut state = self.authority.state()?;
        let grant = self.grant();
        if state
            .grants
            .get(&grant)
            .is_some_and(|grant| grant.operations > 0)
        {
            return Err(Error::Busy);
        }
        state.grants.remove(&grant);
        self.pending = None;
        Ok(())
    }
}

impl Drop for CookieRevocation {
    fn drop(&mut self) {
        if let Some(id) = self.pending.take()
            && let Ok(mut state) = self.authority.state()
            && let Some(grant) = state.grants.get_mut(&id)
        {
            grant.retiring = false;
        }
    }
}

pub(super) async fn wait_drained(
    authority: &Authority,
    deadline: tokio::time::Instant,
    drained: impl Fn(&State) -> bool,
) -> Result<(), Error> {
    let mut change = authority.inner.changed.subscribe();
    loop {
        let ready = drained(&*authority.state()?);
        if ready {
            return Ok(());
        }
        tokio::time::timeout_at(deadline, change.changed())
            .await
            .map_err(|_| Error::Busy)?
            .map_err(|_| Error::Unavailable)?;
    }
}
