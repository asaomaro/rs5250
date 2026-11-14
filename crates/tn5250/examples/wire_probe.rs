//! Bounded, explicit verification adapter (native-tn5250-wire architecture JSON probe / D29).
//! No product API depends on this schema. Raw UTF16 and ordered owned events stay explicit;
//! stdin/stdout are the only I/O, and failure never prints submitted values or partial JSON.
use serde_json::{Map, Value};
use std::io::{self, Read, Write};
use ts5250_tn5250::protocol::gds::{self, RecordHeaderFlags, RecordOptions};
use ts5250_tn5250::telnet::device_name::{DeviceNameEnv, DeviceNameGenerator};
use ts5250_tn5250::telnet::engine::{AuthToken, TelnetEngine, WireEvent};
use ts5250_tn5250::telnet::nvt_text::{NvtCursor, nvt_text_to_wtd};
use ts5250_tn5250::telnet::options::{AuthMode, TelnetOptions};
use ts5250_tn5250::telnet::startup::parse_startup_response;
use ts5250_tn5250::terminal_type::{self, ScreenSize};
use ts5250_tn5250::{AuthOutcome, Resource, UserVar, WireError, WireLimits};

const INPUT_LIMIT: usize = 1_048_576;
const OUTPUT_LIMIT: usize = 8_388_608;
const OP_LIMIT: usize = 65_536;
type Result<T> = std::result::Result<T, ()>;
type Object = Map<String, Value>;

