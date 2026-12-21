//! コメントと文書が`docs/`の節を`…の「見出し」`の形で引いたとき、その見出しが行き先のファイルにあることと、
//! 文書のリンクの行き先があることと、`docs/reports/`の見出しを引いていないことと、文書の「用語」が借りる行が
//! 持ち主の行と等しいことと、仕様のどの文書も文書の地図と同じ群を書くことを確かめる。節を移したときに引用だけが
//! 古いまま残るのを防ぎ、持ち主が用語を直したときに借りた行だけが古いまま残るのを防ぎ、群の文と地図が食い違わない
//! ようにするため (docs/implementation/testing.md の「文書の引用の検査」)。

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

/// 引用を探すファイル。`docs/plans`は作業中の計画で、まだない節を引くので除く。`docs/reports`は書いた時点のまま
/// 残す調査で、後から直さないので除く。`tests/citations`は自己テストのための壊れた引用の見本なので除く。
/// `bench/`は`.em`のほか、計測のスクリプト (`.py`、`.sh`) のコメントも引ける。
fn sources(root: &Path) -> Vec<PathBuf> {
    let mut files = [
        "CLAUDE.md",
        "README.md",
        "flake.nix",
        "rust-toolchain.toml",
        ".config/nextest.toml",
        ".github/workflows/ci.yml",
    ]
    .map(|file| root.join(file))
    .into_iter()
    .filter(|file| file.is_file())
    .collect::<Vec<_>>();
    let mut dirs = vec![
        root.join("bench"),
        root.join("core"),
        root.join("crates"),
        root.join("docs"),
        root.join("nix"),
        root.join("std"),
        root.join("tests"),
    ];
    while let Some(dir) = dirs.pop() {
        if dir.ends_with("docs/plans")
            || dir.ends_with("docs/reports")
            || dir.ends_with("crates/eml_cli/tests/citations")
            || dir.ends_with("target")
            || !dir.is_dir()
        {
            continue;
        }
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else if matches!(
                path.extension().and_then(|ext| ext.to_str()),
                Some("rs" | "em" | "md" | "py" | "sh" | "nix")
            ) {
                files.push(path);
            }
        }
    }
    files
}

fn is_markdown(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "md")
}

/// 空白を除いてつないだ本文と、そのバイトごとにコード片かコードブロックの中かの印。
struct Flat {
    text: String,
    code: Vec<bool>,
}

/// 行の折り返しと字下げをまたいで引用を読めるよう、行頭のコメントの記号を除き、空白をすべて除いてつなぐ。
/// 日本語の文は折り返しで空白が入ったり消えたりするので、見出しとの照合も空白を除いて行う。
/// 素の形と鎖はコード片とコードブロックの中では読まないので、その位置に印を付ける。コードブロックの柵は、Markdownの
/// 行とコメントの行でだけ数える。コードの行の柵は文字列の中身だからである。
fn flatten(path: &Path, text: &str) -> Flat {
    let markdown = is_markdown(path);
    let mut flat = Flat {
        text: String::with_capacity(text.len()),
        code: Vec::with_capacity(text.len()),
    };
    let mut fenced = false;
    for line in text.lines() {
        let line = line.trim_start();
        let (line, prose) = if markdown {
            (line, true)
        } else {
            ["///", "//!", "//", "--", "#"]
                .iter()
                .find_map(|marker| line.strip_prefix(marker))
                .map_or((line, false), |rest| (rest, true))
        };
        let fence = prose && line.trim_start().starts_with("```");
        if fence {
            fenced = !fenced;
        }
        let spans = code_spans(line);
        // 文字ごとに足すより、空白で区切った断片ごとに足すほうが速い。
        for word in line.split_whitespace() {
            let start = word.as_ptr() as usize - line.as_ptr() as usize;
            flat.text.push_str(word);
            flat.code
                .extend((start..start + word.len()).map(|at| fence || fenced || spans[at]));
        }
    }
    flat
}

