//! Parse PCML floating initializers into IEEE bits without a temporary String or Java value wrapper.
//! Facts: 20261116-native-hostserver-program/04-pcml D18, actual PcmlDataValues.convertValue/Java21 observations.

enum Literal<'a> {
    Nan,
    Infinity(bool),
    Decimal(&'a str),
    Hex { digits: &'a str, negative: bool },
}

/// Convert a validated initializer directly at binary32 precision, preserving signed zero.
pub(super) fn f32_bits(text: &str) -> Option<u32> {
    Some(match literal(text)? {
        Literal::Nan => 0x7fc0_0000,
        Literal::Infinity(negative) => 0x7f80_0000 | (u32::from(negative) << 31),
        Literal::Decimal(number) => number.parse::<f32>().ok()?.to_bits(),
        Literal::Hex { digits, negative } => hex_bits(digits, negative, 24, 8)? as u32,
    })
}

/// Convert at binary64 precision; caller-supplied float bit values bypass initializer parsing entirely.
pub(super) fn f64_bits(text: &str) -> Option<u64> {
    Some(match literal(text)? {
        Literal::Nan => 0x7ff8_0000_0000_0000,
        Literal::Infinity(negative) => 0x7ff0_0000_0000_0000 | (u64::from(negative) << 63),
        Literal::Decimal(number) => number.parse::<f64>().ok()?.to_bits(),
        Literal::Hex { digits, negative } => hex_bits(digits, negative, 53, 11)?,
    })
}

/// Validate the Java numeric token domain before using Rust's decimal converter, which accepts extra spellings.
fn literal(text: &str) -> Option<Literal<'_>> {
    let text = text.trim_matches(|c: char| c <= '\u{20}');
    let (negative, unsigned_body) = unsigned(text);
    match unsigned_body {
        "NaN" => return Some(Literal::Nan),
        "Infinity" => return Some(Literal::Infinity(negative)),
        _ => {}
    }
    let number = text.strip_suffix(['f', 'F', 'd', 'D']).unwrap_or(text);
    let (_, body) = unsigned(number);
    if let Some(digits) = body.strip_prefix("0x").or_else(|| body.strip_prefix("0X")) {
        return Some(Literal::Hex { digits, negative });
    }
    decimal(body).then_some(Literal::Decimal(number))
}

/// A sign belongs only at the token's start, with no normalization of the remaining characters.
fn unsigned(text: &str) -> (bool, &str) {
    match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    }
}

