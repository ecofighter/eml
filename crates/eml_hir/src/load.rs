//! 読み込みの段 (docs/implementation/architecture.mdの「`eml_hir` の内部」)。埋め込んだ標準ライブラリとエントリを登録し、
//! importを宣言の順に幅優先でたどって、モジュールの列を作る。モジュールは`ModuleSource`に (パッケージ、パス) の鍵で
//! 問い合わせ、この段はIOを持たない。1つの鍵は1度だけ問い合わせるので、出力は要求と答えだけで決まる
//! (docs/spec/modules.mdの「モジュール」)。

use eml_diagnostics::{Diagnostic, FileId, Label, SourceFiles, TextEdit, TextRange, TextSize};
use eml_syntax::Parse;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::codes;
use crate::def_map::module_id;
use crate::item_tree::{ImportItem, ItemTree, ModulePath, PackageRef, item_tree};
use crate::package::{
    EntryPlace, Lookup, ModuleSource, PackageId, PackageNames, Packages, Place, Reach, ReadError,
    Request, Target, Unreadable, holds, module_name, module_segment,
};
use crate::program::{Builtin, ModuleId, ModuleOrigin};
use crate::{CORE, STD};

/// 2つのPreludeの、パッケージの中のパス。
const PRELUDE: &str = "Prelude";
/// ソースの暗黙の修飾子。2つのPreludeのどちらにも届く (docs/spec/modules.mdの「Prelude」)。
pub(crate) const PRELUDE_QUALIFIER: &str = "Prelude";
const MAIN: &str = "Main";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportTarget {
    Module(ModuleId),
    /// 見つからないか読めない (E1026)、または予約したモジュール (E1030)。
    Broken,
}

#[derive(Debug)]
pub struct LoadedModule {
    /// `core.Prelude`、`Main`、`std.Fs`、`Report.Csv`。標準ライブラリのモジュールは正式な名前である。
    pub name: String,
    pub origin: ModuleOrigin,
    /// パッケージの木かライブラリのディレクトリからのモジュールのパス (`Fs`、`Report.Csv`)。エントリとセッションの入力では
    /// `None`。
    pub path: Option<ModulePath>,
    /// `tree` のポインタを解決する構文木。
    pub parse: Parse,
    pub tree: ItemTree,
    /// `tree.imports` と同じ順。
    pub targets: Vec<ImportTarget>,
}

#[derive(Debug)]
pub struct Loaded {
    pub files: SourceFiles,
    pub prelude: FileId,
    /// ライブラリの検査では`None`である。
    pub entry: Option<FileId>,
    /// 番号が`ModuleId`で、`FileId`の番号とも一致する。0が`core.Prelude`、1が`std.Prelude`、2がエントリで、その後に
    /// importをたどって見つけた順に、標準ライブラリのモジュールとユーザーのモジュールが並ぶ。セッション (`load_session`)
    /// では、2からセッションのモジュールが入力の順に並び、最後の今の入力がエントリである。ライブラリの検査では、2から
    /// ライブラリのモジュールがモジュールのパスの順に並ぶ。どちらも、その後に見つけた順のモジュールが続く
    /// (docs/spec/modules.mdの「標準ライブラリ」)。
    pub modules: Vec<LoadedModule>,
    /// 埋め込んだ`std`と`core`のモジュールのパス (`Fs`)。この順に並び、読み込まなかったものも含み、Preludeは除く。
    /// importのない修飾子のE1031に、足すimportを示すために使う (docs/spec/modules.mdの「名前の解決」)。
    pub builtin_paths: Vec<(Builtin, String)>,
    /// ソースに問い合わせたどの鍵も、答えの種類とともに問い合わせた順に並ぶ。
    pub lookups: Vec<Lookup>,
    /// 要求のパッケージの表の、許しのビットを除いた写し。後の段がキーと名前の綴りを引く。
    pub packages: PackageNames,
    /// エントリがテストのエントリか (`EntryPlace::test`)。エントリとセッションの入力に、根のテストだけの依存が見える。
    pub test: bool,
}

impl Loaded {
    /// この読み込みがソースから読めたモジュールの鍵とテキスト。見つけた順に並ぶ。REPLはこれで`ImportCache`を広げる。
    pub fn read_modules(&self) -> impl Iterator<Item = (PackageId, &ModulePath, &str)> {
        // ライブラリの検査で要求が渡したモジュールはソースに問い合わせていないので、答えを受けた鍵だけを返す
        let answered: FxHashSet<(PackageId, &ModulePath)> = self
            .lookups
            .iter()
            .filter(|lookup| lookup.answer.is_ok())
            .map(|lookup| (lookup.package, &lookup.path))
            .collect();
        self.modules
            .iter()
            .filter_map(move |module| match (module.origin, &module.path) {
                (ModuleOrigin::Package(package), Some(path))
                    if answered.contains(&(package, path)) =>
                {
                    Some((package, path, self.files.text(module.tree.file)))
                }
                _ => None,
            })
    }
}

