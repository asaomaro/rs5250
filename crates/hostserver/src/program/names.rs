//! Purpose-specific identifiers are exact caller values, never trimmed or uppercased.
use super::{
    error::{ErrorKind, Result},
    limits::Budget,
};
use crate::secret::SecretBytes;
use std::fmt;
use ts5250_ebcdic::strict::StrictCodec;
/// A validated IBM object component; its contents require an explicit borrow.
pub struct ObjectName {
    bytes: SecretBytes,
}
impl ObjectName {
    /// Admit the native ASCII object-name grammar without normalization.
    pub fn new(name: &str) -> Result<Self> {
        let b = name.as_bytes();
        validate_object_name(name)?;
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(b.len())
            .map_err(|_| ErrorKind::AllocationFailed)?;
        bytes.extend_from_slice(b);
        Ok(Self {
            bytes: SecretBytes::new(bytes),
        })
    }
    /// Borrow the validated ASCII component explicitly.
    pub fn expose(&self) -> &str {
        std::str::from_utf8(self.bytes.expose()).expect("validated ASCII")
    }
}
/// Validate borrowed object metadata without creating an additional secret owner.
pub(crate) fn validate_object_name(name: &str) -> Result<()> {
    let b = name.as_bytes();
    let head = |v: u8| v.is_ascii_uppercase() || b"$#@".contains(&v);
    if b.is_empty()
        || b.len() > 10
        || !head(b[0])
        || !b[1..]
            .iter()
            .all(|&v| head(v) || v.is_ascii_digit() || v == b'_')
    {
        return Err(ErrorKind::InvalidName.into());
    }
    Ok(())
}
/// Library selectors remain distinct from literal object names.
pub enum Library {
    Name(ObjectName),
    LibraryList,
    Current,
}
/// An object and its explicit library selection.
pub struct QualifiedObject {
    library: Library,
    name: ObjectName,
}
impl QualifiedObject {
    /// Combine already validated components without an extra copy.
    pub fn new(library: Library, name: ObjectName) -> Self {
        Self { library, name }
    }
    /// Explicitly inspect the library selection.
    pub fn library(&self) -> &Library {
        &self.library
    }
    /// Explicitly inspect the object component.
    pub fn name(&self) -> &ObjectName {
        &self.name
    }
}
macro_rules! purpose {
    ($name:ident) => {
        pub struct $name(QualifiedObject);
        impl $name {
            /// Bind a qualified object to this operation's purpose.
            pub fn new(object: QualifiedObject) -> Self {
                Self(object)
            }
            /// Borrow the purpose-checked object explicitly.
            pub fn object(&self) -> &QualifiedObject {
                &self.0
            }
        }
    };
}
purpose!(ProgramName);
purpose!(ServiceProgramName);
purpose!(CommandName);
purpose!(QueueName);
/// Strictly encoded procedure name, including its single terminating NUL byte.
pub struct ProcedureName {
    bytes: SecretBytes,
    ccsid: u32,
}
impl ProcedureName {
    /// Validate a complete procedure and reserve its encoded bytes under the caller's budget.
    pub fn new(name: &str, ccsid: u32, budget: &mut Budget) -> Result<Self> {
        if name.is_empty() || name.contains('\0') {
            return Err(ErrorKind::InvalidProcedure.into());
        }
        let codec = StrictCodec::new(ccsid).map_err(super::values::text_error)?;
        let len = codec.encoded_len(name).map_err(super::values::text_error)?;
        if !(1..=255).contains(&len) {
            return Err(ErrorKind::InvalidProcedure.into());
        }
        let mut out = budget.bytes(len + 1)?;
        codec
            .encode_into(name, &mut out[..len])
            .map_err(super::values::text_error)?;
        if out[..len].contains(&0) {
            return Err(ErrorKind::InvalidProcedure.into());
        }
        Ok(Self {
            bytes: SecretBytes::new(std::mem::take(&mut *out)),
            ccsid,
        })
    }
    /// Transfer an already validated procedure into its ABI input without duplicating secret bytes.
    pub(super) fn into_bytes(self) -> SecretBytes {
        self.bytes
    }
    /// Borrow the complete terminated encoding explicitly.
    pub fn expose(&self) -> &[u8] {
        self.bytes.expose()
    }
    /// Inspect only the encoding identifier.
    pub const fn ccsid(&self) -> u32 {
        self.ccsid
    }
}
macro_rules! redacted {($($name:ty),*)=>{$(impl fmt::Debug for $name {fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result {f.write_str(concat!(stringify!($name)," { redacted }"))}} impl fmt::Display for $name {fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result {f.write_str(concat!(stringify!($name)," { redacted }"))}})*};}
redacted!(
    ObjectName,
    Library,
    QualifiedObject,
    ProgramName,
    ServiceProgramName,
    CommandName,
    QueueName,
    ProcedureName
);
