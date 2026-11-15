use std::{collections::HashSet, error::Error};
use ts5250_base::{
    errors::{As400Error, ErrorCode},
    identifier::{assert_identifier, is_valid_identifier},
    sql::{split_sql_statements, summarize_sql, summarize_sql_with_limit},
};

#[test]
fn error_codes_are_distinct_and_causes_remain_available() {
    let mut names = HashSet::new();
    for &code in ErrorCode::ALL {
        assert!(names.insert(code.as_str()));
        assert_eq!(ErrorCode::parse(code.as_str()), Some(code));
    }
    assert_eq!(ErrorCode::parse("not-a-code"), None);
    let error = As400Error::new(ErrorCode::ConnectFailed, "connection failed")
        .with_cause(std::io::Error::other("synthetic cause"));
    assert_eq!(error.code(), ErrorCode::ConnectFailed);
    assert_eq!(error.message(), "connection failed");
    assert!(
        error
            .source()
            .unwrap()
            .downcast_ref::<std::io::Error>()
            .is_some()
    );
}

#[test]
fn identifiers_use_native_unicode_trim_and_ascii_object_names() {
    for (input, expected) in [
        (" testlib ", "TESTLIB"),
        ("\u{85}a_$#@9\u{85}", "A_$#@9"),
        ("123", "123"),
        ("abcdefghij", "ABCDEFGHIJ"),
    ] {
        assert!(is_valid_identifier(input));
        assert_eq!(assert_identifier(input, "library").unwrap(), expected);
    }
    for invalid in [
        "",
        " ",
        "abcdefghijk",
        "a-b",
        "日本",
        "a;DROP",
        "\u{feff}ABC",
    ] {
        assert!(!is_valid_identifier(invalid));
        assert_eq!(
            assert_identifier(invalid, "library").unwrap_err().code(),
            ErrorCode::ConfigError
        );
    }
}

#[test]
fn csv_preserves_quotes_unicode_empty_fields_and_physical_rows() {
    let value =
        ts5250_base::csv::parse_csv("name,note\r\n日本,\"A,\"\"B\"\"\nC\"\r\n\r\n\"\",\r\n")
            .unwrap();
    assert_eq!(value.header, ["name", "note"]);
    assert_eq!(value.rows, [vec!["日本", "A,\"B\"\nC"], vec!["", ""]]);
    assert_eq!(ts5250_base::csv::parse_csv("\"\"\n").unwrap().header, [""]);
    for invalid in ["", "\n\r\n", "a\n\"unclosed"] {
        assert_eq!(
            ts5250_base::csv::parse_csv(invalid).unwrap_err().code(),
            ErrorCode::ConfigError
        );
    }
}

#[test]
fn sql_offsets_slice_original_utf8_and_keep_statement_contents() {
    let source = "\u{85} SELECT '日本😀;'; \n -- 説明\n SELECT \"表;名\"; SELECT 'it''s;ok';";
    let values = split_sql_statements(source);
    assert_eq!(
        values.iter().map(|v| v.sql.as_str()).collect::<Vec<_>>(),
        [
            "SELECT '日本😀;'",
            "-- 説明\n SELECT \"表;名\"",
            "SELECT 'it''s;ok'"
        ]
    );
    for value in values {
        assert!(source.is_char_boundary(value.byte_offset));
        assert!(source[value.byte_offset..].starts_with(&value.sql));
        assert_eq!(source.find(&value.sql), Some(value.byte_offset));
    }
    assert_eq!(split_sql_statements("😀; 日")[1].byte_offset, "😀; ".len());
    assert!(split_sql_statements("; -- comment\n ; /* comment */ ;\u{85}").is_empty());
    assert_eq!(
        split_sql_statements("SELECT 'unterminated;still one").len(),
        1
    );
    assert_eq!(split_sql_statements("SELECT 1 /* unterminated; ").len(), 1);
}

#[test]
fn sql_blocks_skip_comment_words_and_consume_end_tails() {
    for block in [
        "BEGIN IF 1=1 THEN VALUES 1; END /* IF comment */ IF; END",
        "BEGIN CASE WHEN 1=1 THEN VALUES 1; END /* CASE */ CASE; END",
        "BEGIN WHILE 1=1 DO VALUES 1; END WHILE; END",
        "BEGIN FOR row AS SELECT 1 DO VALUES 1; END FOR; END",
    ] {
        let input = format!("{block}; SELECT 2;");
        let parts = split_sql_statements(&input);
        assert_eq!(
            parts.iter().map(|v| v.sql.as_str()).collect::<Vec<_>>(),
            [block, "SELECT 2"],
            "{block}"
        );
    }
    for identifier in ["日本IF", "éCASE", "column\u{301}FOR", "日本WHILE"] {
        let input = format!("SELECT {identifier} FROM T; SELECT 2;");
        assert_eq!(split_sql_statements(&input).len(), 2, "{identifier}");
    }
    for statement in [
        "SELECT * FROM t FOR UPDATE",
        "DECLARE c CURSOR FOR SELECT 1",
        "DECLARE x CHAR(3) FOR SBCS DATA",
    ] {
        let input = format!("{statement}; SELECT 2");
        assert_eq!(split_sql_statements(&input).len(), 2, "{statement}");
    }
}

#[test]
fn sql_summaries_bound_unicode_scalars_including_ellipsis() {
    assert_eq!(
        summarize_sql(" -- comment\n /* note */ SELECT\t日本😀 \u{85}FROM t "),
        "SELECT 日本😀 FROM t"
    );
    assert_eq!(summarize_sql("-- comment only"), "");
    assert_eq!(summarize_sql(" /* incomplete"), "");
    let normalized = "日😀e\u{301} table";
    for limit in 0..=normalized.chars().count() + 2 {
        let summary = summarize_sql_with_limit(normalized, limit);
        assert!(summary.chars().count() <= limit);
        if limit == 0 {
            assert!(summary.is_empty());
        } else if limit < normalized.chars().count() {
            let expected: String = normalized.chars().take(limit - 1).chain(['…']).collect();
            assert_eq!(summary, expected);
        } else {
            assert_eq!(summary, normalized);
        }
    }
    assert_eq!(summarize_sql_with_limit("😀", 1), "😀");
    assert_eq!(summarize_sql_with_limit("😀日", 1), "…");
    assert_eq!(summarize_sql_with_limit("日本", usize::MAX), "日本");
    assert_eq!(summarize_sql_with_limit("\u{85} x \u{85}", 1), "x");
}

#[test]
fn width_classification_handles_terminal_and_supplementary_characters() {
    use ts5250_base::width::{is_certain_wide_glyph, is_full_width};
    for text in ["日", "Ａ"] {
        assert!(is_full_width(text), "{text}");
    }
    for text in ["", "A", "ｱ"] {
        assert!(!is_full_width(text), "{text}");
    }
    assert!(is_certain_wide_glyph("日"));
    assert!(!is_full_width("가"));
    assert!(is_certain_wide_glyph("가"));
    assert!(!is_full_width("\u{2000b}"));
    assert!(!is_certain_wide_glyph("A"));
}
