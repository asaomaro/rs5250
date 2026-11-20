//! Example-only bounded admission and publication shared by native verification consumers.
//! 20261116-native-hostserver-program child05 T1: runtime/network stays in each consumer;
//! native secret owners erase our buffers, not serde internals, allocator/OS copies or caller storage.
use serde::{
    Deserialize, Deserializer,
    de::{self, MapAccess, SeqAccess, Visitor},
};
use serde_json::{Value, json};
use std::{
    fmt,
    io::{self, Read, Write},
    num::NonZeroU16,
    time::Duration,
};
use ts5250_hostserver::{
    auth::{AdditionalFactor, Credentials, Password, UserId},
    client::{
        ClientConfig, ClientError, ClientErrorKind, Delivery, Host, Phase, PortSelection, Timeouts,
        TlsTrust,
    },
    handshake::Service,
};
use zeroize::{Zeroize, Zeroizing};
pub(super) const INPUT_LIMIT: usize = 1_048_576;
pub(super) const OUTPUT_LIMIT: usize = 65_536;
pub(super) const INVALID: &[u8] = b"{\"version\":1,\"error\":\"invalid_request\"}";
macro_rules! names {
    ($name:ident {$($variant:ident=>$text:literal),+ $(,)?})=>{
        #[derive(Clone,Copy)] enum $name {$($variant),+}
        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D:Deserializer<'de>>(deserializer:D)->Result<Self,D::Error> {
                struct NameVisitor;
                impl Visitor<'_> for NameVisitor {
                    type Value=$name;
                    fn expecting(&self,f:&mut fmt::Formatter<'_>)->fmt::Result {f.write_str("a known verification name")}
                    fn visit_str<E:de::Error>(self,value:&str)->Result<Self::Value,E> {
                        match value {$($text=>Ok($name::$variant),)+_=>Err(E::custom("unknown verification name"))}
                    }
                }
                deserializer.deserialize_str(NameVisitor)
            }
        }
    };
}
pub(super) use names;
names!(ConfigField {Host=>"host",Security=>"security",Ca=>"ca",Ports=>"ports",Timeout=>"timeout_ms",Signon=>"signon",Central=>"central",File=>"file",Print=>"print",Database=>"database",DataQueue=>"data_queue",Command=>"command",Mapper=>"mapper",Ddm=>"ddm"});
names!(Security {Plaintext=>"plaintext",Tls=>"tls"});
/// Reject duplicate members before deserializing a second possibly secret value.
pub(super) fn mark_seen<E: de::Error>(bits: &mut u64, field: u32) -> Result<(), E> {
    let bit = 1u64
        .checked_shl(field)
        .ok_or_else(|| E::custom("too many verification fields"))?;
    if *bits & bit != 0 {
        return Err(E::custom("duplicate field"));
    }
    *bits |= bit;
    Ok(())
}
/// Absence is permitted only for explicitly optional fields; null never becomes absence.
pub(super) fn required<T, E: de::Error>(value: Option<T>) -> Result<T, E> {
    value.ok_or_else(|| E::custom("missing field"))
}
/// Accept only the deserializer's unsigned-integer event, never float or signed-number coercion.
pub(super) struct Unsigned<T>(pub(super) T);
impl<'de, T: TryFrom<u64>> Deserialize<'de> for Unsigned<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct IntegerVisitor<T>(std::marker::PhantomData<T>);
        impl<T: TryFrom<u64>> Visitor<'_> for IntegerVisitor<T> {
            type Value = Unsigned<T>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an unsigned verification integer")
            }
            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
                T::try_from(value)
                    .map(Unsigned)
                    .map_err(|_| E::custom("verification integer out of range"))
            }
        }
        deserializer.deserialize_any(IntegerVisitor(std::marker::PhantomData))
    }
}

