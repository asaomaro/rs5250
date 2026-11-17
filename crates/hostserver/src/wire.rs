//! 原典: ACS同梱jt400 ClientAccessDataStreamのheader契約とSignonInfoReqのLL/CP配置。
//! 数値根拠: 20261116-native-hostserver-auth-core research F1/F10、T1の独立したchecked実装。
//! The twenty-byte header and inclusive LL/CP layout are protocol facts; this module assigns no service meaning.
use crate::{
    error::{Error, ErrorKind},
    limits::WireLimits,
    secret::SecretBytes,
};
use std::fmt;
use zeroize::Zeroizing;

const HEADER: usize = 20;
const PARAMETER_HEADER: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeaderFields {
    pub attributes: u16,
    pub server_id: u16,
    pub instance: u32,
    pub correlation: u32,
    pub request_id: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    total_length: u32,
    fields: HeaderFields,
    template_length: u16,
}
impl Header {
    /// Inspect a fixed prefix so a transport can reject its declared size before receiving the body.
    pub fn decode_prefix(input: &[u8], limits: WireLimits) -> Result<Self, Error> {
        let prefix = input
            .get(..HEADER)
            .ok_or(Error::new(ErrorKind::Truncated))?;
        let total_length = u32::from_be_bytes(prefix[0..4].try_into().unwrap());
        let total = usize::try_from(total_length).map_err(|_| Error::new(ErrorKind::FrameLimit))?;
        if total < HEADER {
            return Err(Error::new(ErrorKind::InvalidLength));
        }
        if total > limits.max_frame_bytes() {
            return Err(Error::new(ErrorKind::FrameLimit));
        }
        let template_length = u16::from_be_bytes([prefix[16], prefix[17]]);
        if usize::from(template_length) > total - HEADER {
            return Err(Error::new(ErrorKind::InvalidLength));
        }
        Ok(Self {
            total_length,
            fields: HeaderFields {
                attributes: u16::from_be_bytes([prefix[4], prefix[5]]),
                server_id: u16::from_be_bytes([prefix[6], prefix[7]]),
                instance: u32::from_be_bytes(prefix[8..12].try_into().unwrap()),
                correlation: u32::from_be_bytes(prefix[12..16].try_into().unwrap()),
                request_id: u16::from_be_bytes([prefix[18], prefix[19]]),
            },
            template_length,
        })
    }
    /// 宣言された完全frameのbyte数を返す。
    pub const fn total_length(self) -> u32 {
        self.total_length
    }
    /// client/server attributeの2byteを保持した値を返す。
    pub const fn attributes(self) -> u16 {
        self.fields.attributes
    }
    /// 受信したservice識別値を返す。
    pub const fn server_id(self) -> u16 {
        self.fields.server_id
    }
    /// 受信したinstance値を変換せず返す。
    pub const fn instance(self) -> u32 {
        self.fields.instance
    }
    /// 呼出し側が相関を照合するための値を返す。
    pub const fn correlation(self) -> u32 {
        self.fields.correlation
    }
    /// header後の固定templateのbyte数を返す。
    pub const fn template_length(self) -> u16 {
        self.template_length
    }
    /// 要求/返答の識別値を返す。
    pub const fn request_id(self) -> u16 {
        self.fields.request_id
    }
}

pub struct FrameView<'a> {
    header: Header,
    template: &'a [u8],
    parameters: &'a [u8],
    limits: WireLimits,
}
impl<'a> FrameView<'a> {
    /// Require one complete frame; concatenated records belong to the transport's framing loop.
    pub fn parse_exact(input: &'a [u8], limits: WireLimits) -> Result<Self, Error> {
        let header = Header::decode_prefix(input, limits)?;
        let length = header.total_length as usize;
        if input.len() < length {
            return Err(Error::new(ErrorKind::Truncated));
        }
        if input.len() > length {
            return Err(Error::new(ErrorKind::TrailingData));
        }
        let template_end = HEADER + usize::from(header.template_length);
        Ok(Self {
            header,
            template: &input[HEADER..template_end],
            parameters: &input[template_end..],
            limits,
        })
    }
    /// 本文を含まない検査済みheaderを返す。
    pub const fn header(&self) -> Header {
        self.header
    }
    /// Explicitly borrow the template, which may contain authentication material.
    pub fn expose_template(&self) -> &'a [u8] {
        self.template
    }
    /// Validate the complete LL/CP region before returning any parameter to a consumer.
    pub fn parameters(&self) -> Result<Parameters<'a>, Error> {
        let mut rest = self.parameters;
        let mut count = 0usize;
        while !rest.is_empty() {
            count = count
                .checked_add(1)
                .ok_or(Error::new(ErrorKind::ParameterLimit))?;
            if count > usize::from(self.limits.max_parameters()) {
                return Err(Error::new(ErrorKind::ParameterLimit));
            }
            let (length, _) = parameter_header(rest)?;
            rest = rest.get(length..).ok_or(Error::new(ErrorKind::Truncated))?;
        }
        Ok(Parameters {
            rest: self.parameters,
            remaining: count,
            offset: HEADER + self.template.len(),
        })
    }
}
impl fmt::Debug for FrameView<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FrameView")
            .field("header", &self.header)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Copy)]
pub struct Parameter<'a> {
    code_point: u16,
    data: &'a [u8],
    data_offset: usize,
}
impl<'a> Parameter<'a> {
    /// パラメーターの意味を利用側が判断するための値を返す。
    pub const fn code_point(self) -> u16 {
        self.code_point
    }
    /// Locate the value in its original frame so an owned response can retain ranges without copies.
    pub const fn data_offset(self) -> usize {
        self.data_offset
    }
    /// Explicitly borrow the value without a payload-bearing Debug implementation.
    pub fn expose_data(self) -> &'a [u8] {
        self.data
    }
}
impl fmt::Debug for Parameter<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Parameter")
            .field("code_point", &self.code_point)
            .field("data_bytes", &self.data.len())
            .finish()
    }
}

