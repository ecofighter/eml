//! 言語に依らない表示の見本`tests/diag/samples.txt`を読み、どの見本も表示して期待する出力と比べる。読み手は見本の形式を
//! ちょうど受け入れ、ほかを断る。emlで書く表示も同じファイルを読むので、Rustの読み手が緩いと、Rustだけが通る見本が
//! 入り込む (docs/implementation/diagnostics.mdの「表示の見本」)。

use eml_diagnostics::{
    Diagnostic, ErrorCode, FileId, Label, SourceFiles, TextEdit, TextRange, TextSize, render,
};

const SAMPLES: &str = include_str!("../../../tests/diag/samples.txt");

struct Sample {
    name: String,
    files: SourceFiles,
    diagnostics: Vec<Diagnostic>,
    expected: String,
}

/// 表示が置き換える文字 (「表示」のD-6)。見本のファイルはLFのほかにこれを置かず、エスケープで書く。
fn replaced(c: char) -> bool {
    matches!(
        c as u32,
        0x00..=0x1F
            | 0x7F..=0x9F
            | 0x061C
            | 0x200E
            | 0x200F
            | 0x2028
            | 0x2029
            | 0x202A..=0x202E
            | 0x2066..=0x2069
    )
}

/// 出力が含んではならない文字 (「表示」のR-13)。LFのほかは、置き換える文字と同じである。
fn forbidden_in_output(c: char) -> bool {
    c != '\n' && replaced(c)
}

/// 1行ずつ読み進める。誤りには1から数える行の番号を付ける。
struct Lines<'a> {
    lines: Vec<&'a str>,
    next: usize,
}

impl<'a> Lines<'a> {
    fn peek(&self) -> Option<&'a str> {
        self.lines.get(self.next).copied()
    }

    fn take(&mut self) -> Result<&'a str, String> {
        let line = self
            .peek()
            .ok_or_else(|| "the file ends inside a sample".to_string())?;
        self.next += 1;
        Ok(line)
    }

    fn error(&self, message: &str) -> String {
        format!("line {}: {message}", self.next)
    }
}

/// `keyword`か`keyword TEXT`の行なら、その文 (なければ空) を返す。
fn keyword_text<'a>(line: &'a str, keyword: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(keyword)?;
    if rest.is_empty() {
        Some("")
    } else {
        rest.strip_prefix(' ')
    }
}

/// `\u{H}`のH。1〜6桁の大文字の16進で、スカラー値でなければならない。
fn scalar(hex: &str) -> Result<char, String> {
    if hex.is_empty()
        || hex.len() > 6
        || !hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'A'..=b'F'))
    {
        return Err(format!("`\\u{{{hex}}}` is not 1 to 6 uppercase hex digits"));
    }
    let value = u32::from_str_radix(hex, 16).map_err(|e| e.to_string())?;
    char::from_u32(value).ok_or_else(|| format!("`\\u{{{hex}}}` is not a scalar value"))
}

/// エスケープを解く。`final_mark`なら、終わりの対にならない`\`を許し、そのときは2つ目の値を真にする。
fn decode(text: &str, final_mark: bool) -> Result<(String, bool), String> {
    let mut out = String::new();
    let mut chars = text.char_indices();
    while let Some((at, c)) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            None if final_mark && !out.is_empty() => return Ok((out, true)),
            None => return Err("an unpaired `\\`".to_string()),
            Some((_, '\\')) => out.push('\\'),
            Some((_, 't')) => out.push('\t'),
            Some((_, 'r')) => out.push('\r'),
            Some((_, 'u')) => {
                let rest = &text[at + 2..];
                let close = rest
                    .strip_prefix('{')
                    .and_then(|r| r.find('}'))
                    .ok_or_else(|| "`\\u` without `{H}`".to_string())?;
                out.push(scalar(&rest[1..close + 1])?);
                // `{`、16進の数字、`}`を読み飛ばす。数字はASCIIだと`scalar`が確かめた
                for _ in 0..close + 2 {
                    chars.next();
                }
            }
            Some((_, other)) => return Err(format!("the escape `\\{other}`")),
        }
    }
    Ok((out, false))
}

