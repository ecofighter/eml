//! 1つのプログラムを`optimize`のある形とない形でコンパイルし、それぞれを検査モードと速いモードで動かして比べる。

use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, PoisonError};

use eml_cli::{Clock, CompileMode, RunConfig};
use eml_core_ir::{Input, Pass, Program, Rhs, StmtKind, core_until, lower_from};
use eml_heap::{Control, Limits};
use eml_lir::Trusted;
use eml_sched::config::{Finished, Sched};
use eml_sched::error::{RunFault, RuntimeError};
use eml_test_support::{CaptureHost, Sources, execute, link, on_run_thread};

use crate::choice::mix;
use crate::regions::REACHED;
use crate::totals::SHAPES;

static LAST_PANIC: Mutex<String> = Mutex::new(String::new());

/// panicの文言を覚え、標準エラーにも書く。プロセスを落とすpanicの文言は、親が標準エラーから読む。
pub fn remember_panics() {
    std::panic::set_hook(Box::new(|info| {
        let mut last = LAST_PANIC.lock().unwrap_or_else(PoisonError::into_inner);
        *last = info.to_string();
        eprintln!("{last}");
    }));
}

/// 覚えた文言を取り出し、空にする。
fn last_panic() -> String {
    let mut last = LAST_PANIC.lock().unwrap_or_else(PoisonError::into_inner);
    std::mem::take(&mut last)
}

/// 報告。`key`は、プログラムを縮めても変わらない。
pub struct Report {
    pub key: String,
    pub text: String,
}

pub fn guarded<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(f)).map_err(|_| last_panic())
}

/// 文言から、同じ誤りを持つ2つのプログラムの間で違うもの (数字と、バッククォートの中) を除いたもの。
pub fn general(text: &str) -> String {
    let mut out = String::new();
    let mut quoted = false;
    for c in text.chars() {
        match c {
            '`' => {
                quoted = !quoted;
                out.push('`');
            }
            _ if quoted => {}
            '0'..='9' if out.ends_with('#') => {}
            '0'..='9' => out.push('#'),
            '\n' => out.push(' '),
            _ => out.push(c),
        }
        if out.len() > 240 {
            break;
        }
    }
    out
}

fn keeps_mask(program: &Program) -> bool {
    let blocks = program.functions.iter().flat_map(|f| &f.blocks);
    let mut stmts = blocks.flat_map(|b| &b.stmts);
    stmts.any(|s| {
        matches!(
            &s.kind,
            StmtKind::Let {
                rhs: Rhs::Call { mask: Some(_), .. },
                ..
            }
        )
    })
}

/// `optimize`のある形とない形。ない形だけが失敗したときも、ある形は動かす価値がある。
fn compile(
    text: &str,
    shapes: &mut BTreeSet<&'static str>,
) -> Result<(Trusted, Result<Trusted, Report>), Report> {
    let finish = |name: &str, core: Program| {
        guarded(|| {
            // SAFETY: 誤りのないプログラムから、コンパイラのパスが作った
            unsafe { Trusted::new(lower_from(core)) }.unwrap_or_else(|error| panic!("{error}"))
        })
        .map_err(|panic| format!("{name}: {panic}"))
    };
    let compiled = guarded(|| {
        on_run_thread(|| {
            let session = Sources::from(text).session();
            let compiled = session.compile_with(|input: Input| {
                let optimized = core_until(input, Pass::Optimize);
                if keeps_mask(&optimized) {
                    shapes.insert("mask kept");
                }
                let plain = core_until(input, Pass::Translate);
                (finish("optimized", optimized), finish("plain", plain))
            });
            let errors = compiled.diagnostics.iter().filter(|d| d.is_error());
            let errors: Vec<(String, String)> = errors
                .map(|d| {
                    let at = d.primary.range.start();
                    let at = session.files().line_col(d.primary.file, at);
                    let what = format!("{} {}", d.code, d.message);
                    (format!("{at} {what}"), what)
                })
                .collect();
            (compiled.program, errors)
        })
    });
    let panicked = |text: String| Report {
        key: format!("compile {}", general(&text)),
        text,
    };
    match compiled {
        Err(panic) => Err(panicked(panic)),
        Ok((Some((Ok(optimized), plain)), _)) => Ok((optimized, plain.map_err(panicked))),
        Ok((Some((Err(one), Err(two))), _)) => Err(panicked(format!("both, {one}\n{two}"))),
        Ok((Some((Err(panic), Ok(_))), _)) => Err(panicked(panic)),
        Ok((None, errors)) => {
            // プログラムを縮めても同じ原因の`key`が変わらないよう、位置を除く
            let (lines, whats): (Vec<String>, BTreeSet<String>) = errors.into_iter().unzip();
            let whats: Vec<String> = whats.into_iter().collect();
            Err(Report {
                key: format!("rejected {}", general(&whats.join("; "))),
                text: lines.join("\n"),
            })
        }
    }
}