pub(super) struct Sensitive<T: Copy + Zeroize>(pub(super) Zeroizing<Vec<T>>);
impl<T: Copy + Zeroize> Sensitive<T> {
    /// Grow into a new erasing owner so a normal reallocation cannot abandon a plaintext allocation.
    fn push<E: de::Error>(&mut self, value: T) -> Result<(), E> {
        if self.0.len() == INPUT_LIMIT {
            return Err(E::custom("verification array too large"));
        }
        if self.0.len() == self.0.capacity() {
            let capacity = self
                .0
                .capacity()
                .checked_mul(2)
                .ok_or_else(|| E::custom("verification array capacity overflow"))?
                .clamp(8, INPUT_LIMIT);
            let mut next = Zeroizing::new(Vec::new());
            next.try_reserve_exact(capacity)
                .map_err(|_| E::custom("verification allocation failed"))?;
            next.extend_from_slice(&self.0);
            let old = std::mem::replace(&mut self.0, next);
            drop(old);
        }
        self.0.push(value);
        Ok(())
    }
}
impl<'de, T: Copy + Zeroize + TryFrom<u64>> Deserialize<'de> for Sensitive<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ArrayVisitor<T>(std::marker::PhantomData<T>);
        impl<'de, T: Copy + Zeroize + TryFrom<u64>> Visitor<'de> for ArrayVisitor<T> {
            type Value = Sensitive<T>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an integer array")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut result = Sensitive(Zeroizing::new(Vec::new()));
                while let Some(Unsigned(value)) = seq.next_element::<Unsigned<T>>()? {
                    result.push::<A::Error>(value)?;
                }
                Ok(result)
            }
        }
        deserializer.deserialize_seq(ArrayVisitor(std::marker::PhantomData))
    }
}
/// Convert only validated UTF16 and keep each allocation under an erasing owner from creation.
pub(super) fn text(units: &[u16]) -> Result<Zeroizing<String>, ()> {
    let mut length = 0usize;
    for scalar in char::decode_utf16(units.iter().copied()) {
        let scalar = scalar.map_err(|_| ())?;
        length = length.checked_add(scalar.len_utf8()).ok_or(())?;
    }
    let mut out = Zeroizing::new(String::new());
    out.try_reserve_exact(length).map_err(|_| ())?;
    for scalar in char::decode_utf16(units.iter().copied()) {
        out.push(scalar.map_err(|_| ())?);
    }
    Ok(out)
}
#[derive(Default)]
struct Ports([Option<NonZeroU16>; 9]);
impl<'de> Deserialize<'de> for Ports {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct PortVisitor;
        impl<'de> Visitor<'de> for PortVisitor {
            type Value = Ports;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("typed endpoint ports")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Ports, A::Error> {
                let mut ports = Ports::default();
                let mut bits = 0;
                while let Some(field) = map.next_key::<ConfigField>()? {
                    mark_seen(&mut bits, field as u32)?;
                    let slot = match field {
                        ConfigField::Signon => 0,
                        ConfigField::Central => 1,
                        ConfigField::File => 2,
                        ConfigField::Print => 3,
                        ConfigField::Database => 4,
                        ConfigField::DataQueue => 5,
                        ConfigField::Command => 6,
                        ConfigField::Mapper => 7,
                        ConfigField::Ddm => 8,
                        _ => return Err(de::Error::custom("unexpected port field")),
                    };
                    ports.0[slot] = Some(
                        NonZeroU16::new(map.next_value::<Unsigned<u16>>()?.0)
                            .ok_or_else(|| de::Error::custom("zero port"))?,
                    );
                }
                Ok(ports)
            }
        }
        d.deserialize_map(PortVisitor)
    }
}
struct Certificates(Vec<Sensitive<u8>>);
impl<'de> Deserialize<'de> for Certificates {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct CaVisitor;
        impl<'de> Visitor<'de> for CaVisitor {
            type Value = Certificates;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("bounded explicit CA arrays")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Certificates, A::Error> {
                let mut certs = Vec::new();
                certs
                    .try_reserve_exact(256)
                    .map_err(|_| de::Error::custom("allocation failed"))?;
                let mut total = 0usize;
                while let Some(cert) = seq.next_element::<Sensitive<u8>>()? {
                    total = total
                        .checked_add(cert.0.len())
                        .ok_or_else(|| de::Error::custom("CA length overflow"))?;
                    if certs.len() == 256
                        || cert.0.is_empty()
                        || cert.0.len() > 65536
                        || total > 4 * 1024 * 1024
                    {
                        return Err(de::Error::custom("CA bound"));
                    }
                    certs.push(cert);
                }
                Ok(Certificates(certs))
            }
        }
        d.deserialize_seq(CaVisitor)
    }
}
pub(super) struct Configuration {
    host: Sensitive<u8>,
    security: Security,
    ca: Certificates,
    ports: Ports,
    timeout: Option<u32>,
}
impl<'de> Deserialize<'de> for Configuration {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct ConfigVisitor;
        impl<'de> Visitor<'de> for ConfigVisitor {
            type Value = Configuration;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an explicit client configuration")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Configuration, A::Error> {
                let (mut host, mut security, mut ca, mut ports, mut timeout) =
                    (None, None, None, None, None);
                let mut bits = 0;
                while let Some(field) = map.next_key::<ConfigField>()? {
                    mark_seen(&mut bits, field as u32)?;
                    match field {
                        ConfigField::Host => host = Some(map.next_value()?),
                        ConfigField::Security => security = Some(map.next_value()?),
                        ConfigField::Ca => ca = Some(map.next_value()?),
                        ConfigField::Ports => ports = Some(map.next_value()?),
                        ConfigField::Timeout => {
                            timeout = Some(map.next_value::<Unsigned<u32>>()?.0)
                        }
                        _ => return Err(de::Error::custom("unexpected configuration field")),
                    }
                }
                Ok(Configuration {
                    host: required(host)?,
                    security: required(security)?,
                    ca: required(ca)?,
                    ports: ports.unwrap_or_default(),
                    timeout,
                })
            }
        }
        d.deserialize_map(ConfigVisitor)
    }
}
impl Configuration {
    /// Validate all input-owned data without preparing DNS, requesting RNG readiness, or opening sockets.
    pub(super) fn admit(self) -> Result<ClientConfig, ()> {
        let host = Host::new(std::str::from_utf8(&self.host.0).map_err(|_| ())?).map_err(|_| ())?;
        let mut config = match self.security {
            Security::Plaintext => {
                if !self.ca.0.is_empty() {
                    return Err(());
                }
                ClientConfig::plaintext(host)
            }
            Security::Tls => {
                let mut ca = Zeroizing::new(Vec::new());
                ca.try_reserve_exact(self.ca.0.len()).map_err(|_| ())?;
                for mut cert in self.ca.0 {
                    ca.push(std::mem::take(&mut *cert.0));
                }
                ClientConfig::tls(host, TlsTrust::from_der(&ca).map_err(|_| ())?).map_err(|_| ())?
            }
        };
        if let Some(port) = self.ports.0[0] {
            config = config.with_signon_port(PortSelection::Explicit(port));
        }
        for (slot, service) in [
            Service::Central,
            Service::File,
            Service::Print,
            Service::Database,
            Service::DataQueue,
            Service::Command,
        ]
        .into_iter()
        .enumerate()
        {
            if let Some(port) = self.ports.0[slot + 1] {
                config = config.with_service_port(service, PortSelection::Explicit(port));
            }
        }
        if let Some(port) = self.ports.0[7] {
            config = config.with_mapper_port(port);
        }
        if let Some(port) = self.ports.0[8] {
            config = config.with_ddm_port(port);
        }
        if let Some(ms) = self.timeout {
            if !(1..=30000).contains(&ms) {
                return Err(());
            }
            let duration = Duration::from_millis(u64::from(ms));
            config = config.with_timeouts(
                Timeouts::new(
                    duration, duration, duration, duration, duration, duration, duration,
                )
                .map_err(|_| ())?,
            );
        }
        Ok(config)
    }
}
/// Transfer all UTF16 credentials into native erasing owners before any runtime or network admission.
pub(super) fn admit_credentials(
    user: Sensitive<u16>,
    password: Sensitive<u16>,
    factor: Option<Sensitive<u16>>,
) -> Result<(Credentials, Option<AdditionalFactor>), ()> {
    admit_credentials_from_units(
        &user.0,
        &password.0,
        factor.as_ref().map(|field| field.0.as_slice()),
    )
}

