use ts5250_tn5250::screen::{
    attributes::{Color, DisplayAttribute},
    error::{ScreenError, ScreenResource as R},
    geometry::Geometry,
    limits::{Budget, ScreenLimits},
};

/// All observed attribute combinations are independently compared, with only three color exceptions.
#[test]
fn observed_attributes_and_information_preserving_colors() {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("data/screen-attributes.json")).unwrap();
    let rows = data["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 32);
    let mut hidden = Vec::new();
    let mut separators = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let raw = row[0].as_u64().unwrap() as u8;
        assert_eq!(raw, 0x20 + index as u8);
        let attr = DisplayAttribute::new(raw).unwrap();
        assert_eq!(attr.raw(), raw);
        let color = match raw {
            0x2f => Color::Red as u8,
            0x37 => Color::Yellow as u8,
            0x3f => Color::Blue as u8,
            _ => row[2].as_u64().unwrap() as u8,
        };
        assert_eq!(attr.color() as u8, color, "color {raw:x}");
        let flags = row[3].as_u64().unwrap() as u8;
        assert_eq!(attr.non_display(), flags & 8 == 0);
        assert_eq!(attr.reverse(), flags & 0x80 != 0);
        assert_eq!(attr.underline(), flags & 0x20 != 0);
        assert_eq!(attr.blink(), flags & 0x40 != 0);
        assert_eq!(attr.column_separator(), flags & 0x10 != 0);
        if attr.non_display() {
            hidden.push(raw);
        }
        if attr.column_separator() {
            separators.push(raw);
        }
    }
    assert_eq!(hidden, [0x27, 0x2f, 0x37, 0x3f]);
    assert_eq!(
        separators,
        [0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x3f]
    );
    assert_eq!(DisplayAttribute::default().raw(), 0x20);
    for raw in 0..=u8::MAX {
        assert_eq!(
            DisplayAttribute::new(raw).is_ok(),
            (0x20..=0x3f).contains(&raw)
        );
    }
}

/// Positional endpoints and both wraps remain safe even with maximum representable dimensions.
#[test]
fn checked_geometry_roundtrips_and_wraps() {
    let limits = ScreenLimits::default();
    for (rows, cols) in [(1, 1), (24, 80), (27, 132), (128, 128)] {
        let g = Geometry::new(rows, cols, &limits).unwrap();
        assert_eq!(
            (g.rows(), g.cols(), g.len(), g.is_empty()),
            (rows, cols, rows * cols, false)
        );
        for pos in 0..g.len() {
            let (r, c) = g.row_col(pos).unwrap();
            assert_eq!(g.position(r, c), Ok(pos));
            assert_eq!(g.backward(g.forward(pos).unwrap()), Ok(pos));
            assert_eq!(g.forward(g.backward(pos).unwrap()), Ok(pos));
        }
        assert_eq!(g.position(rows, 0), Err(ScreenError::InvalidPosition));
        assert_eq!(g.position(0, cols), Err(ScreenError::InvalidPosition));
        for pos in [g.len(), usize::MAX] {
            assert_eq!(g.row_col(pos), Err(ScreenError::InvalidPosition));
            assert_eq!(g.forward(pos), Err(ScreenError::InvalidPosition));
            assert_eq!(g.backward(pos), Err(ScreenError::InvalidPosition));
        }
    }
    assert_eq!(
        Geometry::new(0, 1, &limits),
        Err(ScreenError::InvalidGeometry)
    );
    assert_eq!(
        Geometry::new(1, 0, &limits),
        Err(ScreenError::InvalidGeometry)
    );
    assert!(Geometry::new(1, 16385, &limits).is_err());
    assert!(Geometry::new(usize::MAX, 2, &limits).is_err());
    assert!(
        Geometry::new(
            1,
            1,
            &ScreenLimits {
                max_cells: 0,
                ..limits
            }
        )
        .is_err()
    );
    let g = Geometry::new(
        1,
        usize::MAX,
        &ScreenLimits {
            max_cells: usize::MAX,
            ..limits
        },
    )
    .unwrap();
    assert_eq!(g.position(0, usize::MAX - 1), Ok(usize::MAX - 1));
    assert_eq!(g.forward(usize::MAX - 1), Ok(0));
    assert_eq!(g.backward(0), Ok(usize::MAX - 1));
}

