//! 原版telnet/device-name.tsの装置名手順をraw UTF16で保持する。
//! 20261114-native-tn5250-wire D13/D18: binary64 suffixと採番失敗の原子性を分けない。
use crate::limits::Budget;
use crate::text::uppercase;
use crate::{Resource, Utf16, WireError, WireLimits};
use std::{borrow::Cow, fmt};

/// 展開に使うowned snapshot。OS環境や乱数源はlibraryから読まない。
#[derive(Clone, Default, PartialEq)]
pub struct DeviceNameEnv {
    pub printer: bool,
    pub session: Option<Utf16>,
    pub computer: Option<Utf16>,
    pub user: Option<Utf16>,
    pub start_index: u8,
    pub collision_random: Option<f64>,
}
impl fmt::Debug for DeviceNameEnv {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeviceNameEnv")
            .field("printer", &self.printer)
            .field("session_units", &self.session.as_ref().map(Vec::len))
            .field("computer_units", &self.computer.as_ref().map(Vec::len))
            .field("user_units", &self.user.as_ref().map(Vec::len))
            .finish()
    }
}
/// 特殊記号の有無を検査する。keywordの一致判定や展開は行わない。
pub fn has_device_name_symbols(pattern: &[u16]) -> bool {
    pattern
        .iter()
        .any(|unit| matches!(unit, 37 | 42 | 61 | 43 | 38))
}
/// 装置名のuppercaseとI-dot正規化。入力と結果のunit数を確保前に検査する。
pub fn upper_device_name(input: &[u16], limits: &WireLimits) -> Result<Utf16, WireError> {
    uppercase(input, limits, true)
}
/// plain retryの末尾ASCII数字をbinary64で進める。改行をdotへ吸収しない原版のregex境界。
pub fn next_device_name(input: &[u16], limits: &WireLimits) -> Result<Option<Utf16>, WireError> {
    limits.check(Resource::ConfigTextUnits, input.len())?;
    let numeric = !input.iter().any(|u| matches!(u, 10 | 13 | 0x2028 | 0x2029))
        && input.last().is_some_and(|u| (48..=57).contains(u));
    if numeric {
        let split = input
            .iter()
            .rposition(|u| !(48..=57).contains(u))
            .map_or(0, |i| i + 1);
        let digits = &input[split..];
        // ASCIIのみの変換であり、孤立unitを含むprefixをUSVへ修復しない。
        let ascii: String = digits.iter().map(|u| char::from(*u as u8)).collect();
        let number = ascii.parse::<f64>().map_err(|_| WireError::InvalidConfig {
            field: "numeric suffix",
        })? + 1.0;
        let mut buffer = ryu_js::Buffer::new();
        let next = buffer.format(number);
        if next.len() > digits.len() {
            return Ok(None);
        }
        limits.check(Resource::ConfigTextUnits, input.len())?;
        let mut output = Vec::with_capacity(input.len());
        output.extend_from_slice(&input[..split]);
        output.resize(split + digits.len() - next.len(), 48);
        output.extend(next.encode_utf16());
        Ok(Some(output))
    } else if input.len() < 10 {
        let length = limits.checked_add(Resource::ConfigTextUnits, input.len(), 1)?;
        let mut output = Vec::with_capacity(length);
        output.extend_from_slice(input);
        output.push(50);
        Ok(Some(output))
    } else {
        Ok(None)
    }
}

