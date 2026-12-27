use std::borrow::Cow;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{CommandFactory, Parser, Subcommand};
use eml_cli::build;
use eml_cli::front::{FrontEnd, Fronted};
use eml_cli::package::{self, ManifestArg};
use eml_cli::prof::{self, Profile, Profiled};
use eml_cli::seam::{Kind, SeamError};
use eml_cli::{
    Finished, Limits, LinkError, Linker, Masked, ModulePath, ModuleSource, Options, Request,
    Session, Target, default_limits, execute, on_the_run_thread, script_host,
};
use eml_diagnostics::{has_errors, render};
use eml_io::interrupt::Mode;
use eml_runtime::CompileMode;
use eml_runtime::process::{Process, exit_code, parse_workers, workers_from_env};

mod terminal;

#[derive(Parser)]
#[command(name = "eml", version, about = "The eml programming language")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Check a file and print diagnostics; without FILE, check every module of the library of the package of `--manifest`
    Check {
        /// The package's `eml.toml`, or `none` to check FILE as a single file (default: the nearest `eml.toml` above FILE)
        #[arg(long, value_name = "PATH|none", value_parser = parse_manifest)]
        manifest: Option<ManifestArg>,
        /// Run PROGRAM as the front end (`PROGRAM lir`) and compile the LIR it returns; eml trusts PROGRAM as it trusts a library named by `--link`
        #[arg(long, value_name = "PROGRAM")]
        front: Option<PathBuf>,
        #[arg(required_unless_present = "manifest")]
        file: Option<PathBuf>,
    },
    /// Check a file and run it if there are no errors (`eml FILE` does the same); the ARGS after FILE go to the script
    #[command(override_usage = "eml run [OPTIONS] <FILE> [ARGS]...")]
    Run {
        /// Compile in debug mode: check the heap for reference-count leaks and use-after-free, and print a backtrace with an uncaught runtime error (slower)
        #[arg(long)]
        debug: bool,
        /// Run in debug mode and print the run's counters on stderr after it finishes
        #[arg(long)]
        stats: bool,
        /// Check, compile and load the program, then exit with 0 without running `main` (not with `--stats`)
        #[arg(long, conflicts_with = "stats")]
        load_only: bool,
        /// How many worker threads run `par` children: 1 or more (default: `EML_WORKERS`, else the number of available CPUs)
        #[arg(long, value_name = "N", value_parser = parse_workers)]
        workers: Option<usize>,
        /// Open VALUE in place of the library written as KEY in a `link` item (repeatable)
        #[arg(long = "link", value_name = "KEY=VALUE", value_parser = parse_link)]
        link: Vec<(String, String)>,
        /// The backend that `std.Gui` opens windows with: `native`, or `stub`, which opens nothing and sends one close request to each window it shows (default: `EML_GUI`, else native)
        #[arg(long, value_name = "native|stub", value_parser = parse_gui)]
        gui: Option<GuiChoice>,
        /// Record a time profile of the run into FILE (needs the profiling build of eml; not with `--debug` or `--stats`)
        #[arg(long, value_name = "FILE", conflicts_with_all = ["debug", "stats"])]
        prof: Option<PathBuf>,
        /// How many samples a second `--prof` takes of each running worker: 1 to 1000 (default: 1000)
        #[arg(long, value_name = "N", requires = "prof", value_parser = clap::value_parser!(u32).range(1..=i64::from(eml_prof::MAX_HZ)))]
        prof_hz: Option<u32>,
        /// The package's `eml.toml`, or `none` to run FILE as a single file (default: the nearest `eml.toml` above FILE)
        #[arg(long, value_name = "PATH|none", value_parser = parse_manifest)]
        manifest: Option<ManifestArg>,
        /// Run PROGRAM as the front end (`PROGRAM lir`) and compile the LIR it returns; eml trusts PROGRAM as it trusts a library named by `--link`
        #[arg(long, value_name = "PROGRAM")]
        front: Option<PathBuf>,
        file: PathBuf,
    },
    /// Compile a file into a native executable, linked with the system linker against the runtime library
    Build {
        /// The kind of app: `console`, or `gui`, which links the toolkit (and has no console on Windows)
        #[arg(long, value_name = "console|gui", value_parser = parse_profile, default_value = "console")]
        profile: build::Profile,
        /// Where to write the executable (default: the file's name without its extension, in the working directory)
        #[arg(short, long, value_name = "PATH")]
        output: Option<PathBuf>,
        /// Link VALUE in place of the library written as KEY in a `link` item (repeatable)
        #[arg(long = "link", value_name = "KEY=VALUE", value_parser = parse_link)]
        link: Vec<(String, String)>,
        /// The linker to run instead of the one eml finds (`cc` on Unix, `link.exe` on Windows)
        #[arg(long, value_name = "PROGRAM")]
        linker: Option<PathBuf>,
        /// Pass ARG to the linker as is, after every other argument (repeatable)
        #[arg(long = "link-arg", value_name = "ARG", allow_hyphen_values = true)]
        link_arg: Vec<String>,
        /// The package's `eml.toml`, or `none` to build FILE as a single file (default: the nearest `eml.toml` above FILE)
        #[arg(long, value_name = "PATH|none", value_parser = parse_manifest)]
        manifest: Option<ManifestArg>,
        /// Run PROGRAM as the front end (`PROGRAM lir`) and compile the LIR it returns; eml trusts PROGRAM as it trusts a library named by `--link`
        #[arg(long, value_name = "PROGRAM")]
        front: Option<PathBuf>,
        file: PathBuf,
    },
    /// Answer the seam request on standard input as a front end: LIR text, missing modules or diagnostics
    Lir,
    /// Print one stage of the compiler as text, to compare compilers byte for byte
    Debug {
        #[command(subcommand)]
        command: DebugCommand,
    },
    /// Read a profile that `eml run --prof` recorded
    Prof {
        #[command(subcommand)]
        command: ProfCommand,
    },
    /// Start an interactive session
    Repl {
        /// Compile in debug mode: check the heap for reference-count leaks and use-after-free, and print a backtrace with an uncaught runtime error (slower)
        #[arg(long)]
        debug: bool,
        /// Open VALUE in place of the library written as KEY in a `link` item (repeatable)
        #[arg(long = "link", value_name = "KEY=VALUE", value_parser = parse_link)]
        link: Vec<(String, String)>,
        /// The package's `eml.toml`, or `none` to load files as single files (default: the nearest `eml.toml` above each loaded file; without FILE, the working directory as a single file)
        #[arg(long, value_name = "PATH|none", value_parser = parse_manifest)]
        manifest: Option<ManifestArg>,
        /// A file to load first, as with `:load`
        file: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum DebugCommand {
    /// Print the syntax tree of FILE alone, without a manifest or the modules it imports
    Cst { file: PathBuf },
    /// Print the inferred types of every loaded module, even with errors; without FILE, of the library of the package of `--manifest`
    Types {
        /// The package's `eml.toml`, or `none` to read FILE as a single file (default: the nearest `eml.toml` above FILE)
        #[arg(long, value_name = "PATH|none", value_parser = parse_manifest)]
        manifest: Option<ManifestArg>,
        #[arg(required_unless_present = "manifest")]
        file: Option<PathBuf>,
    },
    /// Print the Core IR after a pass, if the program has no errors
    Core {
        /// The pass whose output to print
        #[arg(long, value_name = "translate|optimize|ep", value_parser = parse_core_pass)]
        after: eml_core_ir::Pass,
        /// The package's `eml.toml`, or `none` to read FILE as a single file (default: the nearest `eml.toml` above FILE)
        #[arg(long, value_name = "PATH|none", value_parser = parse_manifest)]
        manifest: Option<ManifestArg>,
        file: PathBuf,
    },
    /// Print the LIR after a pass, if the program has no errors
    Lir {
        /// The pass whose output to print
        #[arg(long, value_name = "boxing|flatten|contract|borrow|dispatch|perceus|reuse", value_parser = parse_lir_pass)]
        after: eml_lir::Pass,
        /// The package's `eml.toml`, or `none` to read FILE as a single file (default: the nearest `eml.toml` above FILE)
        #[arg(long, value_name = "PATH|none", value_parser = parse_manifest)]
        manifest: Option<ManifestArg>,
        file: PathBuf,
    },
}

#[derive(Subcommand)]
enum ProfCommand {
    /// Print where the run's time went, attributed to source functions, lines, roles or workers
    Report {
        /// The table: `function` (self and total time), `line`, `role` or `worker`
        #[arg(long, value_name = "function|line|role|worker", value_parser = parse_by, default_value = "function")]
        by: prof::By,
        /// Charge each sample to its innermost frame of user code (not std and not generated)
        #[arg(long)]
        user: bool,
        /// List the symbols and the runtime entries under each function
        #[arg(long)]
        split: bool,
        /// Print at most N rows of the table
        #[arg(long, value_name = "N")]
        top: Option<usize>,
        file: PathBuf,
    },
    /// Print the stacks in the folded form, `root;..;leaf ticks` (the input of flamegraph.pl and speedscope)
    Folded {
        /// Cut each stack to the frames of user code (not std and not generated)
        #[arg(long)]
        user: bool,
        /// Add the symbol of each frame to its name
        #[arg(long)]
        split: bool,
        /// Add the source line of each frame to its name
        #[arg(long)]
        lines: bool,
        file: PathBuf,
    },
    /// Write the profile as a Firefox Profiler (processed profile) JSON file
    Export {
        /// The file to write
        #[arg(short, long, value_name = "OUT.json")]
        output: PathBuf,
        file: PathBuf,
    },
}

/// サブコマンドの名前。最初の引数がこのどれでもなく `-` で始まらなければ、`run` のファイルとして読む。
const SUBCOMMANDS: [&str; 8] = [
    "check", "run", "build", "lir", "debug", "prof", "repl", "help",
];

/// 道具の失敗に2を使うのは、clapが引数の誤りで返す値に合わせ、1を診断と実行時エラーに空けるため (docs/implementation/architecture.md)。
fn main() -> ExitCode {
    // Windowsのnativeなbackendは、ここで記録したスレッドでだけ窓を開く (docs/implementation/architecture.mdの「`eml_gui`の内部」)
    #[cfg(feature = "gui-native")]
    eml_gui::claim_first_thread();
    let (argv, script_args) = split_script_args(with_run(std::env::args_os().collect()));
    let cli = Cli::parse_from(argv);
    match cli.command {
        Command::Check {
            manifest,
            front,
            file,
        } => {
            let front = front.map(front_end);
            let fronted = match (file, manifest) {
                (Some(file), manifest) => {
                    let Some((entry, text)) = open(&file, manifest.as_ref()) else {
                        return ExitCode::from(2);
                    };
                    fronted(
                        front.as_ref(),
                        Kind::Check,
                        &entry.request(&text),
                        &entry.source(),
                    )
                }
                (None, Some(ManifestArg::Path(manifest))) => {
                    let Some((project, modules)) = read_library(&manifest) else {
                        return ExitCode::from(2);
                    };
                    let modules: Vec<(ModulePath, &str)> = modules
                        .iter()
                        .map(|(path, text)| (path.clone(), text.as_str()))
                        .collect();
                    let request = Request {
                        packages: Cow::Borrowed(project.packages()),
                        target: Target::Library(&modules),
                    };
                    fronted(front.as_ref(), Kind::Library, &request, &project.source())
                }
                (None, _) => {
                    eprintln!("error: `eml check` without a FILE needs `--manifest PATH`");
                    return ExitCode::from(2);
                }
            };
            match fronted {
                Ok(fronted) => {
                    eprint!("{}", fronted.diagnostics);
                    ExitCode::from(u8::from(fronted.errors))
                }
                Err(code) => code,
            }
        }
        Command::Debug { command } => debug(command),
        Command::Lir => lir(),
        Command::Build {
            profile,
            output,
            link,
            linker,
            link_arg,
            manifest,
            front,
            file,
        } => {
            let front = front.map(front_end);
            let output =
                output.unwrap_or_else(|| build::default_output(&file, build::Target::HOST));
            let options = build::Options {
                profile,
                output,
                links: link,
                linker,
                link_args: link_arg,
            };
            build_file(&file, manifest.as_ref(), front.as_ref(), &options)
        }
        Command::Prof {
            command:
                ProfCommand::Report {
                    by,
                    user,
                    split,
                    top,
                    file,
                },
        } => prof_report(
            &file,
            &prof::Options {
                by,
                user,
                split,
                top,
            },
        ),
        Command::Prof {
            command:
                ProfCommand::Folded {
                    user,
                    split,
                    lines,
                    file,
                },
        } => with_profile(&file, |recorded| {
            let options = prof::FoldedOptions {
                user,
                split,
                lines,
                ..prof::FoldedOptions::default()
            };
            write_stdout(&prof::folded(recorded, &options))
        }),
        Command::Prof {
            command: ProfCommand::Export { output, file },
        } => with_profile(&file, |recorded| {
            match fs::write(&output, prof::export(recorded)) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("error: cannot write `{}`: {error}", output.display());
                    ExitCode::from(2)
                }
            }
        }),
        Command::Repl {
            debug,
            link,
            manifest,
            file,
        } => match on_the_run_thread(|| {
            terminal::run(
                if debug {
                    CompileMode::Debug
                } else {
                    CompileMode::Release
                },
                link,
                manifest,
                file,
            )
        }) {
            Ok(code) => code,
            Err(error) => {
                eprintln!("error: cannot start the run's thread: {error}");
                ExitCode::from(2)
            }
        },
        Command::Run {
            debug,
            stats,
            load_only,
            workers,
            link,
            gui,
            prof,
            prof_hz,
            manifest,
            front,
            file,
        } => {
            let front = front.map(front_end);
            // 既定のビルドの`--prof`は、コンパイルとリンクの前に使い方の誤りとして断る (docs/spec/profile.mdの「コマンド」)
            if prof.is_some()
                && let Err(refusal) = prof::usable()
            {
                eprintln!("error: {}", refusal.message);
                return ExitCode::from(2);
            }
            // 環境変数の誤りも、ファイルを読む前に使い方の誤りとして断る
            if !eml_jit::SUPPORTED {
                eprintln!("error: native code is not supported on this machine");
                return ExitCode::from(2);
            }
            let workers = match workers.map_or_else(workers_from_env, Ok) {
                Ok(workers) => workers,
                Err(message) => {
                    eprintln!("error: {message}");
                    return ExitCode::from(2);
                }
            };
            let gui = match gui.map_or_else(gui_from_env, Ok) {
                Ok(gui) => gui,
                Err(message) => {
                    eprintln!("error: {message}");
                    return ExitCode::from(2);
                }
            };
            // GUIを組み込まないビルドも、値の誤りは使い方の誤りとして断るが、値は使わない
            #[cfg(not(feature = "gui"))]
            let _ = gui;
            // 読み込みとコンパイルの間の Ctrl-C と `Terminate` のシグナルも、OS の既定の動作でプロセスが終わらずに、
            // このハンドラが受ける。そこで立てたビットは、実行の最初の安全点で読まれる
            let process = Process::install(
                Limits {
                    workers,
                    ..default_limits()
                },
                Mode::Run,
            );
            let Some((entry, text)) = open(&file, manifest.as_ref()) else {
                return ExitCode::from(2);
            };
            let config = process
                .config()
                .with_mode(if debug || stats {
                    CompileMode::Debug
                } else {
                    CompileMode::Release
                })
                .with_load_only(load_only);
            #[cfg(feature = "gui")]
            let config = config.with_main_park(process.gui_park(backend(gui)));
            let fronted = match fronted(
                front.as_ref(),
                Kind::Lir,
                &entry.request(&text),
                &entry.source(),
            ) {
                Ok(fronted) => fronted,
                Err(code) => return code,
            };
            // 警告がプログラムの出力の後に出ないように、実行の前に表示する。
            eprint!("{}", fronted.diagnostics);
            let program = match admitted(fronted.program) {
                Ok(program) => program,
                Err(code) => return code,
            };
            // Cのライブラリは、SIGINTとSIGTERMを塞いで開く。ライブラリの初期化が始めるスレッドは塞ぎを受け継ぎ、
            // 2つのシグナルはworker 0だけに届く。その間に来たシグナルは、このスレッドが塞ぎを外したときに受ける
            // (docs/spec/scheduler.md の「上限と割り込み」)
            let linked = {
                let _blocked = Masked::new();
                link_program(&program, link)
            };
            let linked = match linked {
                Ok(linked) => linked,
                Err(error) => {
                    eprintln!("link error: {error}");
                    return ExitCode::from(2);
                }
            };
            // 相対パスはカレントディレクトリを基準にする
            let host = script_host(PathBuf::new(), script_args);
            // runのメインのworkerは、この最初のスレッドで動く (docs/spec/native.mdの「メインのworker」)
            let (result, written) = match prof {
                None => (
                    execute(&program, &linked, &config, host, Options::default()),
                    Ok(()),
                ),
                Some(file) => {
                    let profile = Profile {
                        file,
                        hz: prof_hz.unwrap_or(eml_prof::MAX_HZ),
                    };
                    let options = Options::default();
                    match prof::profile(&profile, &program, &linked, &config, host, options) {
                        Ok(Profiled { result, written }) => (result, written),
                        Err(refusal) => {
                            eprintln!("error: {}", refusal.message);
                            return ExitCode::from(2);
                        }
                    }
                }
            };
            if stats && let Ok(finished) = &result {
                print_stats(finished);
            }
            let code = exit_code(&result);
            // バックトレースを解けるのはエンジンだけなので、誤りの後の塊は配布するアプリと分け合う`exit_code`でなく
            // ここで書く (docs/spec/scheduler.mdの「誤り、止めること、終わり」)
            if let Err(error) = &result
                && let Some(trace) = error.backtrace()
            {
                eprintln!("backtrace:\n{trace}");
            }
            // プロファイルを書けなかったことは、runがほかの理由で失敗していないときだけ終了コードにする
            // (docs/spec/profile.mdの「コマンド」)
            match written {
                Ok(()) => ExitCode::from(code),
                Err(error) => {
                    eprintln!("error: cannot write the profile: {error}");
                    ExitCode::from(if code == 0 { 2 } else { code })
                }
            }
        }
    }
}

