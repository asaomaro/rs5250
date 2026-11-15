use ts5250_tn5250::screen::field::Progression;
use ts5250_tn5250::screen::{
    attributes::DisplayAttribute,
    error::ScreenError,
    field::{ContinuedSegment, DbcsType, Ffw, FieldSpec, SelfCheck, Shift, UnicodeField},
    geometry::Geometry,
    limits::ScreenLimits,
};

/// Build plain metadata explicitly so defaults cannot hide exercised boundary values.
fn field(start: usize, len: usize) -> FieldSpec {
    FieldSpec {
        start,
        len,
        input_len: len,
        ffw: Ffw::new(0),
        attribute: DisplayAttribute::default(),
        dbcs: DbcsType::None,
        continued: ContinuedSegment::None,
        progress: Progression::None,
        unicode: None,
        max_return_bytes: None,
        self_check: None,
    }
}

/// Exhaustive bit patterns verify that unrelated/reserved flags cannot change mode interpretation.
#[test]
fn ffw_preserves_raw_and_interprets_all_modes_and_flags() {
    let shifts = [
        Shift::Alpha,
        Shift::AlphaOnly,
        Shift::NumericShift,
        Shift::NumericOnly,
        Shift::Katakana,
        Shift::DigitsOnly,
        Shift::Io,
        Shift::SignedNumeric,
    ];
    for raw in 0..=u16::MAX {
        let f = Ffw::new(raw);
        assert_eq!(f.raw(), raw);
        assert_eq!(f.shift(), shifts[((raw >> 8) & 7) as usize]);
        assert_eq!(f.bypass(), raw & 0x2000 != 0);
        assert_eq!(f.modified(), raw & 0x0800 != 0);
        assert_eq!(f.dup_enabled(), raw & 0x1000 != 0);
        assert_eq!(f.auto_enter(), raw & 0x0080 != 0);
        assert_eq!(f.field_exit_required(), raw & 0x0040 != 0);
        assert_eq!(f.monocase(), raw & 0x0020 != 0);
        assert_eq!(f.mandatory_enter(), raw & 0x0008 != 0);
        assert_eq!(f.adjust(), (raw & 7) as u8);
    }
}

/// Boundaries include overflow, the exclusive screen end, and valid row-crossing ordinary fields.
#[test]
fn field_ranges_are_checked_without_wrap_or_overflow() {
    let g = Geometry::new(2, 40, &ScreenLimits::default()).unwrap();
    for (start, len) in [(0, 1), (79, 1), (0, 80), (39, 2)] {
        assert_eq!(field(start, len).validate_for_creation(&g), Ok(()));
    }
    for (start, len) in [
        (0, 0),
        (80, 1),
        (79, 2),
        (0, 81),
        (usize::MAX, 1),
        (1, usize::MAX),
    ] {
        assert_eq!(
            field(start, len).validate_for_creation(&g),
            Err(ScreenError::InvalidField)
        );
    }
    for continued in [
        ContinuedSegment::First,
        ContinuedSegment::Middle,
        ContinuedSegment::Last,
    ] {
        let mut f = field(0, 40);
        f.continued = continued;
        assert_eq!(f.validate_for_creation(&g), Ok(()));
        f.start = 40;
        assert_eq!(f.validate_for_creation(&g), Ok(()));
        f.start = 39;
        f.len = 2;
        f.input_len = 2;
        assert_eq!(f.validate_for_creation(&g), Err(ScreenError::InvalidField));
    }
}

/// Length rules cover all physical modes independently of Unicode scalar width and optional encoding.
#[test]
fn dbcs_signed_and_checksum_length_boundaries_are_explicit() {
    let g = Geometry::new(2, 40, &ScreenLimits::default()).unwrap();
    for dbcs in [
        DbcsType::None,
        DbcsType::Only,
        DbcsType::Pure,
        DbcsType::Either,
        DbcsType::Open,
    ] {
        for len in 1..=40 {
            let mut f = field(0, len);
            f.dbcs = dbcs;
            let valid = match dbcs {
                DbcsType::Only | DbcsType::Either => len >= 4 && len % 2 == 0,
                DbcsType::Pure => len >= 2 && len % 2 == 0,
                _ => true,
            };
            assert_eq!(f.validate_for_creation(&g).is_ok(), valid, "{dbcs:?} {len}");
            f.unicode = Some(UnicodeField { ccsid: 1200 });
            f.max_return_bytes = None;
            assert_eq!(f.validate_for_creation(&g).is_ok(), valid);
        }
    }
    let mut f = field(0, 1);
    f.ffw = Ffw::new(0x700);
    assert_eq!(f.validate_for_creation(&g), Err(ScreenError::InvalidField));
    f.len = 2;
    f.input_len = 2;
    assert_eq!(f.validate_for_creation(&g), Ok(()));
    for kind in [SelfCheck::Mod10, SelfCheck::Mod11] {
        for dbcs in [
            DbcsType::None,
            DbcsType::Only,
            DbcsType::Pure,
            DbcsType::Either,
            DbcsType::Open,
        ] {
            let mut f = field(0, 34);
            f.dbcs = dbcs;
            f.self_check = Some(kind);
            assert_eq!(
                f.validate_for_creation(&g).is_ok(),
                matches!(dbcs, DbcsType::Only | DbcsType::Pure | DbcsType::Either)
            );
        }
        for len in [1, 2, 32, 33, 34, 40] {
            let mut f = field(0, len);
            f.self_check = Some(kind);
            assert_eq!(f.validate_for_creation(&g).is_ok(), len <= 33);
        }
    }
}

