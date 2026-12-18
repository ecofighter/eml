//! 読み込みの段 (docs/implementation/architecture.md の「`eml_hir` の内部」)。埋め込んだ標準ライブラリとエントリを登録し、
//! import を宣言の順に幅優先でたどって、モジュールの列を作る。ファイルの読み方は `ModuleSource` で受け取り、この段は IO を
//! 持たない。同じ読み方を渡せば同じ結果を返すので、診断の並びも安定する。

use eml_diagnostics::{Diagnostic, FileId, Label, SourceFiles, TextEdit, TextRange, TextSize};
use eml_syntax::Parse;
use rustc_hash::FxHashMap;

use crate::codes;
use crate::def_map::module_id;
use crate::item_tree::{ImportItem, ItemTree, ModulePath, PackageRef, item_tree};
use crate::program::{Builtin, ModuleId, ModuleOrigin};
use crate::{CORE, STD};

/// 2つのPreludeの、パッケージの中のパス。
const PRELUDE: &str = "Prelude";
/// ソースの暗黙の修飾子。2つのPreludeのどちらにも届く (docs/spec/modules.mdの「Prelude」)。
pub(crate) const PRELUDE_QUALIFIER: &str = "Prelude";
const MAIN: &str = "Main";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    NotFound,
    /// 読めない理由 (UTF-8 でない、IO の誤り)。E1026 のメッセージに書く。
    Unreadable(String),
}

/// 根からの相対パスでモジュールの本文を読む。IO は実装だけが持つ。
pub trait ModuleSource {
    fn read(&self, path: &ModulePath) -> Result<String, ReadError>;
}

/// メモリの上の (根からの相対パス, 本文) の並び。テストと、ほかのファイルを読まない入力が、ファイルシステムの代わりに
/// 渡す。CLI と同じ読み込みの段を通すためである。
pub struct MemorySource<'a>(pub &'a [(&'a str, &'a str)]);

impl ModuleSource for MemorySource<'_> {
    fn read(&self, path: &ModulePath) -> Result<String, ReadError> {
        let wanted = path.file_path();
        self.0
            .iter()
            .find(|(file, _)| *file == wanted)
            .map(|(_, text)| text.to_string())
            .ok_or(ReadError::NotFound)
    }
}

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
    /// パッケージの木か利用者の根からのモジュールのパス (`Fs`、`Report.Csv`)。エントリとセッションの入力では`None`。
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
    pub entry: FileId,
    /// 番号が`ModuleId`で、`FileId`の番号とも一致する。0が`core.Prelude`、1が`std.Prelude`、2がエントリで、その後に
    /// importをたどって見つけた順に、標準ライブラリのモジュールとユーザーのモジュールが並ぶ。セッション (`load_session`)
    /// では、2からセッションのモジュールが入力の順に並び、最後の今の入力がエントリである。その後に、見つけた順のモジュールが
    /// 続く (docs/spec/modules.mdの「標準ライブラリ」)。
    pub modules: Vec<LoadedModule>,
    /// 埋め込んだ`std`と`core`のモジュールのパス (`Fs`)。この順に並び、読み込まなかったものも含み、Preludeは除く。
    /// importのない修飾子のE1031に、足すimportを示すために使う (docs/spec/modules.mdの「名前の解決」)。
    pub builtin_paths: Vec<(Builtin, String)>,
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

/// セッションのimportが読んだユーザーのモジュールの本文。後の入力でも同じモジュールを読むために持つ。ディスクのファイルが
/// 変わっても、セッションの中のモジュールは変わらない。読み直すと、同じ名前の関数が違うコードになるためである
/// (docs/spec/modules.mdの「REPL のセッション」)。
#[derive(Debug, Clone, Default)]
pub struct ImportCache {
    entries: FxHashMap<ModulePath, String>,
}

impl ImportCache {
    /// `other`の項目を足す。REPLは、入力を受け付けなかったときも、その入力のプログラムをマシンに読み込んだなら、その
    /// 入力で読んだものを足す。
    pub fn extend(&mut self, other: ImportCache) {
        self.entries.extend(other.entries);
    }

