//! 読み込みの`App`と`Image`の表を作る所の走査のテスト (docs/spec/native.mdの「`Image`」)。表の行を作るのは`eml_native`の
//! `image.rs`の書く関数だけで、debugビルドのJITのホストは`eml_jit`の`walk.rs`で読み戻して比べる。ほかのファイルが行を
//! 作れば、書く側と読み戻す側の比べを通らない行ができる。
use std::collections::HashMap;
use std::path::Path;

/// 行の型。`image.rs`が書き、`walk.rs`が読む。
const ROWS: [&str; 11] = [
    "App", "Image", "Doors", "DoorRow", "FnRow", "SiteRow", "DatumRow", "MaskRow", "PapRow",
    "CodeRow", "CRow",
];

/// `dir`の下のRustのファイルと、行のコメントを除いた中身。道は`<crate>/`に`src/`からの道を続けたもので、区切りは`/`である。
fn sources(dir: &Path, prefix: &str, out: &mut Vec<(String, String)>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .expect("src/ is readable")
        .map(|entry| entry.expect("an entry").path())
        .collect();
    entries.sort();
    for path in entries {
        let name = path
            .file_name()
            .expect("a name")
            .to_string_lossy()
            .to_string();
        if path.is_dir() {
            sources(&path, &format!("{prefix}{name}/"), out);
        } else if name.ends_with(".rs") {
            let text = std::fs::read_to_string(&path).expect("a source file");
            let code: Vec<&str> = text
                .lines()
                .map(|line| line.find("//").map_or(line, |at| &line[..at]))
                .collect();
            out.push((format!("{prefix}{name}"), code.join("\n")));
        }
    }
}

/// `code`の中の`<ty> {`の、行の中でその前にある文。`ty`の前は識別子の文字でない。
fn uses<'a>(code: &'a str, ty: &str) -> Vec<&'a str> {
    let pattern = format!("{ty} {{");
    code.lines()
        .flat_map(|line| {
            line.match_indices(&pattern)
                .filter(|&(at, _)| {
                    !line[..at]
                        .chars()
                        .next_back()
                        .is_some_and(|c| c.is_alphanumeric() || c == '_')
                })
                .map(move |(at, _)| &line[..at])
        })
        .collect()
}

/// コード生成器とホストのcrate (`eml_native`、`eml_jit`、あれば`eml_aot`) の`src/`で、行の型の`<T> {`はどれも
/// `eml_native/src/image.rs`か`eml_jit/src/walk.rs`の`let`の分解の形で、2つのファイルはどの型も分解する。行を作る構造体の
/// 式はどこにもない。
#[test]
fn one_producer() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    for name in ["eml_native", "eml_jit", "eml_aot"] {
        let dir = crates.join(name).join("src");
        // `eml_aot`はまだないことがある。ほかの2つはある
        if dir.is_dir() || name != "eml_aot" {
            sources(&dir, &format!("{name}/"), &mut files);
        }
    }
    assert!(
        files
            .iter()
            .any(|(path, _)| path == "eml_native/lower/root.rs")
    );
    assert!(files.iter().any(|(path, _)| path == "eml_jit/jit.rs"));
    let writers = ["eml_native/image.rs", "eml_jit/walk.rs"];
    let mut found: HashMap<&str, Vec<&str>> = HashMap::new();
    for (path, code) in &files {
        for ty in ROWS {
            for before in uses(code, ty) {
                assert!(
                    writers.contains(&path.as_str()) && before.trim_end().ends_with("let"),
                    "{path} writes `{before}{ty} {{`: only the `let` patterns of {writers:?} name a row type"
                );
                found.entry(path.as_str()).or_default().push(ty);
            }
        }
    }
    for file in writers {
        let named = found.get(file).cloned().unwrap_or_default();
        for ty in ROWS {
            assert!(named.contains(&ty), "{file} does not destructure `{ty}`");
        }
    }
}