/// REPL のセッションの1つの入力。`form` は読み方と表示のパスを決める (docs/spec/modules.md の「REPL のセッション」)。
#[derive(Debug, Clone, Copy)]
pub struct SessionInput<'a> {
    pub number: u32,
    pub text: &'a str,
    pub form: InputForm<'a>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputForm<'a> {
    /// 端末で打った入力。`eml_syntax::parse_input` で読む。
    Typed,
    /// `:load` のファイル。`eml_syntax::parse` で読み、表示のパスは `path` である。
    File { path: &'a str },
    /// `:type` の問い合わせ。`eml_syntax::parse_query` で読む。
    Query,
}

/// セッションのimportが読んだユーザーのモジュールの本文。読み込みの段が読むソースに重ね、後の入力でも同じモジュールを
/// 読む。ディスクのファイルが変わっても、セッションの中のモジュールは変わらない。読み直すと、同じ名前の関数が違うコードに
/// なるためである (docs/spec/modules.mdの「REPL のセッション」)。中身は呼ぶ側が持ち、読み込みの段は持たない。
#[derive(Debug, Clone, Default)]
pub struct ImportCache {
    entries: FxHashMap<(PackageId, ModulePath), String>,
}

impl ImportCache {
    /// 読んだモジュールを固定する。すでに固定した鍵は最初のテキストのままにする。
    pub fn extend<'b>(
        &mut self,
        read: impl IntoIterator<Item = (PackageId, &'b ModulePath, &'b str)>,
    ) {
        for (package, path, text) in read {
            self.entries
                .entry((package, path.clone()))
                .or_insert_with(|| text.to_string());
        }
    }

    /// 固定した鍵には固定したテキストで答え、ほかは`below`に問うソース。
    pub fn over<'a>(&'a self, below: &'a dyn ModuleSource) -> impl ModuleSource + 'a {
        Overlay { cache: self, below }
    }
}

struct Overlay<'a> {
    cache: &'a ImportCache,
    below: &'a dyn ModuleSource,
}

impl ModuleSource for Overlay<'_> {
    fn read(&self, package: PackageId, path: &ModulePath) -> Result<String, ReadError> {
        match self.cache.entries.get(&(package, path.clone())) {
            Some(text) => Ok(text.clone()),
            None => self.below.read(package, path),
        }
    }
}

/// 埋め込んだ標準ライブラリ (`CORE`と`STD`) で`load_with_std`を呼ぶ。診断は構文解析、`ItemTree`、E1026、E1030のもの。
pub fn load(request: &Request<'_>, source: &dyn ModuleSource) -> (Loaded, Vec<Diagnostic>) {
    load_with_std(CORE, STD, request, source)
}

/// 標準ライブラリの2つの木`core`と`std`を、それぞれ`(ファイル名, 本文)`の並びで受け取る`load`。テストが標準ライブラリを
/// 差し替えられるようにするため。どちらの並びも`Prelude.em`を含める。externの索引が2つのPreludeの行を引くので、足りないと
/// `def_map`がpanicする。標準ライブラリのモジュールは、importしたものだけを読み込む (docs/spec/modules.mdの「標準ライブラリ」)。
pub fn load_with_std(
    core: &[(&str, &str)],
    std: &[(&str, &str)],
    request: &Request<'_>,
    source: &dyn ModuleSource,
) -> (Loaded, Vec<Diagnostic>) {
    match request.target {
        Target::Entry { path, text, place } => {
            let mut loader = Loader::new([core, std], &request.packages, place, source);
            let prelude = loader.add_preludes();
            let entry = loader.add(
                MAIN,
                None,
                path.to_string(),
                text,
                ModuleOrigin::Package(PackageId::ROOT),
            );
            loader.finish(prelude, Some(entry))
        }
        Target::Library(modules) => {
            // エントリがないので、根のモジュールにエントリのファイルを指すimportの予約はない
            let mut loader = Loader::new(
                [core, std],
                &request.packages,
                EntryPlace::default(),
                source,
            );
            let prelude = loader.add_preludes();
            loader.add_library(modules);
            loader.finish(prelude, None)
        }
    }
}