/// A single bounded byte sink avoids first materializing a giant JSON trace Value.
struct Output(Vec<u8>);
impl Output {
    /// Check the shared remaining job budget before growing any serialized buffer.
    fn check(&self, extra: usize) -> Result<()> {
        self.0
            .len()
            .checked_add(extra)
            .filter(|n| *n <= OUTPUT_LIMIT)
            .map(|_| ())
            .ok_or(())
    }
    /// Append already-valid JSON syntax only after its complete increment fits.
    fn raw(&mut self, text: &str) -> Result<()> {
        self.check(text.len())?;
        self.0.extend_from_slice(text.as_bytes());
        Ok(())
    }
    /// Emit a bounded integer without converting raw wire text into a JSON string.
    fn number(&mut self, number: impl std::fmt::Display) -> Result<()> {
        self.raw(&number.to_string())
    }
    /// Keep JSON booleans distinct from integer and null input domains.
    fn boolean(&mut self, value: bool) -> Result<()> {
        self.raw(if value { "true" } else { "false" })
    }
    /// Count escaped JSON bytes first, then serialize into the same bounded sink.
    fn string(&mut self, value: &str) -> Result<()> {
        // Exact serialized length is checked BEFORE the serializer can allocate output storage.
        let mut count = Count(0);
        serde_json::to_writer(&mut count, value).map_err(|_| ())?;
        self.check(count.0)?;
        serde_json::to_writer(self, value).map_err(|_| ())
    }
    /// Count the complete numeric array, including separators, before materializing it.
    fn numbers<T: Copy + std::fmt::Display>(&mut self, values: &[T]) -> Result<()> {
        let mut length = 2usize;
        for (index, value) in values.iter().enumerate() {
            length = length
                .checked_add(usize::from(index > 0))
                .and_then(|n| n.checked_add(value.to_string().len()))
                .ok_or(())?;
        }
        self.check(length)?;
        self.raw("[")?;
        for (index, value) in values.iter().enumerate() {
            if index > 0 {
                self.raw(",")?;
            }
            self.number(*value)?;
        }
        self.raw("]")
    }
    /// Preserve absent versus empty raw UTF16 without USV replacement.
    fn units(&mut self, value: Option<&[u16]>) -> Result<()> {
        match value {
            Some(value) => self.numbers(value),
            None => self.raw("null"),
        }
    }
    /// Expose only typed error categories and structural metadata, never messages or input.
    fn error(&mut self, error: WireError) -> Result<()> {
        self.raw("{\"error\":{\"kind\":")?;
        match error {
            WireError::Closed => self.string("closed")?,
            WireError::StaleAuth => self.string("stale_auth")?,
            WireError::InvalidConfig { .. } => self.string("invalid_config")?,
            WireError::Base(error) => {
                self.string("base")?;
                self.raw(",\"code\":")?;
                self.string(&format!("{:?}", error.code()))?;
            }
            WireError::LimitExceeded { resource, limit } => {
                self.string("limit")?;
                self.raw(",\"resource\":")?;
                self.string(&format!("{resource:?}"))?;
                self.raw(",\"limit\":")?;
                self.number(limit)?;
            }
        }
        self.raw("}}")
    }
    /// Serialize an owned pure-function result without retaining a second trace tree.
    fn bytes_result(&mut self, result: std::result::Result<Vec<u8>, WireError>) -> Result<()> {
        match result {
            Ok(bytes) => {
                self.raw("{\"bytes\":")?;
                self.numbers(&bytes)?;
                self.raw("}")
            }
            Err(error) => self.error(error),
        }
    }
}
impl Write for Output {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.check(bytes.len())
            .map_err(|_| io::Error::other("output limit"))?;
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
struct Count(usize);
impl Write for Count {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 = self
            .0
            .checked_add(bytes.len())
            .filter(|n| *n <= OUTPUT_LIMIT)
            .ok_or_else(|| io::Error::other("output limit"))?;
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Only closed schemas are accepted; null is distinct from an omitted required property.
fn object<'a>(value: &'a Value, allowed: &[&str]) -> Result<&'a Object> {
    let map = value.as_object().ok_or(())?;
    if map.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(());
    }
    Ok(map)
}
/// Require a property before any typed conversion.
fn required<'a>(map: &'a Object, key: &str) -> Result<&'a Value> {
    map.get(key).ok_or(())
}
/// Require the string discriminant used by a closed operation schema.
fn string<'a>(map: &'a Object, key: &str) -> Result<&'a str> {
    required(map, key)?.as_str().ok_or(())
}
/// Borrow an input list without cloning its complete JSON subtree.
fn array<'a>(map: &'a Object, key: &str) -> Result<&'a [Value]> {
    required(map, key)?.as_array().map(Vec::as_slice).ok_or(())
}
/// Reject fractional JSON numbers even when their numeric value is integral.
fn integer(value: &Value, max: u64) -> Result<u64> {
    value.as_u64().filter(|n| *n <= max).ok_or(())
}
/// Validate a required unsigned integer against its public API domain.
fn unsigned(map: &Object, key: &str, max: u64) -> Result<u64> {
    integer(required(map, key)?, max)
}
/// Apply defaults only to omissions, preserving null/type rejection.
fn boolean(map: &Object, key: &str, default: bool) -> Result<bool> {
    map.get(key)
        .map_or(Ok(default), |value| value.as_bool().ok_or(()))
}
/// Validate every raw numeric unit before handing an owned vector to the library.
fn numbers<T: TryFrom<u64>>(value: &Value, max: u64) -> Result<Vec<T>> {
    value
        .as_array()
        .ok_or(())?
        .iter()
        .map(|value| T::try_from(integer(value, max)?).map_err(|_| ()))
        .collect()
}
/// Decode a required byte array without masking out-of-range values.
fn bytes(map: &Object, key: &str) -> Result<Vec<u8>> {
    numbers(required(map, key)?, 255)
}
/// Decode required raw UTF16 units, including isolated surrogates.
fn units(map: &Object, key: &str) -> Result<Vec<u16>> {
    numbers(required(map, key)?, 65535)
}
/// Map explicit null and omission to absence while preserving an empty array.
fn optional_units(map: &Object, key: &str) -> Result<Option<Vec<u16>>> {
    map.get(key)
        .filter(|value| !value.is_null())
        .map(|value| numbers(value, 65535))
        .transpose()
}
/// Parse optional CCSID/config integers without floating-point coercion.
fn optional_u32(map: &Object, key: &str) -> Result<Option<u32>> {
    map.get(key)
        .filter(|value| !value.is_null())
        .map(|value| integer(value, u64::from(u32::MAX)).map(|n| n as u32))
        .transpose()
}
/// Probe callers may shrink product limits, never inflate a bound past its safe default.
fn limits(map: &Object) -> Result<WireLimits> {
    let mut result = WireLimits::default();
    if let Some(value) = map.get("limits") {
        let map = object(
            value,
            &[
                "max_input_bytes",
                "max_record_bytes",
                "max_subnegotiation_bytes",
                "max_auth_stash_bytes",
                "max_outgoing_bytes",
                "max_events",
                "max_config_raw_bytes",
                "max_config_text_units",
                "max_user_variables",
                "max_nvt_output_bytes",
            ],
        )?;
        macro_rules! field {
            ($name:ident) => {
                if let Some(value) = map.get(stringify!($name)) {
                    result.$name = integer(value, result.$name as u64)? as usize;
                }
            };
        }
        field!(max_input_bytes);
        field!(max_record_bytes);
        field!(max_subnegotiation_bytes);
        field!(max_auth_stash_bytes);
        field!(max_outgoing_bytes);
        field!(max_events);
        field!(max_config_raw_bytes);
        field!(max_config_text_units);
        field!(max_user_variables);
        field!(max_nvt_output_bytes);
    }
    Ok(result)
}
/// Keep all device entropy and environment values caller-supplied.
fn environment(value: Option<&Value>) -> Result<DeviceNameEnv> {
    let Some(value) = value else {
        return Ok(DeviceNameEnv::default());
    };
    let map = object(
        value,
        &[
            "printer",
            "session",
            "computer",
            "user",
            "start_index",
            "collision_random",
        ],
    )?;
    Ok(DeviceNameEnv {
        printer: boolean(map, "printer", false)?,
        session: optional_units(map, "session")?,
        computer: optional_units(map, "computer")?,
        user: optional_units(map, "user")?,
        start_index: map
            .get("start_index")
            .map(|value| integer(value, 9))
            .transpose()?
            .unwrap_or(0) as u8,
        collision_random: map
            .get("collision_random")
            .filter(|value| !value.is_null())
            .map(|value| {
                value
                    .as_f64()
                    .filter(|n| n.is_finite() && (0.0..1.0).contains(n))
                    .ok_or(())
            })
            .transpose()?,
    })
}
/// Require an explicit auth mode; credentials never appear in diagnostics.
fn auth(value: Option<&Value>) -> Result<AuthMode> {
    let Some(value) = value else {
        return Ok(AuthMode::None);
    };
    let kind = value.get("kind").and_then(Value::as_str).ok_or(())?;
    match kind {
        "none" => {
            object(value, &["kind"])?;
            Ok(AuthMode::None)
        }
        "substitute" | "legacy_cleartext" => {
            let map = object(value, &["kind", "user", "password"])?;
            let user = units(map, "user")?;
            let password = units(map, "password")?;
            Ok(if kind == "substitute" {
                AuthMode::Substitute { user, password }
            } else {
                AuthMode::LegacyCleartext { user, password }
            })
        }
        _ => Err(()),
    }
}
/// Map one closed options object to its owning library type.
fn options(value: &Value) -> Result<TelnetOptions> {
    let map = object(
        value,
        &[
            "terminal_type",
            "device_name",
            "device_env",
            "retry_device_name",
            "kbd_type",
            "code_page",
            "char_set",
            "user_vars",
            "send_conf_rec",
            "associated_printer",
            "auth",
        ],
    )?;
    let mut result = TelnetOptions::new(units(map, "terminal_type")?);
    result.device_name = optional_units(map, "device_name")?;
    result.device_env = environment(map.get("device_env"))?;
    result.retry_device_name = boolean(map, "retry_device_name", false)?;
    result.kbd_type = optional_units(map, "kbd_type")?;
    result.code_page = optional_u32(map, "code_page")?;
    result.char_set = optional_u32(map, "char_set")?;
    result.send_conf_rec = boolean(map, "send_conf_rec", true)?;
    result.associated_printer = optional_units(map, "associated_printer")?;
    result.auth = auth(map.get("auth"))?;
    if let Some(value) = map.get("user_vars") {
        for value in value.as_array().ok_or(())? {
            let map = object(value, &["name", "value", "raw"])?;
            result.user_vars.push(UserVar {
                name: units(map, "name")?,
                value: optional_units(map, "value")?,
                raw: map
                    .get("raw")
                    .filter(|v| !v.is_null())
                    .map(|v| numbers(v, 255))
                    .transpose()?,
            });
        }
    }
    Ok(result)
}
/// Build only the five declared GDS flags, leaving generic defaults unchanged.
fn flags(value: Option<&Value>) -> Result<RecordHeaderFlags> {
    let Some(value) = value else {
        return Ok(RecordHeaderFlags::default());
    };
    let map = object(value, &["err", "atn", "srq", "trq", "hlp"])?;
    Ok(RecordHeaderFlags {
        err: boolean(map, "err", false)?,
        atn: boolean(map, "atn", false)?,
        srq: boolean(map, "srq", false)?,
        trq: boolean(map, "trq", false)?,
        hlp: boolean(map, "hlp", false)?,
    })
}

