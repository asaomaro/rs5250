use crate::geometry::Size;

use super::*;

fn screen(rows: u16, columns: u16, history: usize) -> Buffer {
    Buffer::new(Size::new(rows, columns).unwrap(), history).unwrap()
}

fn text(buffer: &Buffer, row: u16) -> String {
    buffer
        .row(row)
        .unwrap()
        .filter_map(|cell| cell.scalar)
        .collect()
}

fn history_text(buffer: &Buffer, row: usize) -> String {
    buffer
        .history_row(row)
        .unwrap()
        .filter_map(|cell| cell.scalar)
        .collect()
}

fn write(buffer: &mut Buffer, text: &str) {
    for scalar in text.chars() {
        buffer.write(scalar, Style::default(), true);
    }
}

fn check_pairs<'a>(cells: impl Iterator<Item = CellView<'a>>) {
    let mut needs_trail = false;
    for cell in cells {
        assert_eq!(cell.width == Width::Continuation, needs_trail);
        if cell.width == Width::Continuation {
            assert!(cell.scalar.is_none());
            assert!(cell.combining.is_empty());
        }
        needs_trail = cell.width == Width::Wide;
    }
    assert!(!needs_trail);
}

#[test]
fn wrap_is_deferred_and_combining_at_the_margin_obeys_wrap_mode() {
    let mut buffer = screen(2, 3, 4);
    write(&mut buffer, "ABC");
    assert_eq!(buffer.cursor(), Cursor { row: 0, column: 2 });
    assert!(buffer.wrap_pending());
    assert_eq!(text(&buffer, 1), "   ");
    assert!(buffer.combine('\u{301}', Style::default()));
    assert_eq!(buffer.cell(0, 2).unwrap().combining, ['\u{301}']);
    buffer.write('D', Style::default(), true);
    assert_eq!(text(&buffer, 0), "ABC");
    assert_eq!(text(&buffer, 1), "D  ");

    buffer.move_to(1, 2);
    buffer.write('E', Style::default(), false);
    assert!(!buffer.wrap_pending());
    assert!(buffer.combine('\u{302}', Style::default()));
    assert_eq!(buffer.cell(1, 1).unwrap().combining, ['\u{302}']);
    assert!(buffer.cell(1, 2).unwrap().combining.is_empty());
    buffer.write('F', Style::default(), false);
    assert_eq!(text(&buffer, 1), "D F");
    assert_eq!(buffer.history_len(), 0);
}

#[test]
fn relative_columns_can_cross_a_wide_glyph_in_either_direction() {
    let mut buffer = screen(1, 7, 4);
    write(&mut buffer, "A日B本C");
    buffer.move_to(0, 2);
    assert_eq!(buffer.cursor().column, 1);
    buffer.move_by(0, 1);
    assert_eq!(buffer.cursor().column, 3);
    buffer.move_by(0, -1);
    assert_eq!(buffer.cursor().column, 1);
    buffer.move_by(0, 4);
    assert_eq!(buffer.cursor().column, 6);

    buffer.resize(Size::new(1, 6).unwrap(), Style::default());
    buffer.move_to(0, 4);
    buffer.move_by(0, 1);
    assert_eq!(buffer.cursor().column, 4);
}

#[test]
fn pair_boundaries_survive_character_overwrite_move_insert_delete_and_resize() {
    let mut buffer = screen(2, 5, 4);
    write(&mut buffer, "A日BC");
    assert_eq!(buffer.cell(0, 1).unwrap().width, Width::Wide);
    buffer.move_to(0, 2);
    assert_eq!(buffer.cursor().column, 1);
    buffer.write('X', Style::default(), true);
    assert_eq!(text(&buffer, 0), "AX BC");

    buffer.move_to(0, 0);
    write(&mut buffer, "A日BC");
    buffer.move_to(0, 0);
    buffer.insert_chars(2, Style::default());
    assert_eq!(text(&buffer, 0), "  A日");
    check_pairs(buffer.row(0).unwrap());
    buffer.delete_chars(4, Style::default());
    assert_eq!(text(&buffer, 0), "     ");
    check_pairs(buffer.row(0).unwrap());

    buffer.move_to(0, 2);
    write(&mut buffer, "日");
    buffer.resize(Size::new(2, 3).unwrap(), Style::default());
    assert_eq!(text(&buffer, 0), "   ");
    check_pairs(buffer.row(0).unwrap());
}

