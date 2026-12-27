//! `eml repl` の繰り返し (docs/spec/repl.md)。ここは行を読み、結果を表示するだけで、行を入力にまとめるのは
//! `eml_cli::lines`、入力を評価するのは `eml_cli::Repl` である。

use std::fs;
use std::io::{self, BufRead, IsTerminal, StdinLock};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use eml_cli::lines::{Command, Lines, Step};
use eml_cli::package::{self, Entry, ManifestArg};
use eml_cli::{
    Control, Evaluated, FsProvider, HostRef, Linker, Outcome, Packages, Repl, ReplFile, RunConfig,
    repl_limits, stdio_host,
};
use eml_diagnostics::render;
use eml_io::interrupt::Mode;
use eml_runtime::CompileMode;
use eml_runtime::process::Process;
use rustyline::error::ReadlineError;
use rustyline::{Behavior, Config, DefaultEditor};

const HELP: &str = "\
Commands:
  :quit          end the session
  :help          show this list
  :load <file>   start a new session from a file; without a file, an empty session
  :reload        load the last file again
  :type <expr>   show the type of an expression
  :{             start an input of several lines, blank lines included; a line `:}` ends it
A command may be shortened to any prefix of its name (`:q`, `:l`, `:r`, `:t`).";

pub fn run(
    mode: CompileMode,
    link: Vec<(String, String)>,
    manifest: Option<ManifestArg>,
    file: Option<PathBuf>,
) -> ExitCode {
    let process = Process::install(repl_limits(), Mode::Repl);
    let control = Arc::clone(process.control());
    let config = process.config().with_mode(mode);
    // Hostの相対パスは、`eml run`と同じくカレントディレクトリを基準にする
    let host = stdio_host(PathBuf::new());
    let maker = Maker {
        config,
        host,
        // 端末の大きさの変更は追わない (docs/spec/repl.mdの「結果の表示」)
        width: stdout_width(),
        link,
        manifest,
    };
    // 起動時のファイルが読めないことも、そのパッケージの誤りも、`eml run`と同じく使い方の誤りにする
    // (docs/spec/repl.mdの「コマンドライン」)
    let (repl, file, evaluated) = match file {
        Some(path) => match maker.open(&path) {
            Ok(opened) => {
                let (repl, evaluated) = maker.file_session(&opened);
                (repl, Some(opened.shown), Some(evaluated))
            }
            Err(message) => {
                eprintln!("{message}");
                return ExitCode::from(2);
            }
        },
        None => match maker.empty_session() {
            Ok(repl) => (repl, None, None),
            Err(error) => {
                eprintln!("error: {error}");
                return ExitCode::from(2);
            }
        },
    };
    let mut terminal = Terminal {
        maker,
        control,
        repl,
        file,
        close_failed: false,
    };
    if let Some(evaluated) = evaluated {
        match show(evaluated) {
            Flow::Broken => return ExitCode::from(1),
            Flow::Continue | Flow::Quit | Flow::Interrupted => {}
        }
    }
    let mut reader = match Reader::new() {
        Ok(reader) => reader,
        Err(error) => {
            eprintln!("error: cannot read input: {error}");
            return terminal.close(ExitCode::from(2));
        }
    };
    let mut lines = Lines::new();
    loop {
        let flow = match reader.read(lines.prompt()) {
            Read::Line(text) => steps(&mut terminal, lines.push_text(&text)),
            Read::Interrupted => {
                lines.interrupt();
                Flow::Continue
            }
            Read::Eof => match steps(&mut terminal, lines.end()) {
                Flow::Continue | Flow::Interrupted => Flow::Quit,
                flow => flow,
            },
            Read::Failed(error) => {
                eprintln!("error: cannot read input: {error}");
                return terminal.close(ExitCode::from(2));
            }
        };
        match flow {
            Flow::Continue => {}
            // 同じ読みで届いた残りの行は、`steps` が捨てている
            Flow::Interrupted => lines.interrupt(),
            Flow::Quit => return terminal.close(ExitCode::SUCCESS),
            // 続けられない誤りの後はヒープを信用できないので、`close` を呼ばない (docs/spec/repl.md の「結果の表示」)
            Flow::Broken => return ExitCode::from(1),
        }
    }
}

/// 標準出力の端末の列の数。端末でないか、読めないか、0 なら 80 である (docs/spec/repl.md の「結果の表示」)。
#[cfg(unix)]
fn stdout_width() -> usize {
    if !io::stdout().is_terminal() {
        return 80;
    }
    let mut size = libc::winsize {
        ws_row: 0,
        ws_col: 0,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // TIOCGWINSZ は渡した `winsize` に書くだけで、ほかの前提を持たない。読めなければ -1 を返し、`size` は 0 のままである
    let read = unsafe { libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut size) };
    if read == 0 && size.ws_col > 0 {
        usize::from(size.ws_col)
    } else {
        80
    }
}

#[cfg(not(unix))]
fn stdout_width() -> usize {
    80
}

/// セッションを作るのに要るもの。`:load`と`:reload`はセッションを作り直すので、端末が持ち続ける
/// (docs/spec/repl.mdの「ファイルの読み込み」)。
struct Maker {
    config: RunConfig,
    host: HostRef,
    /// 結果を整形する幅。
    width: usize,
    /// `--link`の上書き。作り直すどのセッションにも渡す (docs/spec/repl.mdの「C の関数」)。
    link: Vec<(String, String)>,
    /// 起動時の`--manifest`。ファイルのパッケージの探し方を上書きし、ファイルのない空のセッションの表も決める。
    manifest: Option<ManifestArg>,
}

/// 読めたファイルと、そのパッケージ。
struct Opened {
    /// 表示のパス。
    shown: String,
    text: String,
    entry: Entry,
}

impl Maker {
    /// ファイルのない空のセッション。`--manifest PATH`ならそのパッケージを根にし、ほかは作業ディレクトリを名無しの根の
    /// ライブラリにする。上へmanifestを探さない (docs/spec/repl.mdの「コマンドライン」)。manifestはこのたびに読み直す。
    fn empty_session(&self) -> Result<Repl, package::Error> {
        let (packages, source) = match &self.manifest {
            Some(ManifestArg::Path(manifest)) => {
                let project = package::for_manifest(manifest)?;
                (project.packages().clone(), project.source())
            }
            Some(ManifestArg::None) | None => {
                (Packages::single(""), FsProvider::new(Path::new("")))
            }
        };
        let mut repl = Repl::new(&self.config, packages, Box::new(source), self.host.clone())
            .with_linker(Linker::new(self.link.clone()));
        repl.set_width(self.width);
        Ok(repl)
    }

    /// 古いセッションを閉じる間だけ置く、使わないセッション。
    fn placeholder(&self) -> Repl {
        Repl::new(
            &self.config,
            Packages::single(""),
            Box::new(FsProvider::new(Path::new(""))),
            self.host.clone(),
        )
    }

    /// ファイルを読み、`eml run`と同じくそのパッケージを決める。誤りは標準エラーに書く行で返す
    /// (docs/spec/repl.mdの「ファイルの読み込み」の手順1から3)。
    fn open(&self, path: &Path) -> Result<Opened, String> {
        let shown = package::entry_name(path);
        let text = fs::read_to_string(&shown)
            .map_err(|error| format!("error: cannot read `{}`: {error}", path.display()))?;
        let entry = package::for_entry(path, self.manifest.as_ref())
            .map_err(|error| format!("error: {}", error.in_repl()))?;
        Ok(Opened { shown, text, entry })
    }

    /// ファイルを最初の入力とする新しいセッション。表、置き場所、ソースは`eml run`がそのファイルを読むものと同じである。
    fn file_session(&self, opened: &Opened) -> (Repl, Evaluated) {
        let (packages, place) = opened.entry.place();
        let file = ReplFile {
            packages: packages.into_owned(),
            path: opened.entry.shown(),
            text: &opened.text,
            place,
        };
        let (mut repl, evaluated) = Repl::with_file(
            &self.config,
            file,
            Box::new(opened.entry.source()),
            self.host.clone(),
            Linker::new(self.link.clone()),
        );
        repl.set_width(self.width);
        (repl, evaluated)
    }
}

/// 端末のセッション (docs/spec/repl.mdの「ファイルの読み込み」)。
struct Terminal {
    maker: Maker,
    control: Arc<Control>,
    repl: Repl,
    /// `:reload` で読み直すファイルの表示のパス。
    file: Option<String>,
    /// `:load` が閉じたセッションに誤りがあった。終わるときの終了コードを 1 にする。
    close_failed: bool,
}

impl Terminal {
    fn eval(&mut self, text: &str) -> Flow {
        show(self.repl.eval(text))
    }

    /// 読めないか、パッケージの誤りがあれば、セッションも覚えたファイルも変えない。読めれば、結果によらずファイルを
    /// 覚えるので、誤りを直してから`:reload`で読める (docs/spec/repl.mdの「ファイルの読み込み」)。
    fn load(&mut self, path: &str) -> Flow {
        let opened = match self.maker.open(Path::new(path)) {
            Ok(opened) => opened,
            Err(message) => {
                eprintln!("{message}");
                return Flow::Continue;
            }
        };
        self.replace(self.maker.placeholder());
        let (repl, evaluated) = self.maker.file_session(&opened);
        self.repl = repl;
        self.file = Some(opened.shown);
        show(evaluated)
    }

    /// 引数のない`:load`。起動時と同じ空のセッションにし、覚えたファイルを忘れる。`--manifest`のmanifestを読めなければ、
    /// `:load`のパッケージの誤りと同じく何も変えない。
    fn load_empty(&mut self) -> Flow {
        match self.maker.empty_session() {
            Ok(repl) => {
                self.replace(repl);
                self.file = None;
            }
            Err(error) => eprintln!("error: {error}"),
        }
        Flow::Continue
    }

    /// 古いセッションを閉じて`repl`に替える。新しいセッションの入力より前に閉じるのは、閉じる誤りがファイルの診断より
    /// 前に出るようにするためである。
    fn replace(&mut self, repl: Repl) {
        let old = std::mem::replace(&mut self.repl, repl);
        if let Some(error) = old.close().leaks {
            eprintln!("runtime error: {error}");
            self.close_failed = true;
        }
    }

    fn type_of(&mut self, expr: &str) -> Flow {
        let typed = self.repl.type_of(expr);
        eprint!("{}", render(&typed.diagnostics, &typed.files));
        // 前端の検査の間の Ctrl-C は、ほかの入力と同じく残りの行を捨てる。型は書かない
        // (docs/spec/repl.md の「割り込み」)
        if self.control.stop_bits() & Control::INTERRUPT != 0 {
            eprintln!("interrupted");
            return Flow::Interrupted;
        }
        if let Some(ty) = typed.ty {
            println!("{expr} : {ty}");
        }
        Flow::Continue
    }

    /// 根を手放して終わる。検査モードのリークと、`:load` が閉じたセッションの誤りは 1 で終わらせる
    /// (docs/spec/repl.md の「終わり方」)。
    fn close(self, code: ExitCode) -> ExitCode {
        match self.repl.close().leaks {
            None if self.close_failed => ExitCode::from(1),
            None => code,
            Some(error) => {
                eprintln!("runtime error: {error}");
                ExitCode::from(1)
            }
        }
    }
}

enum Flow {
    Continue,
    Quit,
    Broken,
    /// 入力を割り込みで止めた。
    Interrupted,
}

/// 結果を順に処理する。`:quit`、続けられない誤り、割り込みで止まれば、残りは捨てる。貼り付けた行を読んだ後の
/// Ctrl-C は、残りの行も止める (docs/spec/repl.md の「割り込み」)。
fn steps(terminal: &mut Terminal, steps: impl IntoIterator<Item = Step>) -> Flow {
    for step in steps {
        let flow = match step {
            Step::Read => Flow::Continue,
            Step::Eval(text) => terminal.eval(&text),
            Step::Command(Command::Quit) => Flow::Quit,
            Step::Command(Command::Help) => {
                println!("{HELP}");
                Flow::Continue
            }
            Step::Command(Command::Load(Some(path))) => terminal.load(&path),
            Step::Command(Command::Load(None)) => terminal.load_empty(),
            Step::Command(Command::Reload) => match terminal.file.clone() {
                Some(path) => terminal.load(&path),
                None => {
                    eprintln!("no file to reload; use ':load'");
                    Flow::Continue
                }
            },
            Step::Command(Command::Type(expr)) => terminal.type_of(&expr),
            Step::Error(message) => {
                eprintln!("{message}");
                Flow::Continue
            }
        };
        if !matches!(flow, Flow::Continue) {
            return flow;
        }
    }
    Flow::Continue
}

/// 入力と `:load` の結果を表示する (docs/spec/repl.md の「結果の表示」)。
fn show(evaluated: Evaluated) -> Flow {
    eprint!("{}", render(&evaluated.diagnostics, &evaluated.files));
    match evaluated.outcome {
        Outcome::Empty | Outcome::Accepted | Outcome::Rejected => {}
        // 止まった所の関数の名前は利用者が書いた名前でないので、割り込みは場所を書かない (docs/spec/repl.md の
        // 「結果の表示」)
        Outcome::Interrupted => {
            eprintln!("interrupted");
            return Flow::Interrupted;
        }
        Outcome::Exited(code) => eprintln!("exited with code {code}"),
        Outcome::Failed(error) if error.interrupted() => {
            eprintln!("interrupted");
            return Flow::Interrupted;
        }
        Outcome::Failed(error) => {
            eprintln!("runtime error: {error}");
            // debugモードの誤りは、解いたバックトレースを持つ (docs/spec/repl.mdの「結果の表示」)
            if let Some(trace) = error.backtrace() {
                eprintln!("backtrace:\n{trace}");
            }
        }
        Outcome::Unlinked(error) => eprintln!("link error: {error}"),
        Outcome::OverLimit(error) => eprintln!("error: {error}"),
        Outcome::Broken(error) => {
            eprintln!("runtime error: {error}");
            if let Some(trace) = error.backtrace() {
                eprintln!("backtrace:\n{trace}");
            }
            return Flow::Broken;
        }
    }
    Flow::Continue
}

enum Reader {
    Edited(Box<DefaultEditor>),
    Piped(StdinLock<'static>),
}

enum Read {
    Line(String),
    Interrupted,
    Eof,
    Failed(String),
}

impl Reader {
    /// 標準入力が端末でなければ `rustyline` を使わない。`TERM` が `dumb` などのとき、`rustyline` はパイプからの読み
    /// でもプロンプトを書くためである (docs/spec/repl.md の「行の編集」)。
    fn new() -> rustyline::Result<Reader> {
        if !io::stdin().is_terminal() {
            return Ok(Reader::Piped(io::stdin().lock()));
        }
        let config = Config::builder().behavior(Behavior::PreferTerm).build();
        Ok(Reader::Edited(Box::new(DefaultEditor::with_config(
            config,
        )?)))
    }

    fn read(&mut self, prompt: &str) -> Read {
        match self {
            // std の `read_line` は `EINTR` で読み直す。待つ間の SIGINT が立てた止める語は、次の入力の始めに下りる
            Reader::Piped(stdin) => {
                let mut line = String::new();
                match stdin.read_line(&mut line) {
                    Ok(0) => Read::Eof,
                    Ok(_) => {
                        if line.ends_with('\n') {
                            line.pop();
                        }
                        Read::Line(line)
                    }
                    Err(error) => Read::Failed(error.to_string()),
                }
            }
            Reader::Edited(editor) => match editor.readline(prompt) {
                Ok(line) => {
                    // 履歴に足せなくても、行は読めている
                    let _ = editor.add_history_entry(line.as_str());
                    Read::Line(line)
                }
                Err(ReadlineError::Eof) => Read::Eof,
                Err(error) if interrupted(&error) => Read::Interrupted,
                Err(error) => Read::Failed(error.to_string()),
            },
        }
    }
}

/// 編集中の Ctrl-C のほかに、`EINTR` で戻った誤りも Ctrl-C と同じに扱う。`rustyline` は端末を raw にする `tcsetattr`
/// を ISIG が立ったまま呼ぶので、その間の SIGINT で `EINTR` が返りうる。REPL は Ctrl-C で終わらない
/// (docs/spec/repl.md の「割り込み」)。
fn interrupted(error: &ReadlineError) -> bool {
    match error {
        ReadlineError::Interrupted => true,
        #[cfg(unix)]
        ReadlineError::Signal(rustyline::error::Signal::Interrupt) => true,
        ReadlineError::Io(error) => error.kind() == io::ErrorKind::Interrupted,
        #[cfg(unix)]
        ReadlineError::Errno(errno) => *errno as i32 == libc::EINTR,
        _ => false,
    }
}
