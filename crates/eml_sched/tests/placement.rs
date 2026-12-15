//! スケジューラの置き場所の規則 (docs/spec/scheduler.mdの「runの手順」「lockの順位」「信頼の一覧」)。テスト1つが規則1つ
//! をソースのファイルで確かめる。走査は`scan`が行う。
use crate::scan::{
    Source, body_of, closing, count, crate_dir, files_with, is_ident, new_files, outside_tests,
    sources, squeeze, statements, walk,
};

const RUNTIME: &str = "docs/spec/scheduler.md";
const ARCHITECTURE: &str = "docs/implementation/architecture.md";

fn code_of(sources: &[Source], path: &str) -> String {
    sources
        .iter()
        .find(|source| source.path == path)
        .unwrap_or_else(|| panic!("no file {path}"))
        .code
        .clone()
}

fn with_crate(crate_: &str, sources: Vec<Source>) -> Vec<(String, Source)> {
    sources
        .into_iter()
        .map(|source| (format!("{crate_}/{}", source.path), source))
        .collect()
}

/// `eml_sched`と`eml_runtime`のファイルのうち、コードが`pattern`を持つものと、その数。
fn callers(pattern: &str) -> Vec<(String, usize)> {
    let mut all = with_crate("eml_sched", sources("eml_sched"));
    all.extend(with_crate("eml_runtime", sources("eml_runtime")));
    all.iter()
        .map(|(path, source)| (path.clone(), count(&source.code, pattern, false)))
        .filter(|&(_, n)| n > 0)
        .collect()
}

#[test]
fn enter_has_one_caller() {
    assert_eq!(
        callers("::enter("),
        [("eml_sched/drive.rs".to_string(), 1)],
        "Exec::enter is called once, in drive ({RUNTIME})"
    );
}

#[test]
fn clear_end_has_one_caller() {
    assert!(
        count(
            &code_of(&sources("eml_heap"), "control.rs"),
            "fn clear_end(",
            false
        ) > 0
    );
    assert_eq!(
        callers(".clear_end("),
        [("eml_sched/sequence.rs".to_string(), 1)],
        "Control::clear_end is called once, in sequence.rs ({RUNTIME})"
    );
    let sequence = code_of(&sources("eml_sched"), "sequence.rs");
    assert_eq!(count(body_of(&sequence, "finish"), ".clear_end(", false), 1);
}

#[test]
fn each_kernel_function_has_one_caller_module() {
    // `eml_steps`の各カーネルと`Open`の各操作と、それを行ってよいmodule。カーネルの状態 (`board`、`slot`、`set`) を
    // 名指すのは`run.rs`だけで、ほかのmoduleは`Run`の関数を通してそれに触れる。手は核が持ち、forkとjoinの速い道だけが
    // それを使う
    let kernels: &[(&str, &[&str])] = &[
        ("plan::", &["drive.rs"]),
        ("idle::step", &[]),
        ("verdict::step", &[]),
        ("eml_steps::board", &["run.rs"]),
        ("eml_steps::slot", &["run.rs"]),
        ("eml_steps::set", &["run.rs"]),
        (
            "eml_steps::hand",
            &["core.rs", "fork.rs", "idle.rs", "run.rs"],
        ),
        ("Board::hand(", &["run.rs"]),
        ("board.retire(", &["run.rs"]),
        ("hand.offer(", &["idle.rs", "run.rs"]),
        ("hand.take(", &["fork.rs", "run.rs"]),
        ("eml_steps::open", &[]),
        ("eml_steps::sleepers", &[]),
        ("Sleepers::", &[]),
        ("push_cell(", &[]),
        ("take_oldest(", &[]),
        ("take_detached(", &["idle.rs", "run.rs"]),
        ("take_own(", &["fork.rs"]),
        ("limit::", &[]),
    ];
    let sources = sources("eml_sched");
    assert!(count(&code_of(&sources, "drive.rs"), "plan::next(", false) > 0);
    let run = code_of(&sources, "run.rs");
    // 眠りの集合の区間を開くのは、それを行う3つの関数だけである
    assert_eq!(
        count(&run, ".set.hold()", false),
        3,
        "run.rs locks the sleeper set outside enlist, delist and pass_on ({RUNTIME})"
    );
    for name in ["enlist", "delist", "pass_on"] {
        assert_eq!(
            count(body_of(&run, name), ".set.hold()", false),
            1,
            "{name}"
        );
    }
    for (kernel, allowed) in kernels {
        let found = files_with(&sources, kernel, false);
        assert!(
            found.iter().all(|path| allowed.contains(&path.as_str())),
            "{kernel} is named in {found:?}, outside {allowed:?} ({RUNTIME})"
        );
    }
}

/// シェルは手順の関数も、その位置も、手順が読むものの組も名指さない。シェルはカーネルが答えた効果を行い、位置はカーネル
/// が持つ (docs/spec/scheduler.mdの「眠りと起こし」)。`use`の組の中で`as`で付け替えた名前も数える。
#[test]
fn the_shell_names_no_step_position() {
    const HIDDEN: [&str; 3] = ["step", "Pc", "Seen"];
    for source in sources("eml_sched") {
        let code = &source.code;
        for module in ["idle", "verdict"] {
            for name in HIDDEN {
                let path = format!("{module}::{name}");
                assert_eq!(
                    count(code, &path, true),
                    0,
                    "{} names {path} ({RUNTIME})",
                    source.path
                );
            }
            let glob = format!("{module}::*");
            assert_eq!(count(code, &glob, true), 0, "{}: {glob}", source.path);
            let group = format!("{module}::{{");
            for (at, _) in code.match_indices(&group) {
                if code[..at].chars().next_back().is_some_and(is_ident) {
                    continue;
                }
                let open = at + group.len() - 1;
                let inner = &code[open + 1..open + closing(&code[open..]) - 1];
                for item in inner.split(',') {
                    let name = item.split(" as ").next().unwrap_or(item);
                    assert!(
                        !HIDDEN.contains(&name),
                        "{} imports {module}::{name} ({RUNTIME})",
                        source.path
                    );
                }
            }
        }
    }
}

/// `code`の`pub fn`の名前。`pub(crate) fn`は`pub fn`を含まないので数えない。
fn public_functions(code: &str) -> Vec<&str> {
    code.match_indices("pub fn ")
        .map(|(at, pattern)| {
            let name = &code[at + pattern.len()..];
            &name[..name.find(|c: char| !is_ident(c)).unwrap_or(name.len())]
        })
        .collect()
}

/// カーネルの状態の公開の関数は、どれもスケジューラのコード (テストの外) から呼ばれる。シェルが使わない入口はカーネルに
/// 置かない (docs/implementation/architecture.mdの「`eml_steps`の内部」)。
#[test]
fn every_kernel_state_function_is_called_by_the_shell() {
    let steps = sources("eml_steps");
    let shell: Vec<String> = sources("eml_sched")
        .iter()
        .map(|source| outside_tests(&source.code))
        .collect();
    for file in ["board.rs", "slot.rs", "set.rs"] {
        let code = code_of(&steps, file);
        let names = public_functions(&code);
        assert!(!names.is_empty(), "{file}");
        for name in names {
            let called = shell.iter().any(|code| {
                count(code, &format!(".{name}("), false) + count(code, &format!("::{name}("), false)
                    > 0
            });
            assert!(
                called,
                "{file}: {name} has no caller in eml_sched ({ARCHITECTURE})"
            );
        }
    }
}

