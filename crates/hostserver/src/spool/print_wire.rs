//! NetPrint framing and attributes follow ACS NPDataStream and NPCPAttributeValue (spool F3/F5).
use crate::{
    error::{Error, ErrorKind as E},
    limits::WireLimits,
    secret::SecretBytes,
    wire::{FrameView, HeaderFields, encode_frame_into, encoded_frame_len},
};
use ts5250_ebcdic::strict::StrictCodec;
use zeroize::Zeroizing;

pub(crate) const SERVER_ID: u16 = 0xe003;
pub(crate) const FRAME_CAP: usize = 256 * 1024;
pub(crate) const CP_CAP: u16 = 32;
const ATTRIBUTE_CAP: usize = 64;
const TEMPLATE_LEN: usize = 12;
const CP_HEADER_LEN: usize = 6;
const ATTR_HEADER_LEN: usize = 4;
const ATTR_ROW_LEN: usize = 12;
const CP_ATTRIBUTE_IDS: u16 = 7;
pub(crate) const CP_ATTRIBUTES: u16 = 8;
pub(crate) const HOST_CCSID: u16 = 138;
pub(crate) const NLV: u16 = 180;
pub(crate) const SERVER_DETAILS: [u16; 4] = [59, 60, 62, 141];

type Result<T> = std::result::Result<T, Error>;

/// The Print stage remains distinct from the general authenticated transport phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrintStage {
    Ccsid,
    Language,
    ServerDetails,
}
impl PrintStage {
    const fn object(self) -> u16 {
        8
    }

    const fn action(self) -> u16 {
        match self {
            Self::Ccsid | Self::ServerDetails => 15,
            Self::Language => 14,
        }
    }
}

pub(crate) struct Request {
    stage: PrintStage,
    frame: Zeroizing<Vec<u8>>,
}
impl Request {
    pub(crate) const fn stage(&self) -> PrintStage {
        self.stage
    }

    /// Bind only the existing transport counter after all frame capacity and contents were admitted.
    pub(crate) fn bind(mut self, correlation: u32) -> SecretBytes {
        self.frame[12..16].copy_from_slice(&correlation.to_be_bytes());
        SecretBytes::new(std::mem::take(&mut *self.frame))
    }
}

fn request(stage: PrintStage, cps: &[(u16, &[u8])], limits: WireLimits) -> Result<Request> {
    let mut template = [0; TEMPLATE_LEN];
    template[..2].copy_from_slice(&stage.action().to_be_bytes());
    let mut frame = reserved(encoded_frame_len(&template, cps, limits)?)?;
    encode_frame_into(
        HeaderFields {
            attributes: 0,
            instance: 0,
            correlation: 0,
            server_id: SERVER_ID,
            request_id: stage.object(),
        },
        &template,
        cps,
        &mut frame,
        limits,
    )?;
    Ok(Request { stage, frame })
}

fn fixed_error(kind: E) -> Error {
    Error::new(kind)
}

fn reserved(len: usize) -> Result<Zeroizing<Vec<u8>>> {
    let mut out = Zeroizing::new(Vec::new());
    out.try_reserve_exact(len)
        .map_err(|_| fixed_error(E::AllocationFailed))?;
    out.resize(len, 0);
    Ok(out)
}

pub(crate) enum AttrValue<'a> {
    Int(i32),
    Text(&'a str),
}

fn id_list(ids: &[u16]) -> Result<Zeroizing<Vec<u8>>> {
    if ids.is_empty() || ids.len() > ATTRIBUTE_CAP {
        return Err(fixed_error(E::ParameterLimit));
    }
    let mut result = reserved(ATTR_HEADER_LEN + ids.len() * 2)?;
    result[..2].copy_from_slice(&(ids.len() as u16).to_be_bytes());
    result[2..4].copy_from_slice(&2_u16.to_be_bytes());
    for (slot, &id) in result[ATTR_HEADER_LEN..]
        .as_chunks_mut::<2>()
        .0
        .iter_mut()
        .zip(ids)
    {
        *slot = id.to_be_bytes();
    }
    Ok(result)
}

