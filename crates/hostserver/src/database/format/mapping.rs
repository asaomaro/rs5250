//! SQLDataFactory facts select a native class; ValueDescriptor remains the sole scalar validator.
use super::*;
use crate::database::value::{ScalarType as Type, ValueDescriptor};

/// Unknown or invalid scalar dimensions remain bounded unsupported metadata, never a guessed type.
pub(super) fn map(
    native: NativeScalarMetadata,
    flags: Option<u32>,
    context: MetadataContext,
) -> FieldClass {
    let sql_type = native.sql_type() & 0xfffe;
    if sql_type == 10000 || flags.is_some_and(|bits| bits & 0x4000_0000 != 0) {
        return FieldClass::Array;
    }
    let unsupported = || FieldClass::Scalar(CellDescriptor::Unsupported(native));
    if let Some(kind) = match sql_type {
        960 => Some(LocatorKind::Blob),
        964 if native.ccsid() == 65535 => Some(LocatorKind::Blob),
        964 => Some(LocatorKind::Clob),
        968 => Some(LocatorKind::Dbclob),
        _ => None,
    } {
        return if native.width() == 4 {
            FieldClass::Locator(kind)
        } else {
            unsupported()
        };
    }
    let ccsid = native.ccsid();
    let (kind, conversion) = match sql_type {
        500 => (Type::Signed16, false),
        496 => (Type::Signed32, false),
        492 => (Type::Signed64, false),
        480 if native.width() == 4 => (Type::F32Bits, false),
        480 if native.width() == 8 => (Type::F64Bits, false),
        484 => (Type::Packed, false),
        488 => (Type::Zoned, false),
        452 if ccsid == 65535 => (Type::Binary, false),
        448 | 456 if ccsid == 65535 => (Type::Varbinary, false),
        408 if ccsid == 65535 => (Type::Blob, false),
        452 => (Type::Char, true),
        448 => (Type::Varchar, true),
        456 => (Type::LongVarchar, true),
        468 | 464 | 472 if ccsid == 65535 => return unsupported(),
        468 => (Type::Graphic, true),
        464 => (Type::Vargraphic, true),
        472 => (Type::LongVargraphic, true),
        912 => (Type::Binary, false),
        908 => (Type::Varbinary, false),
        2436 => (Type::Boolean, false),
        404 => (Type::Blob, false),
        408 => (Type::Clob, true),
        412 => (Type::Dbclob, true),
        384 if context.temporal == TemporalPolicy::Iso => (Type::Date, true),
        388 if context.temporal == TemporalPolicy::Iso => (Type::Time, true),
        392 if context.temporal == TemporalPolicy::Iso => (Type::Timestamp, true),
        _ => return unsupported(),
    };
    let result = if conversion {
        // Bit-data was classified first. Only documented field aliases use the explicit server converter.
        let effective = if matches!(ccsid, 0 | 1 | 65535) {
            context.server_ccsid
        } else {
            ccsid
        };
        if matches!(kind, Type::Date | Type::Time | Type::Timestamp) {
            ValueDescriptor::temporal(
                kind,
                native.width(),
                native.precision(),
                native.scale(),
                effective,
            )
        } else {
            ValueDescriptor::text(
                kind,
                native.width(),
                native.precision(),
                native.scale(),
                effective,
            )
        }
    } else {
        ValueDescriptor::new(kind, native.width(), native.precision(), native.scale())
    };
    match result {
        Ok(value) => FieldClass::Scalar(CellDescriptor::Known(value)),
        Err(_) => unsupported(),
    }
}