/// `eml check`と`eml debug types`のセッション。FILEを省けるのは`--manifest PATH`のときだけで、そのときは根の
/// ライブラリを読む。
fn load_checked(
    command: &str,
    file: Option<PathBuf>,
    manifest: Option<ManifestArg>,
) -> Option<Session> {
    match (file, manifest) {
        (Some(file), manifest) => load(&file, manifest.as_ref()),
        (None, Some(ManifestArg::Path(manifest))) => load_library(&manifest),
        (None, _) => {
            eprintln!("error: `eml {command}` without a FILE needs `--manifest PATH`");
            None
        }
    }
}

/// 診断を標準エラーに書く。誤りがあれば1で、なければ0で終える。
fn report(
    diagnostics: &[eml_diagnostics::Diagnostic],
    files: &eml_diagnostics::SourceFiles,
) -> ExitCode {
    eprint!("{}", render(diagnostics, files));
    if has_errors(diagnostics) {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

/// `eml debug`。dumpは標準出力に、診断は`eml check`と同じ描画で標準エラーに書く。読み込みの失敗は2、誤りの診断が
/// あれば1で終える(docs/implementation/testing.mdの「dumpの形」)。
fn debug(command: DebugCommand) -> ExitCode {
    let (dump, diagnostics, files) = match command {
        DebugCommand::Cst { file } => {
            let text = match fs::read_to_string(&file) {
                Ok(text) => text,
                Err(error) => {
                    eprintln!("error: cannot read `{}`: {error}", file.display());
                    return ExitCode::from(2);
                }
            };
            let (dump, diagnostics, files) =
                eml_cli::syntax_dump(&package::entry_name(&file), &text);
            (Some(dump), diagnostics, files)
        }
        DebugCommand::Types { manifest, file } => {
            let Some(session) = load_checked("debug types", file, manifest) else {
                return ExitCode::from(2);
            };
            let (dump, diagnostics) = session.dump_types();
            (Some(dump), diagnostics, session.into_files())
        }
        DebugCommand::Core {
            after,
            manifest,
            file,
        } => {
            let Some(session) = load(&file, manifest.as_ref()) else {
                return ExitCode::from(2);
            };
            let (dump, diagnostics) = session.dump_core(after);
            (dump, diagnostics, session.into_files())
        }
        DebugCommand::Lir {
            after,
            manifest,
            file,
        } => {
            let Some(session) = load(&file, manifest.as_ref()) else {
                return ExitCode::from(2);
            };
            let (dump, diagnostics) = session.dump_lir(after);
            (dump, diagnostics, session.into_files())
        }
    };
    let code = report(&diagnostics, &files);
    match dump {
        Some(dump) if write_stdout(&dump) != ExitCode::SUCCESS => ExitCode::from(2),
        _ => code,
    }
}

/// `eml lir`。標準入力を終わりまで読み、`seam::answer`の応答をそのまま書く。シグナルの扱いを入れず、環境を読まない
/// (docs/spec/seam.mdの「`eml lir`」)。
fn lir() -> ExitCode {
    use eml_cli::seam::Captured;
    use std::io::{Read as _, Write as _};
    let mut request = Vec::new();
    if let Err(error) = std::io::stdin().lock().read_to_end(&mut request) {
        eprintln!("error: cannot read the standard input: {error}");
        return ExitCode::from(2);
    }
    let reply = eml_cli::seam::answer(&request);
    // `answer`はいつもバイトを返す。`Over`はプロセスの出力を受け取る側だけが作る
    fn bytes(captured: &Captured) -> &[u8] {
        match captured {
            Captured::Bytes(bytes) => bytes,
            Captured::Over => &[],
        }
    }
    let mut out = std::io::stdout().lock();
    if let Err(error) = out
        .write_all(bytes(&reply.stdout))
        .and_then(|()| out.flush())
    {
        eprintln!("error: cannot write to the standard output: {error}");
        return ExitCode::from(2);
    }
    let _ = std::io::stderr().lock().write_all(bytes(&reply.stderr));
    // `answer`は0、1、2のコードでだけ終わる
    match reply.ended {
        eml_cli::seam::Ended::Code(code) => ExitCode::from(u8::try_from(code).unwrap_or(2)),
        _ => ExitCode::from(2),
    }
}

fn parse_core_pass(text: &str) -> Result<eml_core_ir::Pass, String> {
    match text {
        "translate" => Ok(eml_core_ir::Pass::Translate),
        "optimize" => Ok(eml_core_ir::Pass::Optimize),
        "ep" => Ok(eml_core_ir::Pass::Evidence),
        _ => Err("expected `translate`, `optimize` or `ep`".to_string()),
    }
}

fn parse_lir_pass(text: &str) -> Result<eml_lir::Pass, String> {
    match text {
        "boxing" => Ok(eml_lir::Pass::Boxing),
        "flatten" => Ok(eml_lir::Pass::Flatten),
        "contract" => Ok(eml_lir::Pass::Contract),
        "borrow" => Ok(eml_lir::Pass::Borrow),
        "dispatch" => Ok(eml_lir::Pass::Dispatch),
        "perceus" => Ok(eml_lir::Pass::Perceus),
        "reuse" => Ok(eml_lir::Pass::Reuse),
        _ => Err(
            "expected `boxing`, `flatten`, `contract`, `borrow`, `dispatch`, `perceus` or `reuse`"
                .to_string(),
        ),
    }
}

/// `eml build`。診断に誤りがあれば1で、`eml build`の誤りは2で終わる(docs/spec/build.mdの「誤りと終了コード」)。
fn build_file(
    file: &Path,
    manifest: Option<&ManifestArg>,
    front: Option<&FrontEnd>,
    options: &build::Options,
) -> ExitCode {
    let Some((entry, text)) = open(file, manifest) else {
        return ExitCode::from(2);
    };
    let fronted = match fronted(front, Kind::Lir, &entry.request(&text), &entry.source()) {
        Ok(fronted) => fronted,
        Err(code) => return code,
    };
    eprint!("{}", fronted.diagnostics);
    let program = match admitted(fronted.program) {
        Ok(program) => program,
        Err(code) => return code,
    };
    // 出力が上書きしてはならないソース。エントリと、読んだモジュールと、グラフのmanifest
    let sources = entry.read_files(&fronted.read);
    match build::build(&program, &sources, options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(2)
        }
    }
}

fn parse_profile(text: &str) -> Result<build::Profile, String> {
    match text {
        "console" => Ok(build::Profile::Console),
        "gui" => Ok(build::Profile::Gui),
        _ => Err(format!("`{text}` is not a profile (console or gui)")),
    }
}

/// `eml prof report`。
fn prof_report(file: &Path, options: &prof::Options) -> ExitCode {
    with_profile(file, |recorded| {
        write_stdout(&prof::report(recorded, options))
    })
}

/// 標準出力に書く。`| head`のように読み手が先に閉じたら、書くのをやめて静かに成功で終える。`print!`は
/// 閉じたパイプでpanicする。
fn write_stdout(text: &str) -> ExitCode {
    use std::io::Write as _;
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: cannot write to the standard output: {error}");
            ExitCode::from(2)
        }
    }
}

