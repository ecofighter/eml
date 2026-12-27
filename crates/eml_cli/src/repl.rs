//! REPLのセッション。入力ごとにセッション全体を前端から検査し直し、まだない名前の関数だけを、入力をまたいで持つ
//! `NativeSession`のマシンに追記する (docs/spec/modules.mdの「REPLのセッション」、docs/spec/native.mdの「セッション」)。
//! 診断は各段階が作り、ここは段階をつなぐだけである。

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Arc;

use eml_clink::{LinkError, Linker, SessionSymbols};
use eml_diagnostics::{Diagnostic, SourceFiles, TextSize, has_errors};
use eml_hir::{
    EntryPlace, FunctionId, FunctionKind, ImportCache, InputForm, InputKind, ModuleSource,
    Packages, SessionInput,
};
use eml_jit::{NativeSession, Options};
use eml_sched::config::RunConfig;
use eml_sched::error::{RunFault, RuntimeError, SourceLocation};
use eml_sched::{Control, HostRef};
use eml_types::{InputDisplay, InstanceNode, TypedProgram};

use crate::{Session, pretty};

/// 結果を整形する既定の幅と、いちばん狭い幅 (docs/spec/repl.md の「結果の表示」)。
const DEFAULT_WIDTH: usize = 80;
const MIN_WIDTH: usize = 20;

/// REPL のセッション。端末は `eml repl` で、`terminal.rs` が使う。
pub struct Repl {
    control: Arc<Control>,
    /// セッションのパッケージの表。`NativeSession`と同じだけ生き、取り替える関数はない。表が変わらないので、モジュールの
    /// 鍵は入力をまたいで同じ正式な名前を持ち、`cache`の固定がその名前のテキストを決める
    /// (docs/spec/modules.mdの「REPL のセッション」)。
    packages: Packages,
    source: Box<dyn ModuleSource + Send>,
    /// `:load`のファイル。ファイルを受け付けたかによらず持つ。
    file: Option<File>,
    session: NativeSession,
    /// 整形した結果の行を書くHost。セッションのrunと同じHostである。
    host: HostRef,
    /// 入力ごとにCの関数をつなぐ。開いたライブラリを、セッションの間持ち続ける。
    linker: Linker,
    /// セッションでつないだCの記号のアドレス。後の入力はまずここから引くので、前の入力がつないだ記号は同じアドレスの
    /// ままになる (docs/spec/native.mdの「ライブラリと記号」)。
    symbols: SessionSymbols,
    /// 受け付けた定義と `let` の入力。式の入力は後の入力から参照されないので持たない。
    accepted: Vec<Accepted>,
    cache: ImportCache,
    /// 最後に受け付けた入力か、実行のコードに入った最後の入力の時点の一様な位置。
    uniform: BTreeMap<UniformKey, Positions>,
    /// 受け付けた入力までに読んだファイルのパス。セッション全体を入力ごとに検査し直すので、前の入力の警告を繰り返さない
    /// ために使う。
    shown: HashSet<String>,
    next_input: u32,
    /// 続けられない誤りの後は、ヒープを信用できないので実行しない。
    broken: bool,
    /// 結果を整形する幅。
    width: usize,
}

/// `:load`のファイルのセッションを作るもの。`eml run`がこのファイルをエントリとして読むときと同じ表と置き場所を持つ
/// (docs/spec/repl.mdの「ファイルの読み込み」)。
#[derive(Debug, Clone)]
pub struct ReplFile<'a> {
    /// セッションのパッケージの表。
    pub packages: Packages,
    /// ファイルの表示のパス。
    pub path: &'a str,
    pub text: &'a str,
    /// ファイルの置き場所。根のライブラリの中のファイルか、テストのエントリか。
    pub place: EntryPlace<'a>,
}

impl<'a> ReplFile<'a> {
    /// 1つのファイルの形。表と置き場所は`eml_hir::single_file`が決める。
    pub fn single(path: &'a str, text: &'a str) -> ReplFile<'a> {
        let (packages, place) = eml_hir::single_file(path);
        ReplFile {
            packages,
            path,
            text,
            place,
        }
    }
}

/// `:load`のファイルの表示のパスと置き場所。
struct File {
    path: String,
    /// `EntryPlace::library_file`。
    library_file: Option<String>,
    /// `EntryPlace::test`。
    test: bool,
}

