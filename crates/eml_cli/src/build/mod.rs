//! `eml build` (docs/spec/build.md)。リンクの引数はデータとして計算し (`plan`)、実行系のライブラリは
//! 実行系のディレクトリのmanifestで選んで確かめる (`runtime`)。安全でない操作も、プロファイル用のビルドだけの
//! コードも持たない。OSで分かれるコンパイルの条件は`tool`だけにある。組んだコードをこのプロセスで読み込むことも
//! 動かすこともしない。

mod plan;
mod runtime;
mod stack;
mod target;
mod tool;

use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

pub use plan::{LinkPlan, Request, library_args, plan};
pub use runtime::{Manifest, Runtime, runtime_dir};
pub use target::Target;
pub use tool::{SystemLinker, resolve};

/// `eml build`の引数のうち、プログラムのほかに要るもの。
#[derive(Debug)]
pub struct Options {
    pub profile: Profile,
    /// 実行ファイルのパス。
    pub output: PathBuf,
    /// `--link`の対。
    pub links: Vec<(String, String)>,
    /// `--linker`の値。
    pub linker: Option<PathBuf>,
    /// `--link-arg`の値。
    pub link_args: Vec<String>,
}

/// `program`を実行ファイルにする。変種も`--link`のKEYの確かめも、プログラムだけから決める。手順は
/// docs/spec/build.mdの「コマンド」のとおりで、リンカを決めてからobjectを作る。リンカが見つからなければ、
/// コード生成をせずに止まる。成功すると、実行ファイルとその隣の通知の2つを書く。`sources`は出力が上書きしてはならない
/// ファイルで、エントリと読んだモジュールとグラフのmanifestである (`Entry::read_files`)。
pub fn build(
    program: &eml_lir::Trusted,
    sources: &[PathBuf],
    options: &Options,
) -> Result<(), Error> {
    let target = Target::HOST.ok_or(Error::Unsupported)?;
    eml_clink::check_override_keys(&options.links, &program.c_functions, &program.c_handles)
        .map_err(|error| match error {
            eml_clink::LinkError::UnknownOverride { key } => Error::UnknownLink { key },
            other => unreachable!("check_override_keys reports only unknown keys: {other}"),
        })?;
    let variant = variant(options.profile, program)?;
    let runtime = Runtime::locate(variant)?;
    let output = &options.output;
    let notice = notice_path(target, output);
    check_outputs(sources, &runtime, [output, &notice])?;
    let linker = SystemLinker::find(target, options.linker.as_deref())?;
    let object = eml_aot::object(program).map_err(|error| match error {
        eml_aot::BuildError::Unsupported => Error::Unsupported,
        error => Error::Object(error.to_string()),
    })?;
    let scratch = tool::Scratch::new()?;
    let object_path = scratch.path().join(match target {
        Target::X86_64Windows => "app.obj",
        _ => "app.o",
    });
    fs::write(&object_path, &object.bytes).map_err(|error| Error::Write {
        path: object_path.clone(),
        error,
    })?;
    let libraries = library_args(
        target,
        &program.c_functions,
        &program.c_handles,
        &options.links,
    );
    let plan = plan(&Request {
        target,
        profile: options.profile,
        object: &object_path,
        output,
        archive: &runtime.archive,
        runtime_args: &runtime.manifest.links,
        libraries: &libraries,
        link_args: &options.link_args,
    });
    // 出力のパスのシンボリックリンクは、リンカにたどらせずに消す。リンカの書くファイルが、リンクの先のファイルを
    // 書き換えないようにするためである。ディレクトリを指すリンクは残す。リンカはそこに書けずに失敗する
    let link = fs::symlink_metadata(output).is_ok_and(|meta| meta.file_type().is_symlink());
    if link && !output.is_dir() {
        fs::remove_file(output).map_err(|error| Error::Write {
            path: output.clone(),
            error,
        })?;
    }
    linker.run(&plan.args)?;
    copy_notice(&runtime, output, &notice)
}

// 出力と通知のどちらかが、このビルドで読んだソースのファイル (エントリ、読んだモジュール、グラフのmanifest。
// `sources`が渡す) か、実行系のディレクトリ (変種のディレクトリを並べた
// ディレクトリ) とその隣の`{名前}-prof`の中を指すなら断る。後者はプロファイル用のビルドの実行系のディレクトリで、
// どちらもほかのビルドとテストが読む。シンボリックリンクを解いたパスで比べる。まだないファイルは、ディレクトリを
// 解いたパスに名前をつないで比べる
fn check_outputs(sources: &[PathBuf], runtime: &Runtime, paths: [&Path; 2]) -> Result<(), Error> {
    let sources: Vec<PathBuf> = sources
        .iter()
        .filter_map(|path| fs::canonicalize(path).ok())
        .collect();
    let root = runtime.dir.parent().unwrap_or(&runtime.dir);
    let mut twin = root.as_os_str().to_owned();
    twin.push("-prof");
    let guarded: Vec<(PathBuf, PathBuf)> = [root.to_path_buf(), PathBuf::from(twin)]
        .into_iter()
        .filter_map(|dir| Some((fs::canonicalize(&dir).ok()?, dir)))
        .collect();
    for path in paths {
        let Some(resolved) = resolved(path) else {
            continue;
        };
        if sources.contains(&resolved) {
            return Err(Error::OverwritesSource {
                output: path.to_path_buf(),
            });
        }
        if let Some((_, dir)) = guarded.iter().find(|(real, _)| resolved.starts_with(real)) {
            return Err(Error::OverwritesRuntime {
                output: path.to_path_buf(),
                dir: dir.clone(),
            });
        }
    }
    Ok(())
}