#[derive(Clone, Copy, Default)]
struct Progress {
    collision: i32,
    start: i32,
    seeded: bool,
    exhausted: bool,
    plain_tries: u8,
}
pub(crate) struct DeviceNameCheckpoint {
    progress: Progress,
    last: Option<Utf16>,
}
/// 一接続の名前と採番進捗。can_retryは呼出制御情報で、nextそのものを禁止しない。
pub struct DeviceNameGenerator {
    pattern: Utf16,
    env: DeviceNameEnv,
    session: Utf16,
    retry_plain: bool,
    limits: WireLimits,
    retained_units: usize,
    progress: Progress,
    last: Option<Utf16>,
}
impl fmt::Debug for DeviceNameGenerator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeviceNameGenerator")
            .field("pattern_units", &self.pattern.len())
            .field("current_units", &self.last.as_ref().map(Vec::len))
            .field("exhausted", &self.progress.exhausted)
            .finish()
    }
}
impl DeviceNameGenerator {
    /// 入力全文の総量を検査し、sessionは先頭2unitのsnapshotだけを保持する。
    pub fn new(
        pattern: Utf16,
        env: DeviceNameEnv,
        retry_plain: bool,
        limits: WireLimits,
    ) -> Result<Self, WireError> {
        Self::with_reserved_units(pattern, env, retry_plain, limits, 0)
    }
    /// PreparedOptionsと同じ領域を二度保持せず、他の設定の占有量だけをheadroomから除く。
    pub(crate) fn with_reserved_units(
        pattern: Utf16,
        mut env: DeviceNameEnv,
        retry_plain: bool,
        limits: WireLimits,
        reserved_units: usize,
    ) -> Result<Self, WireError> {
        if env.start_index > 9 {
            return Err(WireError::InvalidConfig {
                field: "start_index",
            });
        }
        if env
            .collision_random
            .is_some_and(|r| !r.is_finite() || !(0.0..1.0).contains(&r))
            || (pattern.iter().filter(|u| **u == 61).count() >= 2 && env.collision_random.is_none())
        {
            return Err(WireError::InvalidConfig {
                field: "collision_random",
            });
        }
        let mut budget = Budget::new(limits);
        budget.charge(Resource::ConfigTextUnits, pattern.len())?;
        for value in [&env.session, &env.computer, &env.user]
            .into_iter()
            .flatten()
        {
            budget.charge(Resource::ConfigTextUnits, value.len())?;
        }
        let raw_session = env.session.take().unwrap_or_default();
        let first = &raw_session[..raw_session.len().min(2)];
        let session_len = if first.is_empty() {
            1
        } else if first.len() == 1 && (97..=122).contains(&first[0]) {
            2
        } else {
            first.len()
        };
        let mut retained_units =
            limits.checked_add(Resource::ConfigTextUnits, reserved_units, pattern.len())?;
        for n in [
            session_len,
            env.computer.as_ref().map_or(0, Vec::len),
            env.user.as_ref().map_or(0, Vec::len),
        ] {
            retained_units = limits.checked_add(Resource::ConfigTextUnits, retained_units, n)?;
        }
        // default/prefixを足す派生sessionも、保持総量を通した後だけ確保する（D18/D19）。
        let session: Utf16 = if first.is_empty() {
            vec![65]
        } else if session_len > first.len() {
            vec![48, first[0]]
        } else {
            first.to_vec()
        };
        let progress = Progress {
            collision: i32::from(env.start_index),
            ..Progress::default()
        };
        let result = Self {
            pattern,
            env,
            session,
            retry_plain,
            limits,
            retained_units,
            progress,
            last: None,
        };
        // 設定エラーだけを同じwalkerで先に拒否し、将来のcurrent予算はまだ課金しない。
        let mut preview = result.progress;
        result.expand_internal(&mut preview, true)?;
        Ok(result)
    }
    /// この値は外部reservedも含む。optionsはgenerator所有分を別に再加算しない。
    pub(crate) fn retained_text_units(&self) -> usize {
        self.retained_units + self.last.as_ref().map_or(0, Vec::len)
    }
    /// 既に保持予算内にあるcurrentと小さな進捗だけを保存し、応答拒否で戻せるようにする。
    pub(crate) fn checkpoint(&self) -> DeviceNameCheckpoint {
        DeviceNameCheckpoint {
            progress: self.progress,
            last: self.last.clone(),
        }
    }
    /// 外部へ失敗を返す前に同じ採番位置へ戻す。pattern/envの複製を伴わない。
    pub(crate) fn restore(&mut self, checkpoint: DeviceNameCheckpoint) {
        self.progress = checkpoint.progress;
        self.last = checkpoint.last;
    }
    /// Engineの初回getterは採番前の設定patternを返す（D26）。
    pub(crate) fn configured_pattern(&self) -> &[u16] {
        &self.pattern
    }
    /// 最後に成功した名前を借用する。まだnextしていないときはNone。
    pub fn current(&self) -> Option<&[u16]> {
        self.last.as_deref()
    }
    /// 名前を進めず再試行の可否を返す。plain候補の予算拒否はfalseへ隠さない。
    pub fn can_retry(&self) -> Result<bool, WireError> {
        if self.progress.exhausted {
            return Ok(false);
        }
        if self.pattern.contains(&61) {
            return Ok(true);
        }
        if !self.retry_plain
            || has_device_name_symbols(&self.pattern)
            || self.progress.plain_tries >= 5
        {
            return Ok(false);
        }
        match &self.last {
            Some(last) => self
                .name_result(next_device_name(last, &self.name_limits()))
                .map(|v| v.is_some()),
            None => Ok(false),
        }
    }
    /// 候補の展開/uppercase/総保持量を確認した後だけ進捗とcurrentを更新する。
    #[expect(
        clippy::should_implement_trait,
        reason = "designのnextは枯渇後も値を返し、Iteratorの終了ではなくcan_retryが再試行を示す"
    )]
    pub fn next(&mut self) -> Result<Utf16, WireError> {
        let mut next = self.progress;
        let candidate = self.expand_internal(&mut next, false)?;
        let name = self.name_result(upper_device_name(&candidate, &self.name_limits()))?;
        self.last = Some(name.clone());
        self.progress = next;
        Ok(name)
    }
    /// 入力snapshotに加えcurrentを保持する空きを、確保前のhelper予算へ渡す。
    fn name_limits(&self) -> WireLimits {
        WireLimits {
            max_config_text_units: self.limits.max_config_text_units - self.retained_units,
            ..self.limits
        }
    }
    /// 残量で検査しても、外へ返すlimitはcaller指定の元の総量にする。
    fn name_result<T>(&self, result: Result<T, WireError>) -> Result<T, WireError> {
        result.map_err(|error| match error {
            WireError::LimitExceeded {
                resource: Resource::ConfigTextUnits,
                ..
            } => WireError::LimitExceeded {
                resource: Resource::ConfigTextUnits,
                limit: self.limits.max_config_text_units,
            },
            other => other,
        })
    }
    fn expand_internal<'a>(
        &'a self,
        progress: &mut Progress,
        validate_only: bool,
    ) -> Result<Cow<'a, [u16]>, WireError> {
        let mut remaining = self
            .pattern
            .iter()
            .filter(|u| matches!(u, 37 | 42 | 61 | 43))
            .count();
        let has_amp = self.pattern.contains(&38);
        if remaining == 0 && !has_amp {
            if let Some(last) = self.last.as_ref().filter(|_| self.retry_plain) {
                if let Some(candidate) =
                    self.name_result(next_device_name(last, &self.name_limits()))?
                {
                    progress.plain_tries = progress.plain_tries.saturating_add(1);
                    return Ok(Cow::Owned(candidate));
                }
                return Ok(Cow::Borrowed(last));
            }
            return Ok(Cow::Borrowed(&self.pattern));
        }
        let equals = self.pattern.iter().filter(|u| **u == 61).count();
        if !progress.seeded {
            if equals >= 2 {
                let range = if equals == 2 { 1295.0 } else { 46655.0 };
                let seed = (self.env.collision_random.unwrap_or(0.0) * range).floor() as i32;
                progress.start = seed;
                progress.collision = seed;
            }
            progress.seeded = true;
        } else if progress.start == progress.collision {
            progress.exhausted = true;
            return Ok(Cow::Borrowed(&self.pattern));
        }
        let mut number = progress.collision;
        let mut used = false;
        let mut trim_left = false;
        let mut output = Vec::new();
        let mut output_len = 0;
        let mut index = 0;
        while index < self.pattern.len() && output_len < 10 {
            let unit = self.pattern[index];
            let single: [u16; 1];
            let segment: Cow<'_, [u16]> = match unit {
                37 => {
                    remaining -= 1;
                    {
                        single = [if self.env.printer { 80 } else { 83 }];
                        Cow::Borrowed(&single)
                    }
                }
                42 => {
                    remaining -= 1;
                    Cow::Borrowed(&self.session)
                }
                61 => {
                    remaining -= 1;
                    let digit = if used {
                        i32::from(self.env.start_index)
                    } else if number < 36 {
                        progress.collision += 1;
                        used = true;
                        number
                    } else if remaining == 0 {
                        if progress.start > 1 {
                            progress.collision = 1;
                            35
                        } else {
                            progress.exhausted = true;
                            return Ok(Cow::Borrowed(&self.pattern));
                        }
                    } else {
                        let digit = number % 36;
                        number /= 36;
                        digit
                    };
                    single = [(if digit < 10 {
                        48 + digit
                    } else {
                        65 + digit - 10
                    }) as u16];
                    Cow::Borrowed(&single)
                }
                43 => {
                    remaining -= 1;
                    trim_left = true;
                    index += 1;
                    continue;
                }
                38 => {
                    let keyword = self.pattern.get(index + 1..index + 6);
                    let kind = keyword.and_then(|word| {
                        if ascii_keyword(word, b"COMPN") {
                            Some(&self.env.computer)
                        } else if ascii_keyword(word, b"USERN") {
                            Some(&self.env.user)
                        } else {
                            None
                        }
                    });
                    let Some(value) = kind else {
                        index += 1;
                        continue;
                    };
                    let Some(value) = value else {
                        progress.exhausted = true;
                        return Ok(Cow::Borrowed(&self.pattern));
                    };
                    let room = 10_i128 - index as i128 - remaining as i128 + i128::from(trim_left);
                    if room < 0 {
                        return Err(WireError::InvalidConfig {
                            field: "device pattern room",
                        });
                    }
                    let take = value.len().min(room as usize);
                    index += 5;
                    Cow::Borrowed(if trim_left {
                        &value[..take]
                    } else {
                        &value[value.len() - take..]
                    })
                }
                _ if !has_amp => Cow::Borrowed(&self.pattern[index..index + 1]),
                _ => {
                    index += 1;
                    continue;
                }
            };
            if !validate_only {
                self.name_result(self.name_limits().checked_add(
                    Resource::ConfigTextUnits,
                    output_len,
                    segment.len(),
                ))?;
                output.extend_from_slice(&segment);
            }
            output_len += segment.len();
            index += 1;
        }
        if progress.collision == 0 {
            progress.collision = -1;
        }
        Ok(Cow::Owned(output))
    }
}
/// keywordの比較だけを無確保でuppercaseし、未知名の展開予算を作らない。
fn ascii_keyword(word: &[u16], keyword: &[u8]) -> bool {
    let mut position = 0;
    for decoded in char::decode_utf16(word.iter().copied()) {
        let Ok(ch) = decoded else {
            return false;
        };
        for upper in ch.to_uppercase() {
            if keyword
                .get(position)
                .is_none_or(|byte| u32::from(*byte) != upper as u32)
            {
                return false;
            }
            position += 1;
        }
    }
    position == keyword.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_uppercase_does_not_commit_seed_collision_or_exhaustion() {
        let mut generator = DeviceNameGenerator::new(
            "ß====".encode_utf16().collect(),
            DeviceNameEnv {
                collision_random: Some(0.5),
                ..DeviceNameEnv::default()
            },
            false,
            WireLimits {
                max_config_text_units: 11,
                ..WireLimits::default()
            },
        )
        .unwrap();
        for _ in 0..2 {
            assert!(matches!(
                generator.next(),
                Err(WireError::LimitExceeded {
                    resource: Resource::ConfigTextUnits,
                    limit: 11
                })
            ));
            assert_eq!(generator.progress.collision, 0);
            assert_eq!(generator.progress.start, 0);
            assert!(!generator.progress.seeded);
            assert!(!generator.progress.exhausted);
            assert_eq!(generator.progress.plain_tries, 0);
            assert_eq!(generator.current(), None);
        }
    }
}