/// `code`のすべての関数のシグネチャ。`fn`から本体か`;`までの文と、その行の`fn`の前にあるもの。
fn signatures(code: &str) -> Vec<(bool, &str)> {
    code.match_indices("fn ")
        .filter(|&(at, _)| {
            !code[..at]
                .chars()
                .next_back()
                .is_some_and(crate::scan::is_ident)
        })
        .map(|(at, _)| {
            let end = at + code[at..].find(['{', ';']).unwrap_or(code.len() - at);
            (code[..at].ends_with("unsafe "), &code[at..end])
        })
        .collect()
}

#[test]
fn no_safe_function_is_bounded_by_exec() {
    let bounded = |signature: &str| {
        [":Exec", "impl Exec", ":Workers", "impl Workers"]
            .iter()
            .any(|bound| {
                signature.match_indices(bound).any(|(at, _)| {
                    // `Self::Exec`は関連型を名指し、境界ではない
                    !signature[..at].ends_with(':')
                        && !signature[at + bound.len()..]
                            .chars()
                            .next()
                            .is_some_and(crate::scan::is_ident)
                })
            })
    };
    let files = new_files();
    let mut checked = 0;
    for source in &files {
        for (is_unsafe, signature) in signatures(&outside_tests(&source.code)) {
            if bounded(signature) {
                checked += 1;
                assert!(
                    is_unsafe,
                    "{}: the safe {signature} is bounded by Exec ({RUNTIME})",
                    source.path
                );
            }
        }
    }
    assert!(checked > 0);
}

#[test]
fn a_worker_core_is_reached_only_under_the_run() {
    let files = new_files();
    let core = code_of(&files, "core.rs");
    let at = core
        .find("pub struct WorkerCore")
        .expect("WorkerCore is in core.rs");
    let open = at + core[at..].find('{').unwrap();
    let fields = &core[open..open + crate::scan::closing(&core[open..])];
    assert_eq!(
        count(fields, "pub", true),
        0,
        "WorkerCore has a public field"
    );
    let mut sources_of_cores = Vec::new();
    for source in &files {
        let code = outside_tests(&source.code);
        for (_, signature) in signatures(&code) {
            let at = code.find(signature).unwrap();
            let public = code[..at].ends_with("pub ") || code[..at].ends_with("pub unsafe ");
            let returns = signature.split_once("->").map_or("", |(_, r)| r);
            if public
                && (count(returns, "WorkerCore", true) > 0
                    || count(returns, "Self", true) > 0 && source.path == "core.rs")
            {
                sources_of_cores.push(format!("{}: {signature}", source.path));
            }
        }
    }
    assert_eq!(
        sources_of_cores,
        ["exec.rs: fn take_core(&mut self)->Option<WorkerCore<P>>"],
        "a WorkerCore comes only from Env and Exec::with ({RUNTIME})"
    );
}

#[test]
fn locks_are_taken_only_through_rank() {
    let files = new_files();
    assert!(count(&code_of(&files, "rank.rs"), "Mutex", true) > 0);
    for pattern in ["Mutex", "RwLock", ".lock("] {
        let found: Vec<String> = files_with(&files, pattern, pattern != ".lock(")
            .into_iter()
            .filter(|path| path != "rank.rs")
            .collect();
        assert!(
            found.is_empty(),
            "{pattern} in {found:?} ({RUNTIME}の「lockの順位」)"
        );
    }
}

#[test]
fn the_new_files_have_no_test_only_item() {
    let files = new_files();
    assert!(files.len() >= 9);
    for source in &files {
        let code = &source.code;
        for (at, _) in code.match_indices("#[cfg(test)]") {
            assert!(
                code[at..].starts_with("#[cfg(test)]mod tests"),
                "{}: a cfg(test) item other than mod tests",
                source.path
            );
        }
        for pattern in [
            "cfg(feature",
            "feature=",
            "dead_code",
            "cfg(any(test",
            "cfg(all(test",
        ] {
            assert_eq!(count(code, pattern, false), 0, "{}: {pattern}", source.path);
        }
    }
}

#[test]
fn code_cites_only_spec_and_implementation() {
    // 接頭辞を実行時につなぐのは、このファイルに書いた接頭辞そのものを引用と数えないためである
    let docs = ["docs", ""].join("/");
    let mut cited = 0;
    let mut found = Vec::new();
    let mut paths = Vec::new();
    walk(&crate_dir("eml_sched"), &mut paths);
    for path in paths {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        for (at, _) in text.match_indices(docs.as_str()) {
            let rest = &text[at + docs.len()..];
            if rest.starts_with("spec/") || rest.starts_with("implementation/") {
                cited += 1;
            } else {
                found.push(path.clone());
            }
        }
    }
    assert!(cited > 0);
    assert!(
        found.is_empty(),
        "{found:?} cite docs outside spec and implementation"
    );
}

#[test]
fn the_scanner_sees_only_code() {
    let text = "// Mutex\nlet s = \"plan::next(\";\nlet c = '\"';\nx\n    .lock();\nuse eml_steps::plan;\n";
    let code = squeeze(&crate::scan::blank(text));
    assert_eq!(count(&code, "Mutex", true), 0);
    assert_eq!(count(&code, "plan::next(", false), 0);
    assert_eq!(count(&code, ".lock(", false), 1);
    assert_eq!(count(&code, "plan", true), 1);
    assert_eq!(count("planx xplan", "plan", true), 0);
    let body = body_of("fn f(){let a=catch(||{g();});catch(||h())}fn g(){}", "f");
    assert_eq!(statements(body), ["let a=catch(||{g();})", "catch(||h())"]);
    for statement in [
        "let a=catch(||{g();})",
        "catch(||h())",
        "let _=catch(||h())",
        "catch(||h()).unwrap_or(Err(Halt::Panicked))",
    ] {
        assert!(caught(statement), "{statement}");
    }
    // catchの外で動くコード。後に続く呼び出し、呼び出しが作る閉包、後で計算する値
    for statement in [
        "let settled=catch(||x).expect(   )",
        "catch(||h()).map(|_|g())",
        "catch(make_closure())",
        "let a=catch(||x)+g()",
        "let a=g(catch(||x))",
    ] {
        assert!(!caught(statement), "{statement}");
    }
}

/// catchの下で動く文。閉包の`catch`がちょうど1つあり、それだけか`let`の値で、後に続くのは
/// `.unwrap_or(Err(Halt::Panicked))`だけである。
fn caught(statement: &str) -> bool {
    let value = match statement.strip_prefix("let ") {
        Some(rest) => match rest.split_once('=') {
            Some((_, value)) => value,
            None => return false,
        },
        None => statement,
    };
    if !value.starts_with("catch(||") {
        return false;
    }
    let end = "catch".len() + crate::scan::closing(&value["catch".len()..]);
    // この述語は型を見られない。catchの結果は文の終わりでcatchの外で落とすので、catchの下の文は、閉包の結果に
    // panicしうる`Drop`を持たせない
    // catchの後に続いてよいただ1つのもの。runのコードを動かさない
    matches!(&value[end..], "" | ".unwrap_or(Err(Halt::Panicked))")
}

#[test]
fn the_callback_is_one_catch() {
    let sequence = code_of(&new_files(), "sequence.rs");
    let body = statements(body_of(&sequence, "callback"));
    assert!(body.len() >= 2);
    for statement in body {
        assert!(
            caught(statement),
            "the callback runs {statement} outside a catch ({RUNTIME})"
        );
    }
}

