use super::*;

fn attributes(charset: u8) -> ExtendedAttributes {
    ExtendedAttributes {
        charset,
        ..ExtendedAttributes::default()
    }
}

fn write(screen: &mut Screen, start: u16, bytes: &[u8], attributes: ExtendedAttributes) {
    let length = screen.dimensions().cells();
    for (offset, byte) in bytes.iter().copied().enumerate() {
        assert!(screen.write_data((start + offset as u16) % length, byte, attributes, false));
    }
}

fn assert_pair(cells: &[Cell], first: usize, second: usize, character: char) {
    assert_eq!(cells[first].kind, CellKind::DbcsLead);
    assert_eq!(cells[first].character, Some(character));
    assert_eq!(cells[second].kind, CellKind::DbcsTrail);
    assert_eq!(cells[second].character, None);
}

#[test]
fn erase_changes_size_without_moving_the_host_cursor_during_ordinary_writes() {
    for model in [Model::Two, Model::Three, Model::Four, Model::Five] {
        let mut screen = Screen::new(model, 37).unwrap();
        assert_eq!(screen.dimensions(), Dimensions::PRIMARY);
        assert!(screen.set_cursor(1719));
        assert!(screen.write_data(1919, 0xc1, attributes(0), false));
        assert!(!screen.write_data(1920, 0xc1, attributes(0), false));
        assert!(!screen.write_field(1920, FieldAttributes::default()));
        assert!(!screen.set_cursor(1920));
        assert_eq!(screen.cursor(), 1719);
        screen.erase(Size::Alternate);
        assert_eq!(screen.dimensions(), model.alternate());
        let alternate = screen.snapshot();
        assert_eq!(
            alternate.cells.len(),
            usize::from(model.alternate().cells())
        );
        assert_eq!(alternate.cursor, 0);
        assert!(alternate.cells.iter().all(|cell| *cell == Cell::default()));
        screen.erase(Size::Primary);
        assert_eq!(screen.dimensions(), Dimensions::PRIMARY);
        assert_eq!(screen.cursor(), 0);
    }
}

#[test]
fn dense_field_projection_fits_the_receive_reservation() {
    let mut screen = Screen::new(Model::Five, 37).unwrap();
    screen.erase(Size::Alternate);
    for position in 0..screen.dimensions().cells() {
        screen.write_field(position, FieldAttributes::default());
    }
    let snapshot = screen.snapshot();
    let slots = usize::from(snapshot.dimensions.cells());
    assert_eq!(snapshot.fields.len(), slots);
    assert_eq!(snapshot.fields.capacity(), slots);
    assert_eq!(snapshot.cells.capacity(), slots);
}

#[test]
fn attributes_take_one_physical_slot_and_own_wrapping_and_empty_fields() {
    let mut screen = Screen::new(Model::Two, 37).unwrap();
    assert_eq!(screen.field_at(0), None);
    let protected = FieldAttributes::new(0xfb, attributes(0));
    assert_eq!(protected.basic(), 0x39);
    assert!(protected.is_auto_skip());
    assert!(protected.is_modified());
    assert_eq!(protected.display(), Display::Intensified);
    let visible = FieldAttributes::new(0xc4, attributes(0));
    assert_eq!(visible.display(), Display::Detectable);
    assert!(!visible.is_protected());
    assert!(screen.write_field(2, visible));
    assert!(screen.write_field(3, visible));
    assert!(screen.write_field(1919, protected));
    for position in [1919, 0, 1] {
        assert_eq!(
            screen.field_at(position),
            Some(Field {
                position: 1919,
                length: 2,
                attributes: protected,
            }),
        );
    }
    assert_eq!(screen.field_at(2).unwrap().length, 0);
    assert_eq!(screen.field_at(3).unwrap().length, 1915);
    assert_eq!(screen.field_at(1920), None);
    assert_eq!(screen.snapshot().cells[1919].kind, CellKind::Field);
}