/// 行の中のコード片の位置。コード片は同じ長さのバッククォートの並びで閉じる。閉じないコード片の後ろは、読み方が
/// 決まらないので本文として読む。
fn code_spans(line: &str) -> Vec<bool> {
    let mut code = vec![false; line.len()];
    let mut from = 0;
    while let Some(start) = line[from..].find('`').map(|at| from + at) {
        let run = line[start..].bytes().take_while(|&b| b == b'`').count();
        let fence = &line[start..start + run];
        let Some(end) = line[start + run..].find(fence) else {
            break;
        };
        let end = start + run + end + run;
        code[start..end].fill(true);
        from = end;
    }
    code
}

fn without_whitespace(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

fn headings(path: &Path) -> HashSet<String> {
    fs::read_to_string(path)
        .map(|text| {
            text.lines()
                .filter(|line| line.starts_with('#'))
                .map(|line| without_whitespace(line.trim_start_matches('#')))
                .collect()
        })
        .unwrap_or_default()
}

struct Citation {
    target: PathBuf,
    heading: String,
}

/// 素の形のファイル名を探すディレクトリ。この順に探し、最初に見つかったファイルを行き先にする。
const BARE_DIRS: [&str; 3] = ["docs/spec", "docs/implementation", "docs/future"];

/// `docs/…/x.md の「見出し」` (根からのパス)、`[名前](相対パス) の「見出し」`と、素の形`x.md の「見出し」`を拾う。
/// 素の形の`x.md`はパスの区切りを含まない名前で、`BARE_DIRS`のどれかにある文書を指すときだけ引用である。
/// 引用の後に`と`か`、`でつないだ「…」と、すぐ後に並べた「…」は、同じ文書の見出しの鎖として読む。
/// `の「…」`でつないだものは、節の中の項目の引用なので読まない。素の形と鎖は、コード片とコードブロックの中では
/// 読まない。パスのない`上の「…」`は同じファイルの中の参照なので、ここでは見ない。
fn citations(file: &Path, root: &Path, flat: &Flat) -> Vec<Citation> {
    const OPEN: &str = "の「";
    let text = flat.text.as_str();
    let mut found = Vec::new();
    for (at, _) in text.match_indices(OPEN) {
        let before = &text[..at];
        let after = &text[at + OPEN.len()..];
        let Some(end) = after.find('」') else {
            continue;
        };
        let target = if let Some(link) = before.strip_suffix(')') {
            let Some(open) = link.rfind("](") else {
                continue;
            };
            let path = &link[open + 2..];
            if !path.ends_with(".md") {
                continue;
            }
            file.parent().unwrap().join(path)
        } else if before.ends_with(".md") {
            let start = before
                .char_indices()
                .rev()
                .find(|&(_, c)| !(c.is_ascii_alphanumeric() || "_./-".contains(c)))
                .map_or(0, |(i, c)| i + c.len_utf8());
            let path = &before[start..];
            if path.starts_with("docs/") {
                root.join(path)
            } else if path.len() > ".md".len() && !path.contains('/') && !flat.code[at - 1] {
                let Some(target) = BARE_DIRS
                    .iter()
                    .map(|dir| root.join(dir).join(path))
                    .find(|target| target.is_file())
                else {
                    continue;
                };
                target
            } else {
                continue;
            }
        } else {
            continue;
        };
        let target = target.canonicalize().unwrap_or(target);
        found.push(Citation {
            target: target.clone(),
            heading: after[..end].to_string(),
        });
        // 鎖: 「X」と「Y」、「Z」「W」のYとZとWも、同じ文書の見出しである (docs/README.md の「文書の扱い」)。
        let mut next = at + OPEN.len() + end + "」".len();
        while let Some(rest) = ["と「", "、「", "「"]
            .iter()
            .find_map(|joint| text[next..].strip_prefix(joint))
        {
            if flat.code[next] {
                break;
            }
            let Some(end) = rest.find('」') else {
                break;
            };
            found.push(Citation {
                target: target.clone(),
                heading: rest[..end].to_string(),
            });
            next = text.len() - rest.len() + end + "」".len();
        }
    }
    found
}

/// `root`からの`path`。報告の文言をOSによらず1つにするため、Windowsでも区切りを`/`で書く。
fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// 根`root`の下の引用のうち、行き先に見出しがないもの。
fn broken_citations(root: &Path) -> Vec<String> {
    let mut broken = Vec::new();
    // 引用は同じ文書に集まるので、行き先を引用ごとに読み直すと 1 秒を超える。行き先ごとに一度だけ読む
    // (docs/implementation/testing.md の「性能のテスト」)。
    let mut cache = HashMap::new();
    for file in sources(root) {
        let text = fs::read_to_string(&file).unwrap();
        for citation in citations(&file, root, &flatten(&file, &text)) {
            let found = cache
                .entry(citation.target.clone())
                .or_insert_with(|| headings(&citation.target));
            if !found.contains(&citation.heading) {
                broken.push(format!(
                    "{}: {} の「{}」",
                    relative(root, &file),
                    relative(root, &citation.target),
                    citation.heading
                ));
            }
        }
    }
    broken.sort();
    broken
}

#[test]
fn every_cited_heading_exists() {
    let broken = broken_citations(&repo_root());
    assert!(
        broken.is_empty(),
        "見出しのない引用:\n{}",
        broken.join("\n")
    );
}

// 見本の中の引く文書と引かれる文書。期待する報告をパスと「…」を並べて書くと、それ自体が引用として読まれるので分ける。
const CITING: &str = "docs/spec/citing.md";
const CITED: &str = "docs/spec/cited.md";

/// 自己テストの見本の根。見本は壊れた引用を含むので、`sources`は本物の走査でこのディレクトリを除く。
fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/citations")
        .join(name)
        .canonicalize()
        .unwrap()
}

