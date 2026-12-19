//! manifestの探し方とターゲット (docs/spec/modules.mdの「manifestの探し方」)、ライブラリの一覧
//! (docs/spec/modules.mdの「ライブラリの検査」)。

use std::borrow::Cow;
use std::fs;
use std::path::{Component, Path, PathBuf};

use eml_hir::{EntryPlace, ModulePath, Package, Packages, Request, Target};

use super::graph::{self, Graph, standalone};
use super::paths::{
    absolute, case_mismatch, has_manifest, module_file, module_segment, shown_ancestor, shown_dir,
    slashes,
};
use super::{Error, MANIFEST};
use crate::FsProvider;

/// `--manifest`の値。旗がなければ、エントリから上へmanifestを探す。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManifestArg {
    /// `none`。1つのファイルの形にする。
    None,
    /// manifestのパス。
    Path(PathBuf),
}

impl ManifestArg {
    /// `none`は1つのファイルの形で、ほかはmanifestのパスである。名前が`none`のファイルは`./none`と書く。
    pub fn parse(text: &str) -> ManifestArg {
        if text == "none" {
            ManifestArg::None
        } else {
            ManifestArg::Path(PathBuf::from(text))
        }
    }
}

/// manifestで決まるパッケージのグラフ。
pub struct Project {
    graph: Graph,
    /// 根のパッケージのディレクトリ (字句の上の絶対パス)。
    dir: PathBuf,
    /// 根のパッケージの表示のディレクトリ。`/`で終わるか空である。
    shown: String,
}

impl Project {
    fn read(dir: PathBuf, shown: String) -> Result<Project, Error> {
        let graph = graph::read(dir.clone(), shown.clone())?;
        Ok(Project { graph, dir, shown })
    }

    /// 読み込みの段への表。
    pub fn packages(&self) -> &Packages {
        &self.graph.packages
    }

    /// `Packages::new`に渡したパッケージの並び。添字が`PackageId`である。
    pub fn list(&self) -> &[Package] {
        &self.graph.list
    }

    /// 各パッケージのライブラリのディレクトリから読むソース。
    pub fn source(&self) -> FsProvider {
        FsProvider::with_libraries(self.graph.libraries.clone())
    }

    /// グラフの各パッケージのmanifestのファイル (正規のパス)。
    pub(crate) fn manifests(&self) -> &[PathBuf] {
        &self.graph.manifests
    }

    fn name(&self) -> &str {
        &self.graph.root.name
    }

    fn shown_manifest(&self) -> String {
        format!("{}{MANIFEST}", self.shown)
    }

    fn shown_library(&self) -> String {
        format!("{}{}/", self.shown, self.graph.root.library())
    }

    /// 根のライブラリのモジュールを一覧して読む。名前がモジュールの名前のディレクトリに降り、`<モジュールの名前>.em`の
    /// ファイルを取り、シンボリックリンクをたどる。モジュールの絞り込みはしない (`Main.em`と`Prelude.em`も返す)。
    pub fn library_modules(&self) -> Result<Vec<(ModulePath, String)>, Error> {
        let Some(library) = &self.graph.libraries[0] else {
            return Err(Error::new(format!(
                "the package `{}` (`{}`) has no library: `{}` does not exist",
                self.name(),
                self.shown_manifest(),
                self.shown_library()
            )));
        };
        let mut modules = Vec::new();
        let mut open = Vec::new();
        walk(
            library,
            &self.shown_library(),
            &mut Vec::new(),
            &mut open,
            &mut modules,
        )?;
        Ok(modules)
    }
}

/// ライブラリのディレクトリ`dir` (表示は`shown`) の下を名前の順に歩く。`segments`は`dir`のモジュールのパスで、`open`は
/// 今降りているディレクトリの正規のパスと表示である。
fn walk(
    dir: &Path,
    shown: &str,
    segments: &mut Vec<String>,
    open: &mut Vec<(PathBuf, String)>,
    modules: &mut Vec<(ModulePath, String)>,
) -> Result<(), Error> {
    let unreadable =
        |shown: &str, reason: String| Error::new(format!("cannot read `{shown}`: {reason}"));
    let canonical = fs::canonicalize(dir).map_err(|error| unreadable(shown, error.to_string()))?;
    if let Some((_, ancestor)) = open.iter().find(|(other, _)| *other == canonical) {
        return Err(Error::new(format!(
            "`{shown}` leads back to `{ancestor}`; the library's directories form a loop"
        )));
    }
    let mut names = Vec::new();
    for entry in fs::read_dir(dir).map_err(|error| unreadable(shown, error.to_string()))? {
        let entry = entry.map_err(|error| unreadable(shown, error.to_string()))?;
        // UTF-8でない名前はモジュールの名前でない
        if let Ok(name) = entry.file_name().into_string() {
            names.push(name);
        }
    }
    names.sort();
    open.push((canonical, shown.to_string()));
    for name in names {
        let path = dir.join(&name);
        if module_segment(&name) {
            if fs::metadata(&path).is_ok_and(|meta| meta.is_dir()) {
                segments.push(name.clone());
                walk(&path, &format!("{shown}{name}/"), segments, open, modules)?;
                segments.pop();
            }
        } else if let Some(stem) = name.strip_suffix(".em")
            && module_segment(stem)
        {
            let file = format!("{shown}{name}");
            let meta = fs::metadata(&path).map_err(|error| unreadable(&file, error.to_string()))?;
            if !meta.is_file() {
                continue;
            }
            let bytes = fs::read(&path).map_err(|error| unreadable(&file, error.to_string()))?;
            let text = String::from_utf8(bytes)
                .map_err(|_| unreadable(&file, "not valid UTF-8".to_string()))?;
            let mut path = segments.clone();
            path.push(stem.to_string());
            modules.push((ModulePath(path), text));
        }
    }
    open.pop();
    Ok(())
}