#[test]
fn a_retired_is_held_in_manually_drop() {
    let sources = sources("eml_sched");
    let sequence = code_of(&sources, "sequence.rs");
    assert_eq!(files_with(&sources, ".on_worker(", false), ["sequence.rs"]);
    // factoryの結果は、それを受け取る式で包み、巻き戻しが中止になるcatchの中に置く
    for (at, _) in sequence.match_indices(".on_worker(") {
        let before = &sequence[..at];
        let wrap = before
            .rfind("ManuallyDrop::new(")
            .expect("on_worker outside ManuallyDrop::new");
        assert!(
            !before[wrap..].contains(';')
                && before[..wrap].trim_end_matches('{').ends_with("catch(||"),
            "the factory's result is not wrapped where it is received ({RUNTIME})"
        );
    }
    // 呼ぶスレッドでは、factoryが戻った後の文は、`Retired`を`Outcome`に移すまでどれもcatchの下にある
    assert_eq!(
        held_under_catches(body_of(&sequence, "calling_thread"), "outcome("),
        Ok(())
    );
    // ほかのworkerのスレッドの根元も同じで、`Retired`はjoinを通して呼ぶスレッドに渡る
    assert_eq!(
        held_under_catches(body_of(&sequence, "peer"), "Some(retired)"),
        Ok(())
    );
    // `Retired`を`ManuallyDrop`から出すのは、`Outcome`を組む`outcome`だけである
    assert_eq!(count(&sequence, "ManuallyDrop::into_inner(", false), 1);
    assert_eq!(
        count(
            body_of(&sequence, "outcome"),
            "ManuallyDrop::into_inner(",
            false
        ),
        1
    );
    // factoryが動かなかった道も、`Outcome`を組むまでどの文もcatchの下にある
    for function in ["unstarted", "never_ran"] {
        let body = statements(body_of(&sequence, function));
        for statement in &body[..body.len() - 1] {
            assert!(
                caught(statement),
                "{function} runs {statement} outside a catch ({RUNTIME})"
            );
        }
    }
    // `Retired`を移す文の前に貼り付いたブロックは、どのcatchの外でも動く
    let glued =
        "let retired=unsafe{own_worker(w)};let _=catch(||a());if p{g()}outcome(s,Some(retired))";
    assert!(held_under_catches(glued, "outcome(").is_err());
}

/// factoryが戻ってから`Retired`を手放すまで、本体`body`の文はどれもcatchの下にあり、手放すのは`moves`で始まる最後の文で
/// ある。
fn held_under_catches(body: &str, moves: &str) -> Result<(), String> {
    let run = statements(body);
    let returned = run
        .iter()
        .position(|statement| statement.contains("own_worker("))
        .ok_or("the body calls own_worker")?;
    let moved = run
        .iter()
        .rposition(|statement| statement.contains(moves) && statement.contains("retired"))
        .ok_or("the body gives the Retired away")?;
    if returned >= moved {
        return Err("the Retired is moved before the factory returns".into());
    }
    if !run[returned].starts_with("let retired=unsafe{own_worker(") {
        return Err(format!(
            "the factory's result is received by {}",
            run[returned]
        ));
    }
    if !run[moved].starts_with(moves) || moved != run.len() - 1 {
        return Err(format!("the Retired is moved by {}", run[moved]));
    }
    for statement in &run[returned + 1..moved] {
        if !caught(statement) {
            return Err(format!(
                "run holds a Retired across {statement} outside a catch ({RUNTIME})"
            ));
        }
    }
    Ok(())
}

/// ENDを立てるのはrunの手順だけなので、立てた者が理由を記録したか、runが成功したかのどちらかである
/// (docs/spec/scheduler.mdの「workerのループ」)。
#[test]
fn end_run_is_raised_only_by_the_sequence() {
    assert_eq!(
        callers(".end_run("),
        [("eml_sched/sequence.rs".to_string(), 2)],
        "Control::end_run is called only by sequence.rs ({RUNTIME})"
    );
}

/// ENDを下ろす前の文はどれもcatchの下で動くので、そのどれかがpanicしてもENDは下りる (docs/spec/scheduler.mdの
/// 「runの手順」)。
#[test]
fn clear_end_follows_only_caught_statements() {
    follows_only_caught_statements("finish", "clear_end");
}

/// ENDを立てる前の文はどれもcatchの下で動くので、記録がpanicしてもENDは立つ (docs/spec/scheduler.mdの「runの手順」)。
#[test]
fn end_run_follows_only_caught_statements() {
    for function in ["end_of_loop", "left_without_running"] {
        follows_only_caught_statements(function, "end_run");
    }
}

/// `sequence.rs`の`function`で、`Control`の`method`を呼ぶ前の文はどれもcatchの下にあり、その呼び出しは1つの文である。
fn follows_only_caught_statements(function: &str, method: &str) {
    let sequence = code_of(&new_files(), "sequence.rs");
    let body = statements(body_of(&sequence, function));
    let at = body
        .iter()
        .position(|statement| statement.contains(&format!(".{method}(")))
        .unwrap_or_else(|| panic!("{function} calls {method}"));
    assert!(at > 0);
    for statement in &body[..at] {
        assert!(
            caught(statement),
            "{function} runs {statement} outside a catch before {method} ({RUNTIME})"
        );
    }
    let call = format!("self.control.{method}()");
    assert!(body[at] == call, "{}", body[at]);
}

#[test]
fn abort_has_one_site() {
    assert_eq!(
        callers("process::abort("),
        [("eml_sched/sequence.rs".to_string(), 1)],
        "the abort of a factory that panicked outside its loop has one site ({RUNTIME})"
    );
    // importした`abort`は、別の道の下の2つ目の場所になる
    let mut all = with_crate("eml_sched", sources("eml_sched"));
    all.extend(with_crate("eml_runtime", sources("eml_runtime")));
    let words: Vec<(String, usize)> = all
        .iter()
        .map(|(path, source)| (path.clone(), count(&source.code, "abort", true)))
        .filter(|&(_, n)| n > 0)
        .collect();
    assert_eq!(
        words,
        [("eml_sched/sequence.rs".to_string(), 1)],
        "the abort of a factory that panicked outside its loop has one site ({RUNTIME})"
    );
}

/// `cells::Post`を実装するのは`run.rs`の`Mailer`だけで、それは`pub(crate)`で、どの公開のシグネチャも欄も名指さない
/// (docs/spec/scheduler.mdの「信頼の一覧」のSM-7)。
#[test]
fn the_post_implementer_is_private() {
    let mut implementers = Vec::new();
    for source in sources("eml_sched") {
        if source.path == "cells.rs" {
            continue;
        }
        for (at, pattern) in source.code.match_indices("Post for ") {
            if source.code[..at]
                .chars()
                .next_back()
                .is_some_and(crate::scan::is_ident)
            {
                continue;
            }
            let name: String = source.code[at + pattern.len()..]
                .chars()
                .take_while(|&c| crate::scan::is_ident(c))
                .collect();
            implementers.push((source.path.clone(), name));
        }
    }
    assert_eq!(implementers, [("run.rs".to_string(), "Mailer".to_string())]);
    let run = code_of(&new_files(), "run.rs");
    assert_eq!(count(&run, "pub(crate)struct Mailer", false), 1);
    for source in new_files() {
        for line in source.blanked.lines() {
            let line = line.trim_start();
            assert!(
                !(line.starts_with("pub ") && count(line, "Mailer", true) > 0),
                "{}: a public item names Mailer: {line}",
                source.path
            );
        }
    }
}

