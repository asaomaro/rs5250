//! Public locator capabilities carry local identity and generation without exposing wire handles.
use super::{
    Database, DatabaseFailure, DatabaseFailureCause, DatabaseStage, Deadline, StatementToken,
    local_failure, registry::Token,
};
use crate::{
    client::{Delivery, Phase},
    database::error::{DatabaseErrorKind as Kind, Result},
};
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

impl Database {
    /// Acquire an input marker's existing host locator without sending a request.
    pub fn create_input_lob(
        &mut self,
        statement: &StatementToken,
        marker: usize,
        deadline: Deadline,
    ) -> std::result::Result<InputLobToken, DatabaseFailure> {
        let stage = DatabaseStage::CreateInputLob;
        if !self.framed.is_open() {
            return Err(local_failure(Kind::Closed, stage, Delivery::NotSent, 0));
        }
        let absolute = deadline.absolute();
        absolute
            .check(Phase::DatabaseExchange, Delivery::NotSent)
            .map_err(|error| {
                DatabaseFailure::ready_input(DatabaseFailureCause::Transport(error.kind()), stage)
            })?;
        let result = (|| -> Result<_> {
            let mut lease = self.registry.counters.control.lease()?;
            let mut operation = lease.operation(&mut self.session)?;
            self.registry
                .resources
                .input_from_metadata(statement, marker, &mut operation)
        })();
        let token = match result {
            Ok(token) => token,
            Err(error) if matches!(error.kind(), Kind::Closed | Kind::Internal) => {
                self.framed.abort();
                return Err(local_failure(error.kind(), stage, Delivery::NotSent, 0));
            }
            Err(error) => return Err(DatabaseFailure::cursor_input(error.kind(), stage)),
        };
        if let Err(error) = absolute.check(Phase::DatabaseExchange, Delivery::NotSent) {
            // The registered host owner cannot be returned after the caller's deadline.
            self.framed.abort();
            return Err(DatabaseFailure::transport(error, stage, 0));
        }
        Ok(token)
    }
}