/// エントリのファイルと、そのパッケージ。
pub struct Entry {
    /// エントリの表示のパス。
    shown: String,
    /// `None`は1つのファイルの形である。
    project: Option<Project>,
    /// 根のライブラリの中のエントリの、ライブラリのディレクトリからのパス。
    library_file: Option<String>,
    test: bool,
}

impl Entry {
    /// エントリの本文`text`を読む要求。
    pub fn request<'a>(&'a self, text: &'a str) -> Request<'a> {
        let (packages, place) = self.place();
        Request {
            packages,
            target: Target::Entry {
                path: &self.shown,
                text,
                place,
            },
        }
    }

    /// エントリの表示のパス。
    pub fn shown(&self) -> &str {
        &self.shown
    }

    /// エントリを読む表と、エントリの置き場所。
    pub fn place(&self) -> (Cow<'_, Packages>, EntryPlace<'_>) {
        match &self.project {
            None => {
                let (packages, place) = eml_hir::single_file(&self.shown);
                (Cow::Owned(packages), place)
            }
            Some(project) => (
                Cow::Borrowed(project.packages()),
                EntryPlace {
                    library_file: self.library_file.as_deref(),
                    test: self.test,
                },
            ),
        }
    }

    /// このエントリのファイルと、`session`が読んだモジュールのファイルと、グラフのmanifestのファイル。1つのファイルの形には
    /// manifestがない。`eml build`が出力の上書きを断るのに使う (docs/spec/build.mdの「コマンド」)。
    pub fn read_files(&self, session: &crate::Session) -> Vec<PathBuf> {
        let source = self.source();
        let mut files = vec![PathBuf::from(&self.shown)];
        files.extend(
            session
                .read_modules()
                .filter_map(|(package, path, _)| source.file(package, path)),
        );
        if let Some(project) = &self.project {
            files.extend(project.manifests().iter().cloned());
        }
        files
    }

    /// モジュールを読むソース。
    pub fn source(&self) -> FsProvider {
        match &self.project {
            // 1つのファイルの形の根は、エントリのファイルのディレクトリである
            None => FsProvider::new(Path::new(&self.shown).parent().unwrap_or(Path::new(""))),
            Some(project) => project.source(),
        }
    }
}

