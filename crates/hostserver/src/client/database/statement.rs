//! Statement capabilities deliberately expose no wire identifier or constructor.
use super::registry::Token;
use std::fmt;

/// A statement belonging to exactly one Database and one checked slot generation.
/// Dropping this capability performs no remote cleanup.
/// ```compile_fail
/// use ts5250_hostserver::client::database::StatementToken;
/// fn duplicate(token: StatementToken) { let _ = token.clone(); }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::client::database::StatementToken;
/// let token = StatementToken { inner: todo!() };
/// ```
/// ```compile_fail
/// use ts5250_hostserver::client::database::StatementToken;
/// fn serialize(token: &StatementToken) { let _ = serde_json::to_string(token); }
/// ```
pub struct StatementToken {
    pub(super) inner: Token,
}
impl fmt::Debug for StatementToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("StatementToken { redacted }")
    }
}