    pub fn contains(&self, path: &ModulePath) -> bool {
        self.entries.contains_key(path)
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// 埋め込んだ標準ライブラリ (`CORE`と`STD`) で`load_with_std`を呼ぶ。診断は構文解析、`ItemTree`、E1026、E1030のもの。
pub fn load(
    entry_path: &str,
    entry_text: &str,
    source: &dyn ModuleSource,
) -> (Loaded, Vec<Diagnostic>) {
    load_with_std(CORE, STD, entry_path, entry_text, source)
}

/// 標準ライブラリの2つの木`core`と`std`を、それぞれ`(ファイル名, 本文)`の並びで受け取る`load`。テストが標準ライブラリを
/// 差し替えられるようにするため。どちらの並びも`Prelude.em`を含める。externの索引が2つのPreludeの行を引くので、足りないと
/// `def_map`がpanicする。標準ライブラリのモジュールは、importしたものだけを読み込む (docs/spec/modules.mdの「標準ライブラリ」)。
pub fn load_with_std(
    core: &[(&str, &str)],
    std: &[(&str, &str)],
    entry_path: &str,
    entry_text: &str,
    source: &dyn ModuleSource,
) -> (Loaded, Vec<Diagnostic>) {
    let (root, entry_file) = split_path(entry_path);
    let cache = ImportCache::default();
    let mut loader = Loader::new([core, std], root, entry_file, source, &cache);
    let prelude = loader.add_preludes();
    let entry = loader.add(
        MAIN,
        None,
        entry_path.to_string(),
        entry_text,
        ModuleOrigin::User,
    );
    let (loaded, diagnostics, _) = loader.finish(prelude, entry);
    (loaded, diagnostics)
}

/// REPL のセッションを読む。受け付けた入力と今の入力 (最後) をセッションのモジュールにし、今の入力をエントリにする
/// (docs/spec/modules.md の「REPL のセッション」)。`file` は `:load` のファイルの表示のパスで、import の根はその最後の
/// `/` までである。ファイルがなければ根は空である。ユーザーの import は、`cache` にあればその先と本文を使い、なければ
/// `source` から読む。返す `ImportCache` は、この呼び出しで新しく読んだものだけを持つ。
pub fn load_session(
    core: &[(&str, &str)],
    std: &[(&str, &str)],
    inputs: &[SessionInput<'_>],
    file: Option<&str>,
    source: &dyn ModuleSource,
    cache: &ImportCache,
) -> (Loaded, Vec<Diagnostic>, ImportCache) {
    // エントリのファイルは `:load` のファイルで、なければ空である。依存先と後の入力がそれを import すると E1030 になる
    let (root, entry_file) = file.map_or(("", ""), split_path);
    let mut loader = Loader::new([core, std], root, entry_file, source, cache);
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
    let entry = entry.expect("a session has the current input");
    loader.finish(prelude, entry)
}

/// 表示のパスを、import の根 (最後の `/` まで。なければ空) とファイル名に分ける。
fn split_path(path: &str) -> (&str, &str) {
    path.split_at(path.rfind('/').map_or(0, |slash| slash + 1))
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
    /// エントリの表示のパスのディレクトリ (`/` で終わるか空)。根はエントリのファイルのディレクトリである
    /// (docs/spec/modules.md の「モジュール」)。
    root: &'a str,
    entry_file: &'a str,
    source: &'a dyn ModuleSource,
    files: SourceFiles,
    modules: Vec<LoadedModule>,
    /// 読んだモジュール。パッケージが違えば同じパスのモジュールがありうるので、出どころと組にする。
    by_path: FxHashMap<(ModuleOrigin, ModulePath), ModuleId>,
    diagnostics: Vec<Diagnostic>,
    /// セッションの前の入力までに読んだ import。ファイルの読み込みでは空である。
    cache: &'a ImportCache,
    /// この読み込みで新しく読んだ import。
    read: ImportCache,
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
        root: &'a str,
        entry_file: &'a str,
        source: &'a dyn ModuleSource,
        cache: &'a ImportCache,
    ) -> Loader<'a> {
        Loader {
            trees: trees.map(|files| Tree {
                files,
                paths: files.iter().map(|&(file, _)| builtin_path(file)).collect(),
            }),
            root,
            entry_file,
            source,
            files: SourceFiles::new(),
            modules: Vec::new(),
            by_path: FxHashMap::default(),
            diagnostics: Vec::new(),
            cache,
            read: ImportCache::default(),
        }
    }

    fn tree(&self, builtin: Builtin) -> &Tree<'a> {
        &self.trees[builtin as usize]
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

    /// import をたどり終えて、読み込みの結果にする。
    fn finish(mut self, prelude: FileId, entry: FileId) -> (Loaded, Vec<Diagnostic>, ImportCache) {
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
            files,
            modules,
            diagnostics,
            read,
            ..
        } = self;
        let loaded = Loaded {
            files,
            prelude,
            entry,
            modules,
            builtin_paths,
        };
        (loaded, diagnostics, read)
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
        let file = self.files.add(path, text);
        let (parse, errors) = parse(file, self.files.text(file));
        self.diagnostics.extend(errors);
        let (tree, stage) = item_tree(file, &parse);
        self.diagnostics.extend(stage);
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
        let targets: Vec<ImportTarget> = imports
            .iter()
            .map(|import| self.target(file, origin, import))
            .collect();
        let module = &mut self.modules[index];
        module.tree.imports = imports;
        module.targets = targets;
    }