#[test]
fn snapshot_inherits_each_attribute_and_explicit_normal_overrides_highlight() {
    let mut screen = Screen::new(Model::Two, 37).unwrap();
    let field = ExtendedAttributes {
        highlight: 0xf4,
        foreground: 0xf3,
        ..attributes(0)
    };
    assert!(screen.write_field(1919, FieldAttributes::new(0x28, field)));
    write(&mut screen, 0, &[0xc1], attributes(0));
    let character = ExtendedAttributes {
        highlight: 0xf0,
        background: 0xf2,
        ..attributes(0)
    };
    write(&mut screen, 1, &[0xc2], character);
    let shown = screen.snapshot();
    assert_eq!(shown.cells[0].character, Some('A'));
    assert_eq!(shown.cells[0].display, Display::Intensified);
    assert_eq!(shown.cells[0].attributes, field);
    assert_eq!(shown.cells[1].character, Some('B'));
    assert_eq!(shown.cells[1].attributes.foreground, 0xf3);
    assert_eq!(shown.cells[1].attributes.background, 0xf2);
    assert_eq!(shown.cells[1].attributes.highlight, 0xf0);
    assert_eq!(shown.cells[1919].attributes, attributes(0));
}

#[test]
fn dbcs_from_shifts_field_and_character_attributes_uses_two_physical_cells() {
    let mut screen = Screen::new(Model::Two, 939).unwrap();
    write(&mut screen, 78, &[0x0e, 0x45, 0x62, 0x0f], attributes(0));
    assert!(screen.write_field(120, FieldAttributes::new(0x20, attributes(0xf8))));
    write(&mut screen, 121, &[0x45, 0x62], attributes(0));
    assert!(screen.write_field(150, FieldAttributes::new(0x20, attributes(0))));
    write(&mut screen, 160, &[0x45, 0x62], attributes(0xf8));
    write(&mut screen, 162, &[0xc1], attributes(0));
    let shown = screen.snapshot();
    assert_eq!(shown.cells[78].kind, CellKind::ShiftOut);
    assert_pair(&shown.cells, 79, 80, '日');
    assert_eq!(shown.cells[81].kind, CellKind::ShiftIn);
    assert_eq!(shown.cells[120].kind, CellKind::Field);
    assert_pair(&shown.cells, 121, 122, '日');
    assert_pair(&shown.cells, 160, 161, '日');
    assert_eq!(shown.cells[162].character, Some('A'));
}

#[test]
fn dbcs_projected_across_the_screen_boundary_for_each_entry_path() {
    let mut screen = Screen::new(Model::Two, 930).unwrap();
    write(&mut screen, 1918, &[0x0e, 0x45, 0x62, 0x0f], attributes(0));
    assert_pair(&screen.snapshot().cells, 1919, 0, '日');

    screen.erase(Size::Primary);
    write(&mut screen, 1919, &[0x45, 0x62], attributes(0xf8));
    assert_pair(&screen.snapshot().cells, 1919, 0, '日');

    screen.erase(Size::Primary);
    assert!(screen.write_field(1918, FieldAttributes::new(0x20, attributes(0xf8))));
    assert!(screen.write_field(1, FieldAttributes::default()));
    write(&mut screen, 1919, &[0x45, 0x62], attributes(0));
    assert_pair(&screen.snapshot().cells, 1919, 0, '日');
}

#[test]
fn malformed_dbcs_lead_does_not_swallow_a_field_or_the_next_single_cell() {
    let mut screen = Screen::new(Model::Two, 939).unwrap();
    write(&mut screen, 0, &[0x0e, 0x45, 0x0f, 0xc1], attributes(0));
    write(&mut screen, 4, &[0x45], attributes(0xf8));
    assert!(screen.write_field(5, FieldAttributes::default()));
    write(&mut screen, 6, &[0xc2], attributes(0));
    write(&mut screen, 7, &[0x00, 0x62, 0x45, 0x62], attributes(0xf8));
    let shown = screen.snapshot();
    assert_eq!(shown.cells[1].kind, CellKind::IncompleteDbcs);
    assert_eq!(shown.cells[1].character, None);
    assert_eq!(shown.cells[3].character, Some('A'));
    assert_eq!(shown.cells[4].kind, CellKind::IncompleteDbcs);
    assert_eq!(shown.cells[5].kind, CellKind::Field);
    assert_eq!(shown.cells[6].character, Some('B'));
    assert_eq!(shown.cells[7].kind, CellKind::DbcsLead);
    assert_eq!(shown.cells[7].character, None);
    assert_eq!(shown.cells[8].kind, CellKind::DbcsTrail);
    assert_pair(&shown.cells, 9, 10, '日');
}