/// Every resource accepts exact bounds and rejects arithmetic overflow without partial charges.
#[test]
fn limits_and_transactional_cumulative_costs() {
    let limits = ScreenLimits::default();
    assert_eq!(
        R::ALL.map(|r| limits.limit(r)),
        [16384, 1024, 65536, 65536, 16384, 16384, 8388608]
    );
    for r in R::ALL {
        let n = limits.limit(r);
        assert_eq!(limits.check(r, n), Ok(()));
        assert_eq!(
            limits.check(r, n + 1),
            Err(ScreenError::Limit {
                resource: r,
                limit: n
            })
        );
        assert_eq!(limits.checked_add(r, n - 1, 1), Ok(n));
        assert!(limits.checked_add(r, usize::MAX, 1).is_err());
        assert_eq!(limits.checked_product(r, n, 1), Ok(n));
        assert!(limits.checked_product(r, usize::MAX, 2).is_err());
        let mut b = Budget::new(limits);
        b.charge(r, n - 1).unwrap();
        assert!(b.charge_all(&[(r, 1), (r, 1)]).is_err());
        assert_eq!(b.used(r), n - 1);
        b.ensure(r, 1).unwrap();
        assert_eq!(b.used(r), n - 1);
        b.charge(r, 1).unwrap();
        assert!(b.charge(r, 1).is_err());
        assert_eq!(b.used(r), n);
    }
    let zero = ScreenLimits {
        max_cells: 0,
        max_fields: 0,
        max_raw_bytes: 0,
        max_text_bytes: 0,
        max_query_bytes: 0,
        max_matches: 0,
        max_work: 0,
    };
    for r in R::ALL {
        assert_eq!(zero.check(r, 0), Ok(()));
        assert!(zero.check(r, 1).is_err());
        assert_eq!(zero.checked_product(r, usize::MAX, 0), Ok(0));
    }
    let mut b = Budget::new(limits);
    assert!(
        b.charge_all(&[(R::TextBytes, 4), (R::Work, limits.max_work + 1)])
            .is_err()
    );
    assert_eq!(b.used(R::TextBytes), 0);
    assert_eq!(b.used(R::Work), 0);
    let mut b = Budget::new(ScreenLimits {
        max_work: usize::MAX,
        ..limits
    });
    b.charge(R::Work, usize::MAX).unwrap();
    assert!(b.charge(R::Work, 1).is_err());
    assert_eq!(b.used(R::Work), usize::MAX);
}

/// Public diagnostics are fixed categories and numeric limits, with no dynamic message carrier.
#[test]
fn fixed_error_vocabulary_is_safe_for_display_and_debug() {
    let errors = [
        ScreenError::InvalidGeometry,
        ScreenError::InvalidPosition,
        ScreenError::InvalidAttribute,
        ScreenError::InvalidModel,
        ScreenError::InvalidQuery,
        ScreenError::InvalidField,
        ScreenError::Protected,
        ScreenError::KeyboardInput,
        ScreenError::CharacterClass,
        ScreenError::Encoding,
        ScreenError::DbcsRequired,
        ScreenError::InvalidChecksumInput,
        ScreenError::Limit {
            resource: R::Work,
            limit: 0,
        },
    ];
    for error in errors {
        assert!(!error.to_string().is_empty());
        assert!(!format!("{error:?}").is_empty());
        assert!(std::error::Error::source(&error).is_none());
    }
    assert_eq!(
        ScreenError::InvalidQuery.to_string(),
        "invalid screen query"
    );
    assert_eq!(
        ScreenError::Limit {
            resource: R::Work,
            limit: 0
        }
        .to_string(),
        "screen Work limit exceeded (0)"
    );
}
