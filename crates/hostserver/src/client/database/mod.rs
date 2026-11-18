//! Database admission policy; socket negotiation and resource operations are added by their owners.
mod options;
mod registry;
mod result;
mod statement;

pub use options::DatabaseOptions;
pub use result::{ExecutionToken, ResultToken};
pub use statement::StatementToken;

use crate::database::error::{DatabaseErrorKind, Result};
use std::{fmt, time::Duration};

/// One absolute operation deadline, shared unchanged across all inner exchanges.
/// Construct it when the operation is ready to start; waiting before use consumes its budget too.
/// ```compile_fail
/// use ts5250_hostserver::client::database::Deadline;
/// fn forge() -> Deadline { Deadline(todo!()) }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::client::database::Deadline;
/// let deadline = Deadline::after(std::time::Duration::from_secs(1)).unwrap();
/// let _ = deadline.absolute();
/// ```
#[derive(Clone, Copy)]
pub struct Deadline(super::config::Deadline);
impl Deadline {
    /// Admit a nonzero duration of at most one day before computing the absolute instant.
    pub fn after(duration: Duration) -> Result<Self> {
        if duration.is_zero() || duration > Duration::from_secs(86400) {
            return Err(DatabaseErrorKind::InvalidInput.into());
        }
        Ok(Self(super::config::Deadline::after(duration)))
    }
    /// Borrow the same absolute budget for each exchange rather than restarting its duration.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "20261117-native-hostserver-database/03-statement-client T4 shares this deadline"
        )
    )]
    pub(crate) const fn absolute(&self) -> super::config::Deadline {
        self.0
    }
}
impl fmt::Debug for Deadline {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Deadline { redacted }")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::{ClientErrorKind, Delivery, Phase};

    #[test]
    fn deadline_admission_has_exact_nonzero_one_day_boundaries() {
        for duration in [
            Duration::ZERO,
            Duration::from_secs(86400) + Duration::from_nanos(1),
        ] {
            assert_eq!(
                Deadline::after(duration).unwrap_err().kind(),
                DatabaseErrorKind::InvalidInput
            );
        }
        for duration in [Duration::from_nanos(1), Duration::from_secs(86400)] {
            assert!(Deadline::after(duration).is_ok());
        }
    }

    #[tokio::test]
    async fn repeated_inner_retrieval_keeps_the_original_absolute_expiry() {
        let deadline = Deadline::after(Duration::from_millis(20)).unwrap();
        let first = deadline.absolute();
        tokio::time::sleep(Duration::from_millis(30)).await;
        for inner in [first, deadline.absolute(), deadline.absolute()] {
            let error = inner.check(Phase::Exchange, Delivery::NotSent).unwrap_err();
            assert_eq!(error.kind(), ClientErrorKind::Timeout);
        }
    }
}
