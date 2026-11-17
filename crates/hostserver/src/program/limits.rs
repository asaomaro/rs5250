//! Native admission caps are independent of host protocol capabilities (program design, pure ownership).
use super::error::{ErrorKind, Result};
use zeroize::Zeroizing;
/// Independently lowerable resource domains; none can exceed the native default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Resource {
    FrameBytes,
    ArgumentBytes,
    TotalBytes,
    Arguments,
    Messages,
    MessageFields,
    XmlBytes,
    XmlNodes,
    XmlDepth,
    XmlAttributes,
    ExpandedValueBytes,
    ArrayElements,
    ReferenceEdges,
    CommandUnits,
    /// Cumulative borrowed PCML init bytes examined, including repeated conversion passes.
    PcmlInitBytes,
}
const CAPS: [usize; 15] = [
    16 << 20,
    8 << 20,
    16 << 20,
    255,
    256,
    64,
    1 << 20,
    8192,
    32,
    64,
    4 << 20,
    65536,
    32768,
    32702,
    16 << 20,
];
/// Validated limits contain only public numeric policy.
#[derive(Clone, Copy, Debug)]
pub struct ProgramLimits {
    caps: [usize; 15],
}
impl Default for ProgramLimits {
    fn default() -> Self {
        Self { caps: CAPS }
    }
}
impl ProgramLimits {
    /// Lower one domain, including zero for callers which prohibit that resource.
    pub fn with_limit(mut self, resource: Resource, value: usize) -> Result<Self> {
        if value > self.get(resource) {
            return Err(ErrorKind::InvalidLimit.into());
        }
        self.caps[resource as usize] = value;
        Ok(self)
    }
    /// Inspect a validated resource cap.
    pub const fn get(&self, resource: Resource) -> usize {
        self.caps[resource as usize]
    }
    /// Reject a quantity before allocation or emission.
    pub fn check(&self, resource: Resource, value: usize) -> Result<()> {
        if value > self.get(resource) {
            Err(ErrorKind::Limit.into())
        } else {
            Ok(())
        }
    }
}
/// Per-call cumulative accounting; failed admission does not consume a partial charge.
#[derive(Debug)]
pub struct Budget {
    limits: ProgramLimits,
    used: [usize; 15],
}
impl Budget {
    /// Start a call with explicit immutable limits.
    pub fn new(limits: ProgramLimits) -> Self {
        Self {
            limits,
            used: [0; 15],
        }
    }
    /// Inspect the call's policy without exposing any value.
    pub const fn limits(&self) -> &ProgramLimits {
        &self.limits
    }
    /// Inspect an admitted resource count.
    pub const fn used(&self, r: Resource) -> usize {
        self.used[r as usize]
    }
    /// Charge a checked count before reserving its storage.
    pub fn charge(&mut self, r: Resource, n: usize) -> Result<()> {
        let next = self.used(r).checked_add(n).ok_or(ErrorKind::Overflow)?;
        self.limits.check(r, next)?;
        self.used[r as usize] = next;
        Ok(())
    }
    /// Allocate a zero-filled secret buffer after argument and cumulative byte admission.
    pub(crate) fn bytes(&mut self, n: usize) -> Result<Zeroizing<Vec<u8>>> {
        self.limits.check(Resource::ArgumentBytes, n)?;
        self.charge(Resource::TotalBytes, n)?;
        let mut out = Zeroizing::new(Vec::new());
        out.try_reserve_exact(n)
            .map_err(|_| ErrorKind::AllocationFailed)?;
        out.resize(n, 0);
        Ok(out)
    }
}
