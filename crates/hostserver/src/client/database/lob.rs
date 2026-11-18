//! Public locator capabilities carry local identity and generation without exposing wire handles.
use super::registry::Token;
use std::fmt;

/// An input locator belongs to one prepared statement and marker.
/// Dropping the token leaves the locator tracked for explicit cleanup.
/// ```compile_fail
/// use ts5250_hostserver::client::database::InputLobToken;
/// fn duplicate(token: InputLobToken) { let _ = token.clone(); }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::client::database::InputLobToken;
/// fn forge() -> InputLobToken { InputLobToken { inner: todo!() } }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::client::database::InputLobToken;
/// fn serialize(token: &InputLobToken) { let _ = serde_json::to_string(token); }
/// ```
pub struct InputLobToken {
    #[cfg_attr(
        not(test),
        allow(dead_code, reason = "04-lob-stream T3 connects input bindings")
    )]
    pub(super) inner: Token,
}

/// An output locator belongs to one result and column.
/// Ordinary row advancement and EOF do not revoke it.
/// ```compile_fail
/// use ts5250_hostserver::client::database::OutputLobToken;
/// fn duplicate(token: OutputLobToken) { let _ = token.clone(); }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::client::database::OutputLobToken;
/// fn forge() -> OutputLobToken { OutputLobToken { inner: todo!() } }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::client::database::OutputLobToken;
/// fn serialize(token: &OutputLobToken) { let _ = serde_json::to_string(token); }
/// ```
pub struct OutputLobToken {
    #[cfg_attr(
        not(test),
        allow(dead_code, reason = "04-lob-stream T3 connects returned rows")
    )]
    pub(super) inner: Token,
}

impl fmt::Debug for InputLobToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("InputLobToken { redacted }")
    }
}
impl fmt::Debug for OutputLobToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("OutputLobToken { redacted }")
    }
}