/// runのworkerの間を移る型は語の欄を持たない。語が移るのは`Marked`か`Moved`としてだけで、その欄は公開しない
/// (docs/spec/scheduler.mdの「信頼の一覧」のSM-6)。
#[test]
fn no_crossing_type_has_a_word_field() {
    let files = new_files();
    let mut found = Vec::new();
    for name in ["Job", "Notice", "Stopped", "Cause", "Signs", "Sign"] {
        for source in &files {
            let code = outside_tests(&source.code);
            for kind in ["struct ", "enum "] {
                let head = format!("{kind}{name}");
                let Some(at) = code
                    .match_indices(&head)
                    .find(|&(at, _)| {
                        !code[at + head.len()..]
                            .chars()
                            .next()
                            .is_some_and(crate::scan::is_ident)
                    })
                    .map(|(at, _)| at)
                else {
                    continue;
                };
                let open = at + code[at..].find(['{', '(', ';']).unwrap();
                let body = match code.as_bytes()[open] {
                    b';' => "",
                    _ => &code[open..open + crate::scan::closing(&code[open..])],
                };
                assert_eq!(
                    count(body, "Word", true),
                    0,
                    "{}: {name} crosses threads with a word field ({RUNTIME})",
                    source.path
                );
                found.push(name);
            }
        }
    }
    for name in ["Job", "Notice", "Stopped", "Signs"] {
        assert!(found.contains(&name), "{name} is not found ({RUNTIME})");
    }
    let job = code_of(&files, "job.rs");
    assert_eq!(count(&job, "pub struct Marked(Word)", false), 1);
    assert_eq!(count(&job, "pub struct Moved(End)", false), 1);
}

/// フックの値と`Policy::at`は、どのスケジュールの判断も読まない (docs/spec/scheduler.mdの「フック」)。
#[test]
fn the_hooks_decide_nothing() {
    let run = code_of(&new_files(), "run.rs");
    for reader in ["fn current(", "fn phase(", "fn stack("] {
        assert_eq!(count(&run, reader, false), 1);
    }
    for source in sources("eml_sched") {
        // `Workers::stack`も`.stack(`と書くので、スタックの値はフックの値の名前から読むものを数える
        for read in [".current(", ".phase(", "signs.stack(", "signs().stack("] {
            assert_eq!(
                count(&outside_tests(&source.code), read, false),
                0,
                "{}: the scheduler reads a hook value ({RUNTIME})",
                source.path
            );
        }
    }
    let policy = code_of(&new_files(), "policy.rs");
    let at = policy.find("fn at(").expect("Policy::at");
    let signature = &policy[at..at + policy[at..].find(['{', ';']).unwrap()];
    assert!(!signature.contains("->"), "Policy::at returns {signature}");
    // `Mailer`のメソッドは登録表の下で動くので、地点を知らせず、どれも順位1の印を付ける
    let block = |head: &str| {
        let at = run.find(head).unwrap_or_else(|| panic!("no {head}"));
        let open = at + run[at..].find('{').unwrap();
        run[open..open + crate::scan::closing(&run[open..])].to_string()
    };
    let (own, post) = (block("impl Mailer{"), block("Post for Mailer{"));
    for body in [&own, &post] {
        assert_eq!(count(body, ".at(", false), 0, "Mailer reports a point");
    }
    assert_eq!(
        count(body_of(&own, "notify"), "rank::under_registry(", false),
        1
    );
    let methods: Vec<&str> = post
        .match_indices("fn ")
        .map(|(at, _)| &post[at..])
        .collect();
    assert_eq!(methods.len(), 6);
    for method in methods {
        let body = body_of(method, method[3..].split('(').next().unwrap());
        let calls = statements(body);
        assert!(
            calls.len() == 1 && calls[0].starts_with("self.notify("),
            "a method of Mailer does not mark the registry: {body}"
        );
    }
}

/// 括弧の中の、深さ0の`,`で分けた引数。`->`の`>`は括弧に数えない。
fn arguments(list: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut depth, mut start) = (0, 0);
    for (k, c) in list.char_indices() {
        match c {
            '(' | '[' | '{' | '<' => depth += 1,
            '>' if list[..k].ends_with('-') => {}
            ')' | ']' | '}' | '>' => depth -= 1,
            ',' if depth == 0 => {
                out.push(&list[start..k]);
                start = k + 1;
            }
            _ => {}
        }
    }
    if !list[start..].is_empty() {
        out.push(&list[start..]);
    }
    out
}

/// `Here`を作るのは`core.rs`だけで、スケジューラのファイルはその`post`を読まない。読むのは`Here`を渡された`cells`の
/// 関数だけである (docs/spec/scheduler.mdの「信頼の一覧」のSM-7)。
#[test]
fn no_new_file_reads_a_heres_post() {
    let files = new_files();
    for source in &files {
        let code = outside_tests(&source.code);
        let reads = code
            .match_indices(".post")
            .filter(|&(at, p)| {
                !code[at + p.len()..]
                    .chars()
                    .next()
                    .is_some_and(crate::scan::is_ident)
            })
            .count();
        assert_eq!(
            reads, 0,
            "{}: reads the post of a Here ({RUNTIME})",
            source.path
        );
    }
    let made: Vec<(String, usize)> = files
        .iter()
        .map(|source| (source.path.clone(), count(&source.code, "Here{", false)))
        .filter(|&(_, n)| n > 0)
        .collect();
    assert_eq!(made, [("core.rs".to_string(), 1)]);
}

/// 登録表をlockする`cells`の関数を、スケジューラのファイルは`rank::cells`の中でだけ呼ぶ (docs/spec/scheduler.mdの
/// 「lockの順位」)。
#[test]
fn cells_is_entered_only_through_rank() {
    let mut calls = 0;
    for source in new_files() {
        let code = outside_tests(&source.code);
        // `cells`から関数の名前をimportすると、呼び出しが`cells::`の形を取らない
        for (at, _) in code.match_indices("cells::{") {
            let group = &code[at + "cells::".len()..];
            let group = &group[1..crate::scan::closing(group) - 1];
            for name in arguments(group) {
                assert!(
                    name == "self" || name.starts_with(char::is_uppercase),
                    "{}: imports the function {name} of cells",
                    source.path
                );
            }
        }
        let wrappers: Vec<(usize, usize)> = code
            .match_indices("rank::cells(")
            .map(|(at, p)| {
                let open = at + p.len() - 1;
                (open, open + crate::scan::closing(&code[open..]))
            })
            .collect();
        for (at, p) in code.match_indices("cells::") {
            let rest = &code[at + p.len()..];
            if code[..at].ends_with("rank::") || !rest.starts_with(char::is_lowercase) {
                continue;
            }
            let name: String = rest
                .chars()
                .take_while(|&c| crate::scan::is_ident(c))
                .collect();
            if !rest[name.len()..].starts_with('(') {
                continue;
            }
            calls += 1;
            assert!(
                wrappers
                    .iter()
                    .any(|&(open, close)| open < at && at < close),
                "{}: cells::{name} is called outside rank::cells ({RUNTIME})",
                source.path
            );
        }
    }
    assert!(calls > 0);
}

