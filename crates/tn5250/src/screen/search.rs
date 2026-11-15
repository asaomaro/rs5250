//! Exact scalar KMP over the same masked public cells used by snapshot/text (D2/D4).
//! Physical starts live in a query-sized ring; no private text or whole-screen token buffer is copied.
use super::{
    error::{ScreenError, ScreenResource as R},
    limits::{Budget, ScreenLimits},
    model::{Columns, PublicContent, Screen},
};

/// Match coordinates are physical start and exclusive end, never UTF8 offsets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextMatch {
    pub start: usize,
    pub end: usize,
}
impl Screen {
    /// Find every overlapping exact-scalar match; failed work/output checks publish no partial results.
    pub fn find_text(
        &self,
        query: &str,
        limits: &ScreenLimits,
    ) -> Result<Vec<TextMatch>, ScreenError> {
        let mut b = Budget::new(*limits);
        b.charge(R::QueryBytes, query.len())?;
        b.charge(R::Work, query.len())?;
        if query.is_empty() {
            return Err(ScreenError::InvalidQuery);
        }
        let m = query.chars().count();
        // Prefix construction <=3m comparisons, scalar/prefix/ring initialization <=3m.
        // Each of two passes uses <=6n for cell visits, comparisons, ring writes and match emission.
        let aux = limits.checked_product(R::Work, m, 6)?;
        let scans = limits.checked_product(R::Work, self.geometry().len(), 12)?;
        b.charge_all(&[(R::Work, aux), (R::Work, scans)])?;
        let pattern: Vec<char> = query.chars().collect();
        let mut prefix = vec![0; m];
        for i in 1..m {
            let mut j = prefix[i - 1];
            while j > 0 && pattern[i] != pattern[j] {
                j = prefix[j - 1];
            }
            if pattern[i] == pattern[j] {
                j += 1;
            }
            prefix[i] = j;
        }
        let mut starts = vec![0; m];
        let mut count = 0;
        self.search_pass(&pattern, &prefix, &mut starts, |_| {
            count += 1;
        });
        b.charge(R::Matches, count)?;
        let mut result = Vec::with_capacity(count);
        self.search_pass(&pattern, &prefix, &mut starts, |found| result.push(found));
        Ok(result)
    }
    /// One immutable masked traversal is shared by count and emit; the ring preserves physical span starts.
    fn search_pass(
        &self,
        pattern: &[char],
        prefix: &[usize],
        starts: &mut [usize],
        mut emit: impl FnMut(TextMatch),
    ) {
        let m = pattern.len();
        let mut matched = 0;
        let mut ordinal = 0;
        for (position, cell) in self.public_cells().enumerate() {
            let Some(ch) = cell.content.semantic() else {
                continue;
            };
            starts[ordinal % m] = position;
            while matched > 0 && ch != pattern[matched] {
                matched = prefix[matched - 1];
            }
            if ch == pattern[matched] {
                matched += 1;
            }
            if matched == m {
                let end = position
                    + match cell.content {
                        PublicContent::Glyph {
                            columns: Columns::Two,
                            ..
                        } => 2,
                        _ => 1,
                    };
                emit(TextMatch {
                    start: starts[(ordinal + 1 - m) % m],
                    end,
                });
                matched = prefix[matched - 1];
            }
            ordinal += 1;
        }
    }
}
