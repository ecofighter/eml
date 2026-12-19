//! 依存のグラフ (docs/spec/modules.mdの「パッケージ」)。根のmanifestから幅優先で依存をたどって番号を振り、グラフの
//! 誤りを検査の順に確かめ、根の項目だけから`unsafe`の許しを与えて、読み込みの段への表を作る。

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use eml_hir::{Dependency, Package, PackageId, Packages};

use super::paths::{case_mismatch, has_manifest, normalize, shown_join};
use super::{DepEntry, Error, MANIFEST, Manifest};

/// 読んだグラフ。`list`は`Packages::new`に渡した並びで、添字が`PackageId`である。
pub(super) struct Graph {
    pub(super) list: Vec<Package>,
    pub(super) packages: Packages,
    /// 各パッケージのライブラリのディレクトリ。ライブラリのないパッケージは`None`である。
    pub(super) libraries: Vec<Option<PathBuf>>,
    /// 各パッケージのmanifestのファイル (正規のパス)。
    pub(super) manifests: Vec<PathBuf>,
    /// 根のmanifest。
    pub(super) root: Manifest,
}

/// グラフの1つのパッケージ。
struct Node {
    /// 字句の上の絶対パスのディレクトリ。
    dir: PathBuf,
    /// 同一性に使う正規のディレクトリ。
    canonical: PathBuf,
    /// 表示するディレクトリ。`/`で終わるか空である。
    shown: String,
    manifest: Manifest,
}

impl Node {
    fn read(dir: PathBuf, shown: String) -> Result<Node, Error> {
        let manifest = Manifest::read(&dir, &shown)?;
        let canonical = fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
        Ok(Node {
            dir,
            canonical,
            shown,
            manifest,
        })
    }

    fn library(&self) -> Option<PathBuf> {
        let library = self.canonical.join(self.manifest.library());
        fs::metadata(&library)
            .is_ok_and(|meta| meta.is_dir())
            .then_some(library)
    }

    fn shown_manifest(&self) -> String {
        format!("{}{MANIFEST}", self.shown)
    }
}

/// 根のパッケージのディレクトリ`dir` (字句の上の絶対パス) と、その表示のディレクトリ`shown`からグラフを読む。誤りは
/// docs/spec/modules.mdの「パッケージ」の順に確かめ、最初のものを返す。
pub(super) fn read(dir: PathBuf, shown: String) -> Result<Graph, Error> {
    let mut nodes = vec![Node::read(dir, shown)?];
    let mut deps: Vec<Vec<Dependency>> = Vec::new();
    let mut dev = Vec::new();
    // 根の項目が届くパッケージと、その項目の`unsafe`
    let mut grants = Vec::new();
    let mut next = 0;
    while next < nodes.len() {
        let id = next;
        next += 1;
        let mut own = Vec::new();
        // 同じmanifestのキーが届いたパッケージ (S-18)
        let mut reached: Vec<(String, usize)> = Vec::new();
        let tables: Vec<(&str, BTreeMap<String, DepEntry>)> = {
            let manifest = &nodes[id].manifest;
            let mut tables = vec![("dependencies", manifest.dependencies.clone())];
            // 根でないパッケージのテストだけの依存は、スキーマだけを検査して解決しない
            if id == 0 {
                tables.push(("dev-dependencies", manifest.dev_dependencies.clone()));
            }
            tables
        };
        for (table, entries) in tables {
            for (key, entry) in entries {
                let target = edge(&mut nodes, id, table, &key, &entry)?;
                if let Some((first, _)) = reached.iter().find(|(_, other)| *other == target) {
                    return Err(Error::new(format!(
                        "`{}`: `{first}` and `{key}` reach the same package `{}`",
                        nodes[id].shown_manifest(),
                        nodes[target].manifest.name
                    )));
                }
                reached.push((key.clone(), target));
                if id == 0 {
                    grants.push((target, entry.unsafe_ok));
                }
                let dependency = Dependency {
                    key,
                    package: PackageId::new(target),
                };
                if table == "dependencies" {
                    own.push(dependency);
                } else {
                    dev.push(dependency);
                }
            }
        }
        deps.push(own);
    }
    same_names(&nodes)?;
    cycle(&nodes, &deps)?;
    let libraries = nodes.iter().map(Node::library).collect();
    let manifests = nodes
        .iter()
        .map(|node| node.canonical.join(MANIFEST))
        .collect();
    let mut list: Vec<Package> = nodes
        .iter()
        .zip(deps)
        .map(|(node, deps)| Package {
            name: Some(node.manifest.name.clone()),
            shown: format!("{}{}/", node.shown, node.manifest.library()),
            deps,
            unsafe_ok: false,
        })
        .collect();
    // 許しの付与。根のmanifestの`unsafe = true`の項目が届くパッケージだけに与え、推移させない。ほかのmanifestの
    // `unsafe`は読まない (docs/spec/modules.mdの「パッケージ」)。本番のコードで許しを書くのはここだけである
    for (target, granted) in grants {
        if granted {
            list[target].unsafe_ok = true;
        }
    }
    let packages =
        Packages::new(list.clone(), dev).expect("the graph checks admit only well-formed tables");
    let root = nodes.swap_remove(0).manifest;
    Ok(Graph {
        list,
        packages,
        libraries,
        manifests,
        root,
    })
}