#[test]
fn graphic_escape_and_apl_attributes_do_not_decode_as_single_byte_ebcdic() {
    let mut screen = Screen::new(Model::Two, 37).unwrap();
    for (index, (byte, expected)) in [
        (0x70, Some('⋄')),
        (0x85, Some('│')),
        (0xa2, Some('─')),
        (0xc1, Some('⁼')),
        (0xc4, Some('└')),
        (0xc5, Some('┌')),
        (0xd5, Some('┐')),
        (0xff, None),
    ]
    .into_iter()
    .enumerate()
    {
        let index = index as u16;
        assert!(screen.write_data(index, byte, attributes(0), true));
        assert!(screen.write_data(index + 80, byte, attributes(0xf1), false));
        let shown = screen.snapshot();
        assert_eq!(shown.cells[usize::from(index)].kind, CellKind::Graphic);
        assert_eq!(shown.cells[usize::from(index)].character, expected);
        assert_eq!(shown.cells[usize::from(index + 80)].character, expected);
    }
    write(&mut screen, 160, &[0xc1], attributes(0));
    assert_eq!(screen.snapshot().cells[160].character, Some('A'));
}

#[test]
fn hidden_projection_and_debug_are_identical_for_different_data_and_widths() {
    let mut empty = Screen::new(Model::Two, 939).unwrap();
    assert!(empty.write_field(1918, FieldAttributes::new(0x0c, attributes(0))));
    assert!(empty.write_field(6, FieldAttributes::default()));
    write(&mut empty, 7, &[0xc1], attributes(0));

    let mut filled = empty.clone();
    write(
        &mut filled,
        1919,
        &[0x0e, 0x45, 0x62, 0x0f, 0xc7],
        attributes(0xf8),
    );
    assert!(filled.write_data(4, 0xc5, attributes(0xf1), true));

    let shown = filled.snapshot();
    assert_eq!(shown, empty.snapshot());
    assert_eq!(format!("{filled:?}"), format!("{empty:?}"));
    assert_eq!(format!("{shown:?}"), format!("{:?}", empty.snapshot()));
    for position in [1919, 0, 1, 2, 3, 4, 5] {
        assert_eq!(shown.cells[position].kind, CellKind::Hidden);
        assert_eq!(shown.cells[position].character, None);
        assert_eq!(shown.cells[position].attributes, attributes(0));
    }
    assert_eq!(shown.cells[7].character, Some('A'));
}

#[test]
fn debug_output_does_not_depend_on_visible_screen_text() {
    let mut first = Screen::new(Model::Two, 37).unwrap();
    let second = first.clone();
    write(&mut first, 0, &[0xc1, 0xc2, 0xc3], attributes(0));
    let first = first.snapshot();
    let second = second.snapshot();
    assert_ne!(first.cells[0], second.cells[0]);
    assert_eq!(first.cells[0].character, Some('A'));
    assert_eq!(format!("{first:?}"), format!("{second:?}"));
    assert_eq!(
        format!("{:?}", first.cells[0]),
        format!("{:?}", second.cells[0])
    );
}

#[test]
fn an_apl_byte_that_resembles_si_does_not_reset_wrapping_dbcs() {
    let mut screen = Screen::new(Model::Two, 939).unwrap();
    write(&mut screen, 1919, &[0x0e], attributes(0));
    write(&mut screen, 0, &[0x0f], attributes(0xf1));
    write(&mut screen, 1, &[0x45, 0x62, 0x0f], attributes(0));
    let shown = screen.snapshot();
    assert_eq!(shown.cells[0].kind, CellKind::Graphic);
    assert_pair(&shown.cells, 1, 2, '日');
    assert_eq!(shown.cells[3].kind, CellKind::ShiftIn);
}

#[test]
fn host_written_dup_and_field_mark_display_as_symbols() {
    let mut screen = Screen::new(Model::Two, 37).unwrap();
    write(&mut screen, 0, &[0x1c, 0x1e, 0x00], attributes(0));
    let shown = screen.snapshot();
    assert_eq!(shown.cells[0].character, Some('*'));
    assert_eq!(shown.cells[1].character, Some(';'));
    assert_eq!(shown.cells[2].character, None);
}

#[test]
fn the_renderer_can_distinguish_protection_without_an_explicit_color() {
    let mut screen = Screen::new(Model::Two, 37).unwrap();
    assert!(screen.write_field(0, FieldAttributes::new(0x20, attributes(0))));
    write(&mut screen, 1, &[0xc1], attributes(0));
    assert!(screen.write_field(2, FieldAttributes::new(0x00, attributes(0))));
    write(&mut screen, 3, &[0xc1], attributes(0));
    let shown = screen.snapshot();
    assert_eq!(shown.cells[1].character, shown.cells[3].character);
    assert_eq!(shown.cells[1].attributes, shown.cells[3].attributes);
    assert!(shown.cells[1].protected);
    assert!(!shown.cells[3].protected);
}