/// Library failures remain typed results; malformed probe schemas reject the whole document.
fn protocol(value: &Value, out: &mut Output) -> Result<()> {
    let op = value.get("op").and_then(Value::as_str).ok_or(())?;
    match op {
        "build" => {
            let map = object(
                value,
                &["family", "op", "opcode", "data", "flags", "flag2", "limits"],
            )?;
            let limits = limits(map)?;
            let data = bytes(map, "data")?;
            let opcode = unsigned(map, "opcode", 255)? as u8;
            let opts = RecordOptions {
                flags: flags(map.get("flags"))?,
                flag2: map
                    .get("flag2")
                    .map(|v| integer(v, 255))
                    .transpose()?
                    .unwrap_or(0) as u8,
            };
            let result = limits
                .check(Resource::InputBytes, data.len())
                .and_then(|_| gds::build_record(opcode, &data, opts));
            out.bytes_result(result)
        }
        "parse" => {
            let map = object(value, &["family", "op", "bytes", "limits"])?;
            let limits = limits(map)?;
            let bytes = bytes(map, "bytes")?;
            match limits
                .check(Resource::InputBytes, bytes.len())
                .and_then(|_| gds::parse_record(&bytes))
            {
                Err(error) => out.error(error),
                Ok(record) => {
                    out.raw("{\"opcode\":")?;
                    out.number(record.opcode)?;
                    out.raw(",\"flags\":{\"err\":")?;
                    out.boolean(record.flags.err)?;
                    out.raw(",\"atn\":")?;
                    out.boolean(record.flags.atn)?;
                    out.raw(",\"srq\":")?;
                    out.boolean(record.flags.srq)?;
                    out.raw(",\"trq\":")?;
                    out.boolean(record.flags.trq)?;
                    out.raw(",\"hlp\":")?;
                    out.boolean(record.flags.hlp)?;
                    out.raw("}")?;
                    out.raw(",\"raw_flag1\":")?;
                    out.number(record.raw_flag1)?;
                    out.raw(",\"flag2\":")?;
                    out.number(record.flag2)?;
                    out.raw(",\"reserved\":")?;
                    out.numbers(record.reserved)?;
                    out.raw(",\"extension\":")?;
                    out.numbers(record.extension)?;
                    out.raw(",\"data\":")?;
                    out.numbers(record.data)?;
                    out.raw("}")
                }
            }
        }
        "negative" => {
            let map = object(value, &["family", "op", "sense", "limits"])?;
            let _ = limits(map)?;
            out.bytes_result(gds::build_negative_response(unsigned(
                map,
                "sense",
                u64::from(u32::MAX),
            )? as u32))
        }
        _ => Err(()),
    }
}
/// Execute a bounded sequence on one generator, preserving retry/current distinctions.
fn device(value: &Value, out: &mut Output) -> Result<()> {
    let map = object(
        value,
        &["family", "pattern", "env", "retry", "steps", "limits"],
    )?;
    let pattern = units(map, "pattern")?;
    let env = environment(map.get("env"))?;
    let retry = boolean(map, "retry", false)?;
    let limits = limits(map)?;
    let steps = array(map, "steps")?;
    // Validate even steps after a constructor failure, so errors do not open a schema bypass.
    for value in steps {
        let step = object(value, &["op"])?;
        if !matches!(string(step, "op")?, "next" | "can_retry" | "current") {
            return Err(());
        }
    }
    let mut device = match DeviceNameGenerator::new(pattern, env, retry, limits) {
        Ok(value) => value,
        Err(error) => return out.error(error),
    };
    out.raw("{\"steps\":[")?;
    for (index, value) in steps.iter().enumerate() {
        if index > 0 {
            out.raw(",")?;
        }
        match value["op"].as_str().ok_or(())? {
            "next" => match device.next() {
                Ok(name) => {
                    out.raw("{\"name\":")?;
                    out.numbers(&name)?;
                    out.raw("}")?;
                }
                Err(error) => out.error(error)?,
            },
            "current" => {
                out.raw("{\"name\":")?;
                out.units(device.current())?;
                out.raw("}")?;
            }
            "can_retry" => match device.can_retry() {
                Ok(value) => {
                    out.raw("{\"can_retry\":")?;
                    out.boolean(value)?;
                    out.raw("}")?;
                }
                Err(error) => out.error(error)?,
            },
            _ => return Err(()),
        }
    }
    out.raw("]}")
}
/// Report the separate terminal vocabulary and complete ordered printer variables.
fn declaration(value: &Value, out: &mut Output) -> Result<()> {
    let map = object(
        value,
        &["family", "ccsid", "size", "transform_to", "limits"],
    )?;
    let ccsid = unsigned(map, "ccsid", u64::from(u32::MAX))? as u32;
    let size = match string(map, "size")? {
        "24x80" => ScreenSize::Size24x80,
        "27x132" => ScreenSize::Size27x132,
        _ => return Err(()),
    };
    let model = optional_units(map, "transform_to")?;
    match terminal_type::printer_declaration(ccsid, model.as_deref(), &limits(map)?) {
        Err(error) => out.error(error),
        Ok(declaration) => {
            out.raw("{\"terminal_type\":")?;
            out.string(terminal_type::terminal_type_for(ccsid, size))?;
            out.raw(",\"printer_terminal_type\":")?;
            out.string(declaration.terminal_type)?;
            out.raw(",\"dbcs\":")?;
            out.boolean(terminal_type::is_dbcs_ccsid(ccsid))?;
            out.raw(",\"user_vars\":[")?;
            for (index, var) in declaration.user_vars.iter().enumerate() {
                if index > 0 {
                    out.raw(",")?;
                }
                out.raw("{\"name\":")?;
                out.numbers(&var.name)?;
                out.raw(",\"value\":")?;
                out.units(var.value.as_deref())?;
                out.raw(",\"raw\":")?;
                match &var.raw {
                    Some(bytes) => out.numbers(bytes)?,
                    None => out.raw("null")?,
                };
                out.raw("}")?;
            }
            out.raw("]}")
        }
    }
}
/// Preserve non-candidates as null and recognized fields as raw UTF16.
fn startup(value: &Value, out: &mut Output) -> Result<()> {
    let map = object(value, &["family", "bytes", "limits"])?;
    let bytes = bytes(map, "bytes")?;
    if let Err(error) = limits(map)?.check(Resource::InputBytes, bytes.len()) {
        return out.error(error);
    }
    out.raw("{\"response\":")?;
    match parse_startup_response(&bytes) {
        None => out.raw("null")?,
        Some(response) => {
            out.raw("{\"code\":")?;
            out.numbers(&response.code)?;
            out.raw(",\"system\":")?;
            out.numbers(&response.system)?;
            out.raw(",\"device\":")?;
            out.numbers(&response.device)?;
            out.raw("}")?;
        }
    }
    out.raw("}")
}
/// Report signed cursor state only after the atomic WTD helper succeeds.
fn nvt(value: &Value, out: &mut Output) -> Result<()> {
    let map = object(
        value,
        &["family", "bytes", "cursor", "cols", "rows", "limits"],
    )?;
    let bytes = bytes(map, "bytes")?;
    let pos = required(map, "cursor")?
        .as_i64()
        .filter(|n| i32::try_from(*n).is_ok())
        .ok_or(())? as i32;
    let cols = unsigned(map, "cols", 255)? as u16;
    let rows = unsigned(map, "rows", 255)? as u16;
    if cols == 0 || rows == 0 {
        return Err(());
    }
    let mut cursor = NvtCursor { pos };
    match nvt_text_to_wtd(&bytes, &mut cursor, cols, rows, &limits(map)?) {
        Err(error) => out.error(error),
        Ok(bytes) => {
            out.raw("{\"bytes\":")?;
            out.numbers(&bytes)?;
            out.raw(",\"cursor\":")?;
            out.number(cursor.pos)?;
            out.raw("}")
        }
    }
}

