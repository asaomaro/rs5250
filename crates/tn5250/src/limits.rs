//! 20261114-native-tn5250-wire design「文字・byte・エラーと予算」の論理上限。
//! 使用量は呼出側が寿命を所有し、allocator capacityやcallerの初期Vec確保とは区別する。
use crate::model::{Resource, UserVar, WireError};

/// callerが明示変更できるwire資源の上限。ゼロも有効な設定。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WireLimits {
    pub max_input_bytes: usize,
    pub max_record_bytes: usize,
    pub max_subnegotiation_bytes: usize,
    pub max_auth_stash_bytes: usize,
    pub max_outgoing_bytes: usize,
    pub max_events: usize,
    pub max_config_raw_bytes: usize,
    pub max_config_text_units: usize,
    pub max_user_variables: usize,
    pub max_nvt_output_bytes: usize,
}
impl Default for WireLimits {
    fn default() -> Self {
        Self {
            max_input_bytes: 1048576,
            max_record_bytes: 65535,
            max_subnegotiation_bytes: 65536,
            max_auth_stash_bytes: 1048576,
            max_outgoing_bytes: 4194304,
            max_events: 65536,
            max_config_raw_bytes: 1048576,
            max_config_text_units: 65536,
            max_user_variables: 4096,
            max_nvt_output_bytes: 65525,
        }
    }
}
impl WireLimits {
    /// 全資源を一つの設定集合へ対応させ、同種の独自上限を各consumerへ散らさない。
    pub const fn limit(&self, resource: Resource) -> usize {
        match resource {
            Resource::InputBytes => self.max_input_bytes,
            Resource::RecordBytes => self.max_record_bytes,
            Resource::SubnegotiationBytes => self.max_subnegotiation_bytes,
            Resource::AuthStashBytes => self.max_auth_stash_bytes,
            Resource::OutgoingBytes => self.max_outgoing_bytes,
            Resource::Events => self.max_events,
            Resource::ConfigRawBytes => self.max_config_raw_bytes,
            Resource::ConfigTextUnits => self.max_config_text_units,
            Resource::UserVariables => self.max_user_variables,
            Resource::NvtOutputBytes => self.max_nvt_output_bytes,
        }
    }
    /// 借用inputや事前計算した出力量を、確保せず検査する。
    pub fn check(&self, resource: Resource, amount: usize) -> Result<(), WireError> {
        if amount <= self.limit(resource) {
            Ok(())
        } else {
            Err(WireError::LimitExceeded {
                resource,
                limit: self.limit(resource),
            })
        }
    }
    /// 増分のoverflowとconfigured limitを同じtyped errorで扱う。
    pub fn checked_add(
        &self,
        resource: Resource,
        left: usize,
        right: usize,
    ) -> Result<usize, WireError> {
        let amount = left.checked_add(right).ok_or(WireError::LimitExceeded {
            resource,
            limit: self.limit(resource),
        })?;
        self.check(resource, amount)?;
        Ok(amount)
    }
    /// 展開loopへ入る前に積を検査し、usize overflowを飽和で隠さない。
    pub fn checked_product(
        &self,
        resource: Resource,
        left: usize,
        right: usize,
    ) -> Result<usize, WireError> {
        let amount = left.checked_mul(right).ok_or(WireError::LimitExceeded {
            resource,
            limit: self.limit(resource),
        })?;
        self.check(resource, amount)?;
        Ok(amount)
    }
}

/// 資源別に寿命を持つ累積counter。call用とconnection保持用は別instanceでもよい。
#[derive(Debug, Clone)]
pub struct Budget {
    limits: WireLimits,
    used: [usize; Resource::ALL.len()],
}
impl Budget {
    /// 使用量ゼロで作る。接続/処理callの開始境界はcallerが明示する。
    pub fn new(limits: WireLimits) -> Self {
        Self {
            limits,
            used: [0; Resource::ALL.len()],
        }
    }
    /// 検査だけを行い、拒否時も成功時もcounterを変更しない。
    pub fn ensure(&self, resource: Resource, amount: usize) -> Result<(), WireError> {
        self.limits
            .checked_add(resource, self.used(resource), amount)?;
        Ok(())
    }
    /// 単資源の増分を原子的に受理する。
    pub fn charge(&mut self, resource: Resource, amount: usize) -> Result<(), WireError> {
        self.charge_all(&[(resource, amount)])
    }
    /// event+送出byte等の複合更新を、どれか一つの失敗でも部分課金しない。
    pub fn charge_all(&mut self, amounts: &[(Resource, usize)]) -> Result<(), WireError> {
        let mut next = self.used;
        for &(resource, amount) in amounts {
            next[resource as usize] =
                self.limits
                    .checked_add(resource, next[resource as usize], amount)?;
        }
        self.used = next;
        Ok(())
    }
    /// 二つの必要増分の和を、既存使用量込みで確保前に検査する。
    pub fn sum(&self, resource: Resource, left: usize, right: usize) -> Result<usize, WireError> {
        let amount = self.limits.checked_add(resource, left, right)?;
        self.ensure(resource, amount)?;
        Ok(amount)
    }
    /// 二つの必要量の積を、既存使用量込みで展開前に検査する。
    pub fn product(
        &self,
        resource: Resource,
        left: usize,
        right: usize,
    ) -> Result<usize, WireError> {
        let amount = self.limits.checked_product(resource, left, right)?;
        self.ensure(resource, amount)?;
        Ok(amount)
    }
    /// 指定資源の現在値だけを返し、秘密byteや入力値を保持しない。
    pub fn used(&self, resource: Resource) -> usize {
        self.used[resource as usize]
    }
    /// EOR/call完了等で寿命が終わった資源だけを戻す。stashを別feedで無料にしない。
    pub fn reset(&mut self, resource: Resource) {
        self.used[resource as usize] = 0;
    }
    /// raw優先でもvalueを免除しない。全変数を借用走査してから総量を原子的に課金する。
    pub fn charge_user_variables(&mut self, variables: &[UserVar]) -> Result<(), WireError> {
        self.ensure(Resource::UserVariables, variables.len())?;
        let mut text = 0;
        let mut raw = 0;
        for variable in variables {
            text = self.sum(Resource::ConfigTextUnits, text, variable.name.len())?;
            if let Some(value) = &variable.value {
                text = self.sum(Resource::ConfigTextUnits, text, value.len())?;
            }
            if let Some(value) = &variable.raw {
                raw = self.sum(Resource::ConfigRawBytes, raw, value.len())?;
            }
        }
        self.charge_all(&[
            (Resource::UserVariables, variables.len()),
            (Resource::ConfigTextUnits, text),
            (Resource::ConfigRawBytes, raw),
        ])
    }
}