/// 一覧の`listed`をlockなしで読むのは、判定の`Lists`の効果と、居残る探す側の`Board::shows_work`だけである。判定の読
/// みは`running`を読んだ後で、探す側の読みは何も決めない。ほかの読み書きは欄のlockの下で行う (docs/spec/scheduler.md
/// の「判定」、「眠りと起こし」)。`listed`はカーネルの状態にあり、シェルはそれを名指さない。lockなしの読みのうち、
/// カーネルの`lists`を呼ぶのは`Run::any_listed`だけ、`shows_work`を呼ぶのは`Run::work_shown`だけで、`work_shown`を
/// 呼ぶのは空きの手順の`IncSearching`の腕だけである。
#[test]
fn listed_is_read_without_a_lock_only_by_the_verdict_and_the_peek() {
    let files = new_files();
    let named: Vec<String> = files_with(&files, ".listed", false);
    assert!(named.is_empty(), "listed is reached in {named:?}");
    let run = code_of(&files, "run.rs");
    assert_eq!(files_with(&files, ".lists(", false), ["run.rs"]);
    let reads = count(&run, ".lists(", false);
    assert!(reads > 0);
    let unlocked = body_of(&run, "any_listed");
    assert_eq!(
        count(unlocked, ".lists(", false),
        reads,
        "listed is read outside any_listed ({RUNTIME})"
    );
    let callers: Vec<String> = files_with(&files, "any_listed(", false)
        .into_iter()
        .filter(|path| path != "run.rs")
        .collect();
    assert_eq!(callers, ["idle.rs"]);
    let idle = code_of(&files, "idle.rs");
    let arms: Vec<&str> = idle
        .match_indices("any_listed(")
        .map(|(at, _)| {
            let arm = idle[..at].rfind("Effect::").expect("an arm of an effect");
            &idle[arm..at]
        })
        .collect();
    assert!(!arms.is_empty());
    for arm in arms {
        assert!(
            arm.starts_with("Effect::Lists=>"),
            "listed is read in {arm} ({RUNTIME})"
        );
    }
    assert_eq!(files_with(&files, ".shows_work(", false), ["run.rs"]);
    let peeks = count(&run, ".shows_work(", false);
    assert!(peeks > 0);
    assert_eq!(
        count(body_of(&run, "work_shown"), ".shows_work(", false),
        peeks,
        "a deck or a list is peeked outside work_shown ({RUNTIME})"
    );
    let callers: Vec<String> = files_with(&files, "work_shown(", false)
        .into_iter()
        .filter(|path| path != "run.rs")
        .collect();
    assert_eq!(callers, ["idle.rs"]);
    let arms: Vec<&str> = idle
        .match_indices("work_shown(")
        .map(|(at, _)| {
            let arm = idle[..at].rfind("Effect::").expect("an arm of an effect");
            &idle[arm..at]
        })
        .collect();
    assert!(!arms.is_empty());
    for arm in arms {
        assert!(
            arm.starts_with("Effect::IncSearching=>"),
            "work is peeked in {arm} ({RUNTIME})"
        );
    }
}

/// 空きの手順の入口`Search`を決める`Pass.took`は、ループ自身のものである。書くのは`perform`だけで、項を動かす直前に
/// その項が取った仕事か (通し番号を持つか) を書き、読むのは`Step::Idle`の腕だけで、読んだら下ろす
/// (docs/spec/scheduler.mdの「眠りと起こし」)。
#[test]
fn the_search_entry_comes_only_from_the_item_just_run() {
    let files = new_files();
    assert_eq!(files_with(&files, ".took", false), ["drive.rs"]);
    let drive = code_of(&files, "drive.rs");
    assert_eq!(count(&drive, ".took", false), 2);
    let perform = body_of(&drive, "perform");
    assert_eq!(count(perform, "pass.took=serial.is_some();", false), 1);
    assert_eq!(count(perform, "std::mem::take(&mut pass.took)", false), 1);
    let idle = code_of(&files, "idle.rs");
    assert_eq!(count(&idle, "IdleAt::Search", false), 1);
}

/// workerが居残るのは2か所だけで、どちらも地点`Linger`の直後である。`wait_join`は最初の区間の後、条件変数の待ちの前
/// に自分の止める語を待ち、空きの手順は入口`Search`の`IncSearching`の後、最初の走査の前に取れる仕事を待つ
/// (docs/spec/scheduler.mdの「`par`のforkとjoin」、「眠りと起こし」)。
#[test]
fn a_worker_lingers_only_after_the_point_linger() {
    let files = new_files();
    let mut lingers = files_with(&files, "linger", true);
    lingers.sort();
    assert_eq!(lingers, ["idle.rs", "run.rs"]);
    let joins: Vec<&str> = files
        .iter()
        .filter(|source| count(&outside_tests(&source.code), ".linger_join(", false) > 0)
        .map(|source| source.path.as_str())
        .collect();
    assert_eq!(joins, ["fork.rs"]);
    let fork = code_of(&files, "fork.rs");
    let wait = body_of(&fork, "wait_join");
    let order: Vec<Option<usize>> = [
        "run.join_try(k,serial,core.signs())",
        "core.at(Point::Shell(ShellPoint::Linger));run.linger_join(k);run.join_wait(k,serial,core.signs())",
    ]
    .iter()
    .map(|pattern| wait.find(pattern))
    .collect();
    assert!(
        matches!(order[..], [Some(a), Some(b)] if a < b),
        "wait_join lingers out of its order ({RUNTIME})"
    );
    let idle = code_of(&files, "idle.rs");
    assert_eq!(count(&idle, "linger(", true), 1);
    assert_eq!(
        count(
            &idle,
            "IdleEffect::IncSearching=>{let next=kernel!(run.raise_searching(k));if std::mem::take(&mut lingers){core.at(Point::Shell(ShellPoint::Linger));linger(||run.work_shown(k));}next}",
            false
        ),
        1,
        "the search lingers out of its order ({RUNTIME})"
    );
}

/// `code`の`.share(`の呼び出しごとに、それを含む関数の名前と、同じ本体でその前に`.reclaim_if_due(`を呼ぶか。
fn shares(code: &str) -> Vec<(String, bool)> {
    code.match_indices(".share(")
        .map(|(at, _)| {
            let start = code[..at].rfind("fn ").unwrap_or(0);
            let name = code[start..]
                .strip_prefix("fn ")
                .unwrap_or("")
                .chars()
                .take_while(|&c| is_ident(c))
                .collect();
            (name, code[start..at].contains(".reclaim_if_due("))
        })
        .collect()
}

/// `code`の関数のうち、`.share(`を呼ぶ前に同じ本体で`.reclaim_if_due(`を呼ばないもの。
fn shares_without_reclaim(code: &str) -> Vec<String> {
    shares(code)
        .into_iter()
        .filter(|(_, reclaimed)| !reclaimed)
        .map(|(name, _)| name)
        .collect()
}

/// 動いているrunの`Heap::share`の前には、同じ`Ctx`の`reclaim_if_due`がある (docs/spec/scheduler.mdの「信頼の一覧」の
/// SM-6)。
#[test]
fn share_follows_reclaim_if_due() {
    for source in new_files() {
        let found = shares_without_reclaim(&outside_tests(&source.code));
        assert!(
            found.is_empty(),
            "{}: shares without reclaim_if_due: {found:?} ({RUNTIME})",
            source.path
        );
    }
    // 登録表の`cells.rs`は`NEW`に入れずにここで読む。`NEW`に入れると、`new_files`を読むほかの規則の範囲も変わる。
    // 例外は`Registry::start`の1つだけで、その文書のとおり、呼ぶ側が登録表のlockを取る前に`reclaim_if_due`を呼ぶ。
    // 一覧を丸ごと比べるので、`Depot::publish`の印付けが見つからない走査は通らず、新しい印付けは人が見ることになる
    let cells = sources("eml_sched")
        .into_iter()
        .find(|source| source.path == "cells.rs")
        .expect("cells.rs");
    let found = shares(&outside_tests(&cells.code));
    let expected = [("start", false), ("publish", true)];
    assert_eq!(
        found
            .iter()
            .map(|(name, reclaimed)| (name.as_str(), *reclaimed))
            .collect::<Vec<_>>(),
        expected,
        "cells.rs: the shares and whether reclaim_if_due comes first ({RUNTIME})"
    );
    // 走査そのものの確かめ
    let bad = "fn f(ctx:&mut C){ctx.reclaim_if_due();}fn g(h:&mut H){h.share(w,c);}";
    assert_eq!(shares_without_reclaim(bad).len(), 1);
    let good = "fn g(ctx:&mut C){ctx.reclaim_if_due();let h=ctx.heap_mut();h.share(w,c);}";
    assert!(shares_without_reclaim(good).is_empty());
}

