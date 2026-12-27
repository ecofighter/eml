//! 平らな形の表の、`bench/compile.sh`の側の口。`bench/compile.sh`が`rustc`だけで組む。
//!   shapes rows              # 伸び方の行を、`compile.sh`の`rows`の形で1行に1つ書く
//!   shapes write ROW N DIR   # 行ROWの大きさNのプログラムを`DIR`の下に書く

// 行を持たない形と上限の形の生成器は、深さのコーパスだけが使う
#[allow(dead_code, unused_imports, unused_macros)]
#[path = "../../crates/eml_cli/tests/depth/shapes/mod.rs"]
mod shapes;

use std::{env, fs, path::Path};

use shapes::{FLAT, Growth, Outcome, Term};

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["rows"] => rows(),
        ["write", row, n, dir] => write(row, n.parse().expect("a size"), Path::new(dir)),
        _ => panic!("usage: shapes rows | shapes write ROW N DIR"),
    }
}

fn rows() {
    for (name, shape) in FLAT {
        let (top, term) = match shape.growth {
            None => continue,
            Some(Growth::Gated(top)) => (top, ""),
            Some(Growth::Recorded(top, Term::Memset)) => (top, " recorded=275"),
            Some(Growth::Recorded(top, Term::LiveRanges)) => (top, " recorded=live-ranges"),
            Some(Growth::Recorded(top, Term::Both)) => (top, " recorded=275,live-ranges"),
        };
        let diagnostics = match shape.expected {
            Outcome::Diagnostics(_) => " diagnostics",
            _ => "",
        };
        println!(
            "cat_{name} {} {} {top}{diagnostics}{term}",
            top / 4,
            top / 2
        );
    }
}

fn write(row: &str, n: usize, dir: &Path) {
    let name = row.strip_prefix("cat_").expect("a row of the table");
    for (path, text) in (shapes::shape(name).generate)(n) {
        let path = dir.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}