fn resolved(path: &Path) -> Option<PathBuf> {
    if let Ok(path) = fs::canonicalize(path) {
        return Some(path);
    }
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    Some(fs::canonicalize(parent).ok()?.join(path.file_name()?))
}

// 実行ファイルと通知はそろって書く。通知を書けなければ、リンクした実行ファイルも消す
fn copy_notice(runtime: &Runtime, output: &Path, notice: &Path) -> Result<(), Error> {
    let source = runtime.dir.join("THIRD-PARTY-LICENSES-runtime.md");
    let copied = match fs::read(&source) {
        Ok(text) => write_new(notice, &text).map_err(|error| Error::Write {
            path: notice.to_path_buf(),
            error,
        }),
        Err(error) => Err(Error::Read {
            path: source,
            error,
        }),
    };
    if copied.is_err() {
        let _ = fs::remove_file(output);
    }
    copied
}

// `path`にあるものを消してから、新しいファイルとして書く。前からあったシンボリックリンクをたどって、リンクの先を
// 書き換えないためである。書きかけで失敗すれば、書いた分を消す
fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    if let Err(error) = file.write_all(bytes) {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(error);
    }
    Ok(())
}

/// 実行ファイル`output`の隣に置く通知のパス。ファイルの名前の後に`-THIRD-PARTY-LICENSES.md`を付ける。Windowsの
/// 対象では、名前の最後の`.exe` (大文字と小文字を区別しない) を1つ外してから付ける。ほかの`.`は残す。
pub fn notice_path(target: Target, output: &Path) -> PathBuf {
    let name = Path::new(output.file_name().unwrap_or(output.as_os_str()));
    let exe = name
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"));
    let stem = match name.file_stem() {
        Some(stem) if target == Target::X86_64Windows && exe => stem,
        _ => name.as_os_str(),
    };
    let mut file = OsString::from(stem);
    file.push("-THIRD-PARTY-LICENSES.md");
    output.with_file_name(file)
}

/// `-o`がないときの出力。作業ディレクトリに、ソースのファイルの名前から拡張子を1つ外した名前で置く。
/// Windowsの対象では`.exe`を付ける。
pub fn default_output(file: &Path, target: Option<Target>) -> PathBuf {
    let mut name = OsString::from(file.file_stem().unwrap_or(file.as_os_str()));
    if target == Some(Target::X86_64Windows) {
        name.push(".exe");
    }
    PathBuf::from(name)
}

/// アプリの種類。`Gui`のアプリはtoolkitを持つ変種をリンクし、Windowsではコンソールを持たない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    Console,
    Gui,
}

/// 実行系のライブラリの変種。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Variant {
    pub tls: bool,
    pub gui: bool,
}

impl Variant {
    /// 実行系のディレクトリの中の、変種のディレクトリの名前。Rustのコードで変種の名前を書くのはここだけで、
    /// スクリプトは`nix/variants.sh`だけに書く (docs/spec/build.mdの「プロファイルと変種」)。
    pub fn name(self) -> &'static str {
        match (self.tls, self.gui) {
            (false, false) => "base",
            (true, false) => "tls",
            (false, true) => "gui",
            (true, true) => "tls+gui",
        }
    }
}

/// アプリがリンクする変種。`tls`と`gui`の決めは、プログラムが呼ぶexternの行の名前だけで、`std.Tls.`で始まる行を呼ぶと
/// `tls`、`std.Gui.`で始まる行を呼ぶと`console`では誤りになる。実行系の変種は、プログラムが呼ぶ行を備えればよく、
/// importしただけで行を呼ばないプログラムはTLSやツールキットのコードを走らせない。変種を決めるのはこの関数だけである
/// (docs/spec/build.mdの「プロファイルと変種」)。
pub fn variant(profile: Profile, program: &eml_lir::Program) -> Result<Variant, Error> {
    let mut tls = false;
    let mut gui = false;
    let calls = program
        .functions
        .iter()
        .flat_map(|function| &function.blocks)
        .flat_map(|block| &block.stmts)
        .filter_map(|stmt| match &stmt.kind {
            eml_lir::StmtKind::Let {
                rhs: eml_lir::Rhs::Extern { ext, .. },
                ..
            } => ext.std(),
            _ => None,
        });
    for ext in calls {
        let name = ext.row().name;
        tls |= name.starts_with("std.Tls.");
        gui |= name.starts_with("std.Gui.");
    }
    if gui && profile == Profile::Console {
        return Err(Error::GuiNeedsProfile);
    }
    Ok(Variant {
        tls,
        gui: profile == Profile::Gui,
    })
}