/// `eml_sched`のファイルが名指す`eml_io`の項目の一覧。ここにないファイルは`eml_io`を名指さない。driverの作り方と、
/// 塞いで始めるスレッドの作り方は`driver.rs`だけが名指す。テストのコードは数えない (docs/spec/scheduler.mdの「runの手順」)。
const EML_IO_ITEMS: &[(&str, &[&str])] = &[
    ("config.rs", &["Clock", "Doorbell"]),
    (
        "driver.rs",
        &[
            "Clock",
            "Made",
            "Masked",
            "Thread",
            "Threads",
            "Timebase",
            "spawn_scoped_masked",
            "thread_scope",
        ],
    ),
    ("monitor.rs", &["Doorbell"]),
    ("sequence.rs", &["Doorbell"]),
];

/// `code`が`eml_io`から名指す項目。`eml_io::Item`と`eml_io::{A, B}`の形を読む。
fn eml_io_items(code: &str) -> Vec<String> {
    let mut items = Vec::new();
    for (at, _) in code.match_indices("eml_io::") {
        let rest = &code[at + "eml_io::".len()..];
        let names = match rest.strip_prefix('{') {
            Some(list) => &list[..list.find('}').unwrap()],
            None => {
                &rest[..rest
                    .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                    .unwrap()]
            }
        };
        items.extend(names.split(',').map(|name| name.trim().to_string()));
    }
    items.sort();
    items.dedup();
    items
}

#[test]
fn eml_io_is_named_only_through_listed_items() {
    let mut sources = sources("eml_sched");
    for source in &mut sources {
        source.code = outside_tests(&source.code);
    }
    let listed: Vec<&str> = EML_IO_ITEMS.iter().map(|(file, _)| *file).collect();
    assert_eq!(
        files_with(&sources, "eml_io", true),
        listed,
        "eml_io is named outside the listed files ({RUNTIME})"
    );
    for (file, items) in EML_IO_ITEMS {
        let mut expected: Vec<&str> = items.to_vec();
        expected.sort();
        assert_eq!(
            eml_io_items(&code_of(&sources, file)),
            expected,
            "{file} names other eml_io items than the list ({RUNTIME})"
        );
    }
    assert!(count(&code_of(&sources, "driver.rs"), "spawn_scoped_masked", true) > 0);
}

/// 仕事は取られるもので、送られることはない。どの`Notice`の形も`Job`を運ばず、仕事を持つファイルには`in_flight`というフ
/// ィールドがない (docs/spec/scheduler.mdの「仕事の一覧」)。
#[test]
fn no_notice_carries_a_job() {
    let files = new_files();
    let run = code_of(&files, "run.rs");
    let at = run.find("enum Notice{").expect("Notice is in run.rs");
    let open = at + run[at..].find('{').unwrap();
    let body = &run[open..open + crate::scan::closing(&run[open..])];
    assert!(count(body, "Place", true) > 0);
    assert_eq!(
        count(body, "Job", true),
        0,
        "a notice carries a job ({RUNTIME})"
    );
    for path in [
        "run.rs", "core.rs", "job.rs", "fork.rs", "drive.rs", "idle.rs",
    ] {
        assert_eq!(
            count(&code_of(&files, path), "in_flight", true),
            0,
            "{path} has in_flight ({RUNTIME})"
        );
    }
}

/// `code`が`drive`という名前の関数を呼ぶか。
fn calls_drive(code: &str) -> bool {
    code.match_indices("drive(")
        .any(|(at, _)| !code[..at].chars().next_back().is_some_and(is_ident))
}

/// `drive`を呼ぶのはmodule `sequence`の中だけで、その非公開のsubmodule `main_worker`がメインのworkerのループを動かす。
/// このmoduleには`sequence::run`を通してだけ届く (docs/spec/scheduler.mdの「workerのループ」)。
#[test]
fn drive_is_called_only_by_the_sequence() {
    let mut all = with_crate("eml_sched", sources("eml_sched"));
    all.extend(with_crate("eml_runtime", sources("eml_runtime")));
    let calling: Vec<&str> = all
        .iter()
        .filter(|(_, source)| calls_drive(&source.code))
        .map(|(path, _)| path.as_str())
        .collect();
    assert_eq!(
        calling,
        ["eml_sched/sequence/main_worker.rs", "eml_sched/sequence.rs"],
        "drive is called outside the module sequence ({RUNTIME})"
    );
    let declared: Vec<&str> = all
        .iter()
        .filter(|(_, source)| count(&source.code, "mod main_worker", true) > 0)
        .map(|(path, _)| path.as_str())
        .collect();
    assert_eq!(declared, ["eml_sched/sequence.rs"]);
    let sequence = code_of(&sources("eml_sched"), "sequence.rs");
    let at = sequence.find("mod main_worker;").unwrap();
    assert!(
        !sequence[..at].ends_with("pub ") && !sequence[..at].ends_with(')'),
        "main_worker is a private module"
    );
}

/// `code`のうち、どの`catch(..)`の外でも動く呼び出し。catchをすべて除いた後に呼ばれているものの名前で、関数の定義
/// は除く。
fn uncaught_calls(code: &str) -> Vec<String> {
    let mut rest = String::new();
    let mut at = 0;
    while let Some(found) = code[at..].find("catch(") {
        let start = at + found;
        if code[..start].chars().next_back().is_some_and(is_ident) {
            rest.push_str(&code[at..start + 1]);
            at = start + 1;
            continue;
        }
        rest.push_str(&code[at..start]);
        // この述語は型を見られない。catchの結果は文の終わりでcatchの外で落とすので、catchの下の文は、閉包の結果に
        // panicしうる`Drop`を持たせない
        at = start + "catch".len() + closing(&code[start + "catch".len()..]);
    }
    rest.push_str(&code[at..]);
    let mut calls = Vec::new();
    for (open, _) in rest.match_indices('(') {
        let before = rest[..open].trim_end_matches('!');
        let name: String = before
            .chars()
            .rev()
            .take_while(|&c| is_ident(c))
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        if name.is_empty() {
            // 式を通した呼び出し (turbofish、括弧で囲んだ呼び出し先、添字を付けた呼び出し先) には、許せる単純な名前
            // がない
            if before.ends_with(['>', ')', ']']) {
                calls.push(EXPRESSION.to_string());
            }
            continue;
        }
        if before[..before.len() - name.len()].ends_with("fn ") {
            continue;
        }
        calls.push(name);
    }
    calls
}

/// 呼び出し先が式である呼び出しに`uncaught_calls`が付ける名前。
const EXPRESSION: &str = "a call of an expression";

/// メインのworkerの`Pending`のメソッドがcatchの外でしてよいこと。どれもrunのコードを動かさない。
const UNCAUGHT: [&str; 8] = [
    "matches",
    "Some",
    "Ok",
    "Err",
    "Stopped",
    "Wait",
    "get_or_insert",
    "panicked",
];

/// `code`のcatchの外の呼び出しのうち、許した一覧にないもの。
fn forbidden(code: &str) -> Vec<String> {
    uncaught_calls(code)
        .into_iter()
        .filter(|name| !UNCAUGHT.contains(&name.as_str()))
        .collect()
}