/// REPL のセッションを読む。受け付けた入力と今の入力 (最後) をセッションのモジュールにし、今の入力をエントリにする
/// (docs/spec/modules.mdの「REPL のセッション」)。セッションのモジュールは根のパッケージのモジュールと同じくimportする。
/// `place.library_file`は`:load`のファイルで、依存先と後の入力がそれをimportするとE1030になる。前の入力が読んだものを
/// 固定するのは呼ぶ側で、`ImportCache::over`で固定を重ねたソースを渡す。
///
/// # Panics
///
/// 2つの入力が同じ番号を持つとき。番号が入力のモジュールの正式な名前を決め、1回の読み込みで名前は重ならない
/// (docs/spec/modules.mdの「モジュール」)。
pub fn load_session(
    core: &[(&str, &str)],
    std: &[(&str, &str)],
    packages: &Packages,
    inputs: &[SessionInput<'_>],
    place: EntryPlace<'_>,
    source: &dyn ModuleSource,
) -> (Loaded, Vec<Diagnostic>) {
    let mut loader = Loader::new([core, std], packages, place, source);
    let prelude = loader.add_preludes();
    debug_assert!(
        inputs
            .iter()
            .enumerate()
            .all(|(index, input)| index == 0 || !matches!(input.form, InputForm::File { .. })),
        "only the first input of a session is a file"
    );
    let mut entry = None;
    for input in inputs {
        let name = format!("<input {}>", input.number);
        let path = match input.form {
            InputForm::File { path } => path.to_string(),
            InputForm::Typed | InputForm::Query => name.clone(),
        };
        let origin = ModuleOrigin::Session(input.number);
        entry = Some(loader.add_session(&name, path, input.text, origin, input.form));
    }
    assert!(entry.is_some(), "a session has the current input");
    loader.finish(prelude, entry)
}

/// 標準ライブラリのファイル名 (`Fs.em`) を、パッケージの木の根からのモジュールのパスにする。
fn builtin_path(file: &str) -> ModulePath {
    let stem = file
        .strip_suffix(".em")
        .expect("a standard library file ends with .em");
    ModulePath(stem.split('/').map(str::to_string).collect())
}

/// 診断に出す標準ライブラリのパス。手元の相対パスと見誤らないよう`<core>/`か`<std>/`で始める。
fn builtin_shown(builtin: Builtin, file: &str) -> String {
    format!("<{}>/{file}", builtin.name())
}

/// 埋め込んだ標準ライブラリのパッケージの1つ。モジュールは要るときに読む。
struct Tree<'a> {
    files: &'a [(&'a str, &'a str)],
    /// 各ファイルの、木の根からのモジュールのパス。importのたびにファイル名から作り直さないため、先に作る。
    paths: Vec<ModulePath>,
}

struct Loader<'a> {
    /// `core`と`std`の木。`Builtin`の順に並ぶ。
    trees: [Tree<'a>; 2],
    packages: &'a Packages,
    place: EntryPlace<'a>,
    source: &'a dyn ModuleSource,
    files: SourceFiles,
    modules: Vec<LoadedModule>,
    /// 読んだモジュール。パッケージが違えば同じパスのモジュールがありうるので、出どころと組にする。
    by_path: FxHashMap<(ModuleOrigin, ModulePath), ModuleId>,
    /// ソースが本文を返さなかった鍵と、その答え。同じ鍵の後のimportは問い合わせずにこれを使う。
    failed: FxHashMap<(ModuleOrigin, ModulePath), ReadError>,
    lookups: Vec<Lookup>,
    /// 与えた正式な名前。1回の読み込みで名前が重なれば、後の段で2つの定義が1つの名前を持つ
    /// (docs/spec/modules.mdの「モジュール」)。
    names: FxHashSet<String>,
    diagnostics: Vec<Diagnostic>,
}

/// import できないモジュール。
#[derive(Clone, Copy)]
enum Reserved {
    /// `Prelude` と `Main` は予約したモジュール名で、根に同じ名前のファイルがあっても読まない。
    Name,
    /// 暗黙の修飾子 `Prelude` が、ほかのモジュールと合流しないようにする。
    PreludeQualifier,
    /// エントリは、どの名前でも import できない。
    Entry,
}

