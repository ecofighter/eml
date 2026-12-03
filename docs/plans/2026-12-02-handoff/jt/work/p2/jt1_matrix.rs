//! JT-1 part 2 (b), throwaway: for every UI file native code refuses today, print each function of its compiled LIR
//! with the task rows, `par` and blocking C calls it holds and the functions it names. Copied into
//! `crates/eml_cli/examples/` only to build, and removed afterwards. Not committed.
#![allow(dead_code, unused_imports)]

#[path = "../tests/common/mod.rs"]
mod common;

use std::fs;
use std::path::{Path, PathBuf};

use eml_cli::{FsProvider, Session};
use eml_extern::ExternRef;
use eml_lir::{Call, Rhs, Stmt, Term};

fn ui_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/ui")
        .canonicalize()
        .unwrap()
}

/// `ui.rs`'s `classify`, without its placement asserts: `Some(suffix)` for a test entry.
fn suffix(path: &Path, top: &str) -> Option<String> {
    let relative = path.strip_prefix(ui_root().join(top)).unwrap();
    let parts: Vec<String> = relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    match parts.as_slice() {
        [category, file] => Some(format!("{category}/{file}")),
        [category, name, file] if file == "main.em" => Some(format!("{category}/{name}")),
        _ => None,
    }
}

fn note_call(call: &Call, pars: &mut usize) {
    if let Call::Par { .. } = call {
        *pars += 1;
    }
}

fn main() {
    let fn_ref = regex_like();
    for top in ["run", "run-fail"] {
        let marked = common::marked_files(&ui_root().join(top), "em", true);
        for (path, marks) in &marked {
            let Some(suffix) = suffix(path, top) else {
                continue;
            };
            if marks.native_skip {
                println!("SKIP\t{top}\t{suffix}");
                continue;
            }
            let relative = path
                .strip_prefix(ui_root())
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let root = path.parent().unwrap();
            let session = Session::load(&relative, &fs::read_to_string(path).unwrap(), &FsProvider::new(root));
            let compiled = session.compile();
            let program = compiled.program.expect("a UI run file compiles");
            let forms = eml_native::unsupported(&program);
            let first = forms.first().map(|f| f.form.label()).unwrap_or("accepted");
            println!(
                "FILE\t{top}\t{suffix}\t{}\t{first}\tgui={} real={} signals={} workers_skip={}",
                program.entry.0,
                marks.gui_stub,
                marks.real_clock,
                marks.signals.len(),
                marks.workers_skip
            );
            if forms.is_empty() {
                continue;
            }
            for (idx, function) in program.functions.iter().enumerate() {
                let mut rows: Vec<String> = Vec::new();
                let mut pars = 0usize;
                let mut blocking = 0usize;
                for block in &function.blocks {
                    for stmt in &block.stmts {
                        match stmt {
                            Stmt::Let { rhs, .. } => match rhs {
                                Rhs::Call(call) => note_call(call, &mut pars),
                                Rhs::Extern { ext, .. } => match ext {
                                    ExternRef::Std(row) if row.is_async() => rows.push(format!("{row:?}")),
                                    ExternRef::CSubmit(_) | ExternRef::CTake(_) => blocking += 1,
                                    _ => {}
                                },
                                _ => {}
                            },
                            Stmt::LetMany { call, .. } => note_call(call, &mut pars),
                            _ => {}
                        }
                    }
                    if let Term::TailCall(call) = &block.term {
                        note_call(call, &mut pars);
                    }
                }
                let debug = format!("{function:?}");
                let refs = fn_ref(&debug);
                println!(
                    "FN\t{idx}\t{}\t{}\t{pars}\t{blocking}\t{}",
                    function.name,
                    rows.join(","),
                    refs.iter().map(|r| r.to_string()).collect::<Vec<_>>().join(",")
                );
            }
            println!("END");
        }
    }
}

/// Every `FnIdx(n)` in a `Debug` text: the functions a function names (calls, closures, clauses).
fn regex_like() -> impl Fn(&str) -> Vec<u32> {
    |text: &str| {
        let mut out = Vec::new();
        let mut rest = text;
        while let Some(at) = rest.find("FnIdx(") {
            rest = &rest[at + 6..];
            let end = rest.find(')').unwrap();
            if let Ok(n) = rest[..end].parse::<u32>() {
                if !out.contains(&n) {
                    out.push(n);
                }
            }
        }
        out
    }
}
