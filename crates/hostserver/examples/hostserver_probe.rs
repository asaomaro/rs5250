//! Verification-only schema v1 (20261116-native-hostserver-auth-core design/D4).
//! Secrets enter erasing owners during deserialization; only fixed classifications and safe metadata leave.
use serde::{
    Deserialize, Deserializer,
    de::{self, MapAccess, SeqAccess, Visitor},
};
use serde_json::{Value, json};
use std::{
    fmt,
    io::{self, Read, Write},
    process::ExitCode,
};
use ts5250_hostserver::{
    auth::{Credentials, Password, PasswordLevel, Seed, UserId, password_substitute},
    error::{Error, ErrorKind},
    handshake::decode_attributes,
    limits::WireLimits,
    secret::SecretBytes,
    wire::FrameView,
};
use zeroize::{Zeroize, Zeroizing};

const INPUT_LIMIT: usize = 1_048_576;
const OUTPUT_LIMIT: usize = 65_536;
const OP_LIMIT: usize = 64;
const KDF_LIMIT: usize = 16;
const INVALID: &[u8] = b"{\"version\":1,\"error\":\"invalid_request\"}";
const ARG_ERROR: &[u8] = b"hostserver_probe: invalid arguments\n";
const IO_ERROR: &[u8] = b"hostserver_probe: local I/O failure\n";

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
names!(Field {Kind=>"kind",Bytes=>"bytes",Correlation=>"correlation",User=>"user",Password=>"password",Level=>"level",ClientSeed=>"client_seed",ServerSeed=>"server_seed",Expected=>"expected",Version=>"version",Operations=>"operations"});
names!(Kind {Frame=>"frame",Attributes=>"attributes",Substitute=>"substitute"});
impl Kind {
    fn text(self) -> &'static str {
        match self {
            Self::Frame => "frame",
            Self::Attributes => "attributes",
            Self::Substitute => "substitute",
        }
    }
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
impl Sensitive<u8> {
    fn into_secret(mut self) -> SecretBytes {
        SecretBytes::new(std::mem::take(&mut *self.0))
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

enum Operation {
    Frame {
        bytes: SecretBytes,
    },
    Attributes {
        bytes: SecretBytes,
        correlation: u32,
    },
    Substitute {
        user: Sensitive<u16>,
        password: Sensitive<u16>,
        level: u8,
        client: Sensitive<u8>,
        server: Sensitive<u8>,
        expected: Sensitive<u8>,
    },
}
impl Operation {
    fn kind(&self) -> Kind {
        match self {
            Self::Frame { .. } => Kind::Frame,
            Self::Attributes { .. } => Kind::Attributes,
            Self::Substitute { .. } => Kind::Substitute,
        }
    }
}
fn required<T, E: de::Error>(value: Option<T>) -> Result<T, E> {
    value.ok_or_else(|| E::custom("missing verification field"))
}
impl<'de> Deserialize<'de> for Operation {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct OperationVisitor;
        impl<'de> Visitor<'de> for OperationVisitor {
            type Value = Operation;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a verification operation")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Operation, A::Error> {
                let mut kind = None;
                let mut bytes = None;
                let mut correlation = None;
                let mut user = None;
                let mut password = None;
                let mut level = None;
                let mut client = None;
                let mut server = None;
                let mut expected = None;
                let mut seen = 0u16;
                while let Some(field) = map.next_key::<Field>()? {
                    let bit = 1u16 << (field as u16);
                    if seen & bit != 0 {
                        return Err(de::Error::custom("duplicate verification field"));
                    }
                    seen |= bit;
                    match field {
                        Field::Kind => kind = Some(map.next_value::<Kind>()?),
                        Field::Bytes => bytes = Some(map.next_value::<Sensitive<u8>>()?),
                        Field::Correlation => {
                            correlation = Some(map.next_value::<Unsigned<u32>>()?.0)
                        }
                        Field::User => user = Some(map.next_value::<Sensitive<u16>>()?),
                        Field::Password => password = Some(map.next_value::<Sensitive<u16>>()?),
                        Field::Level => level = Some(map.next_value::<Unsigned<u8>>()?.0),
                        Field::ClientSeed => client = Some(map.next_value::<Sensitive<u8>>()?),
                        Field::ServerSeed => server = Some(map.next_value::<Sensitive<u8>>()?),
                        Field::Expected => expected = Some(map.next_value::<Sensitive<u8>>()?),
                        _ => return Err(de::Error::custom("unexpected verification field")),
                    }
                }
                match required::<_, A::Error>(kind)? {
                    Kind::Frame => {
                        if seen != 0b11 {
                            return Err(de::Error::custom("mixed verification fields"));
                        }
                        Ok(Operation::Frame {
                            bytes: required::<_, A::Error>(bytes)?.into_secret(),
                        })
                    }
                    Kind::Attributes => {
                        if seen != 0b111 {
                            return Err(de::Error::custom("mixed verification fields"));
                        }
                        Ok(Operation::Attributes {
                            bytes: required::<_, A::Error>(bytes)?.into_secret(),
                            correlation: required::<_, A::Error>(correlation)?,
                        })
                    }
                    Kind::Substitute => {
                        if seen != 0b111111001 {
                            return Err(de::Error::custom("mixed verification fields"));
                        }
                        let client: Sensitive<u8> = required(client)?;
                        let server: Sensitive<u8> = required(server)?;
                        let expected: Sensitive<u8> = required(expected)?;
                        if client.0.len() != 8 || server.0.len() != 8 || expected.0.len() > 64 {
                            return Err(de::Error::custom("invalid verification array width"));
                        }
                        Ok(Operation::Substitute {
                            user: required(user)?,
                            password: required(password)?,
                            level: required(level)?,
                            client,
                            server,
                            expected,
                        })
                    }
                }
            }
        }
        deserializer.deserialize_map(OperationVisitor)
    }
}
struct Operations(Vec<Operation>);
impl<'de> Deserialize<'de> for Operations {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct OperationsVisitor;
        impl<'de> Visitor<'de> for OperationsVisitor {
            type Value = Operations;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a bounded operation list")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Operations, A::Error> {
                let mut operations = Vec::new();
                operations
                    .try_reserve_exact(OP_LIMIT)
                    .map_err(|_| de::Error::custom("verification allocation failed"))?;
                while let Some(operation) = seq.next_element()? {
                    if operations.len() == OP_LIMIT {
                        return Err(de::Error::custom("too many verification operations"));
                    }
                    operations.push(operation);
                }
                Ok(Operations(operations))
            }
        }
        deserializer.deserialize_seq(OperationsVisitor)
    }
}
struct Request {
    operations: Vec<Operation>,
}
impl<'de> Deserialize<'de> for Request {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct RequestVisitor;
        impl<'de> Visitor<'de> for RequestVisitor {
            type Value = Request;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a versioned verification request")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Request, A::Error> {
                let mut version = None;
                let mut operations = None;
                while let Some(field) = map.next_key::<Field>()? {
                    match field {
                        Field::Version => {
                            if version.is_some() {
                                return Err(de::Error::custom("duplicate version"));
                            }
                            version = Some(map.next_value::<Unsigned<u8>>()?.0);
                        }
                        Field::Operations => {
                            if operations.is_some() {
                                return Err(de::Error::custom("duplicate operations"));
                            }
                            operations = Some(map.next_value::<Operations>()?);
                        }
                        _ => return Err(de::Error::custom("unexpected request field")),
                    }
                }
                if required::<_, A::Error>(version)? != 1 {
                    return Err(de::Error::custom("unsupported verification version"));
                }
                let operations = required::<_, A::Error>(operations)?.0;
                let kdfs = operations
                    .iter()
                    .filter(|op| matches!(op, Operation::Substitute { level: 4, .. }))
                    .count();
                if kdfs > KDF_LIMIT {
                    return Err(de::Error::custom("too many verification KDFs"));
                }
                Ok(Request { operations })
            }
        }
        deserializer.deserialize_map(RequestVisitor)
    }
}