/// プロファイルを読んで`use_it`に渡す。読めないファイルは誤りで、終了コードは2である
/// (docs/spec/profile.mdの「道具の表示」)。
fn with_profile(file: &Path, use_it: impl FnOnce(&prof::Recorded) -> ExitCode) -> ExitCode {
    let bytes = match fs::read(file) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("error: cannot read `{}`: {error}", file.display());
            return ExitCode::from(2);
        }
    };
    match prof::read(&bytes) {
        Ok(recorded) => use_it(&recorded),
        Err(error) => {
            eprintln!("error: `{}`: {error}", file.display());
            ExitCode::from(2)
        }
    }
}

fn parse_by(text: &str) -> Result<prof::By, String> {
    match text {
        "function" => Ok(prof::By::Function),
        "line" => Ok(prof::By::Line),
        "role" => Ok(prof::By::Role),
        "worker" => Ok(prof::By::Worker),
        _ => Err(format!(
            "`{text}` is not a table (function, line, role or worker)"
        )),
    }
}

/// 読み込む前にCの関数をつなぐ。プログラムが残したCの宣言のどの`link`のitemにも合わないKEYは、書き誤りとして断る
/// (docs/spec/native.mdの「`--link`」)。`Linker`はここで捨ててよい。開いたライブラリは、プロセスの間ずっと残る
/// (docs/spec/native.mdの「ライブラリと記号」)。
fn link_program(
    program: &eml_lir::Program,
    overrides: Vec<(String, String)>,
) -> Result<eml_cli::Linked, LinkError> {
    eml_clink::check_override_keys(&overrides, &program.c_functions, &program.c_handles)
        .map_err(|key| LinkError::UnknownOverride { key })?;
    Linker::new(overrides).link(&program.c_functions, &program.c_handles)
}