struct Ran {
    out: String,
    err: String,
    end: String,
    /// 正しいプログラムの終わり方をした。ふつうに終わったか、生成器の書くただ1つの`panic`で終わり、実行系のRustの
    /// コードはpanicしなかった。
    allowed: bool,
    stopped: bool,
    finished: Option<Finished>,
}

fn run(program: &Trusted, mode: CompileMode, workers: usize, sched: Sched) -> Ran {
    let host = CaptureHost::new(std::path::PathBuf::new());
    let (out, err) = (host.output(), host.errors());
    let limits = Limits {
        workers,
        max_bytes: 1 << 29,
        ..Limits::default()
    };
    let config = RunConfig::new(Clock::virtual_time())
        .with_mode(mode)
        .with_control(Arc::new(Control::new(limits)))
        .with_sched(sched);
    let result = guarded(|| execute(program, &link(program), &config, host.into_ref()));
    // エントリのpanicは`shim`が捕まえ、どれも同じ文言の誤りになる。前のrunやコンパイルが残した文言も、ここで報告になる
    let caught = last_panic();
    let (mut end, stopped, finished) = match result {
        Err(panic) => (format!("panic: {panic}"), false, None),
        Ok(Ok(finished)) => ("ok".into(), false, Some(finished)),
        Ok(Err(error)) => {
            let stuck = matches!(&error, RuntimeError::Fault { fault: RunFault::Panicked(text), .. } if text == "stuck");
            (error.to_string(), stuck, None)
        }
    };
    let clean = caught.is_empty();
    if !clean {
        end += &format!("; {caught}");
    }
    Ran {
        out: out.contents(),
        err: err.contents(),
        end,
        allowed: clean && (stopped || finished.is_some()),
        stopped,
        finished,
    }
}

/// `text`をコンパイルして動かす。監視する側がどこで落ちたか、どこで終わらなかったかを言えるよう、これからすることを
/// `stage`に知らせる。`shapes`には、runで起きたことを入れる。
pub fn check(
    text: &str,
    stage: &mut impl FnMut(&str),
    shapes: &mut BTreeSet<&'static str>,
) -> Result<(), Report> {
    stage("compile");
    // 確かめが無作為に選ぶものは、テキストから決める。だから、もう一度確かめるにはプログラムだけがあればよい
    let mut state = text
        .bytes()
        .fold(0u64, |h, b| h.wrapping_mul(31).wrapping_add(b.into()));
    let (optimized, plain) = compile(text, shapes)?;
    match (
        runs(
            text,
            &optimized,
            plain.as_ref().ok(),
            &mut state,
            stage,
            shapes,
        ),
        plain,
    ) {
        (Err(mut report), Err(plain)) => {
            report.text += &format!("\n--- and, not run: {} ---", plain.key);
            Err(report)
        }
        (Ok(()), Err(plain)) => Err(plain),
        (Err(report), Ok(_)) => Err(report),
        (Ok(()), Ok(_)) => match last_panic() {
            caught if caught.is_empty() => Ok(()),
            caught => Err(Report {
                key: format!("a panic after the runs {}", general(&caught)),
                text: caught,
            }),
        },
    }
}

