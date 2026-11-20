use super::{Identifier, SettingsError};

/// The process chooses one authentication mode before settings are opened.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Authentication {
    Local,
    Authenticated,
}

/// The server's authenticated adapter constructs this value after validating identity.
#[derive(Clone, PartialEq, Eq)]
pub enum Actor {
    Local,
    Administrator(Identifier),
    User(Identifier),
}

/// Personal data has one explicit owner in authenticated mode and a separate local scope.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Scope {
    Shared,
    LocalPersonal,
    Owned(Identifier),
}

impl Authentication {
    /// Apply the same authorization to listing, resolution, updates and secret use.
    pub fn authorize(self, actor: &Actor, scope: &Scope) -> Result<(), SettingsError> {
        // Binding the actor to the configured mode prevents a missing identity from becoming local authority.
        let allowed = match (self, actor, scope) {
            (Self::Local, Actor::Local, Scope::Shared | Scope::LocalPersonal) => true,
            (Self::Authenticated, Actor::Administrator(_), Scope::Shared | Scope::Owned(_)) => true,
            (Self::Authenticated, Actor::User(actor), Scope::Owned(owner)) => actor == owner,
            _ => false,
        };
        if allowed {
            Ok(())
        } else {
            Err(SettingsError::Forbidden)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authorization_checks_mode_scope_and_ownership() {
        let alice = Identifier::new("alice").unwrap();
        let bob = Identifier::new("bob").unwrap();
        let admin = Actor::Administrator(Identifier::new("admin").unwrap());
        let actors = [Actor::Local, admin, Actor::User(alice.clone())];
        let scopes = [
            Scope::Shared,
            Scope::LocalPersonal,
            Scope::Owned(alice),
            Scope::Owned(bob),
        ];
        for (mode, expected) in [
            (
                Authentication::Local,
                [[true, true, false, false], [false; 4], [false; 4]],
            ),
            (
                Authentication::Authenticated,
                [
                    [false; 4],
                    [true, false, true, true],
                    [false, false, true, false],
                ],
            ),
        ] {
            for (actor, access) in actors.iter().zip(expected) {
                for (scope, allowed) in scopes.iter().zip(access) {
                    assert_eq!(
                        mode.authorize(actor, scope),
                        allowed.then_some(()).ok_or(SettingsError::Forbidden)
                    );
                }
            }
        }
    }
}
