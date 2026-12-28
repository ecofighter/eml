//! 深さのコーパス。`Trusted::new`までのどの段階も、決まった大きさのスタックを持つスレッドで流し、
//! 分け方を確かめる(docs/implementation/testing.mdの「深さのコーパス」)。

mod shapes;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs, thread};

use eml_cli::{
    Clock, FsProvider, Linker, Options, Packages, Repl, RunConfig, RunFault, RuntimeError, Session,
    package, script_host,
};
use eml_test_support::CaptureHost;
use shapes::{GUARD, Limit, Outcome, Shape, Source, flat, nest, shape};

/// 平らな形のスレッドの大きさ。普段の大きさでは1要素64バイト以上、守りの大きさでは16バイト以上の再帰があふれる。
const FLAT_STACK: usize = 512 * 1024;
/// 上限の入れ子のスレッドの大きさ。
const NEST_STACK: usize = 2 * 1024 * 1024;
/// `Repl::eval`の場合のスレッドの大きさ。実行系は、スタックが4 MiB以下の呼び手でコードを走らせない
/// (`crates/eml_runtime/src/run.rs`の`CALLER_LEAST`)。
const EVAL_STACK: usize = 8 * 1024 * 1024;

/// 場合を流す道。
#[derive(Debug, Clone, Copy, PartialEq)]
enum Via {
    /// `Session`の段階とdumpだけを流す。
    Session,
    /// `eml run --load-only`と同じ道で、ネイティブのコードを読み込むところまで流す。
    Load,
    /// `Repl::type_of`に入力を渡す。
    TypeOf,
    /// `Repl::eval`に入力を渡し、下ろしとネイティブのコードの実行まで流す。
    Eval,
    /// ファイルの空行で分けた入力を、1つのセッションの`Repl::eval`に順に渡す。
    Inputs,
}

#[derive(Clone, Copy)]
struct Case {
    generate: fn(usize) -> Source,
    /// 上限の形では、E0013が出ない最も大きな`n`を二分で確かめた値である。
    size: usize,
    expected: Outcome,
    via: Via,
}

impl Case {
    const fn new(generate: fn(usize) -> Source, size: usize) -> Case {
        Case {
            generate,
            size,
            expected: Outcome::Trusted,
            via: Via::Session,
        }
    }

    fn small(shape: &Shape) -> Case {
        Case {
            expected: shape.expected,
            ..Case::new(shape.generate, shape.small)
        }
    }

    fn guard(shape: &Shape) -> Case {
        Case {
            expected: shape.guard_over.map_or(shape.expected, Outcome::Limit),
            // エフェクトの数の上限は、読み込みが断る
            via: match shape.guard_over {
                Some(Limit::Effects) => Via::Load,
                Some(Limit::Lir) | None => Via::Session,
            },
            ..Case::new(shape.generate, shape.guard)
        }
    }
}

/// REPLの入力の場合。式をそのまま入力にするので、`main`の中で`let`に束縛する`cap::lists`より1段深く入る。
const REPL: Case = Case {
    via: Via::TypeOf,
    ..Case::new(nest::lists, 254)
};

/// 通る最も深い入れ子と、その1つ上のE0013を流す。
fn run_cap(name: &str, case: Case) {
    run(name, &case, NEST_STACK);
    let above = Case {
        size: case.size + 1,
        expected: Outcome::Diagnostics(&["E0013"]),
        ..case
    };
    run(name, &above, NEST_STACK);
}

/// 平らな形ごとの、普段の実行の大きさの場合。
mod small {
    use super::*;

    macro_rules! case {
        ($name:ident) => {
            #[test]
            fn $name() {
                let case = Case::small(shape(stringify!($name)));
                run(
                    concat!("depth::small::", stringify!($name)),
                    &case,
                    FLAT_STACK,
                );
            }
        };
    }
    shapes::each_flat!(case);
}

