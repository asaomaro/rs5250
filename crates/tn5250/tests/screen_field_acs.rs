//! Root-observed ACS numeric targets, independent of native metadata implementation.
use ts5250_tn5250::screen::{
    attributes::DisplayAttribute,
    field::{ContinuedSegment, DbcsType, Ffw, FieldSpec, Progression, SelfCheck},
    geometry::Geometry,
    limits::ScreenLimits,
};

/// Compare every FFW pattern with actual ACS predicates, including their effective exit rule.
#[test]
fn every_ffw_pattern_matches_independently_observed_acs_flags() {
    let bytes = include_bytes!("data/screen-field-flags.bin");
    assert_eq!(bytes.len(), 65536 * 2);
    for (raw, pair) in bytes.as_chunks::<2>().0.iter().enumerate() {
        let f = Ffw::new(raw as u16);
        let predicates = [
            f.bypass(),
            f.modified(),
            f.dup_enabled(),
            f.auto_enter(),
            f.field_exit_required(),
            f.requires_exit(),
            f.monocase(),
            f.mandatory_enter(),
            f.mandatory_fill(),
            f.right_adjust_zero_fill(),
            f.right_adjust_blank_fill(),
        ];
        let observed = u16::from_be_bytes([pair[0], pair[1]]);
        for (bit, actual) in predicates.into_iter().enumerate() {
            assert_eq!(
                actual,
                observed & (1 << bit) != 0,
                "FFW={raw:04x}, flag={bit}"
            );
        }
    }
}

/// DBCS length rules take precedence over the checksum cap in the installed ACS kernel (D5).
#[test]
fn compound_field_lengths_match_actual_acs_validators() {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("data/screen-field-metadata.json")).unwrap();
    let rows = data["lengths"].as_array().unwrap();
    assert_eq!(rows.len(), 270);
    let geometry = Geometry::new(24, 80, &ScreenLimits::default()).unwrap();
    for row in rows {
        let dbcs = match row[0].as_u64().unwrap() {
            0 => DbcsType::None,
            0x8200 => DbcsType::Only,
            0x8220 => DbcsType::Pure,
            0x8240 => DbcsType::Either,
            0x8280 => DbcsType::Open,
            _ => panic!("unknown observed field mode"),
        };
        let self_check = match row[2].as_u64().unwrap() {
            0 => None,
            0xb1a0 => Some(SelfCheck::Mod10),
            0xb140 => Some(SelfCheck::Mod11),
            _ => panic!("unknown observed checksum mode"),
        };
        let field = FieldSpec {
            start: 9,
            len: row[3].as_u64().unwrap() as usize,
            input_len: row[3].as_u64().unwrap() as usize,
            ffw: Ffw::new(row[1].as_u64().unwrap() as u16),
            attribute: DisplayAttribute::default(),
            dbcs,
            continued: ContinuedSegment::None,
            progress: Progression::None,
            unicode: None,
            max_return_bytes: None,
            self_check,
        };
        assert_eq!(
            field.validate_for_creation(&geometry).is_ok(),
            row[4].as_bool().unwrap() && row[5].as_bool().unwrap(),
            "observed metadata {row}"
        );
    }
}