pub struct Parameters<'a> {
    rest: &'a [u8],
    remaining: usize,
    offset: usize,
}
impl<'a> Iterator for Parameters<'a> {
    type Item = Parameter<'a>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.remaining == 0 {
            return None;
        }
        // parameters() validated the immutable region in full; neither the source nor its limit can change.
        let (length, code_point) = parameter_header(self.rest).expect("validated parameter region");
        let (parameter, rest) = self.rest.split_at(length);
        self.rest = rest;
        self.remaining -= 1;
        let data_offset = self.offset + PARAMETER_HEADER;
        self.offset += length;
        Some(Parameter {
            code_point,
            data: &parameter[PARAMETER_HEADER..],
            data_offset,
        })
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.remaining, Some(self.remaining))
    }
}
impl ExactSizeIterator for Parameters<'_> {}
impl std::iter::FusedIterator for Parameters<'_> {}
impl fmt::Debug for Parameters<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Parameters")
            .field("remaining", &self.remaining)
            .finish()
    }
}

fn parameter_header(input: &[u8]) -> Result<(usize, u16), Error> {
    let header = input
        .get(..PARAMETER_HEADER)
        .ok_or(Error::new(ErrorKind::Truncated))?;
    let length = usize::try_from(u32::from_be_bytes(header[..4].try_into().unwrap()))
        .map_err(|_| Error::new(ErrorKind::InvalidLength))?;
    if length < PARAMETER_HEADER {
        return Err(Error::new(ErrorKind::InvalidLength));
    }
    if length > input.len() {
        return Err(Error::new(ErrorKind::Truncated));
    }
    Ok((length, u16::from_be_bytes([header[4], header[5]])))
}

/// Count every byte and parameter before a single output allocation; return no partial frame on failure.
pub fn encode_frame(
    fields: HeaderFields,
    template: &[u8],
    parameters: &[(u16, &[u8])],
    limits: WireLimits,
) -> Result<SecretBytes, Error> {
    let total = encoded_frame_len(template, parameters, limits)?;
    let mut output = Zeroizing::new(Vec::new());
    output
        .try_reserve_exact(total)
        .map_err(|_| Error::new(ErrorKind::AllocationFailed))?;
    output.resize(total, 0);
    encode_frame_into(fields, template, parameters, &mut output, limits)?;
    Ok(SecretBytes::new(std::mem::take(&mut *output)))
}
/// Share inclusive LL/CP validation with consumers that own their allocation and retention policy.
pub(crate) fn encoded_frame_len(
    template: &[u8],
    parameters: &[(u16, &[u8])],
    limits: WireLimits,
) -> Result<usize, Error> {
    if parameters.len() > usize::from(limits.max_parameters()) {
        return Err(Error::new(ErrorKind::ParameterLimit));
    }
    u16::try_from(template.len()).map_err(|_| Error::new(ErrorKind::InvalidLength))?;
    let mut total = HEADER
        .checked_add(template.len())
        .ok_or(Error::new(ErrorKind::InvalidLength))?;
    for &(_, data) in parameters {
        let length = PARAMETER_HEADER
            .checked_add(data.len())
            .ok_or(Error::new(ErrorKind::InvalidLength))?;
        u32::try_from(length).map_err(|_| Error::new(ErrorKind::InvalidLength))?;
        total = total
            .checked_add(length)
            .ok_or(Error::new(ErrorKind::InvalidLength))?;
    }
    u32::try_from(total).map_err(|_| Error::new(ErrorKind::InvalidLength))?;
    if total > limits.max_frame_bytes() {
        return Err(Error::new(ErrorKind::FrameLimit));
    }
    Ok(total)
}
/// Validate every field and output capacity before writing; preserve the caller's unused tail.
/// The consumer can classify a short output separately; this internal helper retains InvalidLength.
pub(crate) fn encode_frame_into(
    fields: HeaderFields,
    template: &[u8],
    parameters: &[(u16, &[u8])],
    out: &mut [u8],
    limits: WireLimits,
) -> Result<usize, Error> {
    let total = encoded_frame_len(template, parameters, limits)?;
    if out.len() < total {
        return Err(Error::new(ErrorKind::InvalidLength));
    }
    let out = &mut out[..total];
    out[..4].copy_from_slice(&(total as u32).to_be_bytes());
    out[4..6].copy_from_slice(&fields.attributes.to_be_bytes());
    out[6..8].copy_from_slice(&fields.server_id.to_be_bytes());
    out[8..12].copy_from_slice(&fields.instance.to_be_bytes());
    out[12..16].copy_from_slice(&fields.correlation.to_be_bytes());
    out[16..18].copy_from_slice(&(template.len() as u16).to_be_bytes());
    out[18..20].copy_from_slice(&fields.request_id.to_be_bytes());
    let mut at = HEADER + template.len();
    out[HEADER..at].copy_from_slice(template);
    for &(code_point, data) in parameters {
        let length = PARAMETER_HEADER + data.len();
        out[at..at + 4].copy_from_slice(&(length as u32).to_be_bytes());
        out[at + 4..at + 6].copy_from_slice(&code_point.to_be_bytes());
        out[at + 6..at + length].copy_from_slice(data);
        at += length;
    }
    Ok(total)
}
