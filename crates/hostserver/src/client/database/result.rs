//! Execution and cursor capabilities share Registry identity, never a numeric wire handle.
use super::registry::Token;
use std::fmt;

/// One bounded execution of a statement. A dropped token leaves its remote owner counted.
/// ```compile_fail
/// use ts5250_hostserver::client::database::ExecutionToken;
/// fn duplicate(token: ExecutionToken) { let _ = token.clone(); }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::client::database::ExecutionToken;
/// let token = ExecutionToken { inner: todo!() };
/// ```
/// ```compile_fail
/// use ts5250_hostserver::client::database::ExecutionToken;
/// fn serialize(token: &ExecutionToken) { let _ = serde_json::to_string(token); }
/// ```
pub struct ExecutionToken {
    pub(super) inner: Token,
}
/// A cursor result whose statement and execution must both remain locally valid.
/// ```compile_fail
/// use ts5250_hostserver::client::database::ResultToken;
/// fn duplicate(token: ResultToken) { let _ = token.clone(); }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::client::database::ResultToken;
/// let token = ResultToken { inner: todo!() };
/// ```
/// ```compile_fail
/// use ts5250_hostserver::client::database::ResultToken;
/// fn serialize(token: &ResultToken) { let _ = serde_json::to_string(token); }
/// ```
pub struct ResultToken {
    pub(super) inner: Token,
}
impl fmt::Debug for ExecutionToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ExecutionToken { redacted }")
    }
}
impl fmt::Debug for ResultToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ResultToken { redacted }")
    }
}
