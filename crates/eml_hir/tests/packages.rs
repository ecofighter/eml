//! パッケージの表(docs/spec/modules.mdの「パッケージ」)。

use eml_hir::{Dependency, Package, PackageId, Packages};

fn dependency(key: &str, package: usize) -> Dependency {
    Dependency {
        key: key.to_string(),
        package: PackageId::new(package),
    }
}

/// `parts`は`Packages::new`に渡した部品を、許しのビットと表示のディレクトリも含めてそのまま返す。継ぎ目の要求の書き手が
/// 表を書き出すのに使う(docs/spec/seam.mdの「フレーム」)。
#[test]
fn parts_rebuild_the_graph() {
    let list = vec![
        Package {
            name: None,
            shown: "app/".to_string(),
            deps: vec![dependency("json", 1), dependency("net", 2)],
            unsafe_ok: false,
        },
        Package {
            name: Some("json".to_string()),
            shown: "../json/src/".to_string(),
            deps: Vec::new(),
            unsafe_ok: false,
        },
        Package {
            name: Some("net".to_string()),
            shown: String::new(),
            deps: vec![dependency("json", 1)],
            unsafe_ok: true,
        },
        Package {
            name: Some("check".to_string()),
            shown: "check/".to_string(),
            deps: Vec::new(),
            unsafe_ok: false,
        },
    ];
    let dev = vec![dependency("check", 3)];
    let packages = Packages::new(list.clone(), dev.clone()).unwrap();
    assert_eq!(packages.parts(), (list, dev));
    let (list, dev) = packages.parts();
    assert_eq!(Packages::new(list, dev), Ok(packages));

    let single = Packages::single("dir/");
    let (list, dev) = single.parts();
    assert_eq!(Packages::new(list, dev), Ok(single));
}

/// `Packages::single`も`new`の規則を通るので、`/`で終わらない表示のディレクトリでは表を作らない
/// (docs/spec/seam.mdの「フレーム」)。
#[test]
#[should_panic(expected = "a single-file table")]
fn a_single_table_follows_the_rules_of_new() {
    let _ = Packages::single("dir");
}