/// Progress requires a positive local index; global membership belongs to the owned screen constructor.
#[test]
fn optional_metadata_has_native_absence_and_rejects_invalid_zero_values() {
    let g = Geometry::new(2, 40, &ScreenLimits::default()).unwrap();
    let mut f = field(0, 1);
    for progress in [
        Progression::None,
        Progression::Sequential,
        Progression::To(1),
        Progression::To(usize::MAX),
    ] {
        f.progress = progress;
        assert_eq!(f.validate_for_creation(&g), Ok(()));
    }
    f.progress = Progression::To(0);
    assert_eq!(f.validate_for_creation(&g), Err(ScreenError::InvalidField));
    f.progress = Progression::None;
    for (ccsid, max_return_bytes, valid) in [
        (0, None, false),
        (1200, Some(0), false),
        (1200, None, true),
        (1200, Some(1), true),
        (u16::MAX, Some(u16::MAX), true),
    ] {
        f.unicode = Some(UnicodeField { ccsid });
        f.max_return_bytes = max_return_bytes;
        assert_eq!(f.validate_for_creation(&g).is_ok(), valid);
    }
    let debug = format!("{f:?}");
    assert!(debug.contains("FieldSpec"));
    assert!(!debug.contains("String"));
}

/// Metadata retained after FFW changes is not a fresh creation request, but every shape still fits its plane.
#[test]
fn retained_shape_is_separate_from_fresh_field_creation() {
    let g = Geometry::new(2, 40, &ScreenLimits::default()).unwrap();
    let mut zero_target = field(0, 1);
    zero_target.progress = Progression::To(0);
    assert_eq!(
        zero_target.validate_shape(&g),
        Err(ScreenError::InvalidField)
    );
    let mut values = Vec::new();
    let mut signed = field(0, 1);
    signed.ffw = Ffw::new(0x4700);
    signed.progress = Progression::To(255);
    values.push(signed);
    for dbcs in [DbcsType::Only, DbcsType::Pure, DbcsType::Either] {
        let mut f = field(0, 1);
        f.dbcs = dbcs;
        values.push(f);
    }
    let mut checksum = field(0, 34);
    checksum.self_check = Some(SelfCheck::Mod10);
    values.push(checksum);
    let mut continued = field(39, 2);
    continued.continued = ContinuedSegment::Middle;
    values.push(continued);
    for f in values {
        assert_eq!(f.validate_shape(&g), Ok(()));
        assert_eq!(f.validate_for_creation(&g), Err(ScreenError::InvalidField));
    }
    for mut f in [
        field(0, 0),
        field(79, 2),
        field(usize::MAX, 2),
        field(1, usize::MAX),
    ] {
        assert_eq!(f.validate_shape(&g), Err(ScreenError::InvalidField));
        f.progress = Progression::To(0);
        assert_eq!(f.validate_shape(&g), Err(ScreenError::InvalidField));
    }
    for (unicode, max_return_bytes) in [
        (Some(UnicodeField { ccsid: 0 }), None),
        (Some(UnicodeField { ccsid: 1200 }), Some(0)),
        (None, Some(0)),
    ] {
        let mut f = field(0, 1);
        f.unicode = unicode;
        f.max_return_bytes = max_return_bytes;
        assert_eq!(f.validate_shape(&g), Err(ScreenError::InvalidField));
    }
}

/// A current extent is explicit bounded metadata, never an optional sentinel for a full declared range.
#[test]
fn current_input_extent_is_positive_and_inside_the_declared_field() {
    let l = ScreenLimits::default();
    let g = Geometry::new(1, 80, &l).unwrap();
    for (extent, valid) in [
        (0, false),
        (1, true),
        (4, true),
        (8, true),
        (9, false),
        (usize::MAX, false),
    ] {
        let mut f = field(0, 8);
        f.input_len = extent;
        assert_eq!(f.validate_shape(&g).is_ok(), valid);
        assert_eq!(f.len, 8);
    }
}
