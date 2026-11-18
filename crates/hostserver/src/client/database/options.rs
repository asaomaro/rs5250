//! Admission uses the pure SQL policy owners; no connection, credentials or library/RDB inference occurs here.
use crate::database::{
    attributes::{
        CommitmentControl, CompressionMode, DecimalLimits, ExtendedFormats, MAX_LOB_THRESHOLD,
        RelationalDatabaseName,
    },
    error::{DatabaseErrorKind as Kind, Result},
    limits::{DatabaseLimits, Resource},
};
use std::fmt;
use ts5250_ebcdic::strict::StrictCodec;

/// The two independent settings applied to a native SQL transaction conversation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TransactionOptions {
    auto_commit: bool,
    isolation: CommitmentControl,
}

impl TransactionOptions {
    /// Select both settings explicitly. Disabling auto-commit does not change isolation.
    pub const fn new(auto_commit: bool, isolation: CommitmentControl) -> Self {
        Self {
            auto_commit,
            isolation,
        }
    }

    /// Inspect the explicitly selected auto-commit setting.
    pub const fn auto_commit(self) -> bool {
        self.auto_commit
    }

    /// Inspect the explicitly selected commitment-control level.
    pub const fn isolation(self) -> CommitmentControl {
        self.isolation
    }
}

/// Immutable supported SQL policy. ISO date/time, precision 63 and true auto-commit mode 2
/// are required declarations; server acceptance is checked separately during open.
pub struct DatabaseOptions {
    ccsid: u16,
    limits: DatabaseLimits,
    transaction: TransactionOptions,
    formats: ExtendedFormats,
    compression: CompressionMode,
    rdb: Option<RelationalDatabaseName>,
    lob_threshold: Option<u32>,
}
impl DatabaseOptions {
    /// Validate explicit encoding, resource policy and isolation before any socket can be consumed.
    pub fn new(ccsid: u16, limits: DatabaseLimits, isolation: CommitmentControl) -> Result<Self> {
        StrictCodec::new(u32::from(ccsid)).map_err(|_| Kind::UnsupportedCcsid)?;
        if limits.get(Resource::FrameBytes) < 40 {
            return Err(Kind::InvalidInput.into());
        }
        Ok(Self {
            ccsid,
            limits,
            transaction: TransactionOptions::new(true, isolation),
            formats: ExtendedFormats::Extended,
            compression: CompressionMode::None,
            rdb: None,
            lob_threshold: None,
        })
    }
    /// Preserve the settings needed by the separate control socket without sharing mutable options.
    pub(super) fn copy_for_control(&self) -> Self {
        Self {
            ccsid: self.ccsid,
            limits: self.limits.clone(),
            transaction: self.transaction,
            formats: self.formats,
            compression: self.compression,
            rdb: self
                .rdb
                .as_ref()
                .map(RelationalDatabaseName::copy_for_control),
            lob_threshold: self.lob_threshold,
        }
    }

    /// Select an explicit canonical RDB name; no server name or library list is inferred.
    pub fn with_rdb(mut self, rdb: RelationalDatabaseName) -> Self {
        self.rdb = Some(rdb);
        self
    }
    /// Explicitly borrow the caller's bounded name owner.
    pub fn rdb(&self) -> Option<&RelationalDatabaseName> {
        self.rdb.as_ref()
    }
    /// Request the ACS inline LOB threshold in bytes (parent research F17).
    pub fn with_lob_threshold(mut self, bytes: u32) -> Result<Self> {
        if bytes > MAX_LOB_THRESHOLD {
            return Err(Kind::InvalidInput.into());
        }
        self.lob_threshold = Some(bytes);
        Ok(self)
    }

    /// Borrow the explicit threshold declaration for initial attribute negotiation.
    pub const fn lob_threshold(&self) -> Option<u32> {
        self.lob_threshold
    }