/// Convert only validated UTF16 and keep each allocation under an erasing owner from creation.
fn text(units: &[u16]) -> Result<Zeroizing<String>, Error> {
    let mut length = 0usize;
    for scalar in char::decode_utf16(units.iter().copied()) {
        let scalar = scalar.map_err(|_| Error::new(ErrorKind::InvalidUtf16))?;
        length = length
            .checked_add(scalar.len_utf8())
            .ok_or(Error::new(ErrorKind::AllocationFailed))?;
    }
    let mut out = Zeroizing::new(String::new());
    out.try_reserve_exact(length)
        .map_err(|_| Error::new(ErrorKind::AllocationFailed))?;
    for scalar in char::decode_utf16(units.iter().copied()) {
        out.push(scalar.map_err(|_| Error::new(ErrorKind::InvalidUtf16))?);
    }
    Ok(out)
}
fn evaluate(operation: Operation) -> Result<(Value, bool), Error> {
    match operation {
        Operation::Frame { bytes } => {
            let frame = FrameView::parse_exact(bytes.expose(), WireLimits::default())?;
            let count = frame.parameters()?.len();
            Ok((
                json!({"frame_bytes":bytes.len(),"parameter_count":count}),
                true,
            ))
        }
        Operation::Attributes { bytes, correlation } => {
            let reply = decode_attributes(bytes, correlation, WireLimits::default())?;
            Ok((
                json!({"return_code":reply.status().return_code(),"version":reply.version(),"server_level":reply.server_level(),"password_level":reply.password_level(),"mfa":reply.mfa(),"seed_present":reply.expose_seed().is_some(),"parameter_count":reply.parameter_count(),"diagnostic_count":reply.diagnostic_count()}),
                true,
            ))
        }
        Operation::Substitute {
            user,
            password,
            level,
            client,
            server,
            expected,
        } => {
            let user_text = text(&user.0)?;
            let mut password_text = text(&password.0)?;
            let user = UserId::new(&user_text)?;
            let password = Password::new(std::mem::take(&mut *password_text))?;
            let credentials = Credentials::new(user, password);
            let level = PasswordLevel::try_from(level)?;
            let client = Seed::new(client.0.as_slice().try_into().expect("schema seed width"));
            let server = Seed::new(server.0.as_slice().try_into().expect("schema seed width"));
            let result = password_substitute(&credentials, level, &client, &server)?;
            let matched = result.expose() == expected.0.as_slice();
            Ok((json!({"matched":matched}), matched))
        }
    }
}

