//! Native fixed-record values for the dedicated IBM i DDM service.
mod member;
mod record;

pub use member::{DdmMemberMetadata, DdmMemberName, DdmOpenOptions};
pub use record::{DdmColumn, DdmFieldType, DdmFieldValue, DdmRecord, DdmRecordLayout};

pub mod wire;