/// `--link` の値。KEY と VALUE はどちらも空にできない (docs/spec/stdlib.md の「起動」)。
fn parse_link(text: &str) -> Result<(String, String), String> {
    match text.split_once('=') {
        Some((key, value)) if !key.is_empty() && !value.is_empty() => {
            Ok((key.to_string(), value.to_string()))
        }
        _ => Err(format!("`{text}` is not KEY=VALUE")),
    }
}

/// `--gui`と`EML_GUI`の値。`std.Gui`が窓を開くbackendを選ぶ (docs/spec/stdlib.mdの「起動」)。
#[derive(Clone, Copy)]
enum GuiChoice {
    Native,
    Stub,
}

fn parse_gui(text: &str) -> Result<GuiChoice, String> {
    match text {
        "native" => Ok(GuiChoice::Native),
        "stub" => Ok(GuiChoice::Stub),
        _ => Err(format!("`{text}` is not a GUI backend (native or stub)")),
    }
}

/// 選んだbackend。stubは窓を開かず、見せた窓ごとに閉じる求めを1回送る (docs/spec/stdlib.mdの「起動」)。
#[cfg(feature = "gui")]
fn backend(gui: GuiChoice) -> eml_cli::Backend {
    match gui {
        GuiChoice::Native => eml_cli::Backend::Native,
        GuiChoice::Stub => eml_cli::Backend::Stub(eml_cli::Script::default()),
    }
}

