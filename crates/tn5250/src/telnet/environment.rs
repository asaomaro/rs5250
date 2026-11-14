//! 参照: 原版packages/tn5250/src/telnet/telnet.ts::answerEnvSend/serverSeedOf/envValue。
//! ACS NVT5250::Process_SB_NEW_ENVIRONMENT_SEND/insertUser/insertVariableの数値事実を参照。
//! USERはACSのraw送出を写さずlow8後にENV escapeする。最終IAC escapeは呼出側が所有（20261114-native-tn5250-wire D22）。
//! NEW-ENVIRONの要求だけを保持し、値は回答時に評価する。
//! 20261114-native-tn5250-wire D7: seed8byteと完全名を保ち、phantom要求とsuffix欠落を避ける。
use crate::{Bytes, Resource, Utf16, WireError, WireLimits};
use std::{fmt, ops::Range};

const SEED: &[u8] = b"IBMRSEED";
#[derive(Clone)]
struct Request {
    kind: u8,
    name: Range<usize>,
    seed: bool,
}
/// 受信SBのowned snapshot。値や採番結果を先読みしない。
pub struct EnvPlan {
    bytes: Vec<u8>,
    requests: Vec<Request>,
}
impl fmt::Debug for EnvPlan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EnvPlan")
            .field("bytes", &self.bytes.len())
            .field("requests", &self.requests.len())
            .finish()
    }
}
impl EnvPlan {
    /// OPT=39/SEND=1を含むSB payloadを受理し、rangeだけを確保する。
    pub fn new(bytes: Vec<u8>, limits: &WireLimits) -> Result<Self, WireError> {
        limits.check(Resource::SubnegotiationBytes, bytes.len())?;
        if !bytes.starts_with(&[39, 1]) {
            return Err(WireError::InvalidConfig {
                field: "NEW-ENVIRON SEND",
            });
        }
        let count = scan(&bytes).count();
        // range数は検査済みSBのbyte数以下。値のcloneやprovider評価を伴わない。
        let mut requests = Vec::with_capacity(count);
        requests.extend(scan(&bytes));
        Ok(Self { bytes, requests })
    }
    /// 最初のUSERVAR+IBMRSEEDに続く完全8byteだけを、生のまま返す。
    pub fn server_seed(&self) -> Option<[u8; 8]> {
        server_seed_of(&self.bytes)
    }
}
/// seed探索は要求name parserと別。制御byteをseed内容として修復・除去しない。
pub fn server_seed_of(bytes: &[u8]) -> Option<[u8; 8]> {
    bytes.get(2..)?.windows(17).find_map(|window| {
        (window[0] == 3 && &window[1..9] == SEED).then(|| {
            let mut seed = [0; 8];
            seed.copy_from_slice(&window[9..17]);
            seed
        })
    })
}
/// seed名だけはprefix認識し、短い場合も16byte位置まで進める既存規則を保持する。
fn scan(bytes: &[u8]) -> impl Iterator<Item = Request> + '_ {
    let mut index = 2;
    std::iter::from_fn(move || {
        while index < bytes.len() {
            let kind = bytes[index];
            index += 1;
            if kind != 0 && kind != 3 {
                continue;
            }
            let start = index;
            while index < bytes.len() && !matches!(bytes[index], 0 | 1 | 3 | 255) {
                index += 1;
            }
            let end = index;
            let seed = kind == 3 && bytes[start..].starts_with(SEED);
            if seed {
                index = bytes.len().min(start + 16);
            }
            return Some(Request {
                kind,
                name: start..end,
                seed,
            });
        }
        None
    })
}
/// direct helper用の固定値表。外部callbackの実行をpublic APIへ持ち込まない。
#[derive(Clone, PartialEq, Eq)]
pub struct EnvVar {
    pub name: Utf16,
    pub value: Vec<u8>,
}
impl fmt::Debug for EnvVar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EnvVar")
            .field("name_units", &self.name.len())
            .field("value_bytes", &self.value.len())
            .finish()
    }
}
/// bytesは要求へのbody、evaluatedは選択した表rowのindex列。秘密の値はDebugへ出さない。
#[derive(Debug)]
pub struct EnvAnswer {
    pub bytes: Bytes,
    pub evaluated: Vec<usize>,
}
/// UTF16の完全名で照合する。低byteが同じ別名へaliasしない。
enum Name<'a> {
    Units(&'a [u16]),
    Ascii(&'a str),
}
impl Name<'_> {
    fn matches(&self, bytes: &[u8]) -> bool {
        match self {
            Self::Units(units) => units
                .iter()
                .copied()
                .eq(bytes.iter().map(|b| u16::from(*b))),
            Self::Ascii(name) => name.as_bytes() == bytes,
        }
    }
    fn write(&self, writer: &mut Writer) -> Result<(), WireError> {
        match self {
            Self::Units(units) => {
                for unit in *units {
                    writer.byte(*unit as u8)?;
                }
                Ok(())
            }
            Self::Ascii(name) => writer.raw(name.as_bytes()),
        }
    }
}
/// 各appendの直前に最終IAC doublingを含む送出増分を検査する。
struct Writer {
    bytes: Vec<u8>,
    wire_len: usize,
    limits: WireLimits,
}
impl Writer {
    fn new(limits: WireLimits, framing: usize) -> Result<Self, WireError> {
        limits.check(Resource::OutgoingBytes, framing)?;
        Ok(Self {
            bytes: vec![],
            wire_len: framing,
            limits,
        })
    }
    fn raw(&mut self, bytes: &[u8]) -> Result<(), WireError> {
        let count = self.limits.checked_add(
            Resource::OutgoingBytes,
            bytes.len(),
            bytes.iter().filter(|b| **b == 255).count(),
        )?;
        self.wire_len = self
            .limits
            .checked_add(Resource::OutgoingBytes, self.wire_len, count)?;
        self.bytes.extend_from_slice(bytes);
        Ok(())
    }
    fn byte(&mut self, byte: u8) -> Result<(), WireError> {
        self.raw(&[byte])
    }
    fn units(&mut self, units: &[u16], escape: bool, legacy: bool) -> Result<(), WireError> {
        if legacy {
            for point in crate::text::code_points(units) {
                self.auth_byte(point[0] as u8, escape)?;
            }
        } else {
            for unit in units {
                self.auth_byte(*unit as u8, escape)?;
            }
        }
        Ok(())
    }
    fn auth_byte(&mut self, byte: u8, escape: bool) -> Result<(), WireError> {
        if escape && byte < 4 {
            self.raw(&[2, byte])
        } else {
            self.byte(byte)
        }
    }
    fn escaped(&mut self, bytes: &[u8]) -> Result<(), WireError> {
        for byte in bytes {
            self.auth_byte(*byte, true)?;
        }
        Ok(())
    }
}
/// 実装内providerだけが値を評価し、public API利用者のcodeを呼ばない。
trait Provider {
    fn len(&self) -> usize;
    fn name(&self, index: usize) -> Name<'_>;
    fn has_user(&self) -> bool;
    fn user(&self, writer: &mut Writer) -> Result<(), WireError>;
    fn value(&mut self, index: usize, writer: &mut Writer) -> Result<(), WireError>;
}
fn render(
    plan: &EnvPlan,
    provider: &mut impl Provider,
    writer: &mut Writer,
    track_evaluated: bool,
) -> Result<Vec<usize>, WireError> {
    let mut evaluated = vec![];
    for request in &plan.requests {
        let original = &plan.bytes[request.name.clone()];
        if request.kind == 0 {
            writer.byte(0)?;
            if (original.is_empty() || original == b"USER") && provider.has_user() {
                writer.raw(b"USER")?;
                writer.byte(1)?;
                provider.user(writer)?;
            } else {
                writer.raw(original)?;
            }
        } else {
            let requested = if request.seed { SEED } else { original };
            if requested.is_empty() {
                for index in 0..provider.len() {
                    write_row(provider, index, writer)?;
                    if track_evaluated {
                        evaluated.push(index);
                    }
                }
            } else if let Some(index) =
                (0..provider.len()).find(|index| provider.name(*index).matches(requested))
            {
                write_row(provider, index, writer)?;
                if track_evaluated {
                    evaluated.push(index);
                }
            } else {
                writer.byte(3)?;
                writer.raw(original)?;
            }
        }
    }
    Ok(evaluated)
}
fn write_row(
    provider: &mut impl Provider,
    index: usize,
    writer: &mut Writer,
) -> Result<(), WireError> {
    writer.byte(3)?;
    provider.name(index).write(writer)?;
    // Failedも既知の空値として保持し、未知名だけの応答へ化けさせない。
    writer.byte(1)?;
    provider.value(index, writer)
}
struct Snapshot<'a> {
    table: &'a [EnvVar],
    user: Option<&'a [u8]>,
}
impl Provider for Snapshot<'_> {
    fn len(&self) -> usize {
        self.table.len()
    }
    fn name(&self, index: usize) -> Name<'_> {
        Name::Units(&self.table[index].name)
    }
    fn has_user(&self) -> bool {
        self.user.is_some()
    }
    fn user(&self, writer: &mut Writer) -> Result<(), WireError> {
        writer.raw(self.user.unwrap_or_default())
    }
    fn value(&mut self, index: usize, writer: &mut Writer) -> Result<(), WireError> {
        writer.raw(&self.table[index].value)
    }
}
/// OPT/SENDを含む要求に対するbodyだけを返す。値は既にbyte化済みで再escapeしない。
pub fn answer_env_send(
    plan: &EnvPlan,
    table: &[EnvVar],
    user: Option<&[u8]>,
    limits: &WireLimits,
) -> Result<EnvAnswer, WireError> {
    limits.check(Resource::SubnegotiationBytes, plan.bytes.len())?;
    let mut budget = crate::limits::Budget::new(*limits);
    budget.charge(Resource::UserVariables, table.len())?;
    for var in table {
        budget.charge(Resource::ConfigTextUnits, var.name.len())?;
        budget.charge(Resource::ConfigRawBytes, var.value.len())?;
    }
    if let Some(user) = user {
        budget.charge(Resource::ConfigRawBytes, user.len())?;
    }
    let mut writer = Writer::new(*limits, 0)?;
    let evaluated = render(plan, &mut Snapshot { table, user }, &mut writer, true)?;
    Ok(EnvAnswer {
        bytes: Bytes::new(writer.bytes),
        evaluated,
    })
}

