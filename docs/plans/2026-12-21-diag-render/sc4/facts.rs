//! sc4: writes every UI entry's diagnostics as one sample in the sample format (「表示の見本」 F-4, F-5), with the
//! rendering of the tree it is built in as the `expect` block. sc4.sh copies this file into scratch exports of two
//! trees as `crates/eml_cli/tests/sc4_facts.rs`; it is never committed. Loading follows `ui.rs` (`load`,
//! `check_fail`, `compile`): check-fail entries take `check()`, run and run-fail entries take `compile()`.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::fs;

use eml_cli::{FsProvider, Request, Session};
use eml_diagnostics::{Diagnostic, FileId, Label, Severity, SourceFiles, render};

use crate::common::marked_files;
use crate::ui::{Entry, classify, ui_root};

/// The characters the mapping M of 「表示」 D-6 replaces. The sample format must escape them (F-2).
fn mapped(c: char) -> bool {
    let cp = c as u32;
    cp <= 0x1F
        || cp == 0x7F
        || (0x80..=0x9F).contains(&cp)
        || matches!(
            cp,
            0x061C | 0x200E | 0x200F | 0x2028 | 0x2029 | 0x202A..=0x202E | 0x2066..=0x2069
        )
}

/// F-5: `\\`, `\t`, `\r`, `\u{H}` with uppercase hex; a final U+0020 is written `\u{20}` (F-2).
fn esc(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if mapped(c) => write!(out, "\\u{{{:X}}}", c as u32).unwrap(),
            c => out.push(c),
        }
    }
    if out.ends_with(' ') {
        out.pop();
        out.push_str("\\u{20}");
    }
    out
}

/// `[ " " , TEXT ]`: the keyword alone when the text is empty.
fn kw(keyword: &str, text: &str) -> String {
    if text.is_empty() {
        keyword.to_string()
    } else {
        format!("{keyword} {}", esc(text))
    }
}

fn label(keyword: &str, numbers: &HashMap<FileId, usize>, label: &Label) -> String {
    let head = format!(
        "{keyword} {} {}..{}",
        numbers[&label.file],
        u32::from(label.range.start()),
        u32::from(label.range.end())
    );
    kw(&head, &label.message)
}

fn sample(out: &mut String, relative: &str, diagnostics: &[Diagnostic], files: &SourceFiles) {
    let name: String = relative
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_lowercase() || c.is_ascii_digit() { c } else { '_' })
        .collect();
    // Files in the order of their first reference: primary, secondaries, then fix edits, diagnostic by diagnostic.
    let mut order: Vec<FileId> = Vec::new();
    for d in diagnostics {
        let edits = d.fix.iter().flat_map(|fix| fix.edits.iter().map(|edit| edit.file));
        for file in std::iter::once(d.primary.file)
            .chain(d.secondary.iter().map(|l| l.file))
            .chain(edits)
        {
            if !order.contains(&file) {
                order.push(file);
            }
        }
    }
    let numbers: HashMap<FileId, usize> =
        order.iter().enumerate().map(|(i, &file)| (file, i + 1)).collect();
    let mut lines = vec![String::new(), format!("# {relative}"), format!("sample {name}")];
    for &file in &order {
        lines.push(kw("file", files.path(file)));
        let text = files.text(file);
        if text.is_empty() {
            continue;
        }
        let mut parts: Vec<&str> = text.split('\n').collect();
        let last = parts.pop().unwrap();
        lines.extend(parts.iter().map(|part| kw("|", part)));
        if !last.is_empty() {
            lines.push(format!("| {}\\", esc(last)));
        }
    }
    for d in diagnostics {
        let severity = match d.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        lines.push(kw(&format!("{severity} {}", d.code), &d.message));
        lines.push(label("primary", &numbers, &d.primary));
        lines.extend(d.secondary.iter().map(|l| label("secondary", &numbers, l)));
        lines.extend(d.notes.iter().map(|note| kw("note", note)));
        lines.extend(d.help.iter().map(|help| kw("help", help)));
        if let Some(fix) = &d.fix {
            lines.push(kw("fix", &fix.title));
            for edit in &fix.edits {
                let head = format!(
                    "edit {} {}..{}",
                    numbers[&edit.file],
                    u32::from(edit.range.start()),
                    u32::from(edit.range.end())
                );
                lines.push(kw(&head, &edit.replacement));
            }
        }
    }
    lines.push("expect".to_string());
    // The rendering is written raw, as F-6's outlines; a final line without LF is written as if it had one.
    let rendered = render(diagnostics, files);
    let mut rows: Vec<&str> = rendered.split('\n').collect();
    if rows.last() == Some(&"") {
        rows.pop();
    }
    lines.extend(
        rows.iter()
            .map(|row| if row.is_empty() { "|".to_string() } else { format!("| {row}") }),
    );
    lines.push("end".to_string());
    for line in lines {
        out.push_str(&line);
        out.push('\n');
    }
}

#[test]
#[ignore = "run only by the sc4 check of the diag-render plan"]
fn dump() {
    let target = std::env::var("SC4_OUT").expect("SC4_OUT names the output file");
    let root = ui_root();
    let mut entries = Vec::new();
    for (top, run_entry) in [("check-fail", false), ("run", true), ("run-fail", true)] {
        let dir = root.join(top);
        for (path, _) in marked_files(&dir, &dir, "em", run_entry) {
            if let Entry::Test(_) = classify(&path, top) {
                let relative = path
                    .strip_prefix(&root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                entries.push((relative, top, path));
            }
        }
    }
    entries.sort();
    let mut names = HashSet::new();
    let mut out = String::from("# sc4 facts: one sample per UI entry\n");
    for (relative, top, path) in &entries {
        let session = Session::load(
            &Request::file(relative, &fs::read_to_string(path).unwrap()),
            &FsProvider::new(path.parent().unwrap()),
        );
        let diagnostics = if *top == "check-fail" {
            session.check().diagnostics
        } else {
            session.compile().diagnostics
        };
        let before = out.len();
        sample(&mut out, relative, &diagnostics, session.files());
        let name = out[before..].lines().nth(2).unwrap().to_string();
        assert!(names.insert(name.clone()), "duplicate {name}");
    }
    fs::write(&target, out).unwrap();
    eprintln!("sc4 facts: {} entries", entries.len());
}
