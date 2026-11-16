use std::collections::HashSet;
use ts5250_base::{
    device_env::{KatakanaVariant, device_env_for},
    evidence_fonts::{EVIDENCE_FONTS, STD_MONO_STACK, evidence_font_index},
};

#[test]
fn device_declarations_keep_protocol_values_and_supported_aliases() {
    for (ccsid, keyboard, page, charset) in [
        (37, "USB", 37, 697),
        (273, "AGB", 273, 697),
        (930, "JKB", 290, 1172),
        (5026, "JKB", 290, 1172),
        (939, "JPB", 1027, 1172),
        (931, "JEB", 1027, 1172),
        (5035, "JEB", 1027, 1172),
        (1399, "JPE", 1027, 32000),
    ] {
        let value = device_env_for(ccsid, None).unwrap();
        assert_eq!(
            (value.kbd_type, value.code_page, value.char_set),
            (keyboard, page, charset)
        );
    }
    assert_eq!(
        device_env_for(930, Some(KatakanaVariant::Katakana))
            .unwrap()
            .char_set,
        332
    );
    assert_eq!(
        device_env_for(930, Some(KatakanaVariant::KatakanaEx))
            .unwrap()
            .char_set,
        1172
    );
    assert_eq!(
        device_env_for(5026, Some(KatakanaVariant::Katakana))
            .unwrap()
            .char_set,
        1172
    );
    assert_eq!(device_env_for(0, None), None);
}

#[test]
fn font_candidates_have_unique_ids_and_a_complete_fallback() {
    assert_eq!(EVIDENCE_FONTS.len(), 7);
    let mut ids = HashSet::new();
    for (index, font) in EVIDENCE_FONTS.iter().enumerate() {
        assert!(ids.insert(font.id));
        assert!(!font.label.is_empty());
        assert!(font.stack.ends_with(STD_MONO_STACK));
        assert_eq!(evidence_font_index(Some(font.id)), index);
    }
    assert_eq!(evidence_font_index(None), 0);
    assert_eq!(evidence_font_index(Some("unknown")), 0);
}