    fn target(&mut self, file: FileId, origin: ModuleOrigin, import: &ImportItem) -> ImportTarget {
        // パスの後ろの構文の誤りはパーサが報告済みである。読めた部分のパスで読むと、書いたつもりと違うモジュールを
        // 黙って取り込むか、E1026 を連鎖させる
        if import.malformed {
            return ImportTarget::Broken;
        }
        // 1つのimportには診断を1つだけ出す。パッケージ、予約、読み込みの順に調べる (docs/spec/modules.mdの「import」)
        let package = match &import.package {
            Some(package) => match visible_package(origin, &package.name) {
                Some(builtin) => Some(builtin),
                None => {
                    let text = self.files.text(file);
                    self.diagnostics
                        .push(unknown_package(file, text, origin, import, package));
                    return ImportTarget::Broken;
                }
            },
            None => None,
        };
        if let Some(reserved) = self.reserved(origin, import) {
            let shown = format!("{}{}", self.root, import.path.file_path());
            self.diagnostics
                .push(reserved_import(file, import, reserved, &shown));
            return ImportTarget::Broken;
        }
        // パッケージのセグメントがなければ、importするモジュールの自分のパッケージを探し、ほかへ代替しない
        // (docs/spec/modules.mdの「import」)
        match (package, origin) {
            (Some(builtin), _) | (None, ModuleOrigin::Builtin(builtin)) => {
                self.builtin_target(builtin, file, import, &import.path)
            }
            (None, ModuleOrigin::User | ModuleOrigin::Session(_)) => self.user_target(file, import),
        }
    }

    /// ユーザーのモジュールの、パッケージのセグメントのないimport。ユーザーの根だけを探す。
    fn user_target(&mut self, file: FileId, import: &ImportItem) -> ImportTarget {
        let shown = format!("{}{}", self.root, import.path.file_path());
        let key = (ModuleOrigin::User, import.path.clone());
        if let Some(&id) = self.by_path.get(&key) {
            return ImportTarget::Module(id);
        }
        match self.read_user(&import.path) {
            Ok(text) => {
                let id = module_id(self.modules.len());
                self.by_path.insert(key, id);
                self.remember(&import.path, text.clone());
                self.add(
                    &import.path.dotted(),
                    Some(import.path.clone()),
                    shown,
                    &text,
                    ModuleOrigin::User,
                );
                ImportTarget::Module(id)
            }
            Err(ReadError::NotFound) => {
                let diagnostic = unreadable(file, import, &ReadError::NotFound, &shown);
                let diagnostic = match self.builtin_with_path(&import.path) {
                    Some(builtin) => builtin_help(diagnostic, file, import, builtin),
                    None => diagnostic,
                };
                self.diagnostics.push(diagnostic);
                ImportTarget::Broken
            }
            Err(error) => {
                self.diagnostics
                    .push(unreadable(file, import, &error, &shown));
                ImportTarget::Broken
            }
        }
    }

