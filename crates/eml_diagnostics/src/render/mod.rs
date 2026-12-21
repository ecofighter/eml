//! 診断の列を文字列にする。規則はdocs/implementation/diagnostics.mdの「表示」にあり、emlで書く表示も同じ規則で同じ
//! バイト列を出す。そのため、このモジュールは移しやすい形にとどめる。
//!
//! - 文字は、表`width.txt`とコードポイントをはっきり比べることでだけ扱う。`char::is_*`、`str::trim*`、`str::lines`は
//!   使わない。結果がRustの持つUnicodeの版か行の決まりに依るためである。
//! - `HashMap`と`HashSet`、traitオブジェクト、`format!`の幅と埋めの指定を使わない。行の番号は、埋めを明示した補助の
//!   関数で右に寄せる。
//! - `text-size`のほかに依存を持たない。
//! - 大域の変数も遅延して作る大域の値も持たない。表は呼び出しごとに読み、呼び出しの間に状態を持たない。

mod layout;
mod width;

use crate::{Diagnostic, Severity, SourceFiles};
use layout::Section;
use width::{Widths, push_mapped};

/// 並べ替えない。CLIが渡す順は`sort_diagnostics`が決める (docs/spec/diagnostics.mdの「診断の順」)。
pub fn render(diagnostics: &[Diagnostic], files: &SourceFiles) -> String {
    let mut out = String::new();
    if diagnostics.is_empty() {
        return out;
    }
    let widths = Widths::new();
    for (i, diagnostic) in diagnostics.iter().enumerate() {
        // 塊の間に空の行を1つ置く (「表示」のR-12)
        if i > 0 {
            out.push('\n');
        }
        for line in diagnostic_lines(diagnostic, files, &widths) {
            push_line(&mut out, &line);
        }
    }
    out
}

/// 終わりのU+0020を除いて、LFを付けて足す (「表示」のR-11)。
fn push_line(out: &mut String, line: &str) {
    let mut end = line.len();
    while end > 0 && line.as_bytes()[end - 1] == b' ' {
        end -= 1;
    }
    out.push_str(&line[..end]);
    out.push('\n');
}

/// 1つの診断の行を、出す順に並べる (「表示」のR-7、「表示」のR-8、「表示」のR-9)。
fn diagnostic_lines(diagnostic: &Diagnostic, files: &SourceFiles, widths: &Widths) -> Vec<String> {
    let sections = layout::plan(diagnostic, files, widths);
    let widest = sections
        .iter()
        .flat_map(|section| section.lines.iter().map(|shown| shown.number))
        .max()
        .unwrap_or(1);
    let width = decimal(widest).len();
    let gutter = spaces(width + 1);

    let mut lines = Vec::new();
    let mut head = String::from(match diagnostic.severity {
        Severity::Error => "error[",
        Severity::Warning => "warning[",
    });
    head.push('E');
    head.push_str(&padded(decimal(usize::from(diagnostic.code.0)), 4, '0'));
    head.push_str("]: ");
    push_mapped(&mut head, &diagnostic.message);
    lines.push(head);

    for (i, section) in sections.iter().enumerate() {
        section_lines(&mut lines, i, section, files, width, &gutter);
    }

    if !diagnostic.notes.is_empty() || !diagnostic.help.is_empty() {
        lines.push(format!("{gutter}|"));
        for (kind, texts) in [("note", &diagnostic.notes), ("help", &diagnostic.help)] {
            for text in texts {
                let mut line = format!("{gutter}= {kind}: ");
                push_mapped(&mut line, text);
                lines.push(line);
            }
        }
    }
    lines
}

/// i番目の区画の行 (「表示」のR-8)。
fn section_lines(
    lines: &mut Vec<String>,
    i: usize,
    section: &Section,
    files: &SourceFiles,
    width: usize,
    gutter: &str,
) {
    if i > 0 {
        lines.push(format!("{gutter}|"));
    }
    let mut location = spaces(width);
    location.push_str(if i == 0 { "--> " } else { "::: " });
    push_mapped(&mut location, files.path(section.file));
    location.push(':');
    location.push_str(&decimal(section.location.line as usize));
    location.push(':');
    location.push_str(&decimal(section.location.column as usize));
    lines.push(location);
    lines.push(format!("{gutter}|"));

    let text = files.text(section.file);
    let mut previous = None;
    for shown in &section.lines {
        // 1行の間は計画が印のない行として持つので、ここで飛ぶのは2行より大きな間である
        if previous.is_some_and(|previous| shown.number > previous + 1) {
            lines.push("...".to_string());
        }
        let mut line = padded(decimal(shown.number), width, ' ');
        line.push_str(" | ");
        push_mapped(&mut line, &text[shown.text_range.clone()]);
        lines.push(line);
        for mark in &shown.marks {
            let mut line = format!("{gutter}| ");
            line.push_str(&spaces(mark.from));
            for _ in 0..mark.count {
                line.push(char::from(mark.glyph));
            }
            if let Some(text) = mark.text {
                line.push(' ');
                push_mapped(&mut line, text);
            }
            lines.push(line);
        }
        previous = Some(shown.number);
    }
}

/// 0で埋めない10進。
fn decimal(n: usize) -> String {
    n.to_string()
}

/// `digits`の左を`fill`で埋めて、少なくとも`width`文字にする。
fn padded(digits: String, width: usize, fill: char) -> String {
    let mut out = String::new();
    for _ in digits.len()..width {
        out.push(fill);
    }
    out.push_str(&digits);
    out
}

fn spaces(n: usize) -> String {
    " ".repeat(n)
}
