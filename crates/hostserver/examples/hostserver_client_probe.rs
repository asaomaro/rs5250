//! Bounded native client verification. Full typed admission precedes DNS/RNG/network operations.
//! Only fixed classifications and explicitly selected safe metadata leave the process.
use serde::{
    Deserialize, Deserializer,
    de::{self, MapAccess, SeqAccess, Visitor},
};
use serde_json::{Value, json};
use std::{
    fmt,
    io::{self, Read, Write},
    num::NonZeroU16,
    process::ExitCode,
    time::Duration,
};
use ts5250_hostserver::{
    auth::{AdditionalFactor, Credentials, Password, UserId},
    client::{
        Client, ClientConfig, ClientError, ClientErrorKind, Delivery, Host, Phase, PortSelection,
        Timeouts, TlsTrust,
    },
    handshake::Service,
};
use zeroize::{Zeroize, Zeroizing};
const INPUT_LIMIT: usize = 1_048_576;
const OUTPUT_LIMIT: usize = 65_536;
const OP_LIMIT: usize = 64;
const CREDENTIAL_LIMIT: usize = 16;
const INVALID: &[u8] = b"{\"version\":1,\"error\":\"invalid_request\"}";
const ARG_ERROR: &[u8] = b"hostserver_client_probe: invalid arguments\n";
const IO_ERROR: &[u8] = b"hostserver_client_probe: local I/O failure\n";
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
names!(Field {Version=>"version",Config=>"config",Operations=>"operations",Host=>"host",Security=>"security",Ca=>"ca",Ports=>"ports",Timeout=>"timeout_ms",Kind=>"kind",User=>"user",Password=>"password",Factor=>"factor",Service=>"service",Signon=>"signon",Central=>"central",File=>"file",Print=>"print",Database=>"database",DataQueue=>"data_queue",Command=>"command",Mapper=>"mapper"});
names!(Kind {Attributes=>"attributes",VerifySignon=>"verify_signon",Connect=>"connect"});
names!(Security {Plaintext=>"plaintext",Tls=>"tls"});
names!(ServiceName {Central=>"central",File=>"file",Print=>"print",Database=>"database",DataQueue=>"data_queue",Command=>"command"});
impl Kind {
    /// The receipt kind is a closed literal, never a caller supplied string.
    fn text(self) -> &'static str {
        match self {
            Self::Attributes => "attributes",
            Self::VerifySignon => "verify_signon",
            Self::Connect => "connect",
        }
    }
}
impl ServiceName {
    /// Convert the schema vocabulary directly to the native closed service enum.
    fn native(self) -> Service {
        match self {
            Self::Central => Service::Central,
            Self::File => Service::File,
            Self::Print => Service::Print,
            Self::Database => Service::Database,
            Self::DataQueue => Service::DataQueue,
            Self::Command => Service::Command,
        }
    }
    /// Service identity is safe only as a known literal, never a peer or job identifier.
    fn text(self) -> &'static str {
        match self {
            Self::Central => "central",
            Self::File => "file",
            Self::Print => "print",
            Self::Database => "database",
            Self::DataQueue => "data_queue",
            Self::Command => "command",
        }
    }
}
/// Every scope uses this same duplicate rule before reading the duplicate value.
fn seen<E: de::Error>(bits: &mut u64, field: Field) -> Result<(), E> {
    let bit = 1u64 << (field as u32);
    if *bits & bit != 0 {
        return Err(E::custom("duplicate field"));
    }
    *bits |= bit;
    Ok(())
}
/// Absence is permitted only for explicitly optional fields; null never becomes absence.
fn required<T, E: de::Error>(value: Option<T>) -> Result<T, E> {
    value.ok_or_else(|| E::custom("missing field"))
}
/// Accept only the deserializer's unsigned-integer event, never float or signed-number coercion.
struct Unsigned<T>(T);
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