/// プログラムを順に動かして、最初のrunと比べる。検査モードのrunをすべて終えてから、速いモードで動かす。
fn runs(
    text: &str,
    optimized: &Trusted,
    plain: Option<&Trusted>,
    state: &mut u64,
    stage: &mut impl FnMut(&str),
    shapes: &mut BTreeSet<&'static str>,
) -> Result<(), Report> {
    let tasks = text.contains("std.Async");
    // 領域の式は`par`と書き、ほかの式は`Par.par`と書く。数えるのは、どちらの式が渡したかが分かるrunだけである
    let in_region = text.contains("= par (fn");
    let only_region = in_region && !tasks && !text.contains("Par.par");
    let mut grid = vec![(1, Sched::InOrder)];
    if tasks || text.contains("std.Par") {
        grid.push(([2, 4, 8][(mix(state) % 3) as usize], Sched::InOrder));
    }
    if tasks {
        grid.push((1, Sched::Seeded(mix(state))));
    }
    let mut base: Option<Ran> = None;
    // 速いモードは何も確かめないので、検査モードのどのrunも通ったものだけを動かす
    for mode in [CompileMode::Debug, CompileMode::Release] {
        for (name, program, grid) in [
            ("optimized", Some(optimized), &grid[..]),
            ("plain", plain, &grid[..1]),
        ] {
            let Some(program) = program else { continue };
            for &(workers, sched) in grid {
                let label = format!("{name} {mode:?} workers={workers} {sched:?}");
                stage(&label);
                let ran = run(program, mode, workers, sched);
                if !ran.allowed {
                    return Err(Report {
                        key: format!("{name} {mode:?} ends with {}", general(&ran.end)),
                        text: format!("{label}: {}\n{}{}", ran.end, ran.out, ran.err),
                    });
                }
                if let Some(finished) = ran.finished {
                    let stats = finished.stats;
                    for (count, shape) in [
                        (stats.yields, "yield"),
                        (stats.unwound_frames, "unwinding"),
                        (
                            stats.promotions * u64::from(!in_region),
                            "par on another worker",
                        ),
                        (finished.placed_tasks, "task on another worker"),
                        (stats.channel_ops + stats.channel_waits, "channel"),
                        (
                            stats.shared_objects * u64::from(only_region),
                            "region on another worker",
                        ),
                    ] {
                        if count > 0 {
                            shapes.insert(shape);
                        }
                    }
                }
                let Some(base) = &base else {
                    for (shape, _) in SHAPES {
                        if ran.out.contains(&format!("{REACHED}{shape}\n")) {
                            shapes.insert(shape);
                        }
                    }
                    base = Some(ran);
                    continue;
                };
                let loose = tasks && (workers, sched) != grid[0];
                if let Some(what) = differs(&ran, base, loose) {
                    return Err(Report {
                        key: format!("{name} {mode:?} differs in {what}"),
                        text: format!(
                            "{label}: {what}\n--- this run: {} ---\n{}{}\n--- optimized Debug workers=1: {} ---\n{}{}",
                            ran.end, ran.out, ran.err, base.end, base.out, base.err
                        ),
                    });
                }
            }
        }
    }
    Ok(())
}

/// 許した2つのrunの違い。最初のrunと違う順で動くrun (`loose`) では、panicするタスクが動くか、その前に`main`が捨てるか
/// が変わり、`main`がそのときまでに進む所も変わる。だから、どちらかが途中で止まったら、一方の出力がもう一方の出力の先
/// 頭であることだけを求める。
fn differs(one: &Ran, two: &Ran, loose: bool) -> Option<&'static str> {
    if loose && (one.stopped || two.stopped) {
        let starts = |a: &str, b: &str| a.starts_with(b) || b.starts_with(a);
        return (!starts(&one.out, &two.out)).then_some("the start of the output");
    }
    if one.end != two.end {
        return Some("the end");
    }
    if one.out != two.out {
        return Some("the output");
    }
    (one.err != two.err).then_some("stderr")
}
