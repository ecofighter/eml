//! ABIの識別子の後半を、docs/spec/native.mdの「ABIの識別子」の規則でソースの木から計算し直し、`abi::ID`と比べる。
//! 規則は`build.rs`から写さず、仕様から書く。

use std::path::Path;

/// 仕様が挙げる閉包のcrate。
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

/// `dir`の下のファイルを、根から見た`/`区切りのパスと中身で集める。
fn collect(dir: &Path, rel: &str, top: bool, out: &mut Vec<(String, Vec<u8>)>) {
    for entry in std::fs::read_dir(dir).expect("a source directory reads") {
        let entry = entry.expect("a directory entry reads");
        let name = entry.file_name().into_string().expect("a UTF-8 name");
        if name.starts_with('.')
            || (top && ["tests", "examples", "benches"].contains(&name.as_str()))
        {
            continue;
        }
        let rel = format!("{rel}/{name}");
        let path = entry.path();
        // 仕様は、ふつうのファイルとディレクトリのほかのものを断る
        let kind = entry.file_type().expect("a file type reads");
        if kind.is_dir() {
            collect(&path, &rel, false, out);
        } else if kind.is_file() {
            out.push((rel, std::fs::read(&path).expect("a source file reads")));
        } else {
            panic!(
                "{} is neither a regular file nor a directory",
                path.display()
            );
        }
    }
}

#[test]
fn the_second_half_of_the_id_is_the_digest_of_the_tree() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for name in ["Cargo.toml", "Cargo.lock"] {
        files.push((
            name.to_owned(),
            std::fs::read(root.join(name)).expect("a root file reads"),
        ));
    }
    for name in CLOSURE {
        collect(
            &root.join("crates").join(name),
            &format!("crates/{name}"),
            true,
            &mut files,
        );
    }
    files.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    let mut bytes = Vec::new();
    for (path, text) in &files {
        bytes.extend_from_slice(path.as_bytes());
        bytes.push(0);
        bytes.extend_from_slice(&(text.len() as u64).to_le_bytes());
        bytes.extend_from_slice(text);
    }
    let digest = format!("{:016x}", fnv1a64(&bytes));
    let (_, source) = eml_runtime::abi::ID
        .split_once('_')
        .expect("the id has two halves");
    assert_eq!(
        source, digest,
        "the digest in abi::ID is not the digest of the tree: either the tree changed since eml_runtime \
         was built, or crates/eml_runtime/build.rs and docs/spec/native.md disagree. A new entry directly \
         under a closure crate does not rerun the build script: touch the crate's Cargo.toml or run \
         `cargo clean -p eml_runtime`"
    );
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}
