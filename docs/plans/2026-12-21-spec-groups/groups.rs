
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
        if let Some(bold) = cell.strip_prefix("**").and_then(|cell| cell.strip_suffix("**")) {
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
            (None, _) => mismatches.push(format!("docs/spec/{name}: 3行目の位置づけの行に群の文がない")),
            (Some(_), None) => mismatches.push(format!("docs/spec/{name}: 文書の地図の群の行の下にない")),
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