/// エントリのファイル`path`のパッケージを決める。`manifest`がなければ、エントリのディレクトリとその字句の上の祖先で
/// manifestを探し、いちばん近いものを使う。見つからなければ1つのファイルの形である。作業ディレクトリからは探さない
/// (docs/spec/modules.mdの「manifestの探し方」)。
pub fn for_entry(path: &Path, manifest: Option<&ManifestArg>) -> Result<Entry, Error> {
    let shown = entry_name(path);
    let single = |shown: String| Entry {
        shown,
        project: None,
        library_file: None,
        test: false,
    };
    let entry = absolute(path)?;
    let (dir, root_shown) = match manifest {
        Some(ManifestArg::None) => return Ok(single(shown)),
        Some(ManifestArg::Path(manifest)) => manifest_dir(manifest)?,
        None => {
            let written = shown_dir(path.parent().unwrap_or(Path::new("")));
            let found = entry
                .parent()
                .into_iter()
                .flat_map(Path::ancestors)
                .enumerate()
                .find(|(_, dir)| has_manifest(dir));
            match found {
                None => return Ok(single(shown)),
                Some((levels, dir)) => (dir.to_path_buf(), shown_ancestor(&written, levels)),
            }
        }
    };
    let project = Project::read(dir, root_shown)?;
    let refuse = |reason: String| {
        Error::not_an_entry(format!(
            "`{shown}` is not an entry of the package `{}` (`{}`): {reason}",
            project.name(),
            project.shown_manifest()
        ))
    };
    let Ok(relative) = entry.strip_prefix(&project.dir) else {
        return Err(refuse(format!(
            "it is not inside `{}`",
            standalone(&project.shown)
        )));
    };
    let segments: Option<Vec<&str>> = relative
        .components()
        .map(|component| match component {
            Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .collect();
    let (library_file, test) = match target(&project, segments.as_deref().unwrap_or(&[])) {
        Ok(place) => place,
        Err(reason) => return Err(refuse(reason)),
    };
    Ok(Entry {
        shown,
        project: Some(project),
        library_file,
        test,
    })
}

/// パッケージのディレクトリからのエントリのパスの要素`segments`がターゲットか。ターゲットなら、ライブラリの中の
/// パス (`EntryPlace.library_file`) とテストのエントリかを返す。
fn target(project: &Project, segments: &[&str]) -> Result<(Option<String>, bool), String> {
    let library: Vec<&str> = project.graph.root.library().split('/').collect();
    match segments {
        [_] => return Ok((None, false)),
        ["tests", _, ..] => return Ok((None, true)),
        ["examples" | "benches", _, ..] => return Ok((None, false)),
        _ => {}
    }
    if segments.len() > library.len() && segments[..library.len()] == library[..] {
        let rest = segments[library.len()..].join("/");
        return match module_file(&rest) {
            Some(module) => Err(format!(
                "it is the module `{}` of the library",
                module.join(".")
            )),
            None => Ok((Some(rest), false)),
        };
    }
    Err(format!(
        "an entry lies directly in `{}`, under `{}tests/`, `{}examples/` or `{}benches/`, or is a file of `{}` that is not a module",
        standalone(&project.shown),
        project.shown,
        project.shown,
        project.shown,
        project.shown_library()
    ))
}

/// `--manifest PATH`のパッケージのディレクトリ (字句の上の絶対パス) と、その表示のディレクトリ。
fn manifest_dir(manifest: &Path) -> Result<(PathBuf, String), Error> {
    let written = manifest.display();
    let not_a_manifest = || {
        Error::new(format!(
            "`{written}` is not a manifest; `--manifest` takes the path of a file named `{MANIFEST}`, or `none`"
        ))
    };
    if manifest.file_name().is_none_or(|name| name != MANIFEST) {
        return Err(not_a_manifest());
    }
    let base = if manifest.is_absolute() {
        PathBuf::new()
    } else {
        absolute(Path::new("."))?
    };
    if let Some((name, actual)) = case_mismatch(&base, manifest) {
        return Err(Error::case("`--manifest`", &name, &actual));
    }
    let meta = fs::metadata(manifest)
        .map_err(|error| Error::new(format!("cannot read the manifest `{written}`: {error}")))?;
    if !meta.is_file() {
        return Err(not_a_manifest());
    }
    let parent = manifest.parent().unwrap_or(Path::new(""));
    let dir = absolute(manifest)?
        .parent()
        .map_or_else(PathBuf::new, Path::to_path_buf);
    Ok((dir, shown_dir(parent)))
}

/// `eml check --manifest PATH`のパッケージ。
pub fn for_manifest(manifest: &Path) -> Result<Project, Error> {
    let (dir, shown) = manifest_dir(manifest)?;
    Project::read(dir, shown)
}

/// エントリの表示のパス。モジュールの名前は`/`で区切るので、Windowsでは`\`を`/`に替える
/// (docs/spec/modules.mdの「モジュール」)。
pub fn entry_name(path: &Path) -> String {
    slashes(&exact_spelling(path))
}

/// エントリのファイル名を、ディレクトリの一覧にある綴りに直す。大文字小文字を区別しないファイルシステムでは
/// `t/server.em`で`t/Server.em`を開ける。渡された綴りのままでは、依存先の`import Server`がエントリを指すと分からず、
/// エントリを別のモジュールとしてもう1回読んでしまう (docs/spec/modules.mdの「モジュール」)。一覧を読めないか一致する
/// 名前がなければ、渡されたパスをそのまま使う。
fn exact_spelling(path: &Path) -> PathBuf {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return path.to_path_buf();
    };
    let dir = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return path.to_path_buf();
    };
    let lowered = name.to_lowercase();
    let mut differently_cased = None;
    for entry in entries.flatten() {
        let Ok(actual) = entry.file_name().into_string() else {
            continue;
        };
        if actual == name {
            return path.to_path_buf();
        }
        if actual.to_lowercase() == lowered {
            differently_cased = Some(actual);
        }
    }
    match differently_cased {
        Some(actual) => path.with_file_name(actual),
        None => path.to_path_buf(),
    }
}
