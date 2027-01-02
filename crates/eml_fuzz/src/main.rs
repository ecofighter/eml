//! 型の付くプログラムを乱数で作り、一致するはずのいくつかの形で動かす (docs/implementation/testing.mdの
//! 「生成したプログラムの比較」)。

mod choice;
mod generate;
mod layers;
mod reduce;
mod regions;
mod run;
mod totals;
mod ty;
mod worker;

use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use reduce::reduce;
use run::Report;
use totals::{Finding, LEAST, Totals};
use worker::{Answer, Request, Watched, serve};

/// 報告と時間切れが合わせてこの数になったら、新しいプログラムを始めない。何もかも壊す誤りは多くの`key`を持ち、時間切
/// れは1つに1分かかる。調べるには、はじめのいくつかで足りる。
const ENOUGH: u64 = 8;

const USAGE: &str =
    "eml_fuzz run --seed N [--seconds N | --count N] [--jobs N] [--shrink SECONDS] [--out DIR]
eml_fuzz show SEED INDEX
eml_fuzz check FILE [SECONDS TO SHRINK]";

fn usage() -> ! {
    eprintln!("{USAGE}");
    std::process::exit(2);
}

fn number(text: &str) -> u64 {
    text.parse().unwrap_or_else(|_| usage())
}

/// 0では何も流さずに合格してしまう数。
fn positive(text: &str) -> u64 {
    match number(text) {
        0 => usage(),
        n => n,
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let good = match words[..] {
        ["worker"] => {
            serve();
            true
        }
        ["run", ref options @ ..] => campaign(options),
        ["show", seed, index] => {
            let mut choices = choice::Choices::new(number(seed), number(index));
            print!("{}", generate::program(&mut choices).text);
            true
        }
        ["check", path, ref seconds @ ..] => {
            let text = std::fs::read_to_string(path).unwrap();
            let report = Watched::start().ask(Request::Text(&text)).report;
            let limit = seconds.first().map_or(0, |s| number(s));
            match &report {
                Some(Report { key, text: said }) => {
                    let best = reduce(&text, key, Duration::from_secs(limit));
                    println!("{key}\n{said}\n--- the program ---\n{best}");
                }
                None => println!("the runs agree"),
            }
            report.is_none()
        }
        _ => usage(),
    };
    std::process::exit(i32::from(!good));
}

/// 種`seed`のプログラムを、番号0から、次の番号の`more`が真である間、動かす。
fn sweep(
    seed: u64,
    jobs: u64,
    more: impl Fn(u64) -> bool + Sync,
    each: impl Fn(u64, Answer) + Sync,
) {
    let next = AtomicU64::new(0);
    std::thread::scope(|scope| {
        for _ in 0..jobs {
            scope.spawn(|| {
                let mut worker = Watched::start();
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    if !more(index) {
                        return;
                    }
                    each(index, worker.ask(Request::Seed(seed, index)));
                }
            });
        }
    });
}

fn campaign(options: &[&str]) -> bool {
    let (mut seed, mut seconds, mut count, mut jobs, mut shrink) = (1, 60, None, 4, 60);
    let mut out = PathBuf::from("fuzz-out");
    for pair in options.chunks(2) {
        match *pair {
            ["--seed", n] => seed = number(n),
            ["--seconds", n] => seconds = number(n),
            ["--count", n] => count = Some(positive(n)),
            ["--jobs", n] => jobs = positive(n),
            ["--shrink", n] => shrink = number(n),
            ["--out", path] => out = path.into(),
            _ => usage(),
        }
    }
    std::fs::create_dir_all(&out).unwrap();
    let log = File::create(out.join("programs.txt")).unwrap();
    let start = Instant::now();
    let limit = Duration::from_secs(seconds);
    let enough = AtomicBool::new(false);
    let more = |index| {
        !enough.load(Ordering::Relaxed)
            && count.map_or(index < LEAST || start.elapsed() < limit, |count| {
                index < count
            })
    };
    let totals = Mutex::new(Totals::default());
    let name = |index: u64| out.join(format!("{seed}-{index}"));
    // 見つけたものは、すぐに書く。何がこの実行を終わらせても、プログラムは残る
    sweep(seed, jobs, more, |index, answer| {
        let mut totals = totals.lock().unwrap();
        totals.programs += 1;
        for shape in answer.shapes {
            *totals.shapes.entry(shape).or_default() += 1;
        }
        let Some(Report { key, text }) = answer.report else {
            return writeln!(&log, "{index}\tsame").unwrap();
        };
        writeln!(&log, "{index}\t{key}").unwrap();
        totals.late += u64::from(key.starts_with("endless"));
        let program = answer.program;
        let found = totals.findings.entry(key).or_insert_with_key(|key| {
            let none = if program.is_empty() {
                " (no program text)"
            } else {
                std::fs::write(name(index).with_extension("em"), &program).unwrap();
                ""
            };
            println!("FINDING `{seed} {index}`{none}: {key}\n{text}");
            Finding {
                times: 0,
                index,
                program,
                before: answer.before,
            }
        });
        found.times += 1;
        if totals.findings.len() as u64 + totals.late >= ENOUGH {
            enough.store(true, Ordering::Relaxed);
        }
    });
    let totals = totals.into_inner().unwrap();
    let elapsed = start.elapsed().as_secs_f64();
    let programs = totals.programs;
    let rate = programs as f64 / elapsed;
    println!("seed {seed}: {programs} programs in {elapsed:.0} s ({rate:.1} a second)");
    let (good, said) = totals.verdict(count);
    print!("{said}");
    let findings = Mutex::new(totals.findings.iter());
    std::thread::scope(|scope| {
        for _ in 0..jobs {
            scope.spawn(|| {
                loop {
                    let next = findings.lock().unwrap().next();
                    let Some((key, finding)) = next else {
                        return;
                    };
                    let Finding { times, index, .. } = finding;
                    let (said, best) = again(seed, key, finding, Duration::from_secs(shrink));
                    if let Some(best) = best {
                        std::fs::write(name(*index).with_extension("min.em"), best).unwrap();
                    }
                    println!("`{seed} {index}`, x{times}: {key}\n{said}");
                }
            });
        }
    });
    good
}

/// 報告を新しいワーカーで流し直した結果と、縮めたプログラム。
fn again(seed: u64, key: &str, finding: &Finding, shrink: Duration) -> (String, Option<String>) {
    let Finding {
        index,
        program,
        before,
        ..
    } = finding;
    let mut worker = Watched::start();
    let (answer, program) = if program.is_empty() {
        let answer = worker.ask(Request::Seed(seed, *index));
        let program = answer.program.clone();
        (answer, program)
    } else {
        (worker.ask(Request::Text(program)), program.clone())
    };
    let Some(report) = answer.report else {
        let before = before.join(", ");
        let said = format!(
            "NOT ALONE: a new worker does not show this. Suspect the last of the requests that the same worker had before it: {before}"
        );
        return (said, None);
    };
    // 未定義の動作は、流すたびに違う終わり方をしうる
    let other = if report.key == key {
        String::new()
    } else {
        format!("ANOTHER REPORT: {}\n{}\n", report.key, report.text)
    };
    if program.is_empty() {
        return (
            format!("{other}SHOWN AGAIN: the generator gave no text"),
            None,
        );
    }
    let best = reduce(&program, &report.key, shrink);
    (format!("{other}SHRUNK:\n{best}"), Some(best))
}