    /// Lower physical SQL admission to the consumed transport cap before any request allocation.
    pub(super) fn lower_frame_cap(&mut self, cap: usize) -> Result<()> {
        let mut settings = self.limits.settings();
        settings.set(
            Resource::FrameBytes,
            self.limits
                .get(Resource::FrameBytes)
                .min(u64::try_from(cap).map_err(|_| Kind::Overflow)?),
        );
        self.limits = DatabaseLimits::new(settings)?;
        Ok(())
    }
    /// Choose a supported metadata representation without a fallback to original format.
    pub fn with_extended_formats(mut self, formats: ExtendedFormats) -> Self {
        self.formats = formats;
        self
    }
    /// Select reply compression explicitly; old compression has no supported policy variant.
    pub fn with_compression(mut self, compression: CompressionMode) -> Self {
        self.compression = compression;
        self
    }
    /// Set both transaction choices explicitly, without inferring isolation from auto-commit.
    pub fn with_transaction(self, auto_commit: bool, isolation: CommitmentControl) -> Self {
        self.with_transaction_options(TransactionOptions::new(auto_commit, isolation))
    }
    /// Select the transaction settings admitted during open.
    pub fn with_transaction_options(mut self, options: TransactionOptions) -> Self {
        self.transaction = options;
        self
    }
    /// Install a later settings change only after the caller validates the final host attributes.
    pub(super) fn set_transaction_options(&mut self, options: TransactionOptions) {
        self.transaction = options;
    }
    /// Inspect the validated client text encoding.
    pub const fn ccsid(&self) -> u16 {
        self.ccsid
    }
    /// Borrow the existing pure immutable resource policy.
    pub const fn limits(&self) -> &DatabaseLimits {
        &self.limits
    }
    /// Inspect the explicitly selected isolation.
    pub const fn isolation(&self) -> CommitmentControl {
        self.transaction.isolation()
    }
    /// Inspect the initial auto-commit setting.
    pub const fn auto_commit(&self) -> bool {
        self.transaction.auto_commit()
    }
    /// Inspect both requested transaction settings as one value.
    pub const fn transaction_options(&self) -> TransactionOptions {
        self.transaction
    }
    /// Inspect the supported metadata format selection.
    pub const fn extended_formats(&self) -> ExtendedFormats {
        self.formats
    }
    /// Inspect the selected compression policy.
    pub const fn compression(&self) -> CompressionMode {
        self.compression
    }
    /// SQL dates always use ISO; this is a required declaration, not negotiated acceptance.
    pub const fn iso_date(&self) -> bool {
        true
    }
    /// SQL times always use ISO; no locale-dependent default is inferred.
    pub const fn iso_time(&self) -> bool {
        true
    }
    /// Mode 2 is mandatory even when auto-commit is initially disabled; mode 1 is not a fallback.
    pub const fn true_auto_commit_support(&self) -> bool {
        true
    }
    /// Fixed native decimal dimensions; precision promotion or server defaults cannot alter them.
    pub fn decimal_limits(&self) -> DecimalLimits {
        DecimalLimits::new(63, 63, 0).expect("supported fixed decimal dimensions")
    }
}
impl fmt::Debug for DatabaseOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DatabaseOptions { redacted }")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lob_threshold_preserves_the_explicit_wire_range_for_a_control_connection() {
        let options = || {
            DatabaseOptions::new(1208, DatabaseLimits::default(), CommitmentControl::None).unwrap()
        };
        assert_eq!(options().lob_threshold(), None);
        for bytes in [0, 1, MAX_LOB_THRESHOLD] {
            let configured = options().with_lob_threshold(bytes).unwrap();
            assert_eq!(configured.lob_threshold(), Some(bytes));
            assert_eq!(configured.copy_for_control().lob_threshold(), Some(bytes));
        }
        assert_eq!(
            options()
                .with_lob_threshold(MAX_LOB_THRESHOLD + 1)
                .unwrap_err()
                .kind(),
            Kind::InvalidInput
        );
    }

    #[test]
    fn options_reject_unsupported_codec_and_too_small_sql_frames_before_io() {
        assert_eq!(
            DatabaseOptions::new(u16::MAX, DatabaseLimits::default(), CommitmentControl::None)
                .unwrap_err()
                .kind(),
            Kind::UnsupportedCcsid
        );
        for ccsid in [37, 1208] {
            let options = DatabaseOptions::new(
                ccsid,
                DatabaseLimits::default(),
                CommitmentControl::ReadCommitted,
            )
            .unwrap();
            assert_eq!(options.ccsid(), ccsid);
        }
        for frame in [1, 20, 39, 40] {
            let mut settings = DatabaseLimits::default().settings();
            settings.set(Resource::FrameBytes, frame);
            let result = DatabaseOptions::new(
                37,
                DatabaseLimits::new(settings).unwrap(),
                CommitmentControl::ReadCommitted,
            );
            if frame < 40 {
                assert_eq!(result.unwrap_err().kind(), Kind::InvalidInput);
            } else {
                assert_eq!(result.unwrap().limits().get(Resource::FrameBytes), 40);
            }
        }
    }

    #[test]
    fn options_require_explicit_isolation_and_preserve_typed_selections() {
        let options = DatabaseOptions::new(
            37,
            DatabaseLimits::default(),
            CommitmentControl::ReadCommitted,
        )
        .unwrap();
        assert_eq!(options.ccsid(), 37);
        assert_eq!(options.isolation(), CommitmentControl::ReadCommitted);
        assert!(
            options.auto_commit()
                && options.iso_date()
                && options.iso_time()
                && options.true_auto_commit_support()
        );
        assert_eq!(options.extended_formats(), ExtendedFormats::Extended);
        assert_eq!(options.compression(), CompressionMode::None);
        assert_eq!(
            options.decimal_limits(),
            DecimalLimits::new(63, 63, 0).unwrap()
        );
        let options = options
            .with_transaction(false, CommitmentControl::Serializable)
            .with_extended_formats(ExtendedFormats::SuperExtended)
            .with_compression(CompressionMode::Rle);
        assert!(!options.auto_commit());
        assert_eq!(options.isolation(), CommitmentControl::Serializable);
        assert_eq!(
            options.transaction_options(),
            TransactionOptions::new(false, CommitmentControl::Serializable)
        );
        assert_eq!(options.extended_formats(), ExtendedFormats::SuperExtended);
        assert_eq!(options.compression(), CompressionMode::Rle);
        assert_eq!(format!("{options:?}"), "DatabaseOptions { redacted }");
    }
}