/// 広いrowの下の、`mask`つきの呼び出しのIRのテキストは、大きさに比例する。使いごとに項目を書くと、項目の数と使いの数の積で
/// 伸びる(docs/spec/lir.mdの「正規形」)。定数の分を除くために、大きさを倍にしたときの増分の比を見る。2乗なら比は4に近づく。
/// 番号の桁が増える分、比は2を少し超える。
#[test]
fn the_text_of_masked_calls_grows_with_the_program() {
    let text = |n: usize| {
        let files = flat::wide_row_live(n);
        let dir = write_files(&format!("depth::masked_text_{n}"), &files);
        let entry = package::for_entry(&dir.join("main.em"), None).expect("the entry loads");
        let session = Session::load(&entry.request(&files[0].1), &entry.source());
        let core = session.dump_core(eml_core_ir::Pass::Evidence).0;
        let lir = session.dump_lir(eml_lir::Pass::Reuse).0;
        let _ = fs::remove_dir_all(dir);
        [
            core.expect("no errors").len(),
            lir.expect("no errors").len(),
        ]
    };
    let sizes = [64, 128, 256].map(text);
    for (i, ir) in ["Core IR", "LIR"].into_iter().enumerate() {
        let [small, middle, large] = sizes.map(|size| size[i]);
        let ratio = (large - middle) as f64 / (middle - small) as f64;
        assert!(
            ratio < 2.2,
            "{ir}: {small}, {middle}, {large} bytes ({ratio:.2})"
        );
    }
}

/// 平らな形ごとの、releaseで流す守りの大きさの場合。
mod guard {
    use super::*;

    macro_rules! case {
        ($name:ident) => {
            #[test]
            #[ignore = "guard size runs in release"]
            fn $name() {
                let case = Case::guard(shape(stringify!($name)));
                run(
                    concat!("depth::guard::", stringify!($name)),
                    &case,
                    FLAT_STACK,
                );
            }
        };
    }
    shapes::each_flat!(case);
}

/// 深いディレクトリの下のモジュール。macOSのパスの長さの上限(`PATH_MAX`、1,024バイト)は1,000段を持てない。
#[test]
#[cfg_attr(target_os = "macos", ignore = "PATH_MAX is 1024 bytes")]
fn deep_dir() {
    let case = Case::new(flat::deep_dir, 1_000);
    run("depth::deep_dir", &case, FLAT_STACK);
}

/// manifestの入れ子の上限の両側と、`toml`のそれぞれの上限まで重ねた形。上限より深いmanifestは、`toml`が読む前に
/// 断る(docs/spec/modules.mdの「manifest」)。
mod manifest_nest {
    use super::*;

    const TOO_DEEP: &str = "the manifest nests deeper than 128 levels";

    fn run_nest(name: &str, files: Source, expected: &'static str, stack: usize) {
        let case = Case {
            expected: Outcome::Package(expected),
            ..Case::new(flat::hello, 0)
        };
        run_files(name, &case, files, stack);
    }

    #[test]
    fn at_the_limit() {
        run_nest(
            "depth::manifest_nest::at_the_limit",
            flat::manifest_nest(2, 2, 60, 2),
            "unknown field `a`",
            FLAT_STACK,
        );
    }

    #[test]
    fn over_the_limit() {
        run_nest(
            "depth::manifest_nest::over_the_limit",
            flat::manifest_nest(2, 2, 61, 2),
            TOO_DEEP,
            NEST_STACK,
        );
    }

    #[test]
    fn stacked_to_every_limit_of_toml() {
        run_nest(
            "depth::manifest_nest::stacked_to_every_limit_of_toml",
            flat::manifest_nest(80, 80, 80, 80),
            TOO_DEEP,
            FLAT_STACK,
        );
    }

    #[test]
    fn behind_the_recursion_guard_of_toml() {
        run_nest(
            "depth::manifest_nest::behind_the_recursion_guard_of_toml",
            flat::manifest_bypass(),
            TOO_DEEP,
            FLAT_STACK,
        );
    }
}

mod cap {
    use super::*;

    macro_rules! sites {
        ($($name:ident => $case:expr,)*) => {
            $(
                #[test]
                fn $name() {
                    run_cap(concat!("depth::cap::", stringify!($name)), $case);
                }
            )*
        };
    }

