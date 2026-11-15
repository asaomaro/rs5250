//! 20261114-native-scs D11/D12: 1 job/renderが所有し、FFでは交換しない累積予算。
use crate::model::{Resource, ScsError, ScsLimits};

pub(crate) struct Budget {
    limits: ScsLimits,
    used: [usize; 8],
}
impl Budget {
    /// decode/render開始時だけ新規作成する。page境界のreset APIは持たない。
    pub(crate) fn new(limits: ScsLimits) -> Self {
        Self {
            limits,
            used: [0; 8],
        }
    }
    /// エラーに含める設定値を同じ所有元から参照する。
    pub(crate) fn limit(&self, resource: Resource) -> usize {
        self.limits.limit(resource)
    }
    /// 確保前に必要増分を検査する。失敗しても既存課金は変えない。
    pub(crate) fn ensure(&self, resource: Resource, amount: usize) -> Result<(), ScsError> {
        let limit = self.limits.limit(resource);
        match self.used[resource as usize].checked_add(amount) {
            Some(next) if next <= limit => Ok(()),
            _ => Err(ScsError::LimitExceeded { resource, limit }),
        }
    }
    /// 1種類の資源を累積課金する。複合更新では全ensureを済ませてから呼ぶ。
    pub(crate) fn charge(&mut self, resource: Resource, amount: usize) -> Result<(), ScsError> {
        self.ensure(resource, amount)?;
        self.used[resource as usize] += amount;
        Ok(())
    }
    /// 複合記録の増分和を、configured limit付きの同じ境界で検査する。
    pub(crate) fn sum(
        &self,
        resource: Resource,
        left: usize,
        right: usize,
    ) -> Result<usize, ScsError> {
        let amount = left.checked_add(right).ok_or(ScsError::LimitExceeded {
            resource,
            limit: self.limits.limit(resource),
        })?;
        self.ensure(resource, amount)?;
        Ok(amount)
    }
    /// 縦線の行数×本数等を、積のoverflowも含めて確保前に検査する。
    pub(crate) fn product(
        &self,
        resource: Resource,
        left: usize,
        right: usize,
    ) -> Result<usize, ScsError> {
        let amount = left.checked_mul(right).ok_or(ScsError::LimitExceeded {
            resource,
            limit: self.limits.limit(resource),
        })?;
        self.ensure(resource, amount)?;
        Ok(amount)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checked_counters_are_cumulative_and_fail_without_mutation() {
        let limits = ScsLimits {
            max_pages: 2,
            max_decor_records: 6,
            max_row_slots: 0,
            ..ScsLimits::default()
        };
        let mut job = Budget::new(limits);
        job.charge(Resource::Pages, 1).unwrap();
        job.charge(Resource::Pages, 1).unwrap();
        assert!(job.charge(Resource::Pages, 1).is_err());
        assert_eq!(job.used[Resource::Pages as usize], 2);
        assert!(job.charge(Resource::RowSlots, 1).is_err());
        job.charge(Resource::RowSlots, 0).unwrap();
        let count = job.product(Resource::DecorRecords, 2, 3).unwrap();
        job.charge(Resource::DecorRecords, count).unwrap();
        assert!(job.product(Resource::DecorRecords, 1, 1).is_err());
        assert!(job.product(Resource::DecorRecords, usize::MAX, 2).is_err());
        assert_eq!(
            job.sum(Resource::DecorRecords, usize::MAX, 1),
            Err(ScsError::LimitExceeded {
                resource: Resource::DecorRecords,
                limit: 6
            })
        );
        let mut maximal = Budget::new(ScsLimits {
            max_input_bytes: usize::MAX,
            ..limits
        });
        maximal.charge(Resource::InputBytes, usize::MAX).unwrap();
        assert!(maximal.charge(Resource::InputBytes, 1).is_err());
        // 新しいrenderは別所有であり、jobで使い切った予算を引き継がない。
        let mut render = Budget::new(limits);
        render.charge(Resource::Pages, 1).unwrap();
        assert_eq!(job.used[Resource::Pages as usize], 2);
        for resource in [
            Resource::InputBytes,
            Resource::Pages,
            Resource::MaterializedCells,
            Resource::RecordedGlyphs,
            Resource::DecorRecords,
            Resource::RowSlots,
            Resource::OutputTextBytes,
            Resource::HtmlBytes,
        ] {
            let limit = limits.limit(resource);
            let mut budget = Budget::new(limits);
            budget.charge(resource, limit).unwrap();
            assert_eq!(
                budget.charge(resource, 1),
                Err(ScsError::LimitExceeded { resource, limit })
            );
        }
    }
}