/// メインのworkerの`Pending`のメソッドはどれも仕事をcatchの下で行い、失敗の関数の記録も同じなので、`Park`のフレームを越
/// えるpanicはない (docs/spec/scheduler.mdの「メインのworkerの待ち」)。
#[test]
fn the_pending_methods_are_one_catch() {
    assert_eq!(
        forbidden(
            "match catch(||x()){Some(())=>{}None=>self.panicked()};self.fail(Cause::Fault(f))"
        ),
        ["fail", "Fault"]
    );
    assert_eq!(
        forbidden("match x{Ok(())=>{}Err(_)=>self.run.record(self.k,PANICKED)}"),
        ["record"]
    );
    assert_eq!(
        forbidden("self.guard.enter();let ran=catch(||y());"),
        ["enter"]
    );
    for call in ["f::<T>(x)", "(f)(x)", "xs[i](x)"] {
        assert_eq!(forbidden(call), [EXPRESSION], "{call}");
    }
    let main = code_of(&sources("eml_sched"), "sequence/main_worker.rs");
    let at = main
        .find("Pending for Main")
        .expect("Main implements Pending");
    let open = at + main[at..].find('{').unwrap();
    let methods = &main[open..open + closing(&main[open..])];
    assert!(count(methods, "catch(", false) >= 5);
    assert_eq!(forbidden(methods), Vec::<String>::new(), "({RUNTIME})");
    assert_eq!(
        forbidden(body_of(&main, "panicked")),
        Vec::<String>::new(),
        "({RUNTIME})"
    );
}

/// 取られた仕事を閉じるとき、`run_item`は、終わりを送る`deliver`の前に`close` (workerの自分のIDへの切り替えと
/// `reclaim_if_due`) を呼び、`close`は切り替えの後に解放を取り込む。`eml_sched`で`deliver`を呼ぶ所は1つで、
/// `fork::send_back`を呼ぶのは`deliver`だけである。メソッドの`deliver`は別のものである (docs/spec/scheduler.mdの「`par`の
/// forkとjoin」)。
#[test]
fn the_close_precedes_the_delivery() {
    let drive = code_of(&new_files(), "drive.rs");
    let body = body_of(&drive, "run_item");
    let close = body
        .find("close(core,ctx,home);")
        .expect("run_item closes the item");
    let deliver = body.find("deliver(").expect("run_item delivers the end");
    assert!(
        close < deliver,
        "run_item delivers before it closes ({RUNTIME})"
    );
    let close = body_of(&drive, "close");
    let switch = close
        .find("switch_task(Word::UNIT,home)")
        .expect("close switches to the worker's own ID");
    let reclaim = close
        .find(".reclaim_if_due(")
        .expect("close takes in the frees");
    assert!(
        switch < reclaim,
        "close takes in the frees before it switches back ({RUNTIME})"
    );
    let calls = |pattern: &str| {
        sources("eml_sched")
            .iter()
            .map(|source| {
                let code = &source.code;
                let n = code
                    .match_indices(pattern)
                    .filter(|&(at, _)| {
                        let before = &code[..at];
                        !before
                            .chars()
                            .next_back()
                            .is_some_and(|c| is_ident(c) || c == '.')
                            && !before.ends_with("fn ")
                    })
                    .count();
                (source.path.clone(), n)
            })
            .filter(|&(_, n)| n > 0)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        calls("deliver("),
        [("drive.rs".to_string(), 1)],
        "deliver is called once, in run_item ({RUNTIME})"
    );
    assert_eq!(
        calls("send_back("),
        [("drive.rs".to_string(), 1)],
        "send_back is called once, in drive.rs ({RUNTIME})"
    );
    assert_eq!(count(body_of(&drive, "deliver"), "send_back(", false), 1);
}

/// `join`は、右の値を移し戻す前に解放を取り込み、子のIDを退かせる前にそれを移し戻す (docs/spec/scheduler.mdの「`par`の
/// forkとjoin」)。
#[test]
fn join_takes_in_before_it_moves_back() {
    let fork = code_of(&new_files(), "fork.rs");
    let body = body_of(&fork, "join");
    let at = |call: &str| {
        body.find(call)
            .unwrap_or_else(|| panic!("join calls {call} ({RUNTIME})"))
    };
    assert!(
        at(".reclaim_if_due(") < at(".transfer_back(")
            && at(".transfer_back(") < at(".retire_worker("),
        "join does not take in, move back and retire in that order ({RUNTIME})"
    );
}

/// 成功したrunの終わりの確かめ (docs/spec/scheduler.mdの「runの終わり」) は、どのビルドでも行う。`finish`は`end_checks`を
/// 呼び、`end_checks`は3つの事実を読む。`end_checks`、3つの読み手、`finish`のどれも、debugのビルドの表明ではなく、
/// `cfg(debug_assertions)`の下にもない。
#[test]
fn the_end_checks_are_not_debug_assertions() {
    let files = new_files();
    let sequence = code_of(&files, "sequence.rs");
    let run = code_of(&files, "run.rs");
    assert_eq!(
        count(body_of(&sequence, "finish"), ".end_checks(", false),
        1
    );
    let checks = body_of(&sequence, "end_checks");
    for reader in ["counted_left", "open_left", "inbox_left"] {
        assert_eq!(count(checks, &format!(".{reader}("), false), 1, "{reader}");
    }
    let functions = [
        (&sequence, "finish"),
        (&sequence, "end_checks"),
        (&run, "counted_left"),
        (&run, "open_left"),
        (&run, "inbox_left"),
    ];
    for (code, name) in functions {
        for debug in ["debug_assert", "debug_assertions"] {
            assert!(
                !body_of(code, name).contains(debug),
                "{name} holds {debug} ({RUNTIME})"
            );
        }
        let at = code.find(&format!("fn {name}(")).unwrap();
        let item = code[..at].rfind(['}', ';']).map_or(0, |end| end + 1);
        assert!(
            !code[item..at].contains("cfg"),
            "{name} is under {} ({RUNTIME})",
            &code[item..at]
        );
    }
    // 走査そのものの確かめ。関数のすぐ前の属性は見える
    let bad = "fn a(){}#[cfg(debug_assertions)]fn end_checks(){}";
    let at = bad.find("fn end_checks(").unwrap();
    let item = bad[..at].rfind(['}', ';']).map_or(0, |end| end + 1);
    assert!(bad[item..at].contains("cfg"));
}

/// 柵の待ちがworkerを数える前に巻き戻っても、そのworkerを去ったものとして数えるので、ほかのworkerは柵で待ち続けない
/// (docs/spec/scheduler.mdの「runの手順」)。数えたことは、数える代入のすぐ後に書く。待ちのpanicは公開の項目からは起こせ
/// ないので、この形はここで確かめる。
#[test]
fn a_barrier_wait_that_unwinds_still_counts_the_worker() {
    let sequence = code_of(&new_files(), "sequence.rs");
    let arrive = body_of(&sequence, "arrive");
    let waited = arrive
        .find("catch(||self.meet(&counted))")
        .expect("arrive waits at the barrier under a catch");
    let counted = arrive
        .find("if!counted.get(){let _=catch(||self.depart());}")
        .expect("arrive counts a worker whose wait unwound before it was counted");
    assert!(waited < counted);
    assert!(
        body_of(&sequence, "meet")
            .starts_with("let mut arrived=self.arrived.hold();*arrived+=1;counted.set(true);"),
        "meet notes the count right after it ({RUNTIME})"
    );
}

