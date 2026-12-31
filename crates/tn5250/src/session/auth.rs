//! The Telnet owner accepts only an explicitly supplied substitute bound to its server seed.
use crate::{AuthOutcome, Utf16, telnet::options::AuthMode};
use std::{fmt, future::Future, pin::Pin};

/// The configured IBM i password level determines the substitute's wire size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubstituteKind {
    Des,
    Sha1,
    Sha512,
}
impl SubstituteKind {
    const fn length(self) -> usize {
        match self {
            Self::Des => 8,
            Self::Sha1 => 20,
            Self::Sha512 => 64,
        }
    }
}

/// A provider failure deliberately has no dependency diagnostic or credential content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthError {
    ProviderFailed,
    MissingSeed,
    IncorrectProofSize,
    RequestLimit,
}

/// A proof is only consumed inside the originating Telnet exchange.
pub struct AuthResponse {
    client_seed: [u8; 8],
    substitute: Vec<u8>,
}
impl AuthResponse {
    /// Construct a bounded proof with the configured method's size.
    pub fn new(
        kind: SubstituteKind,
        client_seed: [u8; 8],
        substitute: Vec<u8>,
    ) -> Result<Self, AuthError> {
        if substitute.len() != kind.length() {
            return Err(AuthError::IncorrectProofSize);
        }
        Ok(Self {
            client_seed,
            substitute,
        })
    }
}
impl fmt::Debug for AuthResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AuthResponse { redacted }")
    }
}

/// A provider retains credentials outside the wire codec for the duration of one session.
pub trait AuthProvider: Send {
    fn respond(&mut self, server_seed: [u8; 8]) -> AuthFuture<'_>;
}

/// Providers must yield to the runtime so the owner's deadline can cancel the operation.
pub type AuthFuture<'a> =
    Pin<Box<dyn Future<Output = Result<AuthResponse, AuthError>> + Send + 'a>>;

/// An explicit authentication provider is scoped to this configuration and never cloned by the session.
pub struct Authentication {
    user: Utf16,
    kind: Option<SubstituteKind>,
    provider: Box<dyn AuthProvider>,
}
impl Authentication {
    /// Keep the supplied identity private and prepare it with the normal Telnet name rules.
    pub fn new(user: Utf16, kind: SubstituteKind, provider: impl AuthProvider + 'static) -> Self {
        Self {
            user,
            kind: Some(kind),
            provider: Box::new(provider),
        }
    }

    /// Construct a provider whose substitute width is determined dynamically from the host's password level.
    pub fn new_dynamic(user: Utf16, provider: impl AuthProvider + 'static) -> Self {
        Self {
            user,
            kind: None,
            provider: Box::new(provider),
        }
    }

    pub(crate) fn into_wire(self) -> (AuthMode, Challenge) {
        (
            AuthMode::Provider { user: self.user },
            Challenge {
                kind: self.kind,
                provider: self.provider,
                requests: 0,
            },
        )
    }
}

pub(crate) struct Challenge {
    kind: Option<SubstituteKind>,
    provider: Box<dyn AuthProvider>,
    requests: u8,
}
impl Challenge {
    /// Repeated NEW-ENVIRON requests cannot retain credentials indefinitely.
    pub(crate) async fn response(
        &mut self,
        seed: Option<[u8; 8]>,
    ) -> Result<AuthOutcome, AuthError> {
        let seed = seed.ok_or(AuthError::MissingSeed)?;
        if self.requests >= 2 {
            return Err(AuthError::RequestLimit);
        }
        self.requests += 1;
        let response = match self.provider.respond(seed).await {
            Ok(response) => response,
            Err(AuthError::ProviderFailed) => {
                // Fall back to empty IBMSUBSPW so the IBM i host shows the manual Sign On screen
                // when Sign-on Server (449/8476/9476) is unreachable or blocked.
                return Ok(AuthOutcome::Failed {
                    client_seed: [0u8; 8],
                });
            }
            Err(error) => return Err(error),
        };
        if let Some(kind) = self.kind
            && response.substitute.len() != kind.length()
        {
            return Err(AuthError::IncorrectProofSize);
        }
        Ok(AuthOutcome::Ready {
            client_seed: response.client_seed,
            substitute: response.substitute,
        })
    }
}