struct Accepted {
    number: u32,
    text: String,
    /// `:load` のファイルの入力だけが `Some` で、ファイルの表示のパスを持つ。
    path: Option<String>,
}

/// 式の入力の結果の書き方。`Repl::run` が、実行の返した文字列を整形して書く (docs/spec/repl.md の「結果の表示」)。
struct Shown {
    /// `Show` を持たない型なら ` : T`、持つ型なら空。
    suffix: String,
    /// 書けなかったときの誤りの位置。入力の式の先頭である。
    at: SourceLocation,
}

/// `evaluate` が読む入力の形。問い合わせは `type_of` が別に作る。
#[derive(Clone, Copy)]
enum Form {
    Typed,
    File,
}

#[derive(Debug)]
pub struct Evaluated {
    /// 誤りと、この入力で初めて読んだファイルの警告。
    pub diagnostics: Vec<Diagnostic>,
    /// `diagnostics` の位置を表示するためのファイル。番号は `eval` ごとに振り直す。
    pub files: SourceFiles,
    pub outcome: Outcome,
}

/// `:type` の結果。
#[derive(Debug)]
pub struct Typed {
    /// 誤りと、受け付けた入力までに読んでいないファイルの警告。
    pub diagnostics: Vec<Diagnostic>,
    pub files: SourceFiles,
    /// 誤りがなければ `Show a => a -> String` の形の型。
    pub ty: Option<String>,
}