/// `--gui`がないときのbackend。`EML_GUI`がなければnativeにする。
fn gui_from_env() -> Result<GuiChoice, String> {
    match std::env::var("EML_GUI") {
        Ok(text) => parse_gui(&text).map_err(|message| format!("EML_GUI: {message}")),
        Err(std::env::VarError::NotUnicode(_)) => Err("EML_GUI: not valid unicode".to_string()),
        Err(std::env::VarError::NotPresent) => Ok(GuiChoice::Native),
    }
}

/// 実行時エラーでない run の終わりに、数えた仕事を標準エラーの1行に出す (docs/implementation/architecture.md の「CLI と lib API」)。
fn print_stats(finished: &Finished) {
    let fields: Vec<String> = finished
        .stats
        .fields()
        .iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
    eprintln!("stats: {}", fields.join(" "));
}

/// `eml FILE ARGS...` を `eml run FILE ARGS...` にする (docs/spec/stdlib.md の「起動」)。`-` で始まる最初の引数は今と同じく
/// clap が読むので、綴りを誤ったフラグは使い方の誤りのままである。
fn with_run(mut argv: Vec<OsString>) -> Vec<OsString> {
    let is_file = argv.get(1).is_some_and(|first| {
        let first = first.to_string_lossy();
        !first.starts_with('-') && !SUBCOMMANDS.contains(&first.as_ref())
    });
    if is_file {
        argv.insert(1, OsString::from("run"));
    }
    argv
}