    // 上限の256より小さい分は、生成器が入れ子の外で使う段である
    sites! {
        parens => Case::new(nest::parens, 253),
        operators => Case::new(nest::operators, 253),
        blocks => Case::new(nest::blocks, 253),
        types => Case::new(nest::types, 255),
        lists => Case::new(nest::lists, 253),
        types_and_lists => Case::new(nest::types_and_lists, 254),
        patterns => Case::new(nest::patterns, 253),
        string_holes => Case::new(nest::string_holes, 253),
        arrows => Case::new(nest::arrows, 255),
        ifs => Case::new(nest::ifs, 253),
        matches => Case::new(nest::matches, 253),
        lambdas => Case::new(nest::lambdas, 253),
        uses => Case::new(nest::uses, 253),
    }

    /// `type_of`は入力を前端で検査するだけでコードを走らせないので、上限の場合のスレッドで流せる。
    #[test]
    fn repl() {
        run_cap("depth::cap::repl", REPL);
    }
}

/// `var`の上限の場合。`sites!`の外に置くので、`measure`は名前で拾う。
const VAR_BLOCK: Case = Case::new(nest::var_block, 253);
const VAR_USE_MIX: Case = Case::new(nest::var_use_mix, 253);

#[test]
fn var_block() {
    run_cap("depth::var_block", VAR_BLOCK);
}

#[test]
fn var_use_mix() {
    run_cap("depth::var_use_mix", VAR_USE_MIX);
}

mod effects_limit {
    use super::*;

    const fn case(n: usize, expected: Outcome) -> Case {
        Case {
            expected,
            via: Via::Load,
            ..Case::new(flat::effects, n)
        }
    }

    /// `Panic`と`IO`を足して、ちょうど65,535個になる。
    const ACCEPTED: Case = case(65_533, Outcome::Trusted);
    const REFUSED: Case = case(65_534, Outcome::Limit(Limit::Effects));

    #[test]
    #[ignore = "guard size runs in release"]
    fn accepted() {
        run("depth::effects_limit::accepted", &ACCEPTED, FLAT_STACK);
    }

    #[test]
    #[ignore = "guard size runs in release"]
    fn refused() {
        run("depth::effects_limit::refused", &REFUSED, FLAT_STACK);
    }
}

/// LIRの上限の両側。上限ちょうどは通り、1つ上は上限の誤りになる。
mod lir_limit {
    use super::*;