/// Admit independent erasing owners from the same bounded verification input.
pub(super) fn admit_credentials_from_units(
    user: &[u16],
    password: &[u16],
    factor: Option<&[u16]>,
) -> Result<(Credentials, Option<AdditionalFactor>), ()> {
    let user = text(user)?;
    let mut password = text(password)?;
    let credentials = Credentials::new(
        UserId::new(&user).map_err(|_| ())?,
        Password::new(std::mem::take(&mut *password)).map_err(|_| ())?,
    );
    let factor = if let Some(units) = factor {
        let mut value = text(units)?;
        Some(AdditionalFactor::new(std::mem::take(&mut *value)).map_err(|_| ())?)
    } else {
        None
    };
    Ok((credentials, factor))
}
/// Reserve the complete pre-counted receipt before side effects; this does not select a scenario's safe fields.
pub(super) fn reserve_output(maximum: usize) -> Result<Vec<u8>, ()> {
    if maximum > OUTPUT_LIMIT {
        return Err(());
    }
    let mut output = Vec::new();
    output.try_reserve_exact(maximum).map_err(|_| ())?;
    Ok(output)
}
/// Error text is selected from this closed mapping, never Debug/Display of an external failure.
pub(super) fn error_kind(kind: ClientErrorKind) -> &'static str {
    match kind {
        ClientErrorKind::InvalidConfig => "invalid_config",
        ClientErrorKind::Resolve => "resolve",
        ClientErrorKind::Connect => "connect",
        ClientErrorKind::Tls => "tls",
        ClientErrorKind::Timeout => "timeout",
        ClientErrorKind::UnexpectedEof => "unexpected_eof",
        ClientErrorKind::InvalidFrame => "invalid_frame",
        ClientErrorKind::CorrelationMismatch => "correlation_mismatch",
        ClientErrorKind::Limit => "limit",
        ClientErrorKind::Allocation => "allocation",
        ClientErrorKind::Entropy => "entropy",
        ClientErrorKind::UnsupportedCapability => "unsupported_capability",
        ClientErrorKind::HostRejected => "host_rejected",
        ClientErrorKind::Closed => "closed",
    }
}
/// Phase names contain no endpoint, account or lower-level diagnostic strings.
pub(super) fn phase_name(phase: Phase) -> &'static str {
    match phase {
        Phase::Prepare => "prepare",
        Phase::Dns => "dns",
        Phase::Mapper => "mapper",
        Phase::Tcp => "tcp",
        Phase::Tls => "tls",
        Phase::Attributes => "attributes",
        Phase::Seed => "seed",
        Phase::Authenticate => "authenticate",
        Phase::Exchange => "exchange",
        Phase::DatabaseOpen => "database_open",
        Phase::DatabaseAttributes => "database_attributes",
        Phase::DatabaseExchange => "database_exchange",
        Phase::CommandAttributes => "command_attributes",
        Phase::Command => "command",
        Phase::Program => "program",
        Phase::Definition => "definition",
        Phase::Queue => "queue",
        Phase::Pcml => "pcml",
        Phase::Close => "close",
    }
}
/// A complete reply is different from merely attempting a write; neither claims business completion.
pub(super) fn delivery_name(delivery: Delivery) -> &'static str {
    match delivery {
        Delivery::NotSent => "not_sent",
        Delivery::PossiblySent => "possibly_sent",
        Delivery::ReplyReceived => "reply_received",
    }
}
/// Numeric host refusal is explicit; there is no serialization of the error object or its source.
pub(super) fn failure(error: ClientError) -> Value {
    json!({"error":error_kind(error.kind()),"phase":phase_name(error.phase()),"delivery":delivery_name(error.delivery()),"closed":true,"host_return_code":error.host_return_code()})
}
struct Count {
    used: usize,
    limit: usize,
}
impl Write for Count {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.used = self
            .used
            .checked_add(bytes.len())
            .filter(|n| *n <= self.limit)
            .ok_or_else(|| io::Error::other("output bound"))?;
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
/// Count exactly the serializer's bytes, including escaping and punctuation.
pub(super) fn count(value: &Value) -> Result<usize, ()> {
    let mut count = Count {
        used: 0,
        limit: OUTPUT_LIMIT,
    };
    serde_json::to_writer(&mut count, value).map_err(|_| ())?;
    Ok(count.used)
}
/// Bound every possible failure without using an arbitrary free-form error string.
pub(super) fn maximum_failure() -> Value {
    // SQL attribute phase is the longest shared phase label; reserve its complete failure envelope.
    json!({"error":"unsupported_capability","phase":"database_attributes","delivery":"reply_received","closed":true,"host_return_code":u32::MAX})
}
/// Publish into the already reserved worst-case storage; unexpected size growth is a local failure, never partial operation output.
pub(super) fn encode(value: &Value, mut storage: Vec<u8>) -> Result<Vec<u8>, ()> {
    let needed = count(value)?;
    if needed > storage.capacity() {
        return Err(());
    }
    serde_json::to_writer(&mut storage, value).map_err(|_| ())?;
    Ok(storage)
}

/// Own stdin and its reusable read chunk under erasing storage, with one byte of over-limit lookahead.
pub(super) fn read_input(mut reader: impl Read) -> io::Result<Zeroizing<Vec<u8>>> {
    let mut input = Zeroizing::new(Vec::new());
    input
        .try_reserve_exact(INPUT_LIMIT + 1)
        .map_err(|_| io::Error::other("verification allocation failed"))?;
    let mut chunk = Zeroizing::new([0u8; 8192]);
    while input.len() <= INPUT_LIMIT {
        let available = (INPUT_LIMIT + 1 - input.len()).min(chunk.len());
        if available == 0 {
            break;
        }
        let count = reader.read(&mut chunk[..available])?;
        if count == 0 {
            break;
        }
        input.extend_from_slice(&chunk[..count]);
    }
    Ok(input)
}
/// A buffered final flush is part of publication; otherwise a closed pipe could incorrectly exit successfully.
pub(super) fn publish(mut writer: impl Write, bytes: &[u8]) -> io::Result<()> {
    writer.write_all(bytes)?;
    writer.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn erasing_array_growth_preserves_units_and_rejects_overflow_before_mutation() {
        let mut units = Sensitive(Zeroizing::new(Vec::new()));
        for value in 0..257u16 {
            units.push::<serde_json::Error>(value).unwrap();
        }
        assert!(units.0.iter().copied().eq(0..257));
        assert!(units.0.capacity() >= 257 && units.0.capacity() <= 1024);
        // Inspect initialized live storage only. Drop/old-allocation erasure follows the unchanged Zeroizing owner path.
        units.0.as_mut_slice().zeroize();
        assert!(units.0.iter().all(|&value| value == 0));
        let mut full = Sensitive(Zeroizing::new(vec![7u8; INPUT_LIMIT]));
        let pointer = full.0.as_ptr();
        assert!(full.push::<serde_json::Error>(9).is_err());
        assert_eq!(full.0.len(), INPUT_LIMIT);
        assert_eq!(full.0.as_ptr(), pointer);
        assert!(full.0.iter().all(|&value| value == 7));
        // Numeric type checking occurs before conversion into a native credential, with no float coercion.
        for json in [b"[1,-0]".as_slice(), b"[1,2.0]", b"[1,65536]", b"[1,null]"] {
            assert!(serde_json::from_slice::<Sensitive<u16>>(json).is_err());
        }
        assert!(text(&[0xD800]).is_err());
        assert!(text(&[0xFEFF, 0xD83D, 0xDE00, 0x85]).unwrap().as_str() == "\u{FEFF}😀\u{85}");
    }

    #[test]
    fn stdin_short_reads_stop_after_exactly_one_over_limit_byte() {
        struct Short {
            remaining: usize,
            read: usize,
        }
        impl Read for Short {
            fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
                let count = out.len().min(13).min(self.remaining);
                out[..count].fill(b'x');
                self.remaining -= count;
                self.read += count;
                Ok(count)
            }
        }
        for size in [0, INPUT_LIMIT, INPUT_LIMIT + 9] {
            let mut reader = Short {
                remaining: size,
                read: 0,
            };
            let input = read_input(&mut reader).unwrap();
            assert_eq!(reader.read, size.min(INPUT_LIMIT + 1));
            assert_eq!(input.len(), reader.read);
            assert!(input.iter().all(|&byte| byte == b'x'));
        }
    }