struct Sensitive<T: Copy + Zeroize>(Zeroizing<Vec<T>>);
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
fn text(units: &[u16]) -> Result<Zeroizing<String>, ()> {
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
struct Ports([Option<NonZeroU16>; 8]);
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
                while let Some(field) = map.next_key::<Field>()? {
                    seen(&mut bits, field)?;
                    let slot = match field {
                        Field::Signon => 0,
                        Field::Central => 1,
                        Field::File => 2,
                        Field::Print => 3,
                        Field::Database => 4,
                        Field::DataQueue => 5,
                        Field::Command => 6,
                        Field::Mapper => 7,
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
struct Configuration {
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
                while let Some(field) = map.next_key::<Field>()? {
                    seen(&mut bits, field)?;
                    match field {
                        Field::Host => host = Some(map.next_value()?),
                        Field::Security => security = Some(map.next_value()?),
                        Field::Ca => ca = Some(map.next_value()?),
                        Field::Ports => ports = Some(map.next_value()?),
                        Field::Timeout => timeout = Some(map.next_value::<Unsigned<u32>>()?.0),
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
    fn admit(self) -> Result<ClientConfig, ()> {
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
struct RawOperation {
    kind: Kind,
    service: Option<ServiceName>,
    user: Option<Sensitive<u16>>,
    password: Option<Sensitive<u16>>,
    factor: Option<Sensitive<u16>>,
}
impl<'de> Deserialize<'de> for RawOperation {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct OpVisitor;
        impl<'de> Visitor<'de> for OpVisitor {
            type Value = RawOperation;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a closed client operation")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<RawOperation, A::Error> {
                let (mut kind, mut service, mut user, mut password, mut factor) =
                    (None, None, None, None, None);
                let mut bits = 0;
                while let Some(field) = map.next_key::<Field>()? {
                    seen(&mut bits, field)?;
                    match field {
                        Field::Kind => kind = Some(map.next_value::<Kind>()?),
                        Field::Service => service = Some(map.next_value::<ServiceName>()?),
                        Field::User => user = Some(map.next_value::<Sensitive<u16>>()?),
                        Field::Password => password = Some(map.next_value::<Sensitive<u16>>()?),
                        Field::Factor => factor = Some(map.next_value::<Sensitive<u16>>()?),
                        _ => return Err(de::Error::custom("unexpected operation field")),
                    }
                }
                let kind = required(kind)?;
                match kind {
                    Kind::Attributes => {
                        if service.is_some()
                            || user.is_some()
                            || password.is_some()
                            || factor.is_some()
                        {
                            return Err(de::Error::custom("mixed operation"));
                        }
                    }
                    Kind::VerifySignon => {
                        if service.is_some() || user.is_none() || password.is_none() {
                            return Err(de::Error::custom("mixed operation"));
                        }
                    }
                    Kind::Connect => {
                        if service.is_none() || user.is_none() || password.is_none() {
                            return Err(de::Error::custom("missing credential operation field"));
                        }
                    }
                }
                Ok(RawOperation {
                    kind,
                    service,
                    user,
                    password,
                    factor,
                })
            }
        }
        d.deserialize_map(OpVisitor)
    }
}
enum Operation {
    Attributes,
    VerifySignon(Credentials, Option<AdditionalFactor>),
    Connect(ServiceName, Credentials, Option<AdditionalFactor>),
}
impl Operation {
    /// Only fixed receipt names survive the admission phase.
    fn kind(&self) -> Kind {
        match self {
            Self::Attributes => Kind::Attributes,
            Self::VerifySignon(..) => Kind::VerifySignon,
            Self::Connect(..) => Kind::Connect,
        }
    }
}
impl RawOperation {
    /// Convert the complete credential set before an earlier valid operation could contact any peer.
    fn admit(self) -> Result<Operation, ()> {
        if matches!(self.kind, Kind::Attributes) {
            return Ok(Operation::Attributes);
        }
        let user = text(&self.user.ok_or(())?.0)?;
        let mut password = text(&self.password.ok_or(())?.0)?;
        let credentials = Credentials::new(
            UserId::new(&user).map_err(|_| ())?,
            Password::new(std::mem::take(&mut *password)).map_err(|_| ())?,
        );
        let factor = if let Some(units) = self.factor {
            let mut value = text(&units.0)?;
            Some(AdditionalFactor::new(std::mem::take(&mut *value)).map_err(|_| ())?)
        } else {
            None
        };
        match self.kind {
            Kind::VerifySignon => Ok(Operation::VerifySignon(credentials, factor)),
            Kind::Connect => Ok(Operation::Connect(
                self.service.ok_or(())?,
                credentials,
                factor,
            )),
            Kind::Attributes => Err(()),
        }
    }
}
struct Operations(Vec<RawOperation>);
impl<'de> Deserialize<'de> for Operations {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct OpsVisitor;
        impl<'de> Visitor<'de> for OpsVisitor {
            type Value = Operations;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("bounded client operations")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Operations, A::Error> {
                let mut ops = Vec::new();
                ops.try_reserve_exact(OP_LIMIT)
                    .map_err(|_| de::Error::custom("allocation failed"))?;
                let mut credentials = 0;
                while let Some(op) = seq.next_element::<RawOperation>()? {
                    if ops.len() == OP_LIMIT {
                        return Err(de::Error::custom("operation bound"));
                    }
                    credentials += usize::from(!matches!(op.kind, Kind::Attributes));
                    if credentials > CREDENTIAL_LIMIT {
                        return Err(de::Error::custom("credential bound"));
                    }
                    ops.push(op);
                }
                Ok(Operations(ops))
            }
        }
        d.deserialize_seq(OpsVisitor)
    }
}
struct Request {
    config: Configuration,
    operations: Operations,
}
impl<'de> Deserialize<'de> for Request {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct RequestVisitor;
        impl<'de> Visitor<'de> for RequestVisitor {
            type Value = Request;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a versioned client request")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Request, A::Error> {
                let (mut version, mut config, mut operations) = (None, None, None);
                let mut bits = 0;
                while let Some(field) = map.next_key::<Field>()? {
                    seen(&mut bits, field)?;
                    match field {
                        Field::Version => version = Some(map.next_value::<Unsigned<u8>>()?.0),
                        Field::Config => config = Some(map.next_value()?),
                        Field::Operations => operations = Some(map.next_value()?),
                        _ => return Err(de::Error::custom("unexpected request field")),
                    }
                }
                if required::<_, A::Error>(version)? != 1 {
                    return Err(de::Error::custom("unsupported version"));
                }
                Ok(Request {
                    config: required(config)?,
                    operations: required(operations)?,
                })
            }
        }
        d.deserialize_map(RequestVisitor)
    }
}

/// Error text is selected from this closed mapping, never Debug/Display of an external failure.
fn error_kind(kind: ClientErrorKind) -> &'static str {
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
fn phase_name(phase: Phase) -> &'static str {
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
fn delivery_name(delivery: Delivery) -> &'static str {
    match delivery {
        Delivery::NotSent => "not_sent",
        Delivery::PossiblySent => "possibly_sent",
        Delivery::ReplyReceived => "reply_received",
    }
}
/// Numeric host refusal is explicit; there is no serialization of the error object or its source.
fn failure(error: ClientError) -> Value {
    json!({"error":error_kind(error.kind()),"phase":phase_name(error.phase()),"delivery":delivery_name(error.delivery()),"closed":true,"host_return_code":error.host_return_code()})
}
/// Schema-selected metadata is the entire successful receipt surface; all returned secret owners then drop locally.
async fn evaluate(client: &Client, operation: Operation) -> Result<Value, ClientError> {
    match operation {
        Operation::Attributes => {
            let reply = client.attributes().await?;
            Ok(
                json!({"return_code":reply.status().return_code(),"parameter_count":reply.parameter_count(),"diagnostic_count":reply.diagnostic_count(),"server_version":reply.version(),"server_level":reply.server_level(),"password_level":reply.password_level(),"mfa":reply.mfa(),"seed_present":reply.expose_seed().is_some(),"closed":true}),
            )
        }
        Operation::VerifySignon(credentials, factor) => {
            let reply = client.verify_signon(credentials, factor).await?;
            Ok(
                json!({"return_code":reply.status().return_code(),"parameter_count":reply.parameter_count(),"diagnostic_count":reply.diagnostic_count(),"server_ccsid":reply.server_ccsid(),"user_present":reply.user().is_some(),"job_present":reply.job().is_some(),"closed":true}),
            )
        }
        Operation::Connect(service, credentials, factor) => {
            let connection = client
                .connect(service.native(), credentials, factor)
                .await?;
            let reply = connection.metadata();
            let metadata = json!({"service":service.text(),"return_code":reply.status().return_code(),"parameter_count":reply.parameter_count(),"diagnostic_count":reply.diagnostic_count(),"user_present":reply.user().is_some(),"job_present":reply.job().is_some(),"closed":true});
            connection.close().await?;
            Ok(metadata)
        }
    }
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
fn count(value: &Value) -> Result<usize, ()> {
    let mut count = Count {
        used: 0,
        limit: OUTPUT_LIMIT,
    };
    serde_json::to_writer(&mut count, value).map_err(|_| ())?;
    Ok(count.used)
}
/// Bound every possible failure without using an arbitrary free-form error string.
fn maximum_failure() -> Value {
    json!({"error":"unsupported_capability","phase":"authenticate","delivery":"reply_received","closed":true,"host_return_code":u32::MAX})
}
/// Per-kind maxima include nullable values whose null spelling can be longer than their numeric spelling.
fn maximum_success(kind: Kind) -> Value {
    match kind {
        Kind::Attributes => {
            json!({"return_code":u32::MAX,"parameter_count":u64::MAX,"diagnostic_count":u64::MAX,"server_version":u32::MAX,"server_level":u16::MAX,"password_level":null,"mfa":false,"seed_present":false,"closed":true})
        }
        Kind::VerifySignon => {
            json!({"return_code":u32::MAX,"parameter_count":u64::MAX,"diagnostic_count":u64::MAX,"server_ccsid":u32::MAX,"user_present":false,"job_present":false,"closed":true})
        }
        Kind::Connect => {
            json!({"service":"data_queue","return_code":u32::MAX,"parameter_count":u64::MAX,"diagnostic_count":u64::MAX,"user_present":false,"job_present":false,"closed":true})
        }
    }
}
/// Reserve the worst complete receipt before any operation; a late output limit must not follow successful network side effects.
fn output_storage(operations: &[Operation]) -> Result<Vec<u8>, ()> {
    let mut results = Vec::new();
    results.try_reserve_exact(OP_LIMIT).map_err(|_| ())?;
    for operation in operations {
        let kind = operation.kind();
        let mut good = maximum_success(kind);
        good["kind"] = json!(kind.text());
        good["ok"] = json!(true);
        let mut bad = maximum_failure();
        bad["kind"] = json!(kind.text());
        bad["ok"] = json!(false);
        results.push(if count(&good)? >= count(&bad)? {
            good
        } else {
            bad
        });
    }
    let maximum = count(&json!({"version":1,"results":results}))?.max(count(
        &json!({"version":1,"error":"prepare_failed","failure":maximum_failure()}),
    )?);
    let mut output = Vec::new();
    output.try_reserve_exact(maximum).map_err(|_| ())?;
    Ok(output)
}
struct Prepared {
    config: ClientConfig,
    operations: Vec<Operation>,
    output: Vec<u8>,
}
/// Parsing, UTF16 conversion, typed credential/config admission and output reservation all precede runtime or client preparation.
fn prepare_input(input: &[u8]) -> Result<Prepared, ()> {
    if input.len() > INPUT_LIMIT {
        return Err(());
    }
    let raw: Request = serde_json::from_slice(input).map_err(|_| ())?;
    let config = raw.config.admit()?;
    let mut operations = Vec::new();
    operations.try_reserve_exact(OP_LIMIT).map_err(|_| ())?;
    for operation in raw.operations.0 {
        operations.push(operation.admit()?);
    }
    let output = output_storage(&operations)?;
    Ok(Prepared {
        config,
        operations,
        output,
    })
}
/// Client preparation failures are environmental API failures, not a malformed JSON request.
async fn execute(config: ClientConfig, operations: Vec<Operation>) -> (Value, u8) {
    let client = match Client::prepare(config) {
        Ok(client) => client,
        Err(error) => {
            return (
                json!({"version":1,"error":"prepare_failed","failure":failure(error)}),
                1,
            );
        }
    };
    let mut results = Vec::with_capacity(OP_LIMIT);
    let mut all_ok = true;
    for operation in operations {
        let kind = operation.kind().text();
        let mut result = match evaluate(&client, operation).await {
            Ok(mut result) => {
                result["ok"] = json!(true);
                result
            }
            Err(error) => {
                all_ok = false;
                let mut result = failure(error);
                result["ok"] = json!(false);
                result
            }
        };
        result["kind"] = json!(kind);
        results.push(result);
    }
    (
        json!({"version":1,"results":results}),
        if all_ok { 0 } else { 1 },
    )
}
/// Publish into the already reserved worst-case storage; unexpected size growth is a local failure, never partial operation output.
fn encode(value: &Value, mut storage: Vec<u8>) -> Result<Vec<u8>, ()> {
    let needed = count(value)?;
    if needed > storage.capacity() {
        return Err(());
    }
    serde_json::to_writer(&mut storage, value).map_err(|_| ())?;
    Ok(storage)
}

/// Own stdin and its reusable read chunk under erasing storage, with one byte of over-limit lookahead.
fn read_input(mut reader: impl Read) -> io::Result<Zeroizing<Vec<u8>>> {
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
fn publish(mut writer: impl Write, bytes: &[u8]) -> io::Result<()> {
    writer.write_all(bytes)?;
    writer.flush()
}
/// Only a complete admitted request can construct the example-owned current-thread runtime.
fn exchange(reader: impl Read, writer: impl Write, mut diagnostics: impl Write) -> u8 {
    let input = match read_input(reader) {
        Ok(input) => input,
        Err(_) => {
            let _ = diagnostics.write_all(IO_ERROR);
            return 3;
        }
    };
    let prepared = match prepare_input(&input) {
        Ok(prepared) => prepared,
        Err(()) => {
            return if publish(writer, INVALID).is_ok() {
                2
            } else {
                let _ = diagnostics.write_all(IO_ERROR);
                3
            };
        }
    };
    drop(input);
    let Prepared {
        config,
        operations,
        output,
    } = prepared;
    let (document, code) = if operations.is_empty() {
        (json!({"version":1,"results":[]}), 0)
    } else {
        let runtime = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime,
            Err(_) => {
                let _ = diagnostics.write_all(IO_ERROR);
                return 3;
            }
        };
        runtime.block_on(execute(config, operations))
    };
    let output = match encode(&document, output) {
        Ok(output) => output,
        Err(()) => {
            let _ = diagnostics.write_all(IO_ERROR);
            return 3;
        }
    };
    if publish(writer, &output).is_err() {
        let _ = diagnostics.write_all(IO_ERROR);
        return 3;
    }
    code
}
/// Return normally so every input, credential and runtime owner drops before the exit status is returned.
fn run() -> u8 {
    if std::env::args_os().nth(1).is_some() {
        let _ = io::stderr().write_all(ARG_ERROR);
        return 2;
    }
    exchange(io::stdin().lock(), io::stdout().lock(), io::stderr().lock())
}
fn main() -> ExitCode {
    ExitCode::from(run())
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Unit admission probes do not create the runtime or call Client::prepare.
    fn request(operations: Vec<Value>) -> Value {
        json!({"version":1,"config":{"host":[49,50,55,46,48,46,48,46,49],"security":"plaintext","ca":[]},"operations":operations})
    }
    /// Synthetic credential arrays have no relationship to a real account.
    fn credential() -> Value {
        json!({"kind":"verify_signon","user":[85],"password":[65]})
    }
    #[test]
    fn complete_typed_admission_has_exact_operation_and_credential_bounds() {
        let exact = request(vec![json!({"kind":"attributes"}); 64]);
        assert_eq!(
            prepare_input(&serde_json::to_vec(&exact).unwrap())
                .unwrap()
                .operations
                .len(),
            64
        );
        assert!(
            prepare_input(
                &serde_json::to_vec(&request(vec![json!({"kind":"attributes"}); 65])).unwrap()
            )
            .is_err()
        );
        assert_eq!(
            prepare_input(&serde_json::to_vec(&request(vec![credential(); 16])).unwrap())
                .unwrap()
                .operations
                .len(),
            16
        );
        assert!(
            prepare_input(&serde_json::to_vec(&request(vec![credential(); 17])).unwrap()).is_err()
        );
        let mut invalid = credential();
        invalid["password"] = json!([55296]);
        assert!(
            prepare_input(
                &serde_json::to_vec(&request(vec![json!({"kind":"attributes"}), invalid])).unwrap()
            )
            .is_err()
        );
    }
    #[test]
    fn output_preflight_reserves_worst_receipts_and_count_enforces_independent_64kib_boundary() {
        assert_eq!(count(&json!("x".repeat(65534))).unwrap(), 65536);
        assert!(count(&json!("x".repeat(65535))).is_err());
        assert_eq!(count(&json!("\n".repeat(32767))).unwrap(), 65536);
        assert!(count(&json!("\n".repeat(32768))).is_err());
        let operations = (0..64).map(|_| Operation::Attributes).collect::<Vec<_>>();
        let storage = output_storage(&operations).unwrap();
        let results = (0..64)
            .map(|_| {
                let mut result = maximum_success(Kind::Attributes);
                result["kind"] = json!("attributes");
                result["ok"] = json!(true);
                result
            })
            .collect::<Vec<_>>();
        let document = json!({"version":1,"results":results});
        let expected = count(&document).unwrap();
        assert_eq!(encode(&document, storage).unwrap().len(), expected);
        for kind in [Kind::VerifySignon, Kind::Connect] {
            let mut good = maximum_success(kind);
            good["kind"] = json!(kind.text());
            good["ok"] = json!(true);
            let mut bad = maximum_failure();
            bad["kind"] = json!(kind.text());
            bad["ok"] = json!(false);
            assert!(count(&good).unwrap() < 1024 && count(&bad).unwrap() < 1024);
        }
    }
    /// Explicit I/O failure injection does not claim an operating-system partial-write measurement.
    struct Broken {
        bytes: Vec<u8>,
        flush: bool,
    }
    impl Write for Broken {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if self.flush {
                self.bytes.extend_from_slice(bytes);
                return Ok(bytes.len());
            }
            if self.bytes.is_empty() {
                let len = 3.min(bytes.len());
                self.bytes.extend_from_slice(&bytes[..len]);
                Ok(len)
            } else {
                Err(io::Error::other("injected"))
            }
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::other("injected"))
        }
    }
    #[test]
    fn real_publication_classifies_partial_write_and_flush_failures_without_success_receipt() {
        struct FailedRead;
        impl Read for FailedRead {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("injected"))
            }
        }
        let mut output = Vec::new();
        let mut diagnostic = Vec::new();
        assert_eq!(exchange(FailedRead, &mut output, &mut diagnostic), 3);
        assert!(output.is_empty() && diagnostic == IO_ERROR);
        let input = serde_json::to_vec(&request(Vec::new())).unwrap();
        for flush in [false, true] {
            let mut output = Broken {
                bytes: Vec::new(),
                flush,
            };
            let mut diagnostic = Vec::new();
            assert_eq!(exchange(input.as_slice(), &mut output, &mut diagnostic), 3);
            assert!(diagnostic == IO_ERROR);
            if !flush {
                assert!(serde_json::from_slice::<Value>(&output.bytes).is_err());
            }
        }
    }
}