struct Count {
    used: usize,
    limit: usize,
}
impl Write for Count {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let next = self
            .used
            .checked_add(bytes.len())
            .filter(|n| *n <= self.limit)
            .ok_or_else(|| io::Error::other("verification output bound"))?;
        self.used = next;
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
fn encode_output(value: &Value) -> Result<Vec<u8>, ()> {
    let mut count = Count {
        used: 0,
        limit: OUTPUT_LIMIT,
    };
    serde_json::to_writer(&mut count, value).map_err(|_| ())?;
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(count.used).map_err(|_| ())?;
    serde_json::to_writer(&mut bytes, value).map_err(|_| ())?;
    Ok(bytes)
}
/// All shape and KDF checks finish before the first callback, including when later input is malformed.
fn process_with(
    input: &[u8],
    mut evaluate: impl FnMut(Operation) -> Result<(Value, bool), Error>,
) -> Result<(Vec<u8>, u8), ()> {
    if input.len() > INPUT_LIMIT {
        return Err(());
    }
    let request: Request = serde_json::from_slice(input).map_err(|_| ())?;
    let mut all_ok = true;
    let mut results = Vec::new();
    for operation in request.operations {
        let kind = operation.kind().text();
        match evaluate(operation) {
            Ok((mut result, matched)) => {
                result["kind"] = json!(kind);
                result["ok"] = json!(true);
                results.push(result);
                all_ok &= matched;
            }
            Err(error) => {
                results.push(json!({"kind":kind,"ok":false,"error":error.kind().code()}));
                all_ok = false;
            }
        }
    }
    Ok((
        encode_output(&json!({"version":1,"results":results}))?,
        if all_ok { 0 } else { 1 },
    ))
}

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
/// Exercise the real exit classification with injected streams as well as the process's standard I/O.
fn exchange(reader: impl Read, writer: impl Write, mut diagnostics: impl Write) -> u8 {
    let input = match read_input(reader) {
        Ok(input) => input,
        Err(_) => {
            let _ = diagnostics.write_all(IO_ERROR);
            return 3;
        }
    };
    let (output, code) = match process_with(&input, evaluate) {
        Ok(result) => result,
        Err(()) => (INVALID.to_vec(), 2),
    };
    if publish(writer, &output).is_err() {
        let _ = diagnostics.write_all(IO_ERROR);
        return 3;
    }
    code
}
/// Return rather than process::exit so input, credentials, and all erasing owners are dropped first.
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
    #[test]
    fn real_output_counter_and_serialization_have_exact_byte_boundaries() {
        // The independent schema bound must not grow when the implementation constant regresses.
        let required_limit = 65_536;
        let mut count = Count {
            used: 0,
            limit: OUTPUT_LIMIT,
        };
        assert_eq!(
            count.write(&vec![0; required_limit]).unwrap(),
            required_limit
        );
        assert!(count.write(&[0]).is_err());
        assert_eq!(count.used, required_limit);
        let exact = json!("X".repeat(required_limit - 2));
        assert_eq!(encode_output(&exact).unwrap().len(), required_limit);
        assert!(encode_output(&json!("X".repeat(required_limit - 1))).is_err());
        assert!(encode_output(&json!("\"".repeat(required_limit / 2))).is_err());
    }
    #[test]
    fn late_schema_and_kdf_failures_invoke_no_api_callback() {
        let mut calls = 0;
        let request=br#"{"version":1,"operations":[{"kind":"frame","bytes":[]},{"kind":"frame","bytes":[],"extra":1}]}"#;
        assert!(
            process_with(request, |_| {
                calls += 1;
                Ok((json!({}), true))
            })
            .is_err()
        );
        assert_eq!(calls, 0);
        let operation = json!({"kind":"substitute","user":[],"password":[],"level":4,"client_seed":vec![0u8;8],"server_seed":vec![0u8;8],"expected":[]});
        let request =
            serde_json::to_vec(&json!({"version":1,"operations":vec![operation;17]})).unwrap();
        assert!(
            process_with(&request, |_| {
                calls += 1;
                Ok((json!({}), true))
            })
            .is_err()
        );
        assert_eq!(calls, 0);
    }
    #[test]
    fn local_read_write_and_flush_failures_are_not_schema_results() {
        struct Broken;
        impl Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("synthetic"))
            }
        }
        impl Write for Broken {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::Error::other("synthetic"))
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        struct FlushOnly;
        impl Write for FlushOnly {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Err(io::Error::other("synthetic"))
            }
        }
        let valid = br#"{"version":1,"operations":[]}"#;
        let mut output = Vec::new();
        let mut diagnostic = Vec::new();
        assert_eq!(exchange(Broken, &mut output, &mut diagnostic), 3);
        assert!(output.is_empty());
        assert_eq!(diagnostic, IO_ERROR);
        let mut diagnostic = Vec::new();
        assert_eq!(exchange(valid.as_slice(), Broken, &mut diagnostic), 3);
        assert_eq!(diagnostic, IO_ERROR);
        let mut diagnostic = Vec::new();
        assert_eq!(exchange(valid.as_slice(), FlushOnly, &mut diagnostic), 3);
        assert_eq!(diagnostic, IO_ERROR);

        struct Partial<'a>(&'a mut Vec<u8>);
        impl Write for Partial<'_> {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                if self.0.len() == 3 {
                    return Err(io::Error::other("synthetic"));
                }
                let count = (3 - self.0.len()).min(bytes.len());
                self.0.extend_from_slice(&bytes[..count]);
                Ok(count)
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let mut output = Vec::new();
        let mut diagnostic = Vec::new();
        assert_eq!(
            exchange(valid.as_slice(), Partial(&mut output), &mut diagnostic),
            3
        );
        assert_eq!(diagnostic, IO_ERROR);
        assert_eq!(output.len(), 3);
        assert!(serde_json::from_slice::<Value>(&output).is_err());
    }
}