#[test]
fn a_wide_glyph_wraps_from_one_remaining_slot_without_leaving_a_half() {
    let mut buffer = screen(2, 3, 0);
    write(&mut buffer, "AB日");
    assert_eq!(text(&buffer, 0), "AB ");
    assert_eq!(text(&buffer, 1), "日 ");
    assert_eq!(buffer.cell(1, 1).unwrap().width, Width::Continuation);
    assert_eq!(buffer.cursor().column, 2);

    let mut narrow = screen(2, 1, 2);
    write(&mut narrow, "A日");
    assert_eq!(text(&narrow, 0), "A");
    assert_eq!(text(&narrow, 1), " ");
    assert!(narrow.wrap_pending());
    write(&mut narrow, "B");
    assert_eq!(text(&narrow, 1), "B");
}

#[test]
fn erase_uses_the_background_role_and_repairs_a_range_crossing_wide_text() {
    let style = Style {
        foreground: Color::Indexed(3),
        background: Color::Rgb {
            red: 1,
            green: 2,
            blue: 3,
        },
        bold: true,
        underline: true,
        reverse: true,
        hidden: true,
        ..Style::default()
    };
    let mut buffer = screen(2, 4, 4);
    write(&mut buffer, "A日B");
    buffer.move_to(0, 0);
    buffer.erase_chars(2, style);
    assert_eq!(text(&buffer, 0), "   B");
    for column in 0..3 {
        assert_eq!(buffer.cell(0, column).unwrap().style, style.erased());
    }
    buffer.erase_display(Erase::All, style);
    assert!(
        buffer
            .row(1)
            .unwrap()
            .all(|cell| cell.style == style.erased())
    );
    assert_eq!(text(&buffer, 1), "    ");
}

#[test]
fn region_and_line_edits_do_not_write_partial_scrolling_to_history() {
    let mut buffer = screen(4, 4, 4);
    for (row, scalar) in ['A', 'B', 'C', 'D'].into_iter().enumerate() {
        buffer.move_to(row as i32, 0);
        buffer.write(scalar, Style::default(), false);
    }
    assert!(!buffer.set_margins(2, 2));
    assert!(!buffer.set_margins(0, 4));
    assert!(buffer.set_margins(1, 2));
    buffer.move_to(2, 1);
    buffer.line_feed(Style::default());
    assert_eq!(text(&buffer, 0), "A   ");
    assert_eq!(text(&buffer, 1), "C   ");
    assert_eq!(text(&buffer, 2), "    ");
    assert_eq!(text(&buffer, 3), "D   ");
    assert_eq!(buffer.history_len(), 0);
    buffer.move_to(1, 2);
    buffer.insert_lines(1, Style::default());
    assert_eq!(buffer.cursor().column, 0);
    assert_eq!(text(&buffer, 2), "C   ");
    buffer.delete_lines(1, Style::default());
    assert_eq!(text(&buffer, 1), "C   ");
    buffer.reverse_index(Style::default());
    assert_eq!(text(&buffer, 2), "C   ");
    assert_eq!(buffer.history_total(), 0);
    buffer.scroll_up(u16::MAX, Style::default());
    assert_eq!(text(&buffer, 3), "D   ");
    assert_eq!(buffer.history_len(), 0);
}

#[test]
fn history_is_bounded_by_rows_and_cells_even_when_width_changes() {
    assert!(matches!(
        Buffer::new(Size::STANDARD, MAX_HISTORY_ROWS + 1),
        Err(InvalidHistory)
    ));
    let mut row_bound = screen(1, 3, 2);
    for scalar in ['A', 'B', 'C'] {
        row_bound.move_to(0, 0);
        row_bound.write(scalar, Style::default(), false);
        row_bound.scroll_up(1, Style::default());
    }
    assert_eq!(row_bound.history_len(), 2);
    assert_eq!(row_bound.history_total(), 3);
    assert_eq!(history_text(&row_bound, 0), "B  ");
    row_bound.clear_history();
    assert_eq!(row_bound.history_len(), 0);
    assert_eq!(row_bound.history_total(), 3);
    row_bound.hard_reset(Style::default());
    assert_eq!(row_bound.history_total(), 0);

    let mut cells = screen(1, 64, MAX_HISTORY_ROWS);
    for _ in 0..700 {
        cells.scroll_up(1, Style::default());
    }
    assert_eq!(cells.history_len(), 700);
    cells.resize(Size::new(1, 512).unwrap(), Style::default());
    assert_eq!(cells.history_len(), MAX_HISTORY_CELLS / 512);
    assert_eq!(cells.history_total(), 700);
    for index in 0..cells.history_len() {
        assert_eq!(cells.history_row(index).unwrap().len(), 512);
    }
}