#[test]
fn a_bare_citation_of_a_missing_heading_is_reported() {
    // `docs/reports`の素の形の引用は、見出しがなくても報告しない。
    assert_eq!(
        broken_citations(&fixture("bare")),
        [format!("{CITING}: {CITED} の「ない節」")]
    );
}

#[test]
fn a_chained_citation_of_a_missing_heading_is_reported() {
    assert_eq!(
        broken_citations(&fixture("chain")),
        [
            format!("{CITING}: {CITED} の「ない節」"),
            format!("{CITING}: {CITED} の「もうひとつのない節」"),
            format!("{CITING}: {CITED} の「並べたない節」"),
        ]
    );
}

/// 「用語」の節の項目の行の種類。
enum Kind {
    /// その文書が定める用語の行。
    Defined,
    /// 持ち主の文書から借りる用語の行。
    Borrowed(PathBuf),
    /// リンクを持つのに、借りる用語の行の形で終わらない行。定める行として読むと、同じ用語を2つの文書が定めても
    /// 見つからないので、誤りにする。
    Broken,
}

/// 「用語」の節の項目の1行。借りる用語の行は、後ろのリンクを除いた行を持つ。
struct Term {
    line: String,
    kind: Kind,
}

impl Term {
    /// `- 用語: 定義`の用語の部分。
    fn name(&self) -> &str {
        self.line["- ".len()..].split(": ").next().unwrap().trim()
    }
}

/// 文書の「用語」の節の項目の行。行の末尾の`([名前](相対パス))`は持ち主へのリンクで、それで終わる行が借りる
/// 用語の行である。定める用語の行はリンクを持たない (docs/README.md の「文書の扱い」)。
fn terms(path: &Path, text: &str) -> Vec<Term> {
    let mut found = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        if line.starts_with('#') {
            inside = line.trim_start_matches('#').trim() == "用語";
            continue;
        }
        if !inside || !line.starts_with("- ") {
            continue;
        }
        let link = line.strip_suffix("))").and_then(|rest| {
            let open = rest.rfind("](")?;
            let start = rest[..open].rfind("([")?;
            Some((start, &rest[open + 2..]))
        });
        found.push(match link {
            Some((start, target)) => {
                let owner = path.parent().unwrap().join(target);
                Term {
                    line: line[..start].to_string(),
                    kind: Kind::Borrowed(owner.canonicalize().unwrap_or(owner)),
                }
            }
            None => Term {
                line: line.to_string(),
                kind: if line.contains("](") {
                    Kind::Broken
                } else {
                    Kind::Defined
                },
            },
        });
    }
    found
}