impl<'a> Loader<'a> {
    fn new(
        trees: [&'a [(&'a str, &'a str)]; 2],
        packages: &'a Packages,
        place: EntryPlace<'a>,
        source: &'a dyn ModuleSource,
    ) -> Loader<'a> {
        Loader {
            trees: trees.map(|files| Tree {
                files,
                paths: files.iter().map(|&(file, _)| builtin_path(file)).collect(),
            }),
            packages,
            place,
            source,
            files: SourceFiles::new(),
            modules: Vec::new(),
            by_path: FxHashMap::default(),
            failed: FxHashMap::default(),
            lookups: Vec::new(),
            names: FxHashSet::default(),
            diagnostics: Vec::new(),
        }
    }

    fn tree(&self, builtin: Builtin) -> &Tree<'a> {
        &self.trees[builtin as usize]
    }

    /// パッケージの表示のパス。ライブラリのディレクトリにモジュールのファイルのパスをつなぐ。
    fn shown(&self, package: PackageId, path: &ModulePath) -> String {
        format!("{}{}", self.packages.shown(package), path.file_path())
    }

    /// `core.Prelude`をモジュール0に、`std.Prelude`をモジュール1に置き、`core.Prelude`のファイルを返す
    /// (docs/spec/modules.mdの「標準ライブラリ」)。
    fn add_preludes(&mut self) -> FileId {
        let prelude = ModulePath(vec![PRELUDE.to_string()]);
        for builtin in [Builtin::Core, Builtin::Std] {
            let loaded = self.builtin_module(builtin, &prelude);
            assert!(
                loaded.is_some(),
                "the package `{}` has Prelude.em",
                builtin.name()
            );
        }
        self.modules[0].tree.file
    }

    /// パッケージ`builtin`の木の根からのパスが`path`のモジュール。まだ読んでいなければ、ここで読んで末尾に足す。
    fn builtin_module(&mut self, builtin: Builtin, path: &ModulePath) -> Option<ModuleId> {
        let origin = ModuleOrigin::Builtin(builtin);
        if let Some(&id) = self.by_path.get(&(origin, path.clone())) {
            return Some(id);
        }
        let tree = self.tree(builtin);
        let index = tree.paths.iter().position(|own| own == path)?;
        let (file, text) = tree.files[index];
        let id = module_id(self.modules.len());
        let name = builtin_name(builtin, path);
        self.by_path.insert((origin, path.clone()), id);
        self.add(
            &name,
            Some(path.clone()),
            builtin_shown(builtin, file),
            text,
            origin,
        );
        Some(id)
    }

    /// 一覧した根のライブラリのモジュールを、モジュールのパスの順に2から登録する。番号を呼ぶ側の一覧の順に依らせない
    /// ためである。importをたどる前に登録するので、ライブラリの中のimportはソースに問い合わせない。パスが`Main`か
    /// `Prelude`のファイルはどのimportも届かないが、読んで検査し、E1030を出す (docs/spec/modules.mdの「ライブラリの検査」)。
    fn add_library(&mut self, modules: &[(ModulePath, &str)]) {
        assert!(
            modules
                .iter()
                .all(|(path, _)| !path.0.is_empty() && path.0.iter().all(|s| module_segment(s))),
            "every library path is a non-empty sequence of module names"
        );
        let mut sorted: Vec<&(ModulePath, &str)> = modules.iter().collect();
        sorted.sort_by(|(left, _), (right, _)| left.cmp(right));
        assert!(
            sorted.windows(2).all(|pair| pair[0].0 != pair[1].0),
            "a library lists each module once"
        );
        let origin = ModuleOrigin::Package(PackageId::ROOT);
        for (path, text) in sorted {
            self.by_path
                .insert((origin, path.clone()), module_id(self.modules.len()));
            let shown = self.shown(PackageId::ROOT, path);
            let name = module_name(self.packages.names(), PackageId::ROOT, path);
            let file = self.add(&name, Some(path.clone()), shown, text, origin);
            if is_prelude(path) || is_main(path) {
                self.diagnostics.push(reserved_file(file, path));
            }
        }
    }

    /// import をたどり終えて、読み込みの結果にする。
    fn finish(mut self, prelude: FileId, entry: Option<FileId>) -> (Loaded, Vec<Diagnostic>) {
        // 見つけたモジュールを `modules` の末尾に足すので、前から順に処理すれば幅優先になる
        let mut next = 0;
        while next < self.modules.len() {
            self.resolve_imports(next);
            next += 1;
        }
        let builtin_paths = [Builtin::Std, Builtin::Core]
            .into_iter()
            .flat_map(|builtin| {
                self.tree(builtin)
                    .paths
                    .iter()
                    .filter(|path| !is_prelude(path))
                    .map(move |path| (builtin, path.dotted()))
            })
            .collect();
        let Loader {
            packages,
            place,
            files,
            modules,
            lookups,
            diagnostics,
            ..
        } = self;
        let loaded = Loaded {
            files,
            prelude,
            entry,
            modules,
            builtin_paths,
            lookups,
            packages: packages.names().clone(),
            test: place.test,
        };
        (loaded, diagnostics)
    }

    /// ユーザーと標準ライブラリのモジュール。ファイルの文法で読む。`module`は`LoadedModule::path`である。
    fn add(
        &mut self,
        name: &str,
        module: Option<ModulePath>,
        path: String,
        text: &str,
        origin: ModuleOrigin,
    ) -> FileId {
        debug_assert!(
            origin.session().is_none(),
            "a session module goes through `add_session`"
        );
        self.add_parsed(name, module, path, text, origin, eml_syntax::parse)
    }

    /// セッションのモジュール。読み方は `form` だけで決める。
    fn add_session(
        &mut self,
        name: &str,
        path: String,
        text: &str,
        origin: ModuleOrigin,
        form: InputForm,
    ) -> FileId {
        let parse = match form {
            InputForm::Typed => eml_syntax::parse_input,
            InputForm::File { .. } => eml_syntax::parse,
            InputForm::Query => eml_syntax::parse_query,
        };
        self.add_parsed(name, None, path, text, origin, parse)
    }

    fn add_parsed(
        &mut self,
        name: &str,
        module: Option<ModulePath>,
        path: String,
        text: &str,
        origin: ModuleOrigin,
        parse: fn(FileId, &str) -> (Parse, Vec<Diagnostic>),
    ) -> FileId {
        // 名前はコードとABIを決めるので、名前が重なると、後の段が別の定義を1つとして扱う。どのビルドでも止める
        // (docs/spec/lir.mdの「エンジンの約束」)
        let inserted = self.names.insert(name.to_string());
        assert!(inserted, "two modules have the name `{name}`");
        let file = self.files.add(path, text);
        let (parse, errors) = parse(file, self.files.text(file));
        self.diagnostics.extend(errors);
        let (tree, stage) = item_tree(file, &parse);
        self.diagnostics.extend(stage);
        // 許しの検査はモジュールごとに1度で、itemはいつもどおり読む。ほかの診断も読み込みの結果も許しに依らない
        // (docs/spec/declarations.mdの「`unsafe`の許し」)
        if !holds(origin, self.packages)
            && let Some(diagnostic) = unsafe_not_permitted(&tree, origin, self.packages.names())
        {
            self.diagnostics.push(diagnostic);
        }
        self.modules.push(LoadedModule {
            name: name.to_string(),
            origin,
            path: module,
            parse,
            tree,
            targets: Vec::new(),
        });
        file
    }

    fn resolve_imports(&mut self, index: usize) {
        // 読んだモジュールを `modules` に足すので、import の並びを借りたままにできない
        let imports = std::mem::take(&mut self.modules[index].tree.imports);
        let file = self.modules[index].tree.file;
        let origin = self.modules[index].origin;
        // エントリとセッションの入力だけがパスを持たない
        let entry = self.modules[index].path.is_none();
        let place = Place::new(self.packages.names(), origin, entry, self.place.test);
        let targets: Vec<ImportTarget> = imports
            .iter()
            .map(|import| self.target(file, place, import))
            .collect();
        let module = &mut self.modules[index];
        module.tree.imports = imports;
        module.targets = targets;
    }

    fn target(&mut self, file: FileId, place: Place<'a>, import: &ImportItem) -> ImportTarget {
        // パスの後ろの構文の誤りはパーサが報告済みである。読めた部分のパスで読むと、書いたつもりと違うモジュールを
        // 黙って取り込むか、E1026 を連鎖させる
        if import.malformed {
            return ImportTarget::Broken;
        }
        // 1つのimportには診断を1つだけ出す。パッケージ、予約、読み込みの順に調べる。パッケージのセグメントがなければ
        // importするモジュールの自分のパッケージを探し、ほかへ代替しない (docs/spec/modules.mdの「import」)
        let reach = match &import.package {
            Some(package) => match place.resolve(&package.name) {
                Some(reach) => reach,
                None => {
                    let text = self.files.text(file);
                    self.diagnostics
                        .push(unknown_package(file, text, place, import, package));
                    return ImportTarget::Broken;
                }
            },
            None => Reach::own(place.origin),
        };
        if let Some(reserved) = self.reserved(reach, import) {
            // ラベルは、importが届くパッケージの表示のパスを示す
            let shown = match reach {
                Reach::Package(package) => self.shown(package, &import.path),
                Reach::Builtin(builtin) => builtin_shown(builtin, &import.path.file_path()),
            };
            self.diagnostics
                .push(reserved_import(file, import, reserved, &shown));
            return ImportTarget::Broken;
        }
        match reach {
            Reach::Builtin(builtin) => self.builtin_target(builtin, file, import, &import.path),
            Reach::Package(package) => self.package_target(package, file, import),
        }
    }

    /// パッケージ`package`のモジュールを指すimport。そのパッケージのライブラリだけを探す。
    fn package_target(
        &mut self,
        package: PackageId,
        file: FileId,
        import: &ImportItem,
    ) -> ImportTarget {
        let origin = ModuleOrigin::Package(package);
        let key = (origin, import.path.clone());
        if let Some(&id) = self.by_path.get(&key) {
            return ImportTarget::Module(id);
        }
        // 1つの鍵は1度だけ問い合わせる。後のimportは覚えた答えを使い、それぞれがE1026を受ける
        // (docs/spec/modules.mdの「モジュール」)
        let error = match self.failed.get(&key) {
            Some(error) => error.clone(),
            None => {
                let answer = self.source.read(package, &import.path);
                self.lookups.push(Lookup {
                    package,
                    path: import.path.clone(),
                    answer: answer.as_ref().map(|_| ()).map_err(Clone::clone),
                });
                match answer {
                    Ok(text) => {
                        let id = module_id(self.modules.len());
                        self.by_path.insert(key, id);
                        let shown = self.shown(package, &import.path);
                        let name = module_name(self.packages.names(), package, &import.path);
                        self.add(&name, Some(import.path.clone()), shown, &text, origin);
                        return ImportTarget::Module(id);
                    }
                    Err(error) => {
                        self.failed.insert(key, error.clone());
                        error
                    }
                }
            }
        };
        let shown = self.shown(package, &import.path);
        let diagnostic = unreadable(file, import, &error, &shown);
        // パッケージのセグメントを書いたimportには、組み込みのパッケージを勧めない
        let builtin = match (&error, &import.package) {
            (ReadError::NotFound, None) => self.builtin_with_path(&import.path),
            _ => None,
        };
        let diagnostic = match builtin {
            Some(builtin) => builtin_help(diagnostic, file, import, builtin),
            None => diagnostic,
        };
        self.diagnostics.push(diagnostic);
        ImportTarget::Broken
    }

    /// `path`をPreludeでないモジュールとして持つ組み込みのパッケージ。`std`を先に調べる。ユーザーの根にないモジュールの
    /// E1026に、組み込みのパッケージのimportを示すために使う (docs/spec/modules.mdの「import」)。
    fn builtin_with_path(&self, path: &ModulePath) -> Option<Builtin> {
        if is_prelude(path) {
            return None;
        }
        [Builtin::Std, Builtin::Core]
            .into_iter()
            .find(|&builtin| self.tree(builtin).paths.contains(path))
    }

    /// `path`はパッケージ`builtin`の木の根からのパスである。
    fn builtin_target(
        &mut self,
        builtin: Builtin,
        file: FileId,
        import: &ImportItem,
        path: &ModulePath,
    ) -> ImportTarget {
        match self.builtin_module(builtin, path) {
            Some(id) => ImportTarget::Module(id),
            None => {
                let shown = builtin_shown(builtin, &path.file_path());
                self.diagnostics
                    .push(unreadable(file, import, &ReadError::NotFound, &shown));
                ImportTarget::Broken
            }
        }
    }

    /// 標準ライブラリのモジュールもPreludeを暗黙に取り込むので、予約した名前の規則はパッケージによらない。エントリの
    /// ファイルは根のライブラリにあるので、エントリの検査は根のパッケージに届くimportだけにかける。
    fn reserved(&self, reach: Reach, import: &ImportItem) -> Option<Reserved> {
        let name = import.path.dotted();
        if name == PRELUDE || name == MAIN {
            Some(Reserved::Name)
        } else if import.qualifier == PRELUDE_QUALIFIER {
            Some(Reserved::PreludeQualifier)
        } else if reach == Reach::Package(PackageId::ROOT)
            && self.place.library_file == Some(import.path.file_path().as_str())
        {
            Some(Reserved::Entry)
        } else {
            None
        }
    }
}