fn attributes(
    fields: &[(u16, AttrValue<'_>)],
    codec: Option<StrictCodec>,
) -> Result<Zeroizing<Vec<u8>>> {
    if fields.is_empty() || fields.len() > ATTRIBUTE_CAP {
        return Err(fixed_error(E::ParameterLimit));
    }
    let mut lengths = [0; ATTRIBUTE_CAP];
    let mut total = ATTR_HEADER_LEN + ATTR_ROW_LEN * fields.len();
    for (index, (id, value)) in fields.iter().enumerate() {
        if fields[..index].iter().any(|(prior, _)| prior == id) {
            return Err(fixed_error(E::DuplicateParameter));
        }
        let len = match value {
            AttrValue::Int(_) => 4,
            AttrValue::Text(text) => {
                if text.contains('\0') {
                    return Err(fixed_error(E::InvalidField));
                }
                codec
                    .ok_or_else(|| fixed_error(E::UnsupportedLevel))?
                    .encoded_len(text)
                    .map_err(|_| fixed_error(E::InvalidField))?
                    .checked_add(1)
                    .ok_or_else(|| fixed_error(E::InvalidLength))?
            }
        };
        lengths[index] = len;
        total = total
            .checked_add(len)
            .ok_or_else(|| fixed_error(E::InvalidLength))?;
    }
    if total > FRAME_CAP {
        return Err(fixed_error(E::FrameLimit));
    }

    let mut result = reserved(total)?;
    result[..2].copy_from_slice(&(fields.len() as u16).to_be_bytes());
    result[2..4].copy_from_slice(&(ATTR_ROW_LEN as u16).to_be_bytes());
    let mut position = ATTR_HEADER_LEN + ATTR_ROW_LEN * fields.len();
    for (index, ((id, value), len)) in fields.iter().zip(lengths).enumerate() {
        let row = ATTR_HEADER_LEN + ATTR_ROW_LEN * index;
        let end = position + len;
        let kind: u16 = match value {
            AttrValue::Int(value) => {
                result[position..end].copy_from_slice(&value.to_be_bytes());
                3
            }
            AttrValue::Text(value) => {
                let content = &mut result[position..end - 1];
                codec
                    .expect("text was admitted with an encoding")
                    .encode_into(value, content)
                    .map_err(|_| fixed_error(E::InvalidField))?;
                if content.contains(&0) {
                    return Err(fixed_error(E::InvalidField));
                }
                5
            }
        };
        result[row..row + 2].copy_from_slice(&id.to_be_bytes());
        result[row + 2..row + 4].copy_from_slice(&kind.to_be_bytes());
        result[row + 4..row + 8].copy_from_slice(&(len as u32).to_be_bytes());
        result[row + 8..row + 12]
            .copy_from_slice(&((position + CP_HEADER_LEN) as u32).to_be_bytes());
        position = end;
    }
    Ok(result)
}

pub(crate) fn request_ccsid(limits: WireLimits) -> Result<Request> {
    // ACS ExecutionEnvironment in two fresh JVMs advertises UCS2; only a number is sent before negotiation.
    let ids = id_list(&[HOST_CCSID])?;
    let offered = attributes(&[(HOST_CCSID, AttrValue::Int(13488))], None)?;
    request(
        PrintStage::Ccsid,
        &[(CP_ATTRIBUTE_IDS, &ids), (CP_ATTRIBUTES, &offered)],
        limits,
    )
}

pub(crate) fn request_language(
    limits: WireLimits,
    codec: StrictCodec,
    nlv: &str,
) -> Result<Request> {
    let ids = id_list(&[NLV])?;
    let language = attributes(&[(NLV, AttrValue::Text(nlv))], Some(codec))?;
    request(
        PrintStage::Language,
        &[(CP_ATTRIBUTE_IDS, &ids), (CP_ATTRIBUTES, &language)],
        limits,
    )
}

pub(crate) fn request_details(limits: WireLimits) -> Result<Request> {
    let ids = id_list(&SERVER_DETAILS)?;
    request(
        PrintStage::ServerDetails,
        &[(CP_ATTRIBUTE_IDS, &ids)],
        limits,
    )
}

pub(crate) struct Reply {
    raw: SecretBytes,
    code: u16,
    cps: Vec<CodePoint>,
}
struct CodePoint {
    id: u16,
    position: usize,
    len: usize,
}
impl Reply {
    /// Check the complete action envelope before returning an owning reply with borrowed CP access.
    pub(crate) fn parse(
        raw: SecretBytes,
        stage: PrintStage,
        correlation: u32,
        limits: WireLimits,
    ) -> Result<Self> {
        let frame = FrameView::parse_exact(raw.expose(), limits)?;
        let header = frame.header();
        let template = frame.expose_template();
        if header.server_id() != SERVER_ID
            || header.correlation() != correlation
            || header.request_id() != (stage.object() | 0x8000)
            || template.len() != TEMPLATE_LEN
            || u16::from_be_bytes([template[0], template[1]]) != stage.action()
            || template[2..6] != [0; 4]
            || template[8..12] != [0; 4]
        {
            return Err(fixed_error(E::UnexpectedReply));
        }
        let code = u16::from_be_bytes([template[6], template[7]]);
        let parameters = frame.parameters()?;
        let mut cps: Vec<CodePoint> = Vec::new();
        cps.try_reserve_exact(parameters.len())
            .map_err(|_| fixed_error(E::AllocationFailed))?;
        for cp in parameters {
            if cps.iter().any(|previous| previous.id == cp.code_point()) {
                return Err(fixed_error(E::DuplicateParameter));
            }
            cps.push(CodePoint {
                id: cp.code_point(),
                position: cp.data_offset(),
                len: cp.expose_data().len(),
            });
        }
        Ok(Self { raw, code, cps })
    }

    pub(crate) const fn code(&self) -> u16 {
        self.code
    }

    pub(crate) fn code_point(&self, id: u16) -> Option<&[u8]> {
        let item = self.cps.iter().find(|cp| cp.id == id)?;
        Some(&self.raw.expose()[item.position..item.position + item.len])
    }

    /// A terminal operation only accepts code points belonging to its declared reply family.
    pub(crate) fn require_code_points(&self, allowed: &[u16]) -> Result<()> {
        if self.cps.iter().any(|cp| !allowed.contains(&cp.id)) {
            return Err(fixed_error(E::UnexpectedReply));
        }
        Ok(())
    }

    pub(crate) fn attributes(&self) -> Result<Attributes<'_>> {
        let payload = self
            .code_point(CP_ATTRIBUTES)
            .ok_or_else(|| fixed_error(E::MissingParameter))?;
        Attributes::parse(payload)
    }

    pub(crate) fn into_raw(self) -> SecretBytes {
        self.raw
    }
}

/// Admit every referenced range before any attribute can be interpreted.
pub(crate) struct Attributes<'a> {
    raw: &'a [u8],
    fields: Vec<AttributeField>,
}
struct AttributeField {
    id: u16,
    kind: u16,
    start: usize,
    end: usize,
}
impl<'a> Attributes<'a> {
    fn parse(raw: &'a [u8]) -> Result<Self> {
        let header = raw
            .get(..ATTR_HEADER_LEN)
            .ok_or_else(|| fixed_error(E::Truncated))?;
        let count = usize::from(u16::from_be_bytes([header[0], header[1]]));
        let stride = usize::from(u16::from_be_bytes([header[2], header[3]]));
        if count > ATTRIBUTE_CAP || stride < ATTR_ROW_LEN {
            return Err(fixed_error(E::InvalidLength));
        }
        let table_end = ATTR_HEADER_LEN + count * stride;
        if table_end > raw.len() {
            return Err(fixed_error(E::Truncated));
        }
        let mut fields: Vec<AttributeField> = Vec::new();
        fields
            .try_reserve_exact(count)
            .map_err(|_| fixed_error(E::AllocationFailed))?;
        for row in raw[ATTR_HEADER_LEN..table_end].chunks_exact(stride) {
            let id = u16::from_be_bytes([row[0], row[1]]);
            let kind = u16::from_be_bytes([row[2], row[3]]);
            let len = u32::from_be_bytes(row[4..8].try_into().expect("attribute row")) as usize;
            let disp = u32::from_be_bytes(row[8..12].try_into().expect("attribute row")) as usize;
            let start = disp
                .checked_sub(CP_HEADER_LEN)
                .ok_or_else(|| fixed_error(E::InvalidLength))?;
            let end = start
                .checked_add(len)
                .ok_or_else(|| fixed_error(E::InvalidLength))?;
            if start < table_end || end > raw.len() {
                return Err(fixed_error(E::InvalidLength));
            }
            let value = &raw[start..end];
            match kind {
                3 | 4 if len != 4 => return Err(fixed_error(E::InvalidLength)),
                5 | 6
                    if value
                        .strip_suffix(&[0])
                        .is_none_or(|text| text.contains(&0)) =>
                {
                    return Err(fixed_error(E::InvalidField));
                }
                _ => {}
            }
            if fields.iter().any(|prior| prior.id == id) {
                return Err(fixed_error(E::DuplicateParameter));
            }
            if fields
                .iter()
                .any(|prior| start < prior.end && prior.start < end)
            {
                return Err(fixed_error(E::InvalidLength));
            }
            fields.push(AttributeField {
                id,
                kind,
                start,
                end,
            });
        }
        Ok(Self { raw, fields })
    }

    pub(crate) fn integer(&self, id: u16) -> Result<Option<i32>> {
        let Some(field) = self.fields.iter().find(|field| field.id == id) else {
            return Ok(None);
        };
        if !matches!(field.kind, 3 | 4) {
            return Err(fixed_error(E::InvalidField));
        }
        Ok(Some(i32::from_be_bytes(
            self.raw[field.start..field.end]
                .try_into()
                .expect("validated integer"),
        )))
    }

    pub(crate) fn text(&self, id: u16, codec: StrictCodec) -> Result<Option<SecretBytes>> {
        let Some(field) = self.fields.iter().find(|field| field.id == id) else {
            return Ok(None);
        };
        if !matches!(field.kind, 5 | 6) {
            return Err(fixed_error(E::InvalidField));
        }
        let content = &self.raw[field.start..field.end - 1];
        let len = codec
            .decoded_len(content)
            .map_err(|_| fixed_error(E::InvalidField))?;
        let mut output = reserved(len)?;
        codec
            .decode_into(content, &mut output)
            .map_err(|_| fixed_error(E::InvalidField))?;
        Ok(Some(SecretBytes::new(std::mem::take(&mut *output))))
    }
}