impl Evaluated {
    fn without_files(outcome: Outcome) -> Evaluated {
        Evaluated {
            diagnostics: Vec::new(),
            files: SourceFiles::new(),
            outcome,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// 空かコメントだけの入力。入力の番号も進めない。
    Empty,
    Accepted,
    /// 診断に誤りがある。セッションは変わらない。
    Rejected,
    /// 実行を始める前に割り込まれた。セッションは変わらない (docs/spec/repl.md の「割り込み」)。
    Interrupted,
    /// `exit`で終わった。実行時エラーと同じく受け入れず、`let`の束縛も作らない。ヒープには片付けていないタスクの
    /// 物体が残りうるので、セッションが回復する (docs/spec/repl.mdの「割り込みと実行時エラー」)。
    Exited(i64),
    /// 続けられる実行時エラー。`let` の束縛は作らない。
    Failed(RuntimeError),
    /// C の関数をつなげなかった。何も読み込まず、セッションは変わらない (docs/spec/repl.md の「C の関数」)。
    Unlinked(LinkError),
    /// 下ろしたプログラムがLIRの上限を超える。何も読み込まず、セッションは変わらない
    /// (docs/spec/repl.mdの「結果の表示」)。
    OverLimit(eml_lir::LimitError),
    /// 続けられない誤り (ヒープの誤り、内部の誤り、`NativeSession::extend`の誤り)。後の`eval`も実行しない。
    Broken(RuntimeError),
}

#[derive(Debug)]
pub struct Closed {
    /// 検査モードで、根を手放した後に残った物体と、根を手放すときの誤り。速いモードでは誤りがなければ `None` である。
    pub leaks: Option<RuntimeError>,
}

impl Repl {
    /// 空のセッション。モジュールは`packages`の表で引き、`source`から読む。
    pub fn new(
        config: &RunConfig,
        packages: Packages,
        source: Box<dyn ModuleSource + Send>,
        host: HostRef,
    ) -> Repl {
        Repl {
            control: Arc::clone(&config.control),
            packages,
            source,
            file: None,
            session: NativeSession::new(config, host.clone()),
            host,
            linker: Linker::new(Vec::new()),
            symbols: SessionSymbols::default(),
            accepted: Vec::new(),
            cache: ImportCache::default(),
            uniform: BTreeMap::new(),
            shown: HashSet::new(),
            next_input: 1,
            broken: false,
            width: DEFAULT_WIDTH,
        }
    }

    /// ファイルを最初の入力とする新しいセッションを作り、ファイルを評価する。セッションは`file`の表と置き場所を使い、
    /// `source`はその表のモジュールを読む。
    /// ファイルを途中の入力として足すAPIは作らない。前の入力がimportしたモジュールとファイルが同じになる場合や、表と
    /// ファイルの置き場所が食い違う場合が出るためである (docs/spec/repl.mdの「ファイルの読み込み」)。
    ///
    /// `linker`は、ファイルの入力より前に入れておかないと`--link`の上書きがファイルに効かないので、引数で受ける。
    pub fn with_file(
        config: &RunConfig,
        file: ReplFile<'_>,
        source: Box<dyn ModuleSource + Send>,
        host: HostRef,
        linker: Linker,
    ) -> (Repl, Evaluated) {
        let mut repl = Repl::new(config, file.packages, source, host).with_linker(linker);
        repl.file = Some(File {
            path: file.path.to_string(),
            library_file: file.place.library_file.map(str::to_string),
            test: file.place.test,
        });
        let evaluated = repl.evaluate(file.text, Form::File);
        (repl, evaluated)
    }

    /// 既定の linker は何も上書きせず、記号も登録しない。
    pub fn with_linker(self, linker: Linker) -> Repl {
        Repl { linker, ..self }
    }

    /// 結果を整形する幅を変える。20 より狭い幅は 20 にする。端末は列の数を渡す。
    pub fn set_width(&mut self, width: usize) {
        self.width = width.max(MIN_WIDTH);
    }

    pub fn eval(&mut self, text: &str) -> Evaluated {
        self.evaluate(text, Form::Typed)
    }

    /// `text`を`:type`の問い合わせとしてセッションに対して検査する。loweringも実行もせず、入力を受け付けず、番号も
    /// 進めない。番号は次の入力の番号を使う。問い合わせはマシンに追記しないので、同じ番号の`input$N`と食い違わない。
    /// 続けられない誤りの後のセッションでも検査する。前端だけを使い、ヒープに触れないためである
    /// (docs/spec/repl.md の「型の表示」)。
    pub fn type_of(&self, text: &str) -> Typed {
        // 入力を待つ間に立った割り込みで止めないため、`eval` と同じく始めに下ろす
        self.control.clear();
        let mut inputs = self.session_inputs();
        inputs.push(SessionInput {
            number: self.next_input,
            text,
            form: InputForm::Query,
        });
        let session = self.load(&inputs);
        let checked = session.check();
        let diagnostics = self.reported(checked.diagnostics, session.files());
        // 線形性、網羅性、E2012 は型の文字列を作った後で報告するので、診断で決める
        let ty = if has_errors(&diagnostics) {
            None
        } else {
            checked.typed.query
        };
        Typed {
            diagnostics,
            files: session.into_files(),
            ty,
        }
    }

    /// セッションを読む。入力は根のパッケージのモジュールで、置き場所は`:load`のファイルのものである
    /// (docs/spec/modules.mdの「REPL のセッション」)。
    fn load(&self, inputs: &[SessionInput]) -> Session {
        let place = match &self.file {
            Some(file) => EntryPlace {
                library_file: file.library_file.as_deref(),
                test: file.test,
            },
            None => EntryPlace::default(),
        };
        // 固定したテキストを重ねたソースは自分の写ししか返せないので、下のソースの写しはここで取る
        let below = self.source.snapshot();
        let source = self.cache.over(&*below);
        Session::load_session(&self.packages, inputs, place, &source)
    }

    fn evaluate(&mut self, text: &str, form: Form) -> Evaluated {
        // 前の入力で立った止める理由のビットを下ろす。確保量の上限で止まると `MEMORY` のビットが残り、後の入力が
        // すべて止まるため (docs/spec/object-model.md の「実行の制御」)
        self.control.clear();
        // 入力の番号を進めずに何もしないので、読み込みの前に調べる
        if eml_syntax::only_trivia(text) {
            return Evaluated::without_files(Outcome::Empty);
        }
        if self.broken {
            return Evaluated::without_files(Outcome::Broken(broken_session()));
        }
        // 受け付けなかった入力の番号も使い回さない。マシンにすでに追記した`input$N`と同じ名前で、違うコードが
        // できるため。`let`の根の番号は入力の番号なので、根の番号も使い回さない
        let number = self.next_input;
        self.next_input += 1;
        let mut inputs = self.session_inputs();
        inputs.push(SessionInput {
            number,
            text,
            form: match form {
                Form::Typed => InputForm::Typed,
                Form::File => InputForm::File {
                    path: &self.file.as_ref().expect("a file input has a path").path,
                },
            },
        });
        let session = self.load(&inputs);
        let checked = session.check();
        let mut diagnostics = self.reported(checked.diagnostics, session.files());
        let mut uniform = BTreeMap::new();
        if !has_errors(&diagnostics) {
            uniform = uniform_positions(&checked.program, &checked.typed);
            if let Some(name) = first_change(&self.uniform, &uniform) {
                diagnostics.push(eml_types::input_changes_uniform(
                    session.entry().expect("a session has the current input"),
                    TextSize::of(text),
                    name,
                ));
            }
        }
        // 入力の種類は HIR から読む。item の並びは入力の関数を持たない
        let input = checked.program.input();
        let kind = input.map(|id| match checked.program[id].kind {
            FunctionKind::Input(kind) => kind,
            _ => unreachable!("`Program::input` is an input function"),
        });
        // 止める語はloweringの後、`extend`の前に1回だけ読む。ここで止めないと、エントリから最初の安全点までのexternと
        // `root_set`が動く (docs/spec/repl.mdの「割り込み」)
        let program = match input {
            Some(entry) if !has_errors(&diagnostics) => Some((
                // SAFETY: このセッションが検査したプログラムで、`diagnostics`に誤りがないときだけ動く
                unsafe {
                    crate::lower_trusted(eml_core_ir::Input {
                        hir: &checked.program,
                        typed: &checked.typed,
                        entry,
                        files: session.files(),
                    })
                },
                shown(&checked.program, &checked.typed, entry, session.files()),
            )),
            _ => None,
        };
        let outcome = if has_errors(&diagnostics) {
            Outcome::Rejected
        } else if self.control.stop_bits() & Control::INTERRUPT != 0 {
            Outcome::Interrupted
        } else if let Some((program, shown)) = program {
            match program {
                Ok(program) => self.run(&program, shown),
                Err(error) => Outcome::OverLimit(error),
            }
        } else {
            Outcome::Accepted
        };
        let accepted = outcome == Outcome::Accepted;
        // 実行のコードに入った入力が読んだものは、受け付けなかった入力のものでも残す。後の入力が別のテキストや別の
        // 一様な位置から同じ名前の関数を作り、違うコードを追記しないためである (docs/spec/modules.mdの「REPL のセッション」)
        let loaded = matches!(
            outcome,
            Outcome::Exited(_) | Outcome::Failed(_) | Outcome::Broken(_)
        );
        if accepted || loaded {
            self.cache.extend(session.read_modules());
            if !accepted || kind == Some(InputKind::Expr) {
                // 式の入力と受け付けなかった入力のモジュールは次の入力にないので、そのitemを覚えておくと、変わったと
                // 誤って判断する
                let entry = checked
                    .program
                    .entry
                    .expect("a session has the current input");
                let module = &checked.program.modules[entry].name;
                uniform.retain(|key, _| &key.module != module);
            }
            // 読み込むモジュールの集合は入力ごとに単調に増えるので、前の入力の関数と instance はこの入力の表にもある
            // (docs/spec/modules.md の「REPL のセッション」)。表にないのは、この入力のプログラムが使わなかった組の
            // instance の位置だけなので、前の位置のまま覚えておく
            for (key, positions) in std::mem::take(&mut self.uniform) {
                uniform.entry(key).or_insert(positions);
            }
            self.uniform = uniform;
        }
        if accepted {
            self.shown
                .extend(session.files().paths().map(str::to_string));
            if kind != Some(InputKind::Expr) {
                self.accepted.push(Accepted {
                    number,
                    text: text.to_string(),
                    path: match form {
                        Form::Typed => None,
                        Form::File => self.file.as_ref().map(|file| file.path.clone()),
                    },
                });
            }
        }
        Evaluated {
            diagnostics,
            files: session.into_files(),
            outcome,
        }
    }

    /// 根をすべて手放す。検査モードでは、その後に残った物体をリークとして返す。速いモードは`eml run`と同じく
    /// censusを数えない。
    pub fn close(self) -> Closed {
        Closed {
            leaks: self.session.close(Options::default().census).err(),
        }
    }

    /// 受け付けた入力を、セッションを読み直す形にする。`:load` のファイルの入力は、ファイルとして読み直す。
    /// ファイルの入力を `<input 1>` として読み直すと、診断の位置、E1030、警告の絞り込みが変わるためである
    /// (docs/spec/modules.md の「REPL のセッション」)。
    fn session_inputs(&self) -> Vec<SessionInput<'_>> {
        self.accepted
            .iter()
            .map(|accepted| SessionInput {
                number: accepted.number,
                text: &accepted.text,
                form: match &accepted.path {
                    Some(path) => InputForm::File { path },
                    None => InputForm::Typed,
                },
            })
            .collect()
    }

    /// 誤りはどのファイルのものも返す。警告は、前の入力を受け付けたときに一度返したので、この入力で初めて読んだファイルの
    /// ものだけを返す。
    fn reported(&self, diagnostics: Vec<Diagnostic>, files: &SourceFiles) -> Vec<Diagnostic> {
        diagnostics
            .into_iter()
            .filter(|d| d.is_error() || !self.shown.contains(files.path(d.primary.file)))
            .collect()
    }

    fn run(&mut self, program: &eml_lir::Trusted, shown: Option<Shown>) -> Outcome {
        // `extend`の前につなぐので、つなげなければマシンに何も書かない。入力は`Accepted`のときだけ受け付けるので、
        // セッションのモジュールの並びも変わらない
        let linked =
            match self
                .linker
                .link_in(&mut self.symbols, &program.c_functions, &program.c_handles)
            {
                Ok(linked) => linked,
                Err(error) => return Outcome::Unlinked(error),
            };
        // SAFETY: P2: どの入力のプログラムも、このセッションの受け付けた入力とキャッシュしたimportから、同じパッケージの
        // 表のもとで同じloweringで作る。表は`self.session`と同じだけ生きて変わらないので、モジュールの鍵ごとの正式な
        // 名前も変わらない。読み込んだ入力が読んだモジュールのテキストと一様な位置は、受け付けたかによらず後の入力に
        // 残すので、後の入力の同じ名前の関数は同じコードになる。`let`の入力も同じく検査し直すので、根は書いたときの型のまま
        // 読む (docs/spec/modules.mdの「REPLのセッション」)。最初の入力でも`extend`を使う。空のマシンへの`extend`は
        // `load`と同じである
        let loaded = match unsafe { self.session.extend(program, &linked) } {
            Ok(loaded) => loaded,
            // どの追記の誤りの後も続けない。何も書く前に断った誤り (`CMismatch`など) でマシンが使えるままでも、
            // 前の入力と食い違うプログラムをこのセッションが作ったことを示すため
            Err(error) => {
                self.broken = true;
                return Outcome::Broken(error.runtime_error(program));
            }
        };
        let result = match &shown {
            // SAFETY: P4: `shown`が`Some`なのは値を書く式の入力だけで、その入力のエントリは、値を書いた文字列を
            // 結果として返す (docs/spec/core-ir.mdの「REPLの入力」)。`loaded`はその入力のプログラムのエントリである
            Some(_) => unsafe { self.session.run_shown(loaded, pretty::LIMIT + 1) }
                .map(|(finished, text)| (finished.exit, text)),
            None => self
                .session
                .run(loaded)
                .map(|finished| (finished.exit, None)),
        };
        // ヒープを失ったセッションは、`exit`や続けられる誤りで終わったrunの後でも、後の入力を実行できない
        // (docs/spec/native.mdの「セッション」)
        if !self.session.is_usable() {
            self.broken = true;
        }
        match (result, shown) {
            (Ok((Some(code), _)), _) => Outcome::Exited(code),
            (Ok((None, Some(text))), Some(shown)) => {
                let line = pretty::format(&text, &shown.suffix, self.width);
                match self.host.print_line(&line) {
                    Ok(()) => Outcome::Accepted,
                    // 式の入力はセッションを変えないので、書けなくても続けられる
                    Err(fault) => Outcome::Failed(RuntimeError::Fault {
                        fault: RunFault::Extern(fault),
                        function: "<repl>".to_string(),
                        at: Some(shown.at),
                        trace: None,
                    }),
                }
            }
            (Ok(_), _) => Outcome::Accepted,
            (Err(error), _) if error.is_broken() => {
                self.broken = true;
                Outcome::Broken(error)
            }
            (Err(error), _) => Outcome::Failed(error),
        }
    }
}

/// 式の入力の結果の書き方。値を書かない入力 (`Unit` の式、`let`、定義) は `None` である。
fn shown(
    program: &eml_hir::Program,
    typed: &TypedProgram,
    entry: FunctionId,
    files: &SourceFiles,
) -> Option<Shown> {
    let suffix = match &typed.inputs.get(entry)?.display {
        InputDisplay::Unit => return None,
        InputDisplay::Value => String::new(),
        InputDisplay::Typed(ty) => format!(" : {ty}"),
    };
    // `let` の束縛の入力はいつも `Unit` を記録する (docs/spec/types.md の「REPL の入力」)
    debug_assert!(matches!(
        program[entry].kind,
        FunctionKind::Input(InputKind::Expr)
    ));
    let file = program.file(entry.module);
    let body = program.body(entry).expect("an input has a body");
    let position = files.line_col(file, body.exprs[body.root].range.start());
    Some(Shown {
        suffix,
        at: SourceLocation {
            path: files.path(file).to_string(),
            line: position.line,
            column: position.column,
        },
    })
}

/// `RuntimeError` は写せないので、続けられない誤りの後の入力には、そのことを言う内部の誤りを返す。
fn broken_session() -> RuntimeError {
    RuntimeError::Fault {
        fault: RunFault::Internal("an earlier input broke the session"),
        function: "<repl>".to_string(),
        at: None,
        trace: None,
    }
}

/// 入力をまたいで同じ item を指す鍵。HIR の番号は `eval` ごとに振り直すので、モジュールの名前とモジュールの中の番号で
/// 指す。前の入力のテキストと import したモジュールのテキストは変わらないので、モジュールの中の番号も変わらない。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct UniformKey {
    module: String,
    item: UniformItem,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum UniformItem {
    Function(u32),
    Instance(u32),
    Tuple(usize),
}

#[derive(Debug, PartialEq, Eq)]
struct Positions {
    /// 診断に書く名前。
    name: String,
    uniform: BTreeSet<usize>,
}

/// すべての関数と instance の一様な位置。一様な位置のない item も入れる。前からある item に位置が増えたことを
/// 見分けるため。
fn uniform_positions(
    program: &eml_hir::Program,
    typed: &TypedProgram,
) -> BTreeMap<UniformKey, Positions> {
    let function_key = |id: eml_hir::FunctionId| UniformKey {
        module: program.modules[id.module].name.clone(),
        item: UniformItem::Function(u32::from(id.local.into_raw())),
    };
    let instance_key = |id: eml_hir::InstanceId| UniformKey {
        module: program.modules[id.module].name.clone(),
        item: UniformItem::Instance(u32::from(id.local.into_raw())),
    };
    let mut positions = BTreeMap::new();
    for (id, function) in program.functions() {
        positions.insert(
            function_key(id),
            Positions {
                name: function.name.clone(),
                uniform: BTreeSet::new(),
            },
        );
    }
    for (id, instance) in program.instances() {
        positions.insert(
            instance_key(id),
            Positions {
                name: format!(
                    "instance {} {}",
                    program[instance.class].name, program[instance.head].name
                ),
                uniform: BTreeSet::new(),
            },
        );
    }
    for (id, position) in typed.uniform.functions() {
        if let Some(entry) = positions.get_mut(&function_key(id)) {
            entry.uniform.insert(position);
        }
    }
    for (node, position) in typed.uniform.instances() {
        let (key, name) = match node {
            InstanceNode::Declared(id) => (instance_key(id), String::new()),
            InstanceNode::Tuple(count) => (
                UniformKey {
                    module: String::new(),
                    item: UniformItem::Tuple(count),
                },
                format!("the instances of {count}-tuples"),
            ),
        };
        positions
            .entry(key)
            .or_insert(Positions {
                name,
                uniform: BTreeSet::new(),
            })
            .uniform
            .insert(position);
    }
    positions
}

/// 前に受け付けた item のうち、一様な位置が変わった最初のものの名前。受け付けた入力の import は後の入力にも残るので、
/// 読み込むモジュールの集合は入力ごとに単調に増え、前に覚えた item は今のプログラムにもある
/// (docs/spec/modules.md の「REPL のセッション」)。
fn first_change<'a>(
    before: &'a BTreeMap<UniformKey, Positions>,
    now: &BTreeMap<UniformKey, Positions>,
) -> Option<&'a str> {
    before
        .iter()
        .find(|(key, positions)| {
            now.get(*key)
                .is_some_and(|now| now.uniform != positions.uniform)
        })
        .map(|(_, positions)| positions.name.as_str())
}