/// 根`root`の下の文書の「用語」の誤り。空白を除くと持ち主の定める用語の行のどれとも等しくない借りる用語の行、
/// 借りる用語の行の形で終わらないリンクを持つ行、2つ以上の文書が定める用語である。
fn differing_terms(root: &Path) -> Vec<String> {
    let mut differing = Vec::new();
    let mut owners: HashMap<PathBuf, HashSet<String>> = HashMap::new();
    let mut definers: HashMap<String, Vec<String>> = HashMap::new();
    for file in sources(root).into_iter().filter(|file| is_markdown(file)) {
        let text = fs::read_to_string(&file).unwrap();
        for term in terms(&file, &text) {
            match &term.kind {
                Kind::Defined => definers
                    .entry(term.name().to_string())
                    .or_default()
                    .push(relative(root, &file)),
                Kind::Broken => differing.push(format!(
                    "{}: 用語の行「{}」が持ち主へのリンクで終わらない",
                    relative(root, &file),
                    term.name()
                )),
                Kind::Borrowed(owner) => {
                    let defined = owners.entry(owner.clone()).or_insert_with(|| {
                        let text = fs::read_to_string(owner).unwrap_or_default();
                        terms(owner, &text)
                            .into_iter()
                            .filter(|term| matches!(term.kind, Kind::Defined))
                            .map(|term| without_whitespace(&term.line))
                            .collect()
                    });
                    if !defined.contains(&without_whitespace(&term.line)) {
                        differing.push(format!(
                            "{}: {} の用語「{}」",
                            relative(root, &file),
                            relative(root, owner),
                            term.name()
                        ));
                    }
                }
            }
        }
    }
    for (name, mut files) in definers {
        if files.len() > 1 {
            files.sort();
            differing.push(format!(
                "用語「{name}」を定める文書が2つ以上ある: {}",
                files.join(", ")
            ));
        }
    }
    differing.sort();
    differing
}

#[test]
fn every_borrowed_term_equals_its_owner() {
    let differing = differing_terms(&repo_root());
    assert!(
        differing.is_empty(),
        "持ち主の行と違う借りる用語の行:\n{}",
        differing.join("\n")
    );
}

#[test]
fn a_borrowed_term_that_differs_is_reported() {
    // 空白だけが違う行と、「用語」の節の外の行は報告しない。
    assert_eq!(
        differing_terms(&fixture("term")),
        [
            format!("{CITING}: {CITED} の用語「物体」"),
            format!("{CITING}: {CITED} の用語「項」"),
            format!("{CITING}: 用語の行「項目」が持ち主へのリンクで終わらない"),
            format!("用語「語」を定める文書が2つ以上ある: {CITED}, {CITING}"),
        ]
    );
}

/// `docs/reports/` は書いた時点のまま残す調査なので、規則の出典として見出しを引かない
/// (docs/README.md の「文書の扱い」)。
#[test]
fn no_citation_points_into_reports() {
    let root = repo_root();
    // 引用の行き先は canonicalize してあるので、比べる側もそろえる。
    let reports = root.join("docs/reports").canonicalize().unwrap();
    let mut cited = Vec::new();
    for file in sources(&root) {
        let text = fs::read_to_string(&file).unwrap();
        for citation in citations(&file, &root, &flatten(&file, &text)) {
            if citation.target.starts_with(&reports) {
                cited.push(format!(
                    "{}: {} の「{}」",
                    relative(&root, &file),
                    relative(&root, &citation.target),
                    citation.heading
                ));
            }
        }
    }
    assert!(
        cited.is_empty(),
        "docs/reports への見出しつきの引用:\n{}",
        cited.join("\n")
    );
}