/// パッケージの名前を前に付けたモジュールの名前 (`core.Prelude`、`std.Fs`)。どの層もこの名前を使う
/// (docs/spec/modules.mdの「標準ライブラリ」)。
fn builtin_name(builtin: Builtin, path: &ModulePath) -> String {
    format!("{}.{}", builtin.name(), path.dotted())
}

/// E1064。助けは当たる最初の1つで、(1) セグメントが場所の自分のパッケージの名前、(2) 見えるキーが届くパッケージの
/// 名前、(3) 根のパッケージの場所から見えないテストだけの依存のキー、(4) 見えないパッケージの名前、の順に調べる
/// (docs/implementation/diagnostics.mdの「番号ごとの出し方」)。`text`はimportするモジュールの本文である。
fn unknown_package(
    file: FileId,
    text: &str,
    place: Place,
    import: &ImportItem,
    package: &PackageRef,
) -> Diagnostic {
    let name = package.name.as_str();
    let path = import.path.dotted();
    let diagnostic = Diagnostic::error(
        codes::UNKNOWN_PACKAGE,
        format!("cannot find package `{name}`"),
        Label::new(
            file,
            package.range,
            format!("this package has no dependency `{name}`"),
        ),
    );
    let own = Reach::own(place.origin);
    if place.name(own) == Some(name) {
        let diagnostic = diagnostic.with_help(format!(
            "`{name}` is this package; import its modules without the prefix: `import {path}`"
        ));
        // `.`の前に空白があればパーサがE0010を出しており、`k.`だけを消す範囲が決まらないので、fixを付けない
        let end = package.range.end();
        if !text[usize::from(end)..].starts_with('.') {
            return diagnostic;
        }
        let edit = TextEdit {
            file,
            range: TextRange::new(package.range.start(), end + TextSize::of('.')),
            replacement: String::new(),
        };
        return diagnostic.with_fix(format!("remove the prefix `{name}.`"), vec![edit]);
    }
    if let Some((key, _)) = place
        .keys()
        .find(|&(_, reach)| place.name(reach) == Some(name))
    {
        let edit = TextEdit {
            file,
            range: package.range,
            replacement: key.to_string(),
        };
        return diagnostic
            .with_help(format!(
                "this package names the package `{name}` as `{key}`; write `import {key}.{path}`"
            ))
            .with_fix(format!("write `{key}`"), vec![edit]);
    }
    let packages = place.packages;
    if own == Reach::Package(PackageId::ROOT)
        && packages
            .dev()
            .iter()
            .any(|dependency| dependency.key == name)
    {
        return diagnostic.with_help(format!(
            "`{name}` is a test-only dependency of this package, which this module cannot import"
        ));
    }
    if (0..packages.len()).any(|index| packages.name(PackageId::new(index)) == Some(name)) {
        return diagnostic.with_help(format!(
            "the package `{name}` is not a dependency of this package; add it to this package's dependencies"
        ));
    }
    diagnostic
}