/// どのworkerも、ループの終わりの手順と最後の取り出しのpanicを自分のスレッドで記録する (docs/spec/scheduler.mdの「runの
/// 終わり」)。`callback`では、条件が`ended`と`passed`を名指す`PANICKED`の記録が、`catch`の下の独立した文で、joinより
/// 前にあり、`joins`に触れない。呼ぶスレッドでだけ動く`joins.map(`の閉包の中にも、`joins`で条件を付けた所にもない。そこでのpanicは公開の項目からは起こせないので、この
/// 形はここで確かめる。
#[test]
fn every_worker_records_a_panic_of_its_end() {
    let sequence = code_of(&new_files(), "sequence.rs");
    let body = statements(body_of(&sequence, "callback"));
    let records = |statement: &&str| {
        statement.starts_with("let recorded=catch(||")
            && statement.contains("ended!=Some(Some(()))||passed.is_none()")
            && statement.contains("shell.run.record(k,PANICKED)")
            && !statement.contains("joins")
    };
    let recorded = body
        .iter()
        .position(records)
        .expect("callback records a panic of its end steps on every worker");
    let joined = body
        .iter()
        .position(|statement| statement.contains("joins.join(shell)"))
        .expect("callback joins the other threads");
    assert!(
        recorded < joined,
        "the record comes before the joins ({RUNTIME})"
    );
}

/// `run`の外で動くfactoryのコード (`Workers::stack`、`Workers::policy`) は、`None`の腕が中止する
/// `catch`の閉包の中でだけ呼ぶので、そこでのpanicは準備のpanicと同じくプロセスを終える (docs/spec/scheduler.mdの
/// 「panic」)。
#[test]
fn the_factorys_calls_outside_run_are_caught() {
    let files = new_files();
    // 受け手の名前によらず、factoryのどの束縛を通した呼び出しも見る
    for call in [".stack(", ".policy("] {
        let mut sites = 0;
        for path in ["sequence.rs", "sequence/main_worker.rs"] {
            let code = code_of(&files, path);
            for (at, _) in code.match_indices(call) {
                sites += 1;
                assert!(
                    under_aborting_catch(&code, at),
                    "{path} calls {call} outside a catch that aborts ({RUNTIME})"
                );
            }
        }
        assert!(sites > 0, "sequence.rs calls {call}");
    }
    // 走査そのものの確かめ
    let code = concat!(
        "fn f(){if workers.session()&&x{}",
        "let s=match catch(||workers.stack(p)){Some(s)=>s,None=>set_up_panicked(),};",
        "let t=match catch(||{catch(||workers.policy(p))}){Some(t)=>t,None=>set_up_panicked(),};",
        "let u=match catch(||workers.stack(q)){Some(u)=>u,None=>0,};}",
    );
    let at = |call: &str| code.find(call).unwrap();
    assert!(!under_aborting_catch(code, at("workers.session(")));
    assert!(under_aborting_catch(code, at("workers.stack(p")));
    assert!(!under_aborting_catch(code, at("workers.policy(")));
    assert!(!under_aborting_catch(code, at("workers.stack(q")));
}

/// `at`のコードが、それを囲む最も内側の`catch`の閉包の中にあり、その`catch`を`match`が読み、その`None`の腕が
/// `set_up_panicked()`であるか。
fn under_aborting_catch(code: &str, at: usize) -> bool {
    let innermost = code
        .match_indices("catch(")
        .filter(|&(start, _)| !code[..start].chars().next_back().is_some_and(is_ident))
        .map(|(start, pattern)| (start, start + pattern.len() - 1))
        .filter(|&(_, open)| open < at && at < open + closing(&code[open..]))
        .max_by_key(|&(start, _)| start);
    let Some((start, open)) = innermost else {
        return false;
    };
    let arms = &code[open + closing(&code[open..])..];
    code[..start].ends_with("match ")
        && arms.starts_with('{')
        && arms[..closing(arms)].contains("None=>set_up_panicked()")
}

/// ループの外で、`Exec::with`に渡す閉包のうち`Ctx`を束縛するのは片付けのものだけで、それは`Ok`を返したループの後に
/// だけ動く。`sequence.rs`と`sequence/main_worker.rs`のほかの閉包はどれも、`with`か`enter`から巻き戻ったpanicの後に
/// 動きうるので、核だけを読み書きする (docs/spec/scheduler.mdの「信頼の一覧」のSM-5)。
#[test]
fn only_the_sweep_borrows_the_ctx_outside_the_loop() {
    let files = new_files();
    let mut withs = Vec::new();
    for path in ["sequence.rs", "sequence/main_worker.rs"] {
        let code = code_of(&files, path);
        for (at, pattern) in code.match_indices("E::with(") {
            let open = at + pattern.len() - 1;
            withs.push((path, code[open..open + closing(&code[open..])].to_string()));
        }
    }
    assert!(withs.len() >= 2);
    // `<E as Exec>::with(`のような別の綴りの`with`の呼び出しも見落とさない
    for path in ["sequence.rs", "sequence/main_worker.rs"] {
        let code = code_of(&files, path);
        assert_eq!(
            count(&code, "::with(", false),
            count(&code, "E::with(", false),
            "{path} calls with in another spelling ({RUNTIME})"
        );
    }
    let borrowing: Vec<_> = withs.iter().filter(|(_, call)| binds_ctx(call)).collect();
    assert_eq!(
        borrowing.len(),
        1,
        "{borrowing:?} borrow the Ctx outside the loop ({RUNTIME})"
    );
    let (path, call) = borrowing[0];
    assert_eq!(*path, "sequence.rs");
    assert!(
        call.contains("cells::sweep_all("),
        "{call} borrows the Ctx outside the loop and is not the sweep ({RUNTIME})"
    );
    // 走査そのものの確かめ
    assert!(binds_ctx("(this,|core,ctx|f(core,ctx))"));
    assert!(binds_ctx("(this,|core,_ctx|core.ready_len())"));
    assert!(!binds_ctx("(this,|core,_|core.ready_len())"));
}

/// `with`の呼び出し`call`の閉包が、2つ目の引数を束縛するか。
fn binds_ctx(call: &str) -> bool {
    let params = call.split('|').nth(1).expect("with takes a closure");
    params
        .split(',')
        .nth(1)
        .is_some_and(|ctx| ctx.trim() != "_")
}

/// 安全な関数 (`WorkerCore::set_end`、`WorkerCore::schedule`) で核に置いた語を取り出すのは、ループだけである。
/// `take_end`と`take_ready`は`pub(crate)`で、それぞれ`sequence::run`の下の`drive.rs`の`unsafe fn` (`deliver`と
/// `perform`) の中で1回だけ呼ぶ (docs/implementation/architecture.mdの「公開の面と`unsafe`」)。
#[test]
fn a_stored_word_leaves_the_core_only_under_the_loop() {
    let sources = sources("eml_sched");
    let core = code_of(&sources, "core.rs");
    let drive = code_of(&sources, "drive.rs");
    for (taker, function) in [("take_end", "deliver"), ("take_ready", "perform")] {
        assert_eq!(
            count(&core, &format!("pub(crate)fn {taker}("), false),
            1,
            "{taker} is pub(crate) ({ARCHITECTURE})"
        );
        // 呼び出しの形によらず名前を数える。定義と、ループの中の1つの呼び出しである
        let named: usize = sources
            .iter()
            .map(|source| count(&source.code, taker, true))
            .sum();
        assert_eq!(
            named, 2,
            "{taker} is named outside its definition and the loop ({ARCHITECTURE})"
        );
        assert_eq!(
            count(body_of(&drive, function), taker, true),
            1,
            "{taker} is called outside {function} ({ARCHITECTURE})"
        );
        assert!(
            drive.contains(&format!("unsafe fn {function}<")),
            "{function} is not an unsafe fn ({ARCHITECTURE})"
        );
    }
}
