//! Native fixed-record values for the dedicated IBM i DDM service.
mod record;

pub use record::{DdmColumn, DdmFieldType, DdmFieldValue, DdmRecord, DdmRecordLayout};

pub mod wire;