/// E1065。許しのないパッケージのモジュールの、Cの宣言 (`extern "C"`の関数と`data`) と`link`のitemのうち、ソースの順で
/// 最初のものに1つだけ出す。文は要求だけから組み立てる (docs/implementation/diagnostics.mdの「番号ごとの出し方」)。
fn unsafe_not_permitted(
    tree: &ItemTree,
    origin: ModuleOrigin,
    packages: &PackageNames,
) -> Option<Diagnostic> {
    // 宣言のラベルは`extern`からABIの文字列の終わりまでである
    let declaration = |keyword: Option<TextRange>, (_, abi): &(String, TextRange)| {
        keyword.map_or(*abi, |keyword| keyword.cover(*abi))
    };
    let declarations = tree
        .functions
        .iter()
        .filter_map(|function| function.signature.as_ref())
        .filter_map(|signature| {
            let abi = signature.abi.as_ref()?;
            Some(declaration(signature.extern_keyword, abi))
        })
        .chain(tree.data.iter().filter_map(|data| {
            let abi = data.abi.as_ref()?;
            Some(declaration(data.extern_keyword, abi))
        }))
        .map(|range| (range, "`extern \"C\"` needs the `unsafe` permission"));
    let links = tree
        .links
        .iter()
        .map(|link| (link.range, "`link` needs the `unsafe` permission"));
    let (range, label) = declarations
        .chain(links)
        .min_by_key(|(range, _)| range.start())?;
    let (name, help) = match origin {
        ModuleOrigin::Builtin(builtin) => (builtin.name(), None),
        ModuleOrigin::Package(package) => {
            let name = packages
                .name(package)
                .expect("a package other than the root has a name");
            let help = match packages
                .deps(PackageId::ROOT)
                .iter()
                .chain(packages.dev())
                .find(|dependency| dependency.package == package)
            {
                Some(dependency) => format!(
                    "the root package grants it with `unsafe = true` on its dependency `{}`",
                    dependency.key
                ),
                None => format!(
                    "the root package grants it by listing `{name}` among its dependencies with `unsafe = true`"
                ),
            };
            (name, Some(help))
        }
        ModuleOrigin::Session(_) => unreachable!("a session holds the `unsafe` permission"),
    };
    let diagnostic = Diagnostic::error(
        codes::UNSAFE_NOT_PERMITTED,
        format!("the package `{name}` does not have the `unsafe` permission"),
        Label::new(tree.file, range, label),
    );
    Some(match help {
        Some(help) => diagnostic.with_help(help),
        None => diagnostic,
    })
}