    /// The shared failure maximum must cover command phases too, before any future consumer performs I/O.
    #[test]
    fn shared_failure_reservation_bounds_every_current_kind_phase_and_delivery() {
        let maximum = count(&maximum_failure()).unwrap();
        let kinds = [
            ClientErrorKind::InvalidConfig,
            ClientErrorKind::Resolve,
            ClientErrorKind::Connect,
            ClientErrorKind::Tls,
            ClientErrorKind::Timeout,
            ClientErrorKind::UnexpectedEof,
            ClientErrorKind::InvalidFrame,
            ClientErrorKind::CorrelationMismatch,
            ClientErrorKind::Limit,
            ClientErrorKind::Allocation,
            ClientErrorKind::Entropy,
            ClientErrorKind::UnsupportedCapability,
            ClientErrorKind::HostRejected,
            ClientErrorKind::Closed,
        ];
        let phases = [
            Phase::Prepare,
            Phase::Dns,
            Phase::Mapper,
            Phase::Tcp,
            Phase::Tls,
            Phase::Attributes,
            Phase::Seed,
            Phase::Authenticate,
            Phase::Exchange,
            Phase::DatabaseOpen,
            Phase::DatabaseAttributes,
            Phase::DatabaseExchange,
            Phase::CommandAttributes,
            Phase::Command,
            Phase::Program,
            Phase::Definition,
            Phase::Queue,
            Phase::Pcml,
            Phase::Close,
        ];
        for kind in kinds {
            for phase in phases {
                for delivery in [
                    Delivery::NotSent,
                    Delivery::PossiblySent,
                    Delivery::ReplyReceived,
                ] {
                    let actual = json!({"error":error_kind(kind),"phase":phase_name(phase),"delivery":delivery_name(delivery),"closed":true,"host_return_code":u32::MAX});
                    assert!(
                        count(&actual).unwrap() <= maximum,
                        "fixed failure classification exceeds the shared reservation"
                    );
                }
            }
        }
    }

    #[test]
    fn counted_receipt_fits_reserved_storage_without_growth_and_rejects_one_more_byte() {
        let exact = json!("\n".repeat(32767));
        assert_eq!(count(&exact).unwrap(), OUTPUT_LIMIT);
        let storage = reserve_output(OUTPUT_LIMIT).unwrap();
        let pointer = storage.as_ptr();
        let capacity = storage.capacity();
        let encoded = encode(&exact, storage).unwrap();
        assert_eq!(encoded.len(), OUTPUT_LIMIT);
        assert_eq!(encoded.as_ptr(), pointer);
        assert_eq!(encoded.capacity(), capacity);
        assert!(count(&json!("x".repeat(OUTPUT_LIMIT - 1))).is_err());
        assert!(reserve_output(OUTPUT_LIMIT + 1).is_err());
        assert!(encode(&json!("payload"), Vec::new()).is_err());
    }
}