fn number(text: &str, max: u64, what: &str) -> Result<u64, String> {
    let canonical = text == "0" || (text.starts_with(|c: char| matches!(c, '1'..='9')));
    if !canonical || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("`{text}` is not a {what}"));
    }
    match text.parse::<u64>() {
        Ok(value) if value <= max => Ok(value),
        _ => Err(format!("`{text}` is larger than {max}")),
    }
}

fn code(text: &str) -> Result<ErrorCode, String> {
    let digits = text
        .strip_prefix('E')
        .filter(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
        .ok_or_else(|| format!("`{text}` is not a code"))?;
    let value = digits
        .parse::<u16>()
        .map_err(|_| format!("`{text}` is larger than 65535"))?;
    let code = ErrorCode(value);
    if code.to_string() != text {
        return Err(format!("`{text}` is not written as {code}"));
    }
    Ok(code)
}

/// `FILENUM OFFSET..OFFSET [TEXT]`。
fn label(text: &str, files: &[FileId]) -> Result<(FileId, TextRange, String), String> {
    let (file, rest) = text
        .split_once(' ')
        .ok_or_else(|| format!("`{text}` is not a label"))?;
    let (range, message) = match rest.split_once(' ') {
        Some((range, message)) => (range, message),
        None => (rest, ""),
    };
    let file = number(file, u64::MAX, "file number")?;
    let file = usize::try_from(file)
        .ok()
        .filter(|n| (1..=files.len()).contains(n))
        .ok_or_else(|| format!("file {file} is not declared"))?;
    let (start, end) = range
        .split_once("..")
        .ok_or_else(|| format!("`{range}` is not a range"))?;
    let max = u64::from(u32::MAX);
    let start = u32::try_from(number(start, max, "offset")?).expect("checked");
    let end = u32::try_from(number(end, max, "offset")?).expect("checked");
    if start > end {
        return Err(format!("the range {start}..{end} is reversed"));
    }
    let range = TextRange::new(TextSize::from(start), TextSize::from(end));
    Ok((files[file - 1], range, decode(message, false)?.0))
}

fn content(line: &str) -> Option<&str> {
    keyword_text(line, "|")
}

fn parse_sample(lines: &mut Lines, name: &str) -> Result<Sample, String> {
    let mut files = SourceFiles::new();
    let mut ids = Vec::new();
    while let Some(path) = lines.peek().and_then(|line| keyword_text(line, "file")) {
        lines.take()?;
        let path = decode(path, false).map_err(|e| lines.error(&e))?.0;
        let mut text = String::new();
        while let Some(raw) = lines.peek().and_then(content) {
            lines.take()?;
            let last = lines.peek().and_then(content).is_none();
            let (decoded, mark) = decode(raw, last).map_err(|e| lines.error(&e))?;
            text.push_str(&decoded);
            if !mark {
                text.push('\n');
            }
        }
        if text.starts_with('\u{feff}') {
            return Err(lines.error("the file text starts with U+FEFF"));
        }
        ids.push(files.add(path, text));
    }
    let mut diagnostics = Vec::new();
    loop {
        let line = lines.take()?;
        let (error, head) = if let Some(head) = line.strip_prefix("error ") {
            (true, head)
        } else if let Some(head) = line.strip_prefix("warning ") {
            (false, head)
        } else if line == "expect" {
            break;
        } else {
            return Err(lines.error(&format!("`{line}` is not a diagnostic")));
        };
        let (code_text, message) = head.split_once(' ').unwrap_or((head, ""));
        let code = code(code_text).map_err(|e| lines.error(&e))?;
        let message = decode(message, false).map_err(|e| lines.error(&e))?.0;
        let primary = lines.take()?;
        let primary = primary
            .strip_prefix("primary ")
            .ok_or_else(|| lines.error("a diagnostic needs its primary label next"))?;
        let (file, range, text) = label(primary, &ids).map_err(|e| lines.error(&e))?;
        let primary = Label::new(file, range, text);
        let mut diagnostic = if error {
            Diagnostic::error(code, message, primary)
        } else {
            Diagnostic::warning(code, message, primary)
        };
        while let Some(rest) = lines.peek().and_then(|l| l.strip_prefix("secondary ")) {
            lines.take()?;
            let (file, range, text) = label(rest, &ids).map_err(|e| lines.error(&e))?;
            diagnostic = diagnostic.with_secondary(Label::new(file, range, text));
        }
        while let Some(rest) = lines.peek().and_then(|l| keyword_text(l, "note")) {
            lines.take()?;
            diagnostic = diagnostic.with_note(decode(rest, false).map_err(|e| lines.error(&e))?.0);
        }
        while let Some(rest) = lines.peek().and_then(|l| keyword_text(l, "help")) {
            lines.take()?;
            diagnostic = diagnostic.with_help(decode(rest, false).map_err(|e| lines.error(&e))?.0);
        }
        if let Some(title) = lines.peek().and_then(|l| keyword_text(l, "fix")) {
            lines.take()?;
            let title = decode(title, false).map_err(|e| lines.error(&e))?.0;
            let mut edits = Vec::new();
            while let Some(rest) = lines.peek().and_then(|l| l.strip_prefix("edit ")) {
                lines.take()?;
                let (file, range, replacement) = label(rest, &ids).map_err(|e| lines.error(&e))?;
                edits.push(TextEdit {
                    file,
                    range,
                    replacement,
                });
            }
            diagnostic = diagnostic.with_fix(title, edits);
        }
        diagnostics.push(diagnostic);
    }
    let mut expected = String::new();
    loop {
        let line = lines.take()?;
        if line == "end" {
            break;
        }
        let outline =
            content(line).ok_or_else(|| lines.error(&format!("`{line}` is not an output line")))?;
        expected.push_str(outline);
        expected.push('\n');
    }
    Ok(Sample {
        name: name.to_string(),
        files,
        diagnostics,
        expected,
    })
}

/// 見本のファイルを読む。どの誤りも、そこまでの見本を捨てて誤りにする (「表示の見本」のF-7)。
fn parse(text: &str) -> Result<Vec<Sample>, String> {
    let body = text
        .strip_suffix('\n')
        .ok_or_else(|| "the file does not end with LF".to_string())?;
    let lines: Vec<&str> = body.split('\n').collect();
    for (number, line) in lines.iter().enumerate() {
        if line.ends_with(' ') {
            return Err(format!("line {}: a trailing space", number + 1));
        }
        if let Some(c) = line.chars().find(|&c| replaced(c)) {
            return Err(format!(
                "line {}: the character U+{:04X}",
                number + 1,
                c as u32
            ));
        }
    }
    let mut lines = Lines { lines, next: 0 };
    let mut samples: Vec<Sample> = Vec::new();
    while let Some(line) = lines.peek() {
        lines.take()?;
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let name = line
            .strip_prefix("sample ")
            .filter(|n| {
                !n.is_empty()
                    && n.bytes()
                        .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_'))
            })
            .ok_or_else(|| lines.error(&format!("`{line}` does not start a sample")))?;
        if samples.iter().any(|s| s.name == name) {
            return Err(lines.error(&format!("the sample name `{name}` is used twice")));
        }
        samples.push(parse_sample(&mut lines, name)?);
    }
    Ok(samples)
}

#[test]
fn every_sample_renders_to_its_expected_text() {
    let samples = parse(SAMPLES).unwrap_or_else(|e| panic!("tests/diag/samples.txt: {e}"));
    let failures: Vec<String> = samples
        .iter()
        .filter_map(|sample| {
            let actual = render(&sample.diagnostics, &sample.files);
            (actual != sample.expected).then(|| {
                format!(
                    "{}\n  expected: {:?}\n  actual:   {:?}",
                    sample.name, sample.expected, actual
                )
            })
        })
        .collect();
    assert!(
        failures.is_empty(),
        "{} of {} samples differ:\n{}",
        failures.len(),
        samples.len(),
        failures.join("\n")
    );
}

#[test]
fn rendered_output_has_no_forbidden_characters() {
    let samples = parse(SAMPLES).unwrap_or_else(|e| panic!("tests/diag/samples.txt: {e}"));
    for sample in &samples {
        let actual = render(&sample.diagnostics, &sample.files);
        if let Some(c) = actual.chars().find(|&c| forbidden_in_output(c)) {
            panic!("{}: the output has U+{:04X}", sample.name, c as u32);
        }
        for line in actual.split('\n') {
            assert!(
                !line.ends_with(' '),
                "{}: the line {line:?} ends with a space",
                sample.name
            );
        }
    }
}

#[test]
fn the_reader_rejects_malformed_input() {
    // どの誤りの入力も、この正しい見本の1か所を変えたものである。正しい見本が通ることも確かめ、断る理由が
    // 狙った誤りのほかにないようにする。
    const VALID: &str = "\
sample a
file a.em
| x
error E0001 m
primary 1 0..1 p
fix t
edit 1 0..1 r
expect
| out
end
";
    let parsed = parse(VALID).expect("the valid sample parses");
    assert_eq!(parsed.len(), 1);
    let cases: &[(&str, &str, &str)] = &[
        (
            "an unknown keyword",
            "primary 1 0..1 p\n",
            "primary 1 0..1 p\nlabel 1 0..1\n",
        ),
        (
            "secondary before primary",
            "primary 1 0..1 p\n",
            "secondary 1 0..1 s\nprimary 1 0..1 p\n",
        ),
        ("a blank line inside a sample", "expect\n", "\nexpect\n"),
        ("a comment inside a sample", "expect\n", "# c\nexpect\n"),
        ("a missing end", "end\n", ""),
        ("a wrong escape", "| x\n", "| \\qx\n"),
        ("lowercase hex", "| x\n", "| \\u{a}x\n"),
        ("a surrogate", "| x\n", "| \\u{D800}x\n"),
        (
            "an unpaired backslash not on the last content line",
            "| x\n",
            "| x\\\n| y\n",
        ),
        ("a lone unpaired backslash", "| x\n", "| \\\n"),
        ("a non-canonical code", "error E0001 m", "error E001 m"),
        ("a code above 65535", "error E0001 m", "error E65536 m"),
        (
            "an offset above 4294967295",
            "primary 1 0..1 p",
            "primary 1 0..4294967296 p",
        ),
        ("a reversed label", "primary 1 0..1 p", "primary 1 5..3 p"),
        ("a reversed edit", "edit 1 0..1 r", "edit 1 5..3 r"),
        (
            "an undeclared file number",
            "primary 1 0..1 p",
            "primary 2 0..1 p",
        ),
        (
            "a file text starting with U+FEFF",
            "| x\n",
            "| \\u{FEFF}x\n",
        ),
        ("a trailing space", "| out\n", "| out \n"),
        ("a raw TAB", "| x\n", "| \tx\n"),
    ];
    for (what, from, to) in cases {
        assert!(
            VALID.contains(from),
            "{what}: `{from}` is not in the valid sample"
        );
        let input = VALID.replacen(from, to, 1);
        assert!(parse(&input).is_err(), "{what} is accepted:\n{input}");
    }
    assert!(
        parse(&format!("{VALID}\n{VALID}")).is_err(),
        "a sample name used twice is accepted"
    );
    let unterminated = VALID.strip_suffix('\n').expect("ends with LF");
    assert!(
        parse(unterminated).is_err(),
        "a file not ending with LF is accepted"
    );
}