fn is_prelude(path: &ModulePath) -> bool {
    matches!(path.0.as_slice(), [only] if only == PRELUDE)
}

fn is_main(path: &ModulePath) -> bool {
    matches!(path.0.as_slice(), [only] if only == MAIN)
}

/// E1026の組み込みの助け。書いたパスを`b.P`に置き換えるfixを付ける (docs/implementation/diagnostics.mdの
/// 「番号ごとの出し方」)。
fn builtin_help(
    diagnostic: Diagnostic,
    file: FileId,
    import: &ImportItem,
    builtin: Builtin,
) -> Diagnostic {
    let module = builtin_name(builtin, &import.path);
    let edit = TextEdit {
        file,
        range: import.path_range,
        replacement: module.clone(),
    };
    diagnostic
        .with_help(format!(
            "the standard library's module is `{module}`; write `import {module}`"
        ))
        .with_fix(format!("write `import {module}`"), vec![edit])
}

fn reserved_import(
    file: FileId,
    import: &ImportItem,
    reserved: Reserved,
    shown: &str,
) -> Diagnostic {
    let label = |message: String| Label::new(file, import.range, message);
    match reserved {
        Reserved::Name => {
            let name = import.written();
            let why = if import.path.dotted() == MAIN {
                format!("`{MAIN}` is the name of the entry module")
            } else {
                "the Prelude is imported implicitly".to_string()
            };
            Diagnostic::error(
                codes::RESERVED_MODULE,
                format!("the module `{name}` is reserved"),
                label(why),
            )
        }
        Reserved::PreludeQualifier => Diagnostic::error(
            codes::RESERVED_MODULE,
            format!("the qualifier `{PRELUDE_QUALIFIER}` is reserved"),
            label(format!(
                "`{PRELUDE_QUALIFIER}` always qualifies the names of the Prelude"
            )),
        )
        .with_help("choose another qualifier with `as`"),
        Reserved::Entry => Diagnostic::error(
            codes::RESERVED_MODULE,
            "the entry module cannot be imported",
            label(format!("`{shown}` is the entry file")),
        ),
    }
}