/// Decimal floats use ASCII digits, an optional point and exponent, without separators or Unicode coercion.
fn decimal(body: &str) -> bool {
    let bytes = body.as_bytes();
    let mut at = 0;
    let mut digits = 0;
    while bytes.get(at).is_some_and(u8::is_ascii_digit) {
        at += 1;
        digits += 1;
    }
    if bytes.get(at) == Some(&b'.') {
        at += 1;
        while bytes.get(at).is_some_and(u8::is_ascii_digit) {
            at += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return false;
    }
    if matches!(bytes.get(at), Some(b'e' | b'E')) {
        at += 1;
        if matches!(bytes.get(at), Some(b'+' | b'-')) {
            at += 1;
        }
        let start = at;
        while bytes.get(at).is_some_and(u8::is_ascii_digit) {
            at += 1;
        }
        if start == at {
            return false;
        }
    }
    at == bytes.len()
}

/// A retained prefix plus guard/sticky bits prevents binary64 intermediates from double-rounding binary32.
fn hex_bits(text: &str, negative: bool, precision: u32, exponent_bits: u32) -> Option<u64> {
    let separator = text.find(['p', 'P'])?;
    let (mantissa, exponent) = text.split_at(separator);
    let exponent = exponent_value(&exponent[1..])?;
    let mut dot = false;
    let mut digits = 0usize;
    let mut fractional_digits = 0usize;
    let mut bit_count = 0usize;
    let mut head = 0u64;
    let mut head_bits = 0u32;
    let mut sticky = false;
    for byte in mantissa.bytes() {
        if byte == b'.' && !dot {
            dot = true;
            continue;
        }
        let digit = match byte {
            b'0'..=b'9' => byte - b'0',
            b'a'..=b'f' => byte - b'a' + 10,
            b'A'..=b'F' => byte - b'A' + 10,
            _ => return None,
        };
        digits = digits.checked_add(1)?;
        if dot {
            fractional_digits = fractional_digits.checked_add(1)?;
        }
        for shift in (0..4).rev() {
            let bit = u64::from((digit >> shift) & 1);
            if bit_count == 0 && bit == 0 {
                continue;
            }
            bit_count = bit_count.checked_add(1)?;
            if head_bits < precision + 1 {
                head = (head << 1) | bit;
                head_bits += 1;
            } else {
                sticky |= bit != 0;
            }
        }
    }
    if digits == 0 {
        return None;
    }
    let sign = u64::from(negative) << (precision + exponent_bits - 1);
    if bit_count == 0 {
        return Some(sign);
    }
    let bias = (1i128 << (exponent_bits - 1)) - 1;
    let minimum = 1 - bias;
    let maximum = bias;
    let mut power = bit_count as i128 - 1 + exponent - 4 * fractional_digits as i128;
    let infinity = ((1u64 << exponent_bits) - 1) << (precision - 1);
    if power > maximum {
        return Some(sign | infinity);
    }
    if power < minimum {
        let kept = power - minimum + i128::from(precision);
        if kept < 0 {
            return Some(sign);
        }
        return Some(sign | rounded(head, head_bits, sticky, kept as u32));
    }
    let mut significand = rounded(head, head_bits, sticky, precision);
    if significand == 1u64 << precision {
        significand >>= 1;
        power += 1;
    }
    if power > maximum {
        return Some(sign | infinity);
    }
    let fraction = significand - (1u64 << (precision - 1));
    Some(sign | (((power + bias) as u64) << (precision - 1)) | fraction)
}

/// Saturation preserves the zero/infinity result of huge exponents while still validating every digit.
fn exponent_value(text: &str) -> Option<i128> {
    let (negative, digits) = unsigned(text);
    if digits.is_empty() {
        return None;
    }
    let mut value = 0i128;
    for digit in digits.bytes() {
        if !digit.is_ascii_digit() {
            return None;
        }
        value = (value * 10 + i128::from(digit - b'0')).min(1i128 << 80);
    }
    Some(if negative { -value } else { value })
}

/// Round once to nearest with ties to even, including a zero-bit subnormal result.
fn rounded(head: u64, bits: u32, sticky: bool, kept: u32) -> u64 {
    if kept >= bits {
        return head << (kept - bits);
    }
    let discarded = bits - kept;
    let value = head >> discarded;
    let guard = (head >> (discarded - 1)) & 1 != 0;
    let lower = (head & ((1u64 << (discarded - 1)) - 1)) != 0 || sticky;
    value + u64::from(guard && (lower || value & 1 != 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// These Source cases distinguish one binary32 rounding from a lossy binary64 intermediate.
    #[test]
    fn binary32_hex_initializers_do_not_round_through_binary64() {
        // Finite carry changes the exponent too; overflow-to-infinity alone would not expose a lost carry.
        assert_eq!(f32_bits("0x1.ffffffp0"), Some(0x4000_0000));
        assert_eq!(f32_bits("-0x1.ffffffp0"), Some(0xc000_0000));
        assert_eq!(
            f64_bits("0x1.fffffffffffff8p0"),
            Some(0x4000_0000_0000_0000)
        );
        assert_eq!(
            f64_bits("-0x1.fffffffffffff8p0"),
            Some(0xc000_0000_0000_0000)
        );
        for (token, direct, via_double) in [
            ("0x1.00000100000000000001p0", 0x3f80_0001, 0x3f80_0000),
            ("-0x1.00000100000000000001p0", 0xbf80_0001, 0xbf80_0000),
            ("0x1.00000000000000000001p-150", 0x0000_0001, 0x0000_0000),
            ("-0x1.00000000000000000001p-150", 0x8000_0001, 0x8000_0000),
        ] {
            assert_eq!(f32_bits(token), Some(direct));
            assert_eq!(
                f64_bits(token).map(|b| (f64::from_bits(b) as f32).to_bits()),
                Some(via_double)
            );
        }
    }
    /// Two fresh JVMs agreed on these independent IEEE and lexical observations.
    #[test]
    fn source_float_initializers_match_lexical_and_ieee_boundaries() {
        let cases: &[(&str, Option<u32>, Option<u64>)] = &[
            ("0", Some(0), Some(0)),
            ("-0.0", Some(2147483648), Some(9223372036854775808)),
            ("+NaN", Some(2143289344), Some(9221120237041090560)),
            ("-NaN", Some(2143289344), Some(9221120237041090560)),
            ("NaNf", None, None),
            ("Infinity", Some(2139095040), Some(9218868437227405312)),
            ("+Infinity", Some(2139095040), Some(9218868437227405312)),
            ("-Infinity", Some(4286578688), Some(18442240474082181120)),
            ("inf", None, None),
            ("infinity", None, None),
            (" 1.5 ", Some(1069547520), Some(4609434218613702656)),
            ("1.5f", Some(1069547520), Some(4609434218613702656)),
            ("1.5D", Some(1069547520), Some(4609434218613702656)),
            ("0x1.8p1", Some(1077936128), Some(4613937818241073152)),
            ("0X1.P+2", Some(1082130432), Some(4616189618054758400)),
            ("0x.8p0", Some(1056964608), Some(4602678819172646912)),
            ("0x1p0f", Some(1065353216), Some(4607182418800017408)),
            ("0x1.000001p0", Some(1065353216), Some(4607182419068452864)),
            ("0x1.000003p0", Some(1065353218), Some(4607182419605323776)),
            ("0x1p-149", Some(1), Some(3936146074321813504)),
            ("0x1p-150", Some(0), Some(3931642474694443008)),
            ("0x1.0000000000001p-150", Some(1), Some(3931642474694443009)),
            ("0x1.fffffcp-127", Some(8388607), Some(4039728864677593088)),
            ("0x1.fffffep-127", Some(8388608), Some(4039728865214464000)),
            (
                "0x1.fffffep127",
                Some(2139095039),
                Some(5183643170566569984),
            ),
            (
                "0x1.ffffffp127",
                Some(2139095040),
                Some(5183643170835005440),
            ),
            ("0x1p-1074", Some(0), Some(1)),
            ("0x1p-1075", Some(0), Some(0)),
            ("0x1.0000000000001p-1075", Some(0), Some(1)),
            (
                "0x1.00000000000008p0",
                Some(1065353216),
                Some(4607182418800017408),
            ),
            (
                "0x1.00000000000018p0",
                Some(1065353216),
                Some(4607182418800017410),
            ),
            (
                "0x1p99999999999999999999",
                Some(2139095040),
                Some(9218868437227405312),
            ),
            ("0x0p99999999999999999999", Some(0), Some(0)),
            ("0x1p-99999999999999999999", Some(0), Some(0)),
            ("١.٥", None, None),
            ("1e١", None, None),
            ("0x１p0", None, None),
            ("1_0", None, None),
            ("1.", Some(1065353216), Some(4607182418800017408)),
            (".5", Some(1056964608), Some(4602678819172646912)),
            ("1e999", Some(2139095040), Some(9218868437227405312)),
            ("1e-999", Some(0), Some(0)),
            ("0x1", None, None),
            ("0x.p0", None, None),
            ("0x1p", None, None),
            ("0x1p0junk", None, None),
        ];
        for &(token, expected32, expected64) in cases {
            assert_eq!(f32_bits(token), expected32);
            assert_eq!(f64_bits(token), expected64);
        }
    }
}