    /// セッションの前の入力までに読んだものがあればそれを使い、なければ`source`から読む。
    fn read_user(&self, path: &ModulePath) -> Result<String, ReadError> {
        match self.cache.entries.get(path) {
            Some(text) => Ok(text.clone()),
            None => self.source.read(path),
        }
    }

    /// 前の入力までのキャッシュにない import だけを、この読み込みで新しく読んだものとして覚える。
    fn remember(&mut self, path: &ModulePath, text: String) {
        if !self.cache.contains(path) {
            self.read.entries.insert(path.clone(), text);
        }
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

    /// 標準ライブラリのモジュールも Prelude を暗黙に取り込むので、予約した名前の規則は出どころによらない。エントリの
    /// ファイルはユーザーの根にあり、標準ライブラリの import は根を探さないので、エントリの検査はユーザーの import だけに
    /// かける。
    fn reserved(&self, origin: ModuleOrigin, import: &ImportItem) -> Option<Reserved> {
        let name = import.path.dotted();
        // パッケージのセグメントのあるimportは組み込みのパッケージを指すので、エントリのファイルに届かない
        let bare = import.package.is_none();
        if name == PRELUDE || name == MAIN {
            Some(Reserved::Name)
        } else if import.qualifier == PRELUDE_QUALIFIER {
            Some(Reserved::PreludeQualifier)
        } else if bare && !origin.is_builtin() && import.path.file_path() == self.entry_file {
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

/// importするモジュールに見えるパッケージのキーなら、その組み込みのパッケージ。`core`は`core`のほかのどのモジュール
/// にも、`std`は`core`と`std`のほかのどのモジュールにも見える。組み込みのパッケージの中では、自分の名前はキーでない
/// (docs/spec/modules.mdの「import」)。
fn visible_package(origin: ModuleOrigin, name: &str) -> Option<Builtin> {
    let builtin = [Builtin::Core, Builtin::Std]
        .into_iter()
        .find(|builtin| builtin.name() == name)?;
    let visible = match origin {
        ModuleOrigin::Builtin(Builtin::Core) => false,
        ModuleOrigin::Builtin(Builtin::Std) => builtin == Builtin::Core,
        ModuleOrigin::User | ModuleOrigin::Session(_) => true,
    };
    visible.then_some(builtin)
}

/// E1064。セグメントが自分のパッケージの名前なら、前置きを外したimportを示し、fixが`k.`を消す。別名と並びはそのまま
/// 残る (docs/implementation/diagnostics.mdの「番号ごとの出し方」)。`text`はimportするモジュールの本文である。
fn unknown_package(
    file: FileId,
    text: &str,
    origin: ModuleOrigin,
    import: &ImportItem,
    package: &PackageRef,
) -> Diagnostic {
    let name = &package.name;
    let diagnostic = Diagnostic::error(
        codes::UNKNOWN_PACKAGE,
        format!("cannot find package `{name}`"),
        Label::new(
            file,
            package.range,
            format!("this package has no dependency `{name}`"),
        ),
    );
    match origin {
        ModuleOrigin::Builtin(builtin) if builtin.name() == name => {
            let path = import.path.dotted();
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
            diagnostic.with_fix(format!("remove the prefix `{name}.`"), vec![edit])
        }
        _ => diagnostic,
    }
}

fn is_prelude(path: &ModulePath) -> bool {
    matches!(path.0.as_slice(), [only] if only == PRELUDE)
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

fn unreadable(file: FileId, import: &ImportItem, error: &ReadError, shown: &str) -> Diagnostic {
    let module = import.written();
    let (message, label) = match error {
        ReadError::NotFound => (
            format!("cannot find module `{module}`"),
            format!("there is no file `{shown}`"),
        ),
        ReadError::Unreadable(reason) => (
            format!("cannot read module `{module}`: {reason}"),
            format!("`{shown}` cannot be read"),
        ),
    };
    Diagnostic::error(
        codes::MODULE_NOT_FOUND,
        message,
        Label::new(file, import.path_range, label),
    )
}
