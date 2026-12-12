//! 読み込みの`App`と`Image`の表を作る所のテスト (docs/spec/native.mdの「`Image`」)。表の行を作るのは`image.rs`の書く
//! 関数だけで、debugビルドのJITのホストは`walk.rs`で読み戻して比べる。ほかのファイルが行を作れば、書く側と読み戻す側の
//! 比べを通らない行ができる。
use std::collections::HashMap;
use std::path::Path;

use eml_io::Clock;
use eml_native::NativeMachine;
use eml_runtime::RunConfig;
use eml_runtime::image::DATUM_C;

use crate::common::c::{calls, dtors, linked};

/// 行の型。`image.rs`が書き、`walk.rs`が読む。
const ROWS: [&str; 11] = [
    "App", "Image", "Doors", "DoorRow", "FnRow", "SiteRow", "DatumRow", "MaskRow", "PapRow",
    "CodeRow", "CRow",
];

/// `dir`の下のRustのファイルと、行のコメントを除いた中身。道は`src/`からで、区切りは`/`である。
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

/// `eml_native`の`src/`で、行の型の`<T> {`はどれも`image.rs`か`walk.rs`の`let`の分解の形で、2つのファイルはどの型も
/// 分解する。行を作る構造体の式はどこにもない。
#[test]
fn one_producer() {
    let mut files = Vec::new();
    sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        "",
        &mut files,
    );
    assert!(files.iter().any(|(path, _)| path == "lower/root.rs"));
    let mut found: HashMap<&str, Vec<&str>> = HashMap::new();
    for (path, code) in &files {
        for ty in ROWS {
            for before in uses(code, ty) {
                assert!(
                    matches!(path.as_str(), "image.rs" | "walk.rs")
                        && before.trim_end().ends_with("let"),
                    "{path} writes `{before}{ty} {{`: only the `let` patterns of image.rs and walk.rs name a row type"
                );
                found.entry(path.as_str()).or_default().push(ty);
            }
        }
    }
    for file in ["image.rs", "walk.rs"] {
        let named = found.get(file).cloned().unwrap_or_default();
        for ty in ROWS {
            assert!(named.contains(&ty), "{file} does not destructure `{ty}`");
        }
    }
}

const TWO_BLOCKING: &str = "\
import Async (Async)

extern \"C\" blocking symbol \"rs_sum_gated\" sum_gated : String -> Int -> Int -> <IO, Async> Unit
extern \"C\" blocking symbol \"rs_gate_wait\" gate_wait : Int -> <IO, Async> Int

main : Unit -> <IO, Async> Unit
main () =
  let _ = gate_wait 0
  sum_gated \"a\" 1 2
";

/// `DATUM_C`の行の`bits`は、同じ読み込みの`Image.c`の行の添字で、その行は値のslot`c:<名前>`の関数のものである。
#[test]
fn a_c_datum_names_its_row() {
    let program = eml_test_support::lir(TWO_BLOCKING);
    let host = eml_io::stdio_host(std::path::PathBuf::new());
    let mut machine = NativeMachine::new(&RunConfig::new(Clock::virtual_time()), host);
    machine
        .load(&program, &linked(&program, &calls(), &dtors()))
        .unwrap_or_else(|error| panic!("{error:?}"));
    let slots: HashMap<usize, String> = machine
        .data_symbols()
        .into_iter()
        .map(|(name, address, _)| (address.addr(), name))
        .collect();
    let image = *machine.image().expect("a program is loaded");
    // SAFETY: 表はマシンのmoduleの物で、マシンが生きている間ある
    let (data, c) = unsafe { (image.data.as_slice(), image.c.as_slice()) };
    let mut named = Vec::new();
    for row in data.iter().filter(|row| row.kind == DATUM_C) {
        // SAFETY: 名前はマシンのmoduleの塊のUTF-8の文字列である
        let name = unsafe { c[row.bits as usize].name.as_str() };
        assert_eq!(slots[&row.slot.addr()], format!("c:{name}"));
        named.push(name.to_string());
    }
    named.sort();
    assert_eq!(named, ["Main.gate_wait", "Main.sum_gated"]);
    assert_eq!(c.len(), 2);
}