/// `run`のファイルより後ろの引数をclapに渡さずに切り離す (docs/spec/stdlib.mdの「起動」)。clapに読ませると、ファイルの直後の
/// `--debug`や`--help`や`--`をスクリプトの引数にできない。ファイルは`run`の後の、値を取るフラグの値でない、`-`で
/// 始まらない最初の引数である。値を取るフラグと同じ引数は次の引数も取り、`--workers=2`のような引数は自分だけを取る。
fn split_script_args(mut argv: Vec<OsString>) -> (Vec<OsString>, Vec<OsString>) {
    if argv.get(1).is_none_or(|command| command != "run") {
        return (argv, Vec::new());
    }
    let value_flags = run_value_flags();
    let mut index = 2;
    while let Some(arg) = argv.get(index) {
        let arg = arg.to_string_lossy();
        if value_flags.iter().any(|flag| *flag == arg) {
            index += 2;
        } else if arg.starts_with('-') {
            index += 1;
        } else {
            let tail = argv.split_off(index + 1);
            return (argv, tail);
        }
    }
    (argv, Vec::new())
}

/// `run` の値を取るフラグの長い名前 (`--workers`)。clap の定義から読むので、フラグを足しても分け方の規則を直さずに済む。
fn run_value_flags() -> Vec<String> {
    let cli = Cli::command();
    let Some(run) = cli.find_subcommand("run") else {
        return Vec::new();
    };
    run.get_arguments()
        .filter(|arg| arg.get_action().takes_values())
        .filter_map(|arg| arg.get_long())
        .map(|long| format!("--{long}"))
        .collect()
}