/// Validate and own one command at a time; no queue of all generated event/value results is kept.
enum Action {
    Feed(Vec<u8>),
    Send(Vec<u8>),
    Complete(usize, AuthOutcome),
    Close,
    SendFailed,
}
struct Step {
    action: Action,
    close_after: Option<usize>,
    fail_after: Option<usize>,
}
/// Validate one engine command without accepting caller-forged opaque tokens.
fn step(value: &Value) -> Result<Step> {
    let op = value.get("op").and_then(Value::as_str).ok_or(())?;
    let allowed: &[&str] = match op {
        "feed" => &[
            "op",
            "bytes",
            "dispatch_close_after",
            "dispatch_send_failed_after",
        ],
        "send_record" => &["op", "bytes"],
        "complete_auth" => &[
            "op",
            "token",
            "outcome",
            "dispatch_close_after",
            "dispatch_send_failed_after",
        ],
        "close" | "send_failed" => &["op"],
        _ => return Err(()),
    };
    let map = object(value, allowed)?;
    let close_after = map
        .get("dispatch_close_after")
        .map(|v| integer(v, (OP_LIMIT - 1) as u64).map(|v| v as usize))
        .transpose()?;
    let fail_after = map
        .get("dispatch_send_failed_after")
        .map(|v| integer(v, (OP_LIMIT - 1) as u64).map(|v| v as usize))
        .transpose()?;
    if close_after.is_some() && fail_after.is_some() {
        return Err(());
    }
    let action = match op {
        "feed" => Action::Feed(bytes(map, "bytes")?),
        "send_record" => Action::Send(bytes(map, "bytes")?),
        "close" => Action::Close,
        "send_failed" => Action::SendFailed,
        "complete_auth" => {
            let token = unsigned(map, "token", (OP_LIMIT - 1) as u64)? as usize;
            let value = required(map, "outcome")?;
            let kind = value.get("kind").and_then(Value::as_str).ok_or(())?;
            let allowed: &[&str] = match kind {
                "ready" => &["kind", "client_seed", "substitute"],
                "failed" => &["kind", "client_seed"],
                _ => return Err(()),
            };
            let map = object(value, allowed)?;
            let client_seed: [u8; 8] = bytes(map, "client_seed")?.try_into().map_err(|_| ())?;
            let outcome = if kind == "ready" {
                AuthOutcome::Ready {
                    client_seed,
                    substitute: bytes(map, "substitute")?,
                }
            } else {
                AuthOutcome::Failed { client_seed }
            };
            Action::Complete(token, outcome)
        }
        _ => return Err(()),
    };
    Ok(Step {
        action,
        close_after,
        fail_after,
    })
}
/// Expose only public structural state, keeping internal option IDs and secrets private.
fn state(engine: &TelnetEngine, out: &mut Output) -> Result<()> {
    out.raw(",\"closed\":")?;
    out.boolean(engine.is_closed())?;
    out.raw(",\"record_mode\":")?;
    out.boolean(engine.record_mode())?;
    out.raw(",\"device_name\":")?;
    out.units(engine.device_name())
}
/// Dispatch is caller-owned: closing after an event discards the remainder without starting auth.
/// The complete owned batch remains visible separately, so discarded events cannot masquerade as sent.
fn batch(
    engine: &mut TelnetEngine,
    events: Vec<WireEvent>,
    tokens: &mut Vec<AuthToken>,
    close_after: Option<usize>,
    fail_after: Option<usize>,
    out: &mut Output,
) -> Result<()> {
    if close_after
        .or(fail_after)
        .is_some_and(|index| index >= events.len())
    {
        return Err(());
    }
    let mut dispatched = 0;
    for (index, _) in events.iter().enumerate() {
        if engine.is_closed() {
            break;
        }
        dispatched += 1;
        if close_after == Some(index) {
            engine.close();
        }
        if fail_after == Some(index) {
            engine.send_failed();
        }
    }
    out.raw("{\"events\":[")?;
    for (index, event) in events.iter().enumerate() {
        if index > 0 {
            out.raw(",")?;
        }
        match event {
            WireEvent::Send(bytes) | WireEvent::Record(bytes) | WireEvent::NvtText(bytes) => {
                out.raw("{\"kind\":")?;
                out.string(match event {
                    WireEvent::Send(_) => "send",
                    WireEvent::Record(_) => "record",
                    _ => "nvt_text",
                })?;
                out.raw(",\"bytes\":")?;
                out.numbers(bytes.as_slice())?;
                out.raw("}")?;
            }
            WireEvent::AuthRequest { token, server_seed } => {
                out.raw("{\"kind\":\"auth_request\",\"token\":")?;
                out.number(tokens.len())?;
                tokens.push(token.clone());
                out.raw(",\"server_seed\":")?;
                match server_seed {
                    Some(seed) => out.numbers(seed)?,
                    None => out.raw("null")?,
                };
                out.raw("}")?;
            }
        }
    }
    out.raw("],\"dispatched\":")?;
    out.number(dispatched)?;
    out.raw(",\"discarded\":")?;
    out.number(events.len() - dispatched)?;
    state(engine, out)?;
    out.raw("}")
}
/// Retain real tokens inside a single engine job and replay explicit caller completions.
fn engine(value: &Value, out: &mut Output) -> Result<()> {
    let map = object(value, &["family", "options", "steps", "limits"])?;
    let options = options(required(map, "options")?)?;
    let limits = limits(map)?;
    let steps = array(map, "steps")?;
    // Validation covers unreachable steps too. Each temporary command is dropped immediately.
    for value in steps {
        let _ = step(value)?;
    }
    let mut engine = match TelnetEngine::new(options, limits) {
        Ok(engine) => engine,
        Err(error) => return out.error(error),
    };
    let mut tokens = Vec::new();
    out.raw("{\"steps\":[")?;
    for (index, value) in steps.iter().enumerate() {
        if index > 0 {
            out.raw(",")?;
        }
        let step = step(value)?;
        match step.action {
            Action::Feed(bytes) => {
                let result = engine.feed(&bytes);
                match result {
                    Ok(events) => batch(
                        &mut engine,
                        events,
                        &mut tokens,
                        step.close_after,
                        step.fail_after,
                        out,
                    )?,
                    Err(error) => out.error(error)?,
                }
            }
            Action::Complete(label, outcome) => {
                let token = tokens.get(label).ok_or(())?.clone();
                let result = engine.complete_auth(token, outcome);
                match result {
                    Ok(events) => batch(
                        &mut engine,
                        events,
                        &mut tokens,
                        step.close_after,
                        step.fail_after,
                        out,
                    )?,
                    Err(error) => out.error(error)?,
                }
            }
            Action::Send(bytes) => out.bytes_result(engine.send_record(&bytes))?,
            Action::Close | Action::SendFailed => {
                if matches!(step.action, Action::Close) {
                    engine.close();
                } else {
                    engine.send_failed();
                }
                out.raw("{\"closed\":true,\"record_mode\":false,\"device_name\":")?;
                out.units(engine.device_name())?;
                out.raw("}")?;
            }
        }
    }
    out.raw("]}")
}
/// The operation limit counts every job plus every nested device/engine command, before execution.
fn run(input: &[u8]) -> Result<Vec<u8>> {
    let value: Value = serde_json::from_slice(input).map_err(|_| ())?;
    let root = object(&value, &["jobs"])?;
    let jobs = array(root, "jobs")?;
    let mut operations = jobs.len();
    for value in jobs {
        if matches!(
            value.get("family").and_then(Value::as_str),
            Some("device" | "engine")
        ) {
            operations = operations
                .checked_add(
                    value
                        .get("steps")
                        .and_then(Value::as_array)
                        .ok_or(())?
                        .len(),
                )
                .ok_or(())?;
        }
    }
    if operations > OP_LIMIT {
        return Err(());
    }
    let mut out = Output(Vec::new());
    out.raw("{\"results\":[")?;
    for (index, value) in jobs.iter().enumerate() {
        if index > 0 {
            out.raw(",")?;
        }
        match value.get("family").and_then(Value::as_str).ok_or(())? {
            "protocol" => protocol(value, &mut out)?,
            "device" => device(value, &mut out)?,
            "declaration" => declaration(value, &mut out)?,
            "startup" => startup(value, &mut out)?,
            "nvt" => nvt(value, &mut out)?,
            "engine" => engine(value, &mut out)?,
            _ => return Err(()),
        }
    }
    out.raw("]}\n")?;
    Ok(out.0)
}
/// Hold all bounded output until every job succeeds; failures never leak input through diagnostics.
fn main() {
    let result = (|| -> Result<()> {
        if std::env::args_os().len() != 1 {
            return Err(());
        }
        let mut input = Vec::new();
        io::stdin()
            .lock()
            .take((INPUT_LIMIT + 1) as u64)
            .read_to_end(&mut input)
            .map_err(|_| ())?;
        if input.len() > INPUT_LIMIT {
            return Err(());
        }
        let output = run(&input)?;
        io::stdout().lock().write_all(&output).map_err(|_| ())
    })();
    if result.is_err() {
        let _ = io::stderr().lock().write_all(b"wire_probe: rejected\n");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Array and escaped-string expansion must fit before any output bytes are added.
    #[test]
    fn exact_serialized_remaining_capacity_is_checked_before_writing() {
        let mut output = Output(vec![b' '; OUTPUT_LIMIT - 2]);
        assert!(output.numbers::<u8>(&[]).is_ok());
        assert_eq!(output.0.len(), OUTPUT_LIMIT);
        assert!(output.raw("x").is_err());
        assert_eq!(output.0.len(), OUTPUT_LIMIT);

        let mut output = Output(vec![b' '; OUTPUT_LIMIT - 3]);
        assert!(output.numbers(&[255u8]).is_err());
        assert_eq!(output.0.len(), OUTPUT_LIMIT - 3);
        assert!(output.string("\n").is_err());
        assert_eq!(output.0.len(), OUTPUT_LIMIT - 3);
        assert!(output.string("a").is_ok());
        assert_eq!(output.0.len(), OUTPUT_LIMIT);
    }
}