/// ライブラリのファイルのパスが予約したモジュールのパスである。ファイルに書いた位置はないので、先頭の空の範囲を指す
/// (docs/implementation/diagnostics.mdの「番号ごとの出し方」)。
fn reserved_file(file: FileId, path: &ModulePath) -> Diagnostic {
    Diagnostic::error(
        codes::RESERVED_MODULE,
        format!("the module `{}` is reserved", path.dotted()),
        Label::new(
            file,
            TextRange::empty(TextSize::from(0)),
            "no import can reach a module with this name; rename the file",
        ),
    )
}

fn unreadable(file: FileId, import: &ImportItem, error: &ReadError, shown: &str) -> Diagnostic {
    let module = import.written();
    let (message, label) = match error {
        ReadError::NotFound => (
            format!("cannot find module `{module}`"),
            format!("there is no file `{shown}`"),
        ),
        ReadError::CaseMismatch { actual } => (
            format!(
                "cannot read module `{module}`: the file is named `{actual}`, and module paths match the case of file names exactly"
            ),
            format!("`{shown}` cannot be read"),
        ),
        ReadError::Unreadable(kind) => {
            let reason = match kind {
                Unreadable::NotUtf8 => "the file is not valid UTF-8",
                Unreadable::NotAFile => "it is not a regular file",
                Unreadable::Denied => "permission denied",
                Unreadable::Other => "the file system reported an error",
            };
            (
                format!("cannot read module `{module}`: {reason}"),
                format!("`{shown}` cannot be read"),
            )
        }
    };
    Diagnostic::error(
        codes::MODULE_NOT_FOUND,
        message,
        Label::new(file, import.path_range, label),
    )
}