/// エントリが読めないことは、読み込みの段に入る前に使い方の誤りとして報告する。依存先が読めないことは E1026 である。
/// パッケージの誤りも、読み込みの段に入る前に報告する (docs/spec/modules.mdの「manifestの探し方」)。
fn load(path: &Path, manifest: Option<&ManifestArg>) -> Option<Session> {
    let (entry, text) = open(path, manifest)?;
    Some(Session::load(&entry.request(&text), &entry.source()))
}

/// エントリのファイルを読み、そのパッケージを決める。誤りは`load`と同じく書く。
fn open(path: &Path, manifest: Option<&ManifestArg>) -> Option<(package::Entry, String)> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("error: cannot read `{}`: {error}", path.display());
            return None;
        }
    };
    match package::for_entry(path, manifest) {
        Ok(entry) => Some((entry, text)),
        Err(error) => {
            eprintln!("error: {error}");
            None
        }
    }
}

/// ライブラリの検査のセッション。根のライブラリのどのモジュールも読む (docs/spec/modules.mdの「ライブラリの検査」)。
fn load_library(manifest: &Path) -> Option<Session> {
    let (project, modules) = read_library(manifest)?;
    let modules: Vec<(ModulePath, &str)> = modules
        .iter()
        .map(|(path, text)| (path.clone(), text.as_str()))
        .collect();
    let request = Request {
        packages: Cow::Borrowed(project.packages()),
        target: Target::Library(&modules),
    };
    Some(Session::load(&request, &project.source()))
}

