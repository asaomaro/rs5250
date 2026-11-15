//! SCS内部のUTF16境界操作。孤立unitを置換して印字情報を失わせない。

/// JSのfor-ofと同じ1 codepoint単位の、元sliceを返す。
pub(crate) fn code_points(mut input: &[u16]) -> impl Iterator<Item = &[u16]> {
    std::iter::from_fn(move || {
        let first = *input.first()?;
        let length = if (0xd800..=0xdbff).contains(&first)
            && input
                .get(1)
                .is_some_and(|lo| (0xdc00..=0xdfff).contains(lo))
        {
            2
        } else {
            1
        };
        let (point, tail) = input.split_at(length);
        input = tail;
        Some(point)
    })
}
/// 1 codepoint/孤立unitの数値。UTF16の孤立surrogateも元の値で返す。
pub(crate) fn code_point(point: &[u16]) -> Option<u32> {
    let first = u32::from(*point.first()?);
    Some(
        if point.len() >= 2
            && (0xd800..=0xdbff).contains(&point[0])
            && (0xdc00..=0xdfff).contains(&point[1])
        {
            0x10000 + ((first - 0xd800) << 10) + (u32::from(point[1]) - 0xdc00)
        } else {
            first
        },
    )
}
/// Unicode空白を行末から除去する。BOMや孤立unitは本文として保持する。
#[cfg(test)]
pub(crate) fn trim_end(mut input: &[u16]) -> &[u16] {
    while input
        .last()
        .is_some_and(|u| char::from_u32(u32::from(*u)).is_some_and(char::is_whitespace))
    {
        input = &input[..input.len() - 1];
    }
    input
}
/// 比較対象がASCIIである内部keyword用。Unicode/孤立unitを修復して一致させない。
pub(crate) fn eq_ascii(input: &[u16], ascii: &str) -> bool {
    input.iter().copied().eq(ascii.encode_utf16())
}
/// CSS/見出しへ渡すECMAScript数値表記。Rust既定の指数閾値/負0表記を使わない。
pub(crate) fn number(value: f64) -> String {
    ryu_js::Buffer::new().format(value).to_owned()
}
/// HTML本文/属性に共通の5文字escape。その他のunitはそのまま残す。
pub(crate) fn escaped(input: &[u16]) -> impl Iterator<Item = u16> + '_ {
    input.iter().flat_map(|unit| {
        let replacement: &[u16] = match unit {
            38 => &[38, 97, 109, 112, 59],
            60 => &[38, 108, 116, 59],
            62 => &[38, 103, 116, 59],
            34 => &[38, 113, 117, 111, 116, 59],
            39 => &[38, 35, 51, 57, 59],
            _ => std::slice::from_ref(unit),
        };
        replacement.iter().copied()
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    fn units(v: &Value) -> Vec<u16> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|n| u16::try_from(n.as_u64().unwrap()).unwrap())
            .collect()
    }
    #[test]
    fn native_trailing_whitespace_keeps_bom_and_raw_units() {
        for (input, expected) in [
            (vec![65, 0x85], vec![65]),
            (vec![65, 0x3000, 0xa0, 9, 10], vec![65]),
            (vec![65, 0xfeff], vec![65, 0xfeff]),
            (vec![0x85, 65, 0x85], vec![0x85, 65]),
            (vec![65, 0xd800, 0x85], vec![65, 0xd800]),
            (vec![0xd83d, 0xde00, 32], vec![0xd83d, 0xde00]),
            (vec![0x85], vec![]),
            (vec![], vec![]),
        ] {
            assert_eq!(trim_end(&input), expected);
        }
    }
    #[test]
    fn iteration_and_number_primitives_keep_raw_units() {
        let fixture: Value =
            serde_json::from_str(include_str!("../../../contracts/scs/fixtures.json")).unwrap();
        for case in fixture["primitives"]["cases"].as_array().unwrap() {
            let input = units(&case["input_units"]);
            let expected: Vec<_> = case["for_of_units"]
                .as_array()
                .unwrap()
                .iter()
                .map(units)
                .collect();
            assert_eq!(
                code_points(&input).map(<[u16]>::to_vec).collect::<Vec<_>>(),
                expected,
                "{}",
                case["id"]
            );
        }
        assert_eq!(code_point(&[0xd83d, 0xde00]), Some(0x1f600));
        assert_eq!(code_point(&[0xd800]), Some(0xd800));
        assert_eq!(code_point(&[]), None);
        for (value, expected) in [
            (f64::NAN, "NaN"),
            (f64::INFINITY, "Infinity"),
            (f64::NEG_INFINITY, "-Infinity"),
            (-0.0, "0"),
            (1e-7, "1e-7"),
            (1e21, "1e+21"),
        ] {
            assert_eq!(number(value), expected);
        }
        assert!(eq_ascii(&[65, 66], "AB"));
        assert!(!eq_ascii(&[0xd800], "A"));
        assert_eq!(
            escaped(&[38, 60, 62, 34, 39, 0xd800]).collect::<Vec<_>>(),
            "&amp;&lt;&gt;&quot;&#39;"
                .encode_utf16()
                .chain([0xd800])
                .collect::<Vec<_>>()
        );
    }
}