use super::options::{PreparedAuth, PreparedAuthKind, PreparedOptions};
use crate::model::AuthOutcome;
#[derive(Clone, Copy)]
enum Descriptor {
    Device,
    Kbd,
    CodePage,
    CharSet,
    Custom(usize),
    Substitute,
    Seed,
    Confirm,
    Associated,
}
/// descriptorは固定列＋userVarsのindexだけで解決し、値の表を複製しない。
struct PreparedProvider<'a> {
    options: &'a mut PreparedOptions,
    outcome: Option<&'a AuthOutcome>,
}
impl PreparedProvider<'_> {
    fn descriptor(&self, mut index: usize) -> Descriptor {
        for descriptor in [
            Some(Descriptor::Device),
            self.options.kbd_type.as_ref().map(|_| Descriptor::Kbd),
            self.options.code_page.map(|_| Descriptor::CodePage),
            self.options.char_set.map(|_| Descriptor::CharSet),
        ]
        .into_iter()
        .flatten()
        {
            if index == 0 {
                return descriptor;
            }
            index -= 1;
        }
        if index < self.options.user_vars.len() {
            return Descriptor::Custom(index);
        }
        index -= self.options.user_vars.len();
        if self.options.auth_kind() != PreparedAuthKind::None {
            if index == 0 {
                return Descriptor::Substitute;
            }
            if index == 1 {
                return Descriptor::Seed;
            }
            index -= 2;
        }
        if self.options.send_conf_rec {
            if index == 0 {
                return Descriptor::Confirm;
            }
            index -= 1;
        }
        debug_assert_eq!(index, 0);
        Descriptor::Associated
    }
}
impl Provider for PreparedProvider<'_> {
    fn len(&self) -> usize {
        1 + usize::from(self.options.kbd_type.is_some())
            + usize::from(self.options.code_page.is_some())
            + usize::from(self.options.char_set.is_some())
            + self.options.user_vars.len()
            + if self.options.auth_kind() == PreparedAuthKind::None {
                0
            } else {
                2
            }
            + usize::from(self.options.send_conf_rec)
            + usize::from(self.options.associated_printer.is_some())
    }
    fn name(&self, index: usize) -> Name<'_> {
        match self.descriptor(index) {
            Descriptor::Device => Name::Ascii("DEVNAME"),
            Descriptor::Kbd => Name::Ascii("KBDTYPE"),
            Descriptor::CodePage => Name::Ascii("CODEPAGE"),
            Descriptor::CharSet => Name::Ascii("CHARSET"),
            Descriptor::Custom(i) => Name::Units(&self.options.user_vars[i].name),
            Descriptor::Substitute => Name::Ascii("IBMSUBSPW"),
            Descriptor::Seed => Name::Ascii("IBMRSEED"),
            Descriptor::Confirm => Name::Ascii("IBMSENDCONFREC"),
            Descriptor::Associated => Name::Ascii("IBMASSOCPRT"),
        }
    }
    fn has_user(&self) -> bool {
        self.options.auth.user().is_some()
    }
    fn user(&self, writer: &mut Writer) -> Result<(), WireError> {
        writer.units(self.options.auth.user().unwrap_or_default(), true, false)
    }
    fn value(&mut self, index: usize, writer: &mut Writer) -> Result<(), WireError> {
        match self.descriptor(index) {
            Descriptor::Device => {
                if let Some(device) = &mut self.options.device {
                    writer.units(&device.next()?, false, false)
                } else {
                    Ok(())
                }
            }
            Descriptor::Kbd => writer.units(
                self.options.kbd_type.as_deref().unwrap_or_default(),
                false,
                false,
            ),
            Descriptor::CodePage | Descriptor::CharSet => {
                let n = if matches!(self.descriptor(index), Descriptor::CodePage) {
                    self.options.code_page
                } else {
                    self.options.char_set
                }
                .unwrap_or(0);
                let mut buffer = ryu_js::Buffer::new();
                writer.raw(buffer.format(f64::from(n)).as_bytes())
            }
            Descriptor::Custom(i) => {
                let var = &self.options.user_vars[i];
                if let Some(raw) = &var.raw {
                    writer.raw(raw)
                } else {
                    writer.units(var.value.as_deref().unwrap_or_default(), false, false)
                }
            }
            Descriptor::Substitute => match (&self.options.auth, self.outcome) {
                (PreparedAuth::LegacyCleartext { password, .. }, _) => {
                    writer.units(password, true, true)
                }
                (PreparedAuth::Substitute { .. }, Some(AuthOutcome::Ready { substitute, .. })) => {
                    writer.escaped(substitute)
                }
                _ => Ok(()),
            },
            Descriptor::Seed => match (&self.options.auth, self.outcome) {
                (
                    PreparedAuth::Substitute { .. },
                    Some(
                        AuthOutcome::Ready { client_seed, .. }
                        | AuthOutcome::Failed { client_seed },
                    ),
                ) => writer.escaped(client_seed),
                _ => Ok(()),
            },
            Descriptor::Confirm => writer.raw(b"YES"),
            Descriptor::Associated => writer.units(
                self.options
                    .associated_printer
                    .as_deref()
                    .unwrap_or_default(),
                false,
                false,
            ),
        }
    }
}
impl PreparedOptions {
    /// 39/ISを含むSB payloadを返す。最終IAC framingはcaller、総送出予算は呼出ごとにも検査する。
    /// 値評価は一度だけ行い、途中拒否なら既存current/採番へ戻す。
    pub fn answer_environment(
        &mut self,
        plan: &EnvPlan,
        outcome: Option<&AuthOutcome>,
    ) -> Result<Bytes, WireError> {
        self.answer_environment_budgeted(plan, outcome, self.limits.max_outgoing_bytes)
    }
    /// Engineの累積send残量を確保/採番前に反映し、通常設定の保持予算は変えない。
    pub(crate) fn answer_environment_budgeted(
        &mut self,
        plan: &EnvPlan,
        outcome: Option<&AuthOutcome>,
        remaining: usize,
    ) -> Result<Bytes, WireError> {
        self.limits
            .check(Resource::SubnegotiationBytes, plan.bytes.len())?;
        if self.auth_kind() == PreparedAuthKind::Substitute && outcome.is_none() {
            return Err(WireError::InvalidConfig {
                field: "authentication outcome",
            });
        }
        let reply_limits = WireLimits {
            max_outgoing_bytes: remaining.min(self.limits.max_outgoing_bytes),
            ..self.limits
        };
        let mut writer = Writer::new(reply_limits, 4)?;
        writer.raw(&[39, 0])?;
        let checkpoint = self.device.as_ref().map(|device| device.checkpoint());
        let result = render(
            plan,
            &mut PreparedProvider {
                options: self,
                outcome,
            },
            &mut writer,
            false,
        );
        if let Err(error) = result {
            if let (Some(device), Some(checkpoint)) = (&mut self.device, checkpoint) {
                device.restore(checkpoint);
            }
            return Err(error);
        }
        Ok(Bytes::new(writer.bytes))
    }
}