/// 根のライブラリのパッケージと、そのどのモジュールの本文も読む。誤りは書いて`None`を返す。
fn read_library(manifest: &Path) -> Option<(package::Project, Vec<(ModulePath, String)>)> {
    let read = package::for_manifest(manifest).and_then(|project| {
        let modules = project.library_modules()?;
        Ok((project, modules))
    });
    match read {
        Ok(read) => Some(read),
        Err(error) => {
            eprintln!("error: {error}");
            None
        }
    }
}

/// `--front`の値のフロントエンド。
fn front_end(program: PathBuf) -> FrontEnd {
    // SAFETY: 利用者がコマンドラインで名指した実行ファイルを、利用者の言葉で信頼する。`--link`が信頼するライブラリを
    // 名指すのと同じである(docs/spec/unsafe.md、R-13)。
    unsafe { FrontEnd::at(program) }
}

/// 直接か`front`の子で要求を流す。継ぎ目の誤りは`` error: front end `{p}`: {SeamError} ``の1行を書いて2で、子が
/// 割り込まれたら何も書かずに130か143で終わる。`Failed`では子の標準エラーのバイトを先に写す
/// (docs/spec/seam.mdの「誤りと終了コード」)。
fn fronted(
    front: Option<&FrontEnd>,
    kind: Kind,
    request: &Request<'_>,
    source: &dyn ModuleSource,
) -> Result<Fronted, ExitCode> {
    use std::io::Write as _;
    eml_cli::front::request(front, kind, request, source).map_err(|error| {
        match &error {
            SeamError::Interrupted { terminated } => {
                return ExitCode::from(if *terminated { 143 } else { 130 });
            }
            SeamError::Failed { stderr, .. } => {
                let _ = std::io::stderr().lock().write_all(stderr);
            }
            _ => {}
        }
        let shown = front.map_or_else(String::new, |front| front.program().display().to_string());
        eprintln!("error: front end `{shown}`: {error}");
        ExitCode::from(2)
    })
}

/// 実行かビルドに使うプログラム。診断の誤りがあれば何も書かず、LIRの上限を超えていればその1行を書いて、1で終わる
/// (docs/implementation/status.mdの「上限」)。
fn admitted(
    program: Option<Result<eml_lir::Trusted, eml_lir::LimitError>>,
) -> Result<eml_lir::Trusted, ExitCode> {
    match program {
        Some(Ok(program)) => Ok(program),
        Some(Err(error)) => {
            eprintln!("error: {error}");
            Err(ExitCode::from(1))
        }
        None => Err(ExitCode::from(1)),
    }
}

fn parse_manifest(text: &str) -> Result<ManifestArg, String> {
    Ok(ManifestArg::parse(text))
}