/// コード片とコードブロックを除いた本文。Core IRのテキスト (`prim evv_mask[State*2](w.1)`) のように、コードの
/// 中の`](`はリンクでないためである。コード片は同じ長さのバッククォートの並びで閉じる。
///
/// 閉じないコードブロックは残りをすべてコードとして読み、閉じないコード片は行の残りの読み方が決まらない。どちらも
/// リンクを知らないうちに見落とすので、誤りにする。Markdown ではコード片が行をまたげるが、文書ではコード片を行の中で
/// 閉じることにし、行をまたぐものも閉じないコード片として扱う。
fn without_code(text: &str) -> Result<String, String> {
    let mut prose = String::new();
    let mut fenced = None;
    for (number, line) in (1..).zip(text.lines()) {
        if line.trim_start().starts_with("```") {
            fenced = match fenced {
                Some(_) => None,
                None => Some(number),
            };
        } else if fenced.is_none() {
            let mut rest = line;
            while let Some(start) = rest.find('`') {
                prose.push_str(&rest[..start]);
                let run = rest[start..].chars().take_while(|&c| c == '`').count();
                let (fence, after) = rest[start..].split_at(run);
                let Some(end) = after.find(fence) else {
                    return Err(format!(
                        "line {number}: a code span is not closed on its line"
                    ));
                };
                rest = &after[end + run..];
            }
            prose.push_str(rest);
        }
        prose.push('\n');
    }
    match fenced {
        Some(number) => Err(format!("line {number}: a code block is not closed")),
        None => Ok(prose),
    }
}

/// 文書の中のリンク `](相対パス)` の行き先があることを確かめる。節を別のファイルへ移したとき、移した文の相対リンクの
/// 深さが変わるため。
#[test]
fn every_linked_document_exists() {
    let root = repo_root();
    let mut broken = Vec::new();
    for file in sources(&root).into_iter().filter(|file| is_markdown(file)) {
        let text = match without_code(&fs::read_to_string(&file).unwrap()) {
            Ok(text) => text,
            Err(error) => {
                broken.push(format!("{}: {error}", relative(&root, &file)));
                continue;
            }
        };
        for (at, _) in text.match_indices("](") {
            let rest = &text[at + 2..];
            let Some(end) = rest.find(')') else {
                continue;
            };
            let link = rest[..end].split('#').next().unwrap();
            if link.is_empty() || link.contains("://") {
                continue;
            }
            if !file.parent().unwrap().join(link).exists() {
                broken.push(format!("{}: {}", relative(&root, &file), link));
            }
        }
    }
    assert!(
        broken.is_empty(),
        "行き先のないリンクと、閉じないコード:\n{}",
        broken.join("\n")
    );
}

#[test]
fn unclosed_code_is_an_error() {
    assert_eq!(
        without_code("a\n```\nb](c)\n"),
        Err("line 2: a code block is not closed".to_string())
    );
    assert_eq!(
        without_code("a `b\nc` [d](e)\n"),
        Err("line 1: a code span is not closed on its line".to_string())
    );
    assert_eq!(
        without_code("a ``b ` c`` [d](e)\n```\nf](g)\n```\n"),
        Ok("a  [d](e)\n\n\n\n".to_string())
    );
}

/// 仕様の4つの群 (docs/README.md の「文書の扱い」)。
const GROUPS: [&str; 4] = ["言語", "unsafe", "internal", "ツールチェーン"];

/// 仕様の文書が自分で書く群。3行目の`位置づけ:`の行で、最初の文 (規範か説明) の次の文が`<群>の群`で始まるとき、
/// その群である。3行目に限るのは、本文に引いた`位置づけ:`の行を群の文と読まないためである。
fn stated_group(text: &str) -> Option<&'static str> {
    let line = text.lines().nth(2)?.strip_prefix("位置づけ:")?;
    let (_, rest) = line.split_once('。')?;
    GROUPS
        .into_iter()
        .find(|group| rest.trim_start().starts_with(&format!("{group}の群")))
}