/// パッケージ`id`の表`table`の項目`key`をたどり、届くパッケージの番号を返す。初めて届いたパッケージは、そのmanifestを
/// 読んで`nodes`に足す。
fn edge(
    nodes: &mut Vec<Node>,
    id: usize,
    table: &str,
    key: &str,
    entry: &DepEntry,
) -> Result<usize, Error> {
    let m = nodes[id].shown_manifest();
    let written = Path::new(&entry.path);
    let base = if written.is_absolute() {
        PathBuf::new()
    } else {
        nodes[id].dir.clone()
    };
    if let Some((name, actual)) = case_mismatch(&base, written) {
        return Err(Error::case(
            &format!("`{m}`: `{table}.{key}.path`"),
            &name,
            &actual,
        ));
    }
    let dir = normalize(&nodes[id].dir.join(written));
    let shown = shown_join(&nodes[id].shown, &entry.path);
    let at = standalone(&shown);
    if !fs::metadata(&dir).is_ok_and(|meta| meta.is_dir()) {
        return Err(Error::new(format!(
            "`{m}`: the dependency `{key}` at `{at}` does not exist"
        )));
    }
    if !has_manifest(&dir) {
        return Err(Error::new(format!(
            "`{m}`: the dependency `{key}` at `{at}` has no `{MANIFEST}`"
        )));
    }
    let canonical = fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
    let target = match nodes.iter().position(|node| node.canonical == canonical) {
        Some(target) => target,
        None => {
            nodes.push(Node::read(dir, shown)?);
            nodes.len() - 1
        }
    };
    let name = &nodes[target].manifest.name;
    let at = standalone(&nodes[target].shown);
    match &entry.package {
        None if key != name => {
            return Err(Error::new(format!(
                "`{m}`: the dependency `{key}` at `{at}` is the package `{name}`; write `{key} = {{ path = \"{}\", package = \"{name}\" }}` to use another key",
                entry.path
            )));
        }
        Some(package) if package != name => {
            return Err(Error::new(format!(
                "`{m}`: `{table}.{key}.package` is `{package}`, but the package at `{at}` is named `{name}`"
            )));
        }
        _ => {}
    }
    if target == id {
        return Err(Error::new(format!(
            "`{m}`: the dependency `{key}` is this package itself"
        )));
    }
    if nodes[target].library().is_none() {
        return Err(Error::new(format!(
            "`{m}`: the dependency `{key}` has no library: `{}{}/` does not exist",
            nodes[target].shown,
            nodes[target].manifest.library()
        )));
    }
    Ok(target)
}

/// 同じ名前の2つのパッケージ。番号の組がいちばん小さいものを報告する。
fn same_names(nodes: &[Node]) -> Result<(), Error> {
    for (i, first) in nodes.iter().enumerate() {
        if let Some(second) = nodes[i + 1..]
            .iter()
            .find(|other| other.manifest.name == first.manifest.name)
        {
            return Err(Error::new(format!(
                "two packages are named `{}`: `{}` and `{}`",
                first.manifest.name,
                standalone(&first.shown),
                standalone(&second.shown)
            )));
        }
    }
    Ok(())
}

/// 普通の依存の循環。番号のいちばん小さいパッケージから深さ優先でたどり、辺はキーの順に見る。テストだけの依存は
/// 入れない。
fn cycle(nodes: &[Node], deps: &[Vec<Dependency>]) -> Result<(), Error> {
    #[derive(Clone, Copy, PartialEq)]
    enum State {
        New,
        Open,
        Done,
    }
    fn visit(
        node: usize,
        deps: &[Vec<Dependency>],
        states: &mut [State],
        stack: &mut Vec<usize>,
    ) -> Option<Vec<usize>> {
        states[node] = State::Open;
        stack.push(node);
        for dependency in &deps[node] {
            let next = dependency.package.index();
            match states[next] {
                State::Open => {
                    let start = stack.iter().position(|&open| open == next)?;
                    let mut found = stack[start..].to_vec();
                    found.push(next);
                    return Some(found);
                }
                State::New => {
                    if let Some(found) = visit(next, deps, states, stack) {
                        return Some(found);
                    }
                }
                State::Done => {}
            }
        }
        stack.pop();
        states[node] = State::Done;
        None
    }
    let mut states = vec![State::New; nodes.len()];
    for start in 0..nodes.len() {
        if states[start] != State::New {
            continue;
        }
        if let Some(found) = visit(start, deps, &mut states, &mut Vec::new()) {
            let names: Vec<String> = found
                .iter()
                .map(|&node| format!("`{}`", nodes[node].manifest.name))
                .collect();
            return Err(Error::new(format!(
                "the dependencies form a cycle: {}",
                names.join(" -> ")
            )));
        }
    }
    Ok(())
}

/// 文の中で単独に示す表示のディレクトリ。空のディレクトリは`./`と書く。
pub(super) fn standalone(shown: &str) -> &str {
    if shown.is_empty() { "./" } else { shown }
}