#[test]
fn disabling_history_keeps_the_full_primary_scroll_total() {
    let mut buffer = screen(3, 3, 0);
    buffer.scroll_up(2, Style::default());
    assert_eq!(buffer.history_len(), 0);
    assert_eq!(buffer.history_total(), 2);
    buffer.move_to(2, 0);
    buffer.resize(Size::new(1, 3).unwrap(), Style::default());
    assert_eq!(buffer.history_len(), 0);
    assert_eq!(buffer.history_total(), 4);
    buffer.enter_alternate(Style::default());
    buffer.scroll_up(1, Style::default());
    assert_eq!(buffer.history_total(), 4);
}

#[test]
fn resizing_primary_keeps_the_cursor_line_and_saves_only_displaced_top_rows() {
    let mut buffer = screen(4, 4, 5);
    for (row, letter) in ['A', 'B', 'C', 'D'].into_iter().enumerate() {
        buffer.move_to(row as i32, 0);
        buffer.write(letter, Style::default(), false);
    }
    buffer.move_to(2, 1);
    buffer.resize(Size::new(2, 3).unwrap(), Style::default());
    assert_eq!(text(&buffer, 0), "B  ");
    assert_eq!(text(&buffer, 1), "C  ");
    assert_eq!(buffer.cursor(), Cursor { row: 1, column: 1 });
    assert_eq!(buffer.history_len(), 1);
    assert_eq!(history_text(&buffer, 0), "A  ");
    assert_eq!(buffer.margins(), (0, 1));
}

#[test]
fn alternate_changes_resize_and_scroll_without_losing_the_primary_surface() {
    let mut buffer = screen(3, 6, 3);
    write(&mut buffer, "MAIN");
    assert!(buffer.set_margins(0, 1));
    buffer.enter_alternate(Style::default());
    assert!(buffer.alternate());
    buffer.move_to(0, 0);
    write(&mut buffer, "ALT");
    buffer.enter_alternate(Style::default());
    assert_eq!(text(&buffer, 0), "ALT   ");
    buffer.resize(Size::new(2, 5).unwrap(), Style::default());
    buffer.scroll_up(1, Style::default());
    assert_eq!(buffer.history_total(), 0);
    buffer.leave_alternate();
    assert!(!buffer.alternate());
    assert_eq!(text(&buffer, 0), "MAIN ");
    assert_eq!(buffer.row(1).unwrap().len(), 5);
    assert!(buffer.row(2).is_none());
    assert_eq!(buffer.cursor(), Cursor { row: 0, column: 4 });
}

#[test]
fn concealment_masks_base_character_marks_and_history_and_has_a_mark_limit() {
    let mut buffer = screen(1, 4, 3);
    buffer.write(
        '秘',
        Style {
            hidden: true,
            ..Style::default()
        },
        true,
    );
    assert!(buffer.combine('\u{301}', Style::default()));
    let hidden = buffer.cell(0, 0).unwrap();
    assert_eq!(hidden.width, Width::Wide);
    assert!(hidden.scalar.is_none());
    assert!(hidden.combining.is_empty());
    assert!(!format!("{hidden:?}").contains('秘'));
    buffer.write('L', Style::default(), true);
    for _ in 0..12 {
        assert!(buffer.combine('\u{301}', Style::default()));
    }
    assert_eq!(buffer.cell(0, 2).unwrap().combining.len(), 8);
    buffer.scroll_up(1, Style::default());
    let retained = buffer.history_row(0).unwrap().next().unwrap();
    assert!(retained.style.hidden);
    assert!(retained.scalar.is_none());
    assert!(retained.combining.is_empty());
}

#[test]
fn mixed_operations_keep_exact_rows_and_complete_pairs() {
    let mut buffer = screen(4, 8, 18);
    for index in 0..500 {
        buffer.move_to(
            index % i32::from(buffer.size().rows()),
            (index * 3) % i32::from(buffer.size().columns()),
        );
        match index % 8 {
            0 => write(&mut buffer, "日A本"),
            1 => buffer.insert_chars((index % 7) as u16, Style::default()),
            2 => buffer.delete_chars((index % 7) as u16, Style::default()),
            3 => buffer.erase_chars((index % 7) as u16, Style::default()),
            4 => buffer.resize(
                Size::new((3 + index % 5) as u16, (1 + index % 8) as u16).unwrap(),
                Style::default(),
            ),
            5 => buffer.scroll_up(1, Style::default()),
            6 if buffer.alternate() => buffer.leave_alternate(),
            6 => buffer.enter_alternate(Style::default()),
            _ => buffer.reverse_index(Style::default()),
        }
        for row in 0..buffer.size().rows() {
            let cells = buffer.row(row).unwrap();
            assert_eq!(cells.len(), usize::from(buffer.size().columns()));
            check_pairs(cells);
        }
        for index in 0..buffer.history_len() {
            let cells = buffer.history_row(index).unwrap();
            assert_eq!(cells.len(), usize::from(buffer.size().columns()));
            check_pairs(cells);
        }
    }
}
