//! Native screen safety budgets (20261115-native-screen-model design, geometry and costs).
use super::error::{ScreenError, ScreenResource};

/// Caller-selected logical limits; zero deliberately permits only empty costs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenLimits {
    pub max_cells: usize,
    pub max_fields: usize,
    pub max_raw_bytes: usize,
    pub max_text_bytes: usize,
    pub max_query_bytes: usize,
    pub max_matches: usize,
    pub max_work: usize,
}
impl Default for ScreenLimits {
    /// Safety defaults are product budgets, not an ACS geometry declaration.
    fn default() -> Self {
        Self {
            max_cells: 16384,
            max_fields: 1024,
            max_raw_bytes: 65536,
            max_text_bytes: 65536,
            max_query_bytes: 16384,
            max_matches: 16384,
            max_work: 8388608,
        }
    }
}
impl ScreenLimits {
    /// A single mapping prevents different consumers from inventing resource limits.
    pub const fn limit(&self, resource: ScreenResource) -> usize {
        match resource {
            ScreenResource::Cells => self.max_cells,
            ScreenResource::Fields => self.max_fields,
            ScreenResource::RawBytes => self.max_raw_bytes,
            ScreenResource::TextBytes => self.max_text_bytes,
            ScreenResource::QueryBytes => self.max_query_bytes,
            ScreenResource::Matches => self.max_matches,
            ScreenResource::Work => self.max_work,
        }
    }
    /// Inspect a borrowed input count before any allocation or expansion.
    pub fn check(&self, resource: ScreenResource, amount: usize) -> Result<(), ScreenError> {
        if amount <= self.limit(resource) {
            Ok(())
        } else {
            Err(self.exceeded(resource))
        }
    }
    /// Overflow is a limit failure, even when the configured bound is usize::MAX.
    pub fn checked_add(
        &self,
        resource: ScreenResource,
        left: usize,
        right: usize,
    ) -> Result<usize, ScreenError> {
        let amount = left.checked_add(right).ok_or(self.exceeded(resource))?;
        self.check(resource, amount)?;
        Ok(amount)
    }
    /// Check the product before indexing or reserving expanded storage.
    pub fn checked_product(
        &self,
        resource: ScreenResource,
        left: usize,
        right: usize,
    ) -> Result<usize, ScreenError> {
        let amount = left.checked_mul(right).ok_or(self.exceeded(resource))?;
        self.check(resource, amount)?;
        Ok(amount)
    }
    /// Construct only fixed diagnostic metadata.
    const fn exceeded(&self, resource: ScreenResource) -> ScreenError {
        ScreenError::Limit {
            resource,
            limit: self.limit(resource),
        }
    }
}

/// Call-local cumulative accounting; callers choose a fresh lifetime for each operation.
#[derive(Debug, Clone)]
pub struct Budget {
    limits: ScreenLimits,
    used: [usize; 7],
}
impl Budget {
    /// Start a new operation without carrying previous query costs forward.
    pub const fn new(limits: ScreenLimits) -> Self {
        Self {
            limits,
            used: [0; 7],
        }
    }
    /// A new owned projection has its own shape/text maxima; cumulative record Work is never reset (D17).
    pub(crate) fn begin_projection(&mut self) {
        for resource in [
            ScreenResource::Cells,
            ScreenResource::Fields,
            ScreenResource::RawBytes,
            ScreenResource::TextBytes,
        ] {
            self.used[resource as usize] = 0;
        }
    }
    /// Inspect current cost without exposing any input data.
    pub const fn used(&self, resource: ScreenResource) -> usize {
        self.used[resource as usize]
    }
    /// Preflight a future increment without changing the accounting state.
    pub fn ensure(&self, resource: ScreenResource, amount: usize) -> Result<(), ScreenError> {
        self.limits
            .checked_add(resource, self.used(resource), amount)?;
        Ok(())
    }
    /// Commit a single checked cost atomically.
    pub fn charge(&mut self, resource: ScreenResource, amount: usize) -> Result<(), ScreenError> {
        self.charge_all(&[(resource, amount)])
    }
    /// Stage every counter so failure, including duplicate-resource overflow, changes none.
    pub fn charge_all(&mut self, amounts: &[(ScreenResource, usize)]) -> Result<(), ScreenError> {
        let mut next = self.used;
        for &(resource, amount) in amounts {
            next[resource as usize] =
                self.limits
                    .checked_add(resource, next[resource as usize], amount)?;
        }
        self.used = next;
        Ok(())
    }
}