    macro_rules! sides {
        ($($(#[$attr:meta])? $name:ident => ($generate:expr, $size:expr, $expected:expr),)*) => {
            $(
                #[test]
                $(#[$attr])?
                fn $name() {
                    let case = Case {
                        expected: $expected,
                        ..Case::new($generate, $size)
                    };
                    run(concat!("depth::lir_limit::", stringify!($name)), &case, FLAT_STACK);
                }
            )*
        };
    }

    sides! {
        tuple_wide_limit_at => (flat::tuple_wide, 32_768, Outcome::Trusted),
        tuple_wide_limit_over => (flat::tuple_wide, 32_769, Outcome::Limit(Limit::Lir)),
        // ラムダの関数の引数は`n + 1`個である。devの1つの場合は1秒を超える
        #[ignore = "guard size runs in release"]
        capture_params_at => (flat::capture_params, 7_999, Outcome::Trusted),
        #[ignore = "guard size runs in release"]
        capture_params_over => (flat::capture_params, 8_000, Outcome::Limit(Limit::Lir)),
        // devの1つの場合は1秒を超える
        #[ignore = "guard size runs in release"]
        constructors_limit_over => (flat::constructors_limit, 65_537, Outcome::Limit(Limit::Lir)),
    }

    /// コンストラクタが65,536個のdata型は、ネイティブのコードまで下ろして読み込める。最後のコンストラクタのタグは
    /// ヘッダの16ビットの最大の値で、下ろしはそれを狭めて書く(docs/spec/lir.mdの「verifier」)。
    #[test]
    #[ignore = "guard size runs in release"]
    fn constructors_limit_at() {
        let case = Case {
            via: Via::Load,
            ..Case::new(flat::constructors_limit, 65_536)
        };
        run("depth::lir_limit::constructors_limit_at", &case, FLAT_STACK);
    }

    /// `apply`の引数が`MAX_PARAMS`より多くても、ネイティブのコードを読み込める。数がちょうどの道の署名はx64の`tail`の
    /// 引数の上限を超えるので、下ろしはその道を作らない(docs/spec/native.mdの「関数の値」)。
    #[test]
    #[ignore = "guard size runs in release"]
    fn curry_over_the_parameter_bound() {
        let case = Case {
            via: Via::Load,
            ..Case::new(flat::curry, 16_384)
        };
        run(
            "depth::lir_limit::curry_over_the_parameter_bound",
            &case,
            FLAT_STACK,
        );
    }
}

/// `name`のスレッドで、`case`のプログラムを流し、分け方を確かめる。スタックがあふれたときの文は
/// スレッドの名前を出すので、場合の名前をスレッドに付ける。
fn run(name: &str, case: &Case, stack: usize) {
    run_files(name, case, (case.generate)(case.size), stack);
}

fn run_files(name: &str, case: &Case, files: Source, stack: usize) {
    // `measure`は、この変数で子のプロセスのスレッドの大きさを変える
    let stack = env::var("EML_DEPTH_STACK").ok().map_or(stack, |bytes| {
        bytes.parse().expect("EML_DEPTH_STACK is in bytes")
    });
    let dir = write_files(name, &files);
    let (via, expected) = (case.via, case.expected);
    let thread = thread::Builder::new()
        .name(name.to_string())
        .stack_size(stack)
        .spawn({
            let dir = dir.clone();
            move || {
                let actual = match via {
                    Via::Session => session(&dir, &files, false),
                    Via::Load => session(&dir, &files, true),
                    Via::TypeOf => type_of(&dir, &files),
                    Via::Eval => eval(&dir, &files),
                    Via::Inputs => inputs(&dir, &files),
                };
                assert_outcome(expected, actual);
            }
        })
        .expect("cannot spawn the case's thread");
    if let Err(payload) = thread.join() {
        std::panic::resume_unwind(payload);
    }
    let _ = fs::remove_dir_all(dir);
}

fn write_files(name: &str, files: &Source) -> PathBuf {
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    // Windowsのパスは`:`を持てない
    crate::common::temp_project(&name.replace("::", "-"), &files)
}

/// 流した場合の実際の終わり方。
#[derive(Debug)]
enum Actual {
    Trusted,
    Diagnostics(Vec<String>),
    Package(String),
    Limit(Limit),
}

fn assert_outcome(expected: Outcome, actual: Actual) {
    let matches = match (&expected, &actual) {
        (Outcome::Trusted, Actual::Trusted) => true,
        (Outcome::Diagnostics(codes), Actual::Diagnostics(found)) => found == codes,
        (Outcome::Package(part), Actual::Package(message)) => message.contains(part),
        (Outcome::Limit(limit), Actual::Limit(found)) => limit == found,
        _ => false,
    };
    assert!(matches, "expected {expected:?}, got {actual:?}");
}

fn errors(diagnostics: &[eml_diagnostics::Diagnostic]) -> Vec<String> {
    let mut codes: Vec<String> = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.is_error())
        .map(|diagnostic| diagnostic.code.to_string())
        .collect();
    codes.sort();
    codes.dedup();
    codes
}

/// `Session`のどの段階のメソッドと、どのdumpの書き手も流す。`load`なら、続けて`eml run --load-only`の道を流す。
fn session(dir: &Path, files: &Source, load: bool) -> Actual {
    let entry_path = dir.join("main.em");
    let entry = match package::for_entry(&entry_path, None) {
        Ok(entry) => entry,
        Err(error) => return Actual::Package(error.to_string()),
    };
    let text = &files[0].1;
    for (path, text) in files.iter().filter(|(path, _)| path.ends_with(".em")) {
        eml_cli::syntax_dump(path, text);
    }
    let session = Session::load(&entry.request(text), &entry.source());
    session.def_map();
    session.lower();
    session.check();
    session.dump_types();
    for pass in [
        eml_core_ir::Pass::Translate,
        eml_core_ir::Pass::Optimize,
        eml_core_ir::Pass::Evidence,
    ] {
        session.dump_core(pass);
    }
    for pass in [
        eml_lir::Pass::Boxing,
        eml_lir::Pass::Flatten,
        eml_lir::Pass::Contract,
        eml_lir::Pass::Borrow,
        eml_lir::Pass::Dispatch,
        eml_lir::Pass::Perceus,
        eml_lir::Pass::Reuse,
    ] {
        session.dump_lir(pass);
    }
    let compiled = session.compile();
    let codes = errors(&compiled.diagnostics);
    if !codes.is_empty() {
        return Actual::Diagnostics(codes);
    }
    let Ok(program) = compiled.program.expect("a program without errors compiles") else {
        return Actual::Limit(Limit::Lir);
    };
    if !load {
        return Actual::Trusted;
    }
    let linked = Linker::new(Vec::new())
        .link(&program.c_functions, &program.c_handles)
        .expect("the program links");
    let config = RunConfig::new(Clock::virtual_time()).with_load_only(true);
    let host = script_host(PathBuf::new(), Vec::new());
    match eml_cli::execute(&program, &linked, &config, host, Options::default()) {
        Ok(_) => Actual::Trusted,
        Err(RuntimeError::Fault {
            fault: RunFault::Internal(reason),
            ..
        }) if reason == eml_native::Failure::TOO_MANY_EFFECTS => Actual::Limit(Limit::Effects),
        Err(error) => panic!("the load failed: {error}"),
    }
}

/// ファイルの`main`の束縛の式。REPLには、`let`の入力でなく式の入力として渡す。
fn bound_expression(files: &Source) -> &str {
    files[0]
        .1
        .lines()
        .find_map(|line| line.trim().strip_prefix("let x = "))
        .expect("the case binds `x`")
}

fn new_repl(dir: &Path) -> Repl {
    let host = CaptureHost::new(dir.to_path_buf())
        .without_stdin()
        .into_ref();
    Repl::new(
        &RunConfig::new(Clock::virtual_time()),
        Packages::single(""),
        Box::new(FsProvider::new(dir)),
        host,
    )
}

fn type_of(dir: &Path, files: &Source) -> Actual {
    let typed = new_repl(dir).type_of(bound_expression(files));
    let codes = errors(&typed.diagnostics);
    if !codes.is_empty() {
        return Actual::Diagnostics(codes);
    }
    assert!(typed.ty.is_some(), "the query has no type");
    Actual::Trusted
}

fn eval(dir: &Path, files: &Source) -> Actual {
    let mut repl = new_repl(dir);
    let evaluated = repl.eval(bound_expression(files));
    let codes = errors(&evaluated.diagnostics);
    if !codes.is_empty() {
        return Actual::Diagnostics(codes);
    }
    assert_eq!(evaluated.outcome, eml_cli::Outcome::Accepted);
    assert!(repl.close().leaks.is_none(), "the session leaks");
    Actual::Trusted
}

fn inputs(dir: &Path, files: &Source) -> Actual {
    let mut repl = new_repl(dir);
    let mut codes = Vec::new();
    for input in files[0].1.split("\n\n") {
        let evaluated = repl.eval(input);
        let found = errors(&evaluated.diagnostics);
        if found.is_empty() {
            assert_eq!(evaluated.outcome, eml_cli::Outcome::Accepted);
        }
        codes.extend(found);
    }
    assert!(repl.close().leaks.is_none(), "the session leaks");
    if codes.is_empty() {
        return Actual::Trusted;
    }
    codes.sort();
    codes.dedup();
    Actual::Diagnostics(codes)
}

/// `depth::cap::repl`と同じ入力を、下ろしと実行まで流す。実行系の要るスタックが上限の場合のスレッドより
/// 大きいので、`cap`の外に置き、`measure`に入れない。
#[test]
fn repl_eval() {
    let case = Case {
        via: Via::Eval,
        ..REPL
    };
    run("depth::repl_eval", &case, EVAL_STACK);
}

/// 深い型を束ねたREPLのセッション。最初の入力を`Repl::eval`で走らせるので、`repl_eval`と同じく8 MiBのスレッドで
/// 流し、`measure`に入れない。入力の1つの長い関数のネイティブのコードを作る時間(Craneliftのegraphとregalloc2)が
/// 大きさより速く伸び、devの`-j 1`で4,096が1.3 sかかるので、普段の大きさは0.5 s以下に収まる2,048にする
mod repl_deep_type {
    use super::*;

    const SMALL: usize = 2_048;

    const fn deep(size: usize) -> Case {
        Case {
            via: Via::Inputs,
            ..Case::new(flat::repl_deep_type, size)
        }
    }

    const fn deep_err(size: usize) -> Case {
        Case {
            via: Via::Inputs,
            expected: Outcome::Diagnostics(&["E2001", "E2006"]),
            ..Case::new(flat::repl_deep_type_err, size)
        }
    }

    #[test]
    fn small() {
        run("depth::repl_deep_type::small", &deep(SMALL), EVAL_STACK);
    }

    #[test]
    fn small_err() {
        run(
            "depth::repl_deep_type::small_err",
            &deep_err(SMALL),
            EVAL_STACK,
        );
    }

    #[test]
    #[ignore = "guard size runs in release"]
    fn guard() {
        run("depth::repl_deep_type::guard", &deep(GUARD), EVAL_STACK);
    }

    #[test]
    #[ignore = "guard size runs in release"]
    fn guard_err() {
        run(
            "depth::repl_deep_type::guard_err",
            &deep_err(GUARD),
            EVAL_STACK,
        );
    }
}

/// 普段の実行の場合が通る最も小さなスタックを、16 KiBきざみの二分で探して表にする。スタックのあふれは
/// プロセスを止めるので、自分のテストのバイナリを子のプロセスとして起こして測る。
#[test]
#[ignore = "measures the stack each case needs"]
fn measure() {
    const STEP: usize = 16 * 1024;
    let exe = env::current_exe().unwrap();
    let listed = Command::new(&exe)
        .args(["--list", "--format", "terse"])
        .output()
        .unwrap();
    let names: Vec<String> = String::from_utf8(listed.stdout)
        .unwrap()
        .lines()
        .filter_map(|line| line.strip_suffix(": test"))
        .filter(|name| {
            ["depth::small::", "depth::cap::", "depth::var_"]
                .iter()
                .any(|prefix| name.starts_with(prefix))
        })
        .map(str::to_string)
        .collect();
    assert!(!names.is_empty(), "the test binary lists no depth case");

    let passes = |name: &str, bytes: usize| {
        let output = Command::new(&exe)
            // 一覧は`#[ignore]`の場合も含むので、子のプロセスはそれも流す
            .args([name, "--exact", "--include-ignored"])
            .env("EML_DEPTH_STACK", bytes.to_string())
            .output()
            .unwrap();
        output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed")
    };
    let (mut flat_max, mut nest_max) = (0, 0);
    for name in &names {
        let flat = name.starts_with("depth::small::");
        let limit = if flat { FLAT_STACK } else { NEST_STACK };
        assert!(passes(name, limit), "{name} fails at its own stack size");
        let (mut low, mut high) = (1, limit / STEP);
        while low < high {
            let middle = (low + high) / 2;
            if passes(name, middle * STEP) {
                high = middle;
            } else {
                low = middle + 1;
            }
        }
        let needed = high * STEP;
        println!("{name}: {} KiB", needed / 1024);
        if flat {
            flat_max = flat_max.max(needed);
        } else {
            nest_max = nest_max.max(needed);
        }
    }
    println!(
        "flat max: {} KiB, nest max: {} KiB",
        flat_max / 1024,
        nest_max / 1024
    );
    // ほかの対象はフレームの大きさが違うので、測って書くだけにする
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        assert!(flat_max <= 128 * 1024, "flat shapes need more than 128 KiB");
        assert!(nest_max <= 1024 * 1024, "nest limits need more than 1 MiB");
    }
}
