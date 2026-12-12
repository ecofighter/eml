//! 実行系の閉包のソースの要約を計算し、`EML_RUNTIME_SOURCE`として`eml_runtime`に渡す。ABIの識別子の後半である
//! (docs/spec/native.mdの「ABIの識別子」)。要約はfeature、対象、profile、`cfg(eml_prof)`によらないので、閉包の
//! crateはいつもすべてを読む。

use std::fs;
use std::path::{Path, PathBuf};

/// 実行系の閉包のcrate。`nix/crate-graph.sh --check`が、`eml_rtlib`から届くworkspaceのcrateと等しいことを確かめる。
const CLOSURE: [&str; 11] = [
    "eml_heap",
    "eml_extern",
    "eml_io",
    "eml_cabi",
    "eml_sched",
    "eml_steps",
    "eml_runtime",
    "eml_tls",
    "eml_gui",
    "eml_prof",
    "eml_rtlib",
];

/// crateのディレクトリの直下で読まない名前。cargoの別のtargetで、ライブラリのコンパイルに入らない。
const SKIPPED: [&str; 3] = ["tests", "examples", "benches"];

fn main() {
    let manifest = PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"),
    );
    let root = manifest
        .parent()
        .and_then(Path::parent)
        .expect("eml_runtime is crates/eml_runtime in the workspace");
    // (ワークスペースの根から見た`/`区切りのパス, 実際のパス)
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    for name in ["Cargo.toml", "Cargo.lock"] {
        let path = root.join(name);
        assert!(path.is_file(), "the source digest needs {}", path.display());
        files.push((name.to_owned(), path));
    }
    for name in CLOSURE {
        let dir = root.join("crates").join(name);
        assert!(
            dir.join("Cargo.toml").is_file(),
            "the source digest needs the crate {}",
            dir.display()
        );
        walk(&dir, &format!("crates/{name}"), true, &mut files);
    }
    files.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    let mut hash = Fnv::new();
    for (name, path) in &files {
        let bytes =
            fs::read(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
        hash.write(name.as_bytes());
        hash.write(&[0]);
        hash.write(&(bytes.len() as u64).to_le_bytes());
        hash.write(&bytes);
        println!("cargo::rerun-if-changed={}", path.display());
    }
    println!("cargo::rustc-env=EML_RUNTIME_SOURCE={:016x}", hash.0);
}

/// `dir`の下のファイルを`files`に足す。`.`で始まる名前はどの深さでも読まず、`SKIPPED`はcrateの直下でだけ読まない。
/// crateの直下より下の歩いたディレクトリは`rerun-if-changed`に出し、ファイルが増えたことと消えたことも組み直しに
/// つなげる。crateのディレクトリそのものは出さない。cargoはディレクトリの下をすべて見るので、`tests`の編集でも
/// 組み直すことになるためである。直下に新しく置いたものがコンパイルに入るのは、読むファイルがそれを名指したときで、
/// その編集が組み直しを起こす。cargoが自分で見つける`build.rs`は、`Cargo.toml`の`build`のキーで名指す
/// (`nix/crate-graph.sh --check`が確かめる)。
fn walk(dir: &Path, rel: &str, top: bool, files: &mut Vec<(String, PathBuf)>) {
    if !top {
        println!("cargo::rerun-if-changed={}", dir.display());
    }
    let entries =
        fs::read_dir(dir).unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()));
    for entry in entries {
        let entry = entry.unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()));
        let name = entry.file_name();
        let name = name
            .to_str()
            .unwrap_or_else(|| panic!("a file name under {} is not UTF-8", dir.display()));
        if name.starts_with('.') || (top && SKIPPED.contains(&name)) {
            continue;
        }
        let path = entry.path();
        let rel = format!("{rel}/{name}");
        // `file_type`はシンボリックリンクをたどらない。リンク、FIFO、ソケットは要約の規則の外なので止める
        let kind = entry
            .file_type()
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
        if kind.is_dir() {
            walk(&path, &rel, false, files);
        } else if kind.is_file() {
            files.push((rel, path));
        } else {
            panic!(
                "{} is neither a regular file nor a directory, so the source digest cannot read it",
                path.display()
            );
        }
    }
}

/// FNV-1a-64。`abi.rs`の`text()`の識別子と同じ関数である。
struct Fnv(u64);

impl Fnv {
    fn new() -> Fnv {
        Fnv(0xcbf2_9ce4_8422_2325)
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
}
