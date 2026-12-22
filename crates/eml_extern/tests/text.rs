//! IRのテキストの綴りの規則(docs/spec/lir.mdの「字句」)。

use eml_extern::FloatBits;
use eml_extern::text::{quote, read_float, unquote, write_float};

#[test]
fn quote_escapes_only_controls_quote_and_backslash() {
    assert_eq!(quote("a\"b\\c"), r#""a\"b\\c""#);
    assert_eq!(quote("\n\r\t\0"), r#""\n\r\t\0""#);
    assert_eq!(quote("\u{1}\u{1f}\u{7f}"), r#""\u{1}\u{1f}\u{7f}""#);
    // `{:?}`が逃がしていた文字もそのまま書く
    let raw = "e\u{301}\u{200b}\u{feff}\u{e000}\u{10ffff}\u{ad}日本 '";
    assert_eq!(quote(raw), format!("\"{raw}\""));
    assert_eq!(quote(""), "\"\"");
}

#[test]
fn unquote_reads_what_quote_writes() {
    let values = [
        "",
        "plain",
        "a\"b\\c",
        "\n\r\t\0\u{1}\u{1f}\u{7f}",
        "e\u{301}\u{200b}\u{feff}\u{e000}\u{10ffff}\u{ad}日本 '",
    ];
    for value in values {
        let quoted = quote(value);
        let rest = format!("{quoted} tail");
        assert_eq!(
            unquote(&rest),
            Some((value.to_string(), quoted.len())),
            "{quoted}"
        );
    }
}

#[test]
fn unquote_rejects_other_spellings() {
    for text in [
        "plain",
        "\"open",
        "\"a\nb\"",
        "\"\t\"",
        "\"\u{7f}\"",
        r#""\'""#,
        r#""\x41""#,
        r#""\u{41}""#,
        r#""\u{e9}""#,
        r#""\u{01}""#,
        r#""\u{A}""#,
        r#""\u{a}""#,
        r#""\u{1}"#,
        r#""\u{}""#,
        r#""\u{d800}""#,
        r#""\u{110000}""#,
        r#""\u1""#,
        "\"\\",
    ] {
        assert_eq!(unquote(text), None, "{text:?}");
    }
}

#[test]
fn floats_have_one_spelling() {
    let cases: [(f64, &str); 14] = [
        (0.0, "0.0"),
        (-0.0, "-0.0"),
        (1.0, "1.0"),
        (1.5, "1.5"),
        (-2.25, "-2.25"),
        (0.0001, "0.0001"),
        (0.00001, "1e-5"),
        (1.5e-7, "1.5e-7"),
        (1e15, "1000000000000000.0"),
        (1e16, "1e16"),
        (1.25e20, "1.25e20"),
        (f64::INFINITY, "inf"),
        (f64::NEG_INFINITY, "-inf"),
        (0.1, "0.1"),
    ];
    for (value, text) in cases {
        let bits = FloatBits::new(value);
        assert_eq!(write_float(bits), text);
        assert_eq!(bits.to_string(), text);
        assert_eq!(read_float(text), Some(bits), "{text}");
    }
    assert_eq!(write_float(FloatBits::new(f64::NAN)), "NaN");
    assert_eq!(read_float("NaN"), Some(FloatBits::new(f64::NAN)));
    for text in [
        "1",
        "1.",
        ".5",
        "1.50",
        "01.5",
        "+1.5",
        "1e+16",
        "1E16",
        "1.0e16",
        "10e15",
        "1e016",
        "0.00001",
        "100000000000000000.0",
        "1e2",
        "nan",
        "Inf",
        "-NaN",
        "-0",
        "x",
    ] {
        assert_eq!(read_float(text), None, "{text}");
    }
}