/// 「文書の地図」の表の、`spec/`の文書ごとの群と、表の誤り。`**<群>の群**`の行から次の太字の行までの
/// `[spec/x.md](spec/x.md)`の行が、その群の文書である。4つの群の行はどれもなければならない。群の中の文書の順は
/// 確かめない。順は読みやすさのためのもので、規則ではないからである。
fn listed_groups(readme: &str) -> (HashMap<String, &'static str>, Vec<String>) {
    let mut listed = HashMap::new();
    let mut errors = Vec::new();
    let mut group = None;
    let mut seen = HashSet::new();
    let section = readme
        .split("\n## ")
        .find(|section| section.starts_with("文書の地図"))
        .unwrap_or_default();
    for line in section.lines().filter(|line| line.starts_with('|')) {
        let cell = line.split('|').nth(1).unwrap_or_default().trim();
        if let Some(bold) = cell
            .strip_prefix("**")
            .and_then(|cell| cell.strip_suffix("**"))
        {
            // 群でない太字の行 (`**implementation/**`など) は、群の文書の並びを終える。
            group = bold.strip_suffix("の群").and_then(|name| {
                let known = GROUPS.into_iter().find(|group| *group == name);
                match known {
                    Some(known) => {
                        seen.insert(known);
                    }
                    None => errors.push(format!("docs/README.md: 知らない群の行 {name}")),
                }
                known
            });
            continue;
        }
        let Some(name) = cell
            .strip_prefix("[spec/")
            .and_then(|rest| rest.split_once(']'))
            .map(|(name, _)| name)
        else {
            continue;
        };
        match group {
            Some(group) => {
                if listed.insert(name.to_string(), group).is_some() {
                    errors.push(format!("docs/README.md: spec/{name} が2回ある"));
                }
            }
            None => errors.push(format!("docs/README.md: spec/{name} が群の行の下にない")),
        }
    }
    for group in GROUPS.into_iter().filter(|group| !seen.contains(group)) {
        errors.push(format!("docs/README.md: 群の行 {group} がない"));
    }
    (listed, errors)
}

/// 根`root`の下の仕様の文書のうち、群の文がないものと、「文書の地図」の群と違うもの。地図にあってファイルのない行も
/// 誤りにする。
fn group_mismatches(root: &Path) -> Vec<String> {
    let readme = fs::read_to_string(root.join("docs/README.md")).unwrap();
    let (listed, mut mismatches) = listed_groups(&readme);
    let mut files = HashSet::new();
    for entry in fs::read_dir(root.join("docs/spec")).unwrap() {
        let path = entry.unwrap().path();
        if !is_markdown(&path) {
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        files.insert(name.clone());
        let stated = stated_group(&fs::read_to_string(&path).unwrap());
        match (stated, listed.get(&name)) {
            (None, _) => mismatches.push(format!(
                "docs/spec/{name}: 3行目の位置づけの行に群の文がない"
            )),
            (Some(_), None) => {
                mismatches.push(format!("docs/spec/{name}: 文書の地図の群の行の下にない"))
            }
            (Some(stated), Some(&listed)) if stated != listed => mismatches.push(format!(
                "docs/spec/{name}: 群は{stated}だが、文書の地図では{listed}"
            )),
            _ => {}
        }
    }
    for name in listed.keys().filter(|name| !files.contains(*name)) {
        mismatches.push(format!("docs/README.md: spec/{name} のファイルがない"));
    }
    mismatches.sort();
    mismatches
}

/// 仕様のどの文書も自分の群を1文で書き、それが「文書の地図」の群と同じである。群の名前が古いまま残るのを防ぐため
/// (docs/implementation/testing.md の「文書の引用の検査」)。
#[test]
fn every_spec_file_states_its_group() {
    let mismatches = group_mismatches(&repo_root());
    assert!(
        mismatches.is_empty(),
        "群の文の誤り:\n{}",
        mismatches.join("\n")
    );
}

#[test]
fn a_missing_or_differing_group_is_reported() {
    assert_eq!(
        group_mismatches(&fixture("group")),
        [
            "docs/README.md: spec/g.md が群の行の下にない",
            "docs/README.md: spec/h.md のファイルがない",
            "docs/README.md: 知らない群の行 台所",
            "docs/README.md: 群の行 internal がない",
            "docs/README.md: 群の行 unsafe がない",
            "docs/spec/b.md: 3行目の位置づけの行に群の文がない",
            "docs/spec/c.md: 群はinternalだが、文書の地図ではツールチェーン",
            "docs/spec/d.md: 文書の地図の群の行の下にない",
            "docs/spec/f.md: 3行目の位置づけの行に群の文がない",
            "docs/spec/g.md: 文書の地図の群の行の下にない",
            "docs/spec/i.md: 3行目の位置づけの行に群の文がない",
        ]
    );
}