/// `eml build`を止める誤り。`Display`はstderrに書く行そのもので、どれも終了コード2で終わる
/// (docs/spec/build.mdの「誤りと終了コード」)。
#[derive(Debug)]
pub enum Error {
    /// `std.Gui`を読むプログラムを`console`で組もうとした。
    GuiNeedsProfile,
    /// このコンパイラの対象が、`eml build`の組める対象でない。
    Unsupported,
    /// 実行系のディレクトリに、変種のディレクトリか、manifestか、manifestの名指すアーカイブがない。`dir`は実行系の
    /// ディレクトリである。
    NoRuntime { variant: Variant, dir: PathBuf },
    /// manifestの値が、このemlの値と違う。`dir`は変種のディレクトリである。
    Mismatch {
        dir: PathBuf,
        key: &'static str,
        found: String,
        expected: String,
    },
    /// manifestの形が違う。`line`は1から数える。
    Malformed { path: PathBuf, line: usize },
    /// manifestがあるのに読めない。
    Read { path: PathBuf, error: io::Error },
    /// 実行系のディレクトリを決めるのに要る、このemlの実行ファイルの場所が分からない。
    CurrentExe(io::Error),
    /// 出力か通知のパスが、このビルドで読んだソースのファイルである。
    OverwritesSource { output: PathBuf },
    /// 出力か通知のパスが、実行系のディレクトリかその`-prof`の付いた隣 (`dir`) の中にある。
    OverwritesRuntime { output: PathBuf, dir: PathBuf },
    /// `--link`のKEYが、プログラムが残したCの宣言のどの`link`の項目にも合わない。
    UnknownLink { key: String },
    /// リンカが見つからない。`name`は探した名前で、Windowsで`--linker`がなければ`None`である。
    NoLinker { name: Option<PathBuf> },
    /// リンカを起動できない。
    RunLinker { program: PathBuf, error: io::Error },
    /// リンカが失敗した。`code`はリンカの終了コードで、シグナルで止まったなら`None`である。`abi`は、リンカの出力に
    /// `eml_abi_`があったかである。
    LinkerFailed {
        program: PathBuf,
        code: Option<i32>,
        abi: bool,
    },
    /// objectを作れない。値は`eml_aot::BuildError`の表示である。
    Object(String),
    /// ファイルを書けない。
    Write { path: PathBuf, error: io::Error },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::GuiNeedsProfile => {
                f.write_str("error: `std.Gui` needs the gui profile (eml build --profile gui)")
            }
            Error::Unsupported => f.write_str("error: eml build is not supported on this machine"),
            Error::NoRuntime { variant, dir } => write!(
                f,
                "error: no `{}` runtime library at `{}` (EML_RUNTIME_DIR names the directory)",
                variant.name(),
                dir.display()
            ),
            Error::Mismatch {
                dir,
                key,
                found,
                expected,
            } => write!(
                f,
                "error: the runtime library at `{}` does not match this eml: {key} is `{found}`, expected `{expected}`",
                dir.display()
            ),
            Error::Malformed { path, line } => write!(
                f,
                "error: the runtime library manifest `{}` is malformed at line {line}",
                path.display()
            ),
            Error::Read { path, error } => {
                write!(f, "error: cannot read `{}`: {error}", path.display())
            }
            Error::CurrentExe(error) => {
                write!(f, "error: cannot find the eml executable: {error}")
            }
            Error::OverwritesSource { output } => write!(
                f,
                "error: the output `{}` would overwrite the source file (pass -o)",
                output.display()
            ),
            Error::OverwritesRuntime { output, dir } => write!(
                f,
                "error: the output `{}` would overwrite the runtime library at `{}` (pass -o)",
                output.display(),
                dir.display()
            ),
            Error::UnknownLink { key } => {
                write!(
                    f,
                    "link error: {}",
                    eml_clink::LinkError::UnknownOverride { key: key.clone() }
                )
            }
            Error::NoLinker { name: Some(name) } => write!(
                f,
                "link error: no linker found: `{}` is not on PATH (pass --linker)",
                name.display()
            ),
            Error::NoLinker { name: None } => f.write_str(
                "link error: no linker found: install the Visual Studio Build Tools with the C++ workload, or pass --linker",
            ),
            Error::RunLinker { program, error } => write!(
                f,
                "link error: cannot run the linker `{}`: {error}",
                program.display()
            ),
            Error::LinkerFailed { program, code, abi } => {
                write!(f, "link error: the linker `{}` failed ", program.display())?;
                match code {
                    Some(code) => write!(f, "(exit code {code})")?,
                    None => f.write_str("(killed)")?,
                }
                if *abi {
                    f.write_str("\nnote: the runtime library and this eml disagree on the ABI (rebuild the runtime library)")?;
                }
                Ok(())
            }
            Error::Object(error) => write!(f, "error: cannot build the object: {error}"),
            Error::Write { path, error } => {
                write!(f, "error: cannot write `{}`: {error}", path.display())
            }
        }
    }
}

impl std::error::Error for Error {}
