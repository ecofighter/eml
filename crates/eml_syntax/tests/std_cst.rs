//! 標準ライブラリのどのファイルもCSTのdumpの形で書けること(docs/implementation/testing.mdの「CSTのdump」)。

use std::fs;
use std::path::{Path, PathBuf};

use eml_extern::text::unquote;
use eml_syntax::debug_tree;
use eml_test_support::parse;

fn em_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            em_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "em") {
            out.push(path);
        }
    }
}

/// 1行を(深さ、種類、始まり、終わり、トークンの文)に分ける。形が違えば`None`。
fn split(line: &str) -> Option<(usize, &str, u32, u32, Option<String>)> {
    let body = line.trim_start_matches(' ');
    let indent = line.len() - body.len();
    if !indent.is_multiple_of(2) {
        return None;
    }
    let (kind, rest) = body.split_once('@')?;
    if kind.is_empty()
        || !kind
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
    {
        return None;
    }
    let (range, text) = match rest.split_once(' ') {
        Some((range, quoted)) => {
            let (text, used) = unquote(quoted)?;
            if used != quoted.len() {
                return None;
            }
            (range, Some(text))
        }
        None => (rest, None),
    };
    let (start, end) = range.split_once("..")?;
    Some((
        indent / 2,
        kind,
        start.parse().ok()?,
        end.parse().ok()?,
        text,
    ))
}

#[test]
fn every_std_file_dumps() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    em_files(&root.join("core"), &mut files);
    em_files(&root.join("std"), &mut files);
    files.sort();
    assert!(files.len() > 10, "{files:?}");
    for path in &files {
        let text = fs::read_to_string(path).unwrap();
        let parsed = parse(&text);
        assert!(parsed.diagnostics.is_empty(), "{}", path.display());
        let dump = debug_tree(&parsed.parse.syntax());
        assert!(dump.ends_with('\n'), "{}", path.display());
        // トークンの文を順につなぐとファイルに戻り、ずれはそれまでの文のバイトの長さに等しい
        let mut joined = String::new();
        let mut depth = 0;
        for (index, line) in dump.lines().enumerate() {
            assert!(
                !line.chars().any(char::is_control),
                "{}: line {}: {line}",
                path.display(),
                index + 1
            );
            let (at, _kind, start, end, token) = split(line)
                .unwrap_or_else(|| panic!("{}: line {}: {line}", path.display(), index + 1));
            assert!(
                index == 0 && at == 0 || at >= 1 && at <= depth + 1,
                "{line}"
            );
            assert_eq!(start as usize, joined.len(), "{}: {line}", path.display());
            match token {
                Some(token) => {
                    joined.push_str(&token);
                    assert_eq!(end as usize, joined.len(), "{}: {line}", path.display());
                    depth = at - 1;
                }
                None => depth = at,
            }
        }
        assert_eq!(
            joined,
            text.trim_start_matches('\u{feff}'),
            "{}",
            path.display()
        );
    }
}
