//! 基準のプログラム (`bench/`) の実行の仕事の回数を、検査モードのネイティブのコードで固定する
//! (docs/implementation/benchmarks.md の「回数のテスト」)。

use eml_cli::CompileMode;
use std::path::{Path, PathBuf};

use eml_cli::{RunConfig, RunStats, Sched};
use eml_io::Clock;
use eml_test_support::{
    capture, execute, link, lir, run_stats_on, schedule_independent, with_modules,
};

/// テストを持つ基準のプログラム。`bench/` にプログラムを足したら、ここと下のテストの関数の両方に足す。
const PROGRAMS: [&str; 59] = [
    "apply_float",
    "apply_int",
    "atomic",
    "byte_loop",
    "bytes_loop",
    "char_loop",
    "empty",
    "ep_float",
    "fannkuch_by_hand",
    "fannkuch_var",
    "fib",
    "fold_state",
    "iter_generate",
    "iter_pipeline",
    "iter_pipeline_by_hand",
    "list",
    "loop",
    "mandelbrot",
    "nbody",
    "orders",
    "orders_by_hand",
    "par_flat",
    "par_map",
    "par_map_unboxed",
    "par_reduce",
    "par_tabulate_float",
    "par_tabulate_int",
    "par_tree",
    "pfib",
    "pfib_coarse",
    "pfib_cos",
    "push_fold",
    "push_fold_by_hand",
    "rbtree",
    "records",
    "records_shared",
    "records_wide",
    "sieve_by_hand",
    "sieve_var",
    "spectral_norm",
    "state",
    "state_loop",
    "state_loop_by_hand",
    "state_nested",
    "std_list",
    "std_map",
    "sum_loop",
    "tree",
    "tree_by_hand",
    "tree_map",
    "uf",
    "uf_one_cell",
    "uf_poly",
    "uf_var",
    "upsert",
    "upsert_by_hand",
    "vec_mut",
    "vec_swap",
    "words_loop",
];

/// 自動に任せたプログラムと手で特殊化した `_by_hand` のプログラムの組と、両方の出力。`state_loop` の組は、状態を渡す形の
/// 特殊化と、状態を手で渡すプログラムを比べる (docs/implementation/benchmarks.md の「回数のテスト」)。
const PAIRS: [(&str, &str, &str); 6] = [
    ("orders", "orders_by_hand", "150308561\n"),
    ("push_fold", "push_fold_by_hand", "5000050000\n"),
    (
        "iter_pipeline",
        "iter_pipeline_by_hand",
        "166671666700000\n",
    ),
    ("tree", "tree_by_hand", "14898 7454478318\n"),
    ("upsert", "upsert_by_hand", "2000 k1182 23\n"),
    ("state_loop", "state_loop_by_hand", "5000050000\n"),
];

fn bench_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bench")
}

/// debugモードで走らせ、出力を確かめてから回数を返す。リークと実行時エラーはpanicにする。
fn stats(name: &str, expected: &str) -> RunStats {
    stats_at(&bench_dir().join(format!("{name}.em")), expected)
}

/// `stats` と同じく流し、プログラムに引数 `args` (大きさ) を渡す。
fn stats_with_args(name: &str, args: &[&str], expected: &str) -> RunStats {
    let path = bench_dir().join(format!("{name}.em"));
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let (out, result) = run_stats_on(
        &text,
        capture().with_args(args.iter().map(std::ffi::OsString::from).collect()),
    );
    assert_eq!(out, expected, "{result:?}");
    result.unwrap_or_else(|error| panic!("{error}"))
}

/// `stats` と同じく、`tests/ui/run/` の下の UI テストのプログラムを走らせる。`path` はそこからの相対パスである。
fn ui_stats(path: &str, expected: &str) -> RunStats {
    let ui = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/ui/run");
    stats_at(&ui.join(path), expected)
}

/// 行の処理のスクリプトの入力`bench/scripts/access-1000k.log`の行数とバイト数。`gen.py log 1000`の出力そのものである
const LOG_LINES: u64 = 19_786;
const LOG_BYTES: u64 = 1_024_026;

/// `tests/ui/run/scripts/<script>/main.em`を、`bench/scripts/access-1000k.log`を標準入力にして検査モードで走らせ、
/// 出力を確かめてから回数を返す。入力はバイト列のまま渡し、改行の変換を通さない。
fn script_stats(script: &str, args: &[&str], expected: &str) -> RunStats {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/ui/run/scripts")
        .join(script)
        .join("main.em");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let log_path = bench_dir().join("scripts/access-1000k.log");
    let log =
        std::fs::read(&log_path).unwrap_or_else(|error| panic!("{}: {error}", log_path.display()));
    assert_eq!(log.len() as u64, LOG_BYTES, "the log's size");
    assert_eq!(
        log.iter().filter(|&&byte| byte == b'\n').count() as u64,
        LOG_LINES,
        "the log's lines"
    );
    let (out, result) = run_stats_on(
        &text,
        capture()
            .with_args(args.iter().map(std::ffi::OsString::from).collect())
            .with_stdin(log),
    );
    assert_eq!(out, expected, "{result:?}");
    result.unwrap_or_else(|error| panic!("{error}"))
}

fn stats_at(path: &Path, expected: &str) -> RunStats {
    let text =
        std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let (out, result) = run_stats_on(&text, capture());
    // 実行時エラーやリークで止まると出力も欠けるので、出力の差だけでなく止まった理由も見せる
    assert_eq!(out, expected, "{result:?}");
    result.unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn every_program_in_bench_has_a_test() {
    let mut names: Vec<String> = std::fs::read_dir(bench_dir())
        .expect("bench/ exists")
        .map(|entry| entry.expect("a readable entry").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "em"))
        .map(|path| {
            path.file_stem()
                .expect("a file name")
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    assert_eq!(names, PROGRAMS);
    // 一覧に足しただけでテストの関数を書かないと、そのプログラムの回数が固定されないまま通る
    let source = include_str!("bench.rs");
    for name in PROGRAMS {
        assert!(
            source.contains(&format!("stats(\"{name}\"")),
            "`{name}` has no test function"
        );
    }
}

#[test]
fn byte_loop() {
    insta::assert_debug_snapshot!(stats("byte_loop", "11999995\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 100008,
        rc_increments: 0,
        rc_decrements: 16,
        boxes: 0,
        unboxes: 0,
        allocations: 17,
        reuses: 0,
        peak_objects: 3,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn char_loop() {
    insta::assert_debug_snapshot!(stats("char_loop", "11999995\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 100008,
        rc_increments: 0,
        rc_decrements: 16,
        boxes: 0,
        unboxes: 0,
        allocations: 17,
        reuses: 0,
        peak_objects: 3,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn bytes_loop() {
    insta::assert_debug_snapshot!(stats("bytes_loop", "6500000\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 100007,
        rc_increments: 0,
        rc_decrements: 17,
        boxes: 0,
        unboxes: 0,
        allocations: 18,
        reuses: 0,
        peak_objects: 3,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn apply_float() {
    insta::assert_debug_snapshot!(stats("apply_float", "2.0\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 3,
        rc_increments: 0,
        rc_decrements: 200001,
        boxes: 200000,
        unboxes: 200000,
        allocations: 200002,
        reuses: 0,
        peak_objects: 2,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn apply_int() {
    insta::assert_debug_snapshot!(stats("apply_int", "100000\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 6,
        rc_increments: 0,
        rc_decrements: 1,
        boxes: 200000,
        unboxes: 200000,
        allocations: 2,
        reuses: 0,
        peak_objects: 2,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn ep_float() {
    insta::assert_debug_snapshot!(stats("ep_float", "2500025000.0\n"), @"
    RunStats {
        evidence_steps: 200000,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 12,
        rc_increments: 400004,
        rc_decrements: 400012,
        boxes: 100006,
        unboxes: 100004,
        allocations: 9,
        reuses: 0,
        peak_objects: 8,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn records_shared() {
    let stats = stats("records_shared", "10000300000\n");
    // 共有された土台の更新を分けても、`rc_increments`は増えない
    assert!(stats.rc_increments <= 200_000, "{}", stats.rc_increments);
    insta::assert_debug_snapshot!(stats, @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 11,
        rc_increments: 199999,
        rc_decrements: 400005,
        boxes: 100005,
        unboxes: 100000,
        allocations: 200007,
        reuses: 100001,
        peak_objects: 100008,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

/// 一意なレコードを1000回更新する。上書きするリストのフィールドを読む更新は古い値を分けるので、フィールドは`dup`されずに
/// 移り、箱は毎回使い回される (docs/spec/core-ir.mdの「変換の規則」)。
#[test]
fn update_moves_a_field() {
    insta::assert_debug_snapshot!(ui_stats("reuse/update_moves_a_field.em", "1000 base\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 9,
        rc_increments: 0,
        rc_decrements: 1005,
        boxes: 1002,
        unboxes: 0,
        allocations: 1006,
        reuses: 1000,
        peak_objects: 1003,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

/// 同じ道の入れ子の更新で、外側と内側の箱をどちらも分ける。1000回の更新で、どちらの箱も使い回す
/// (docs/spec/core-ir.mdの「変換の規則」)。
#[test]
fn update_moves_nested_fields() {
    insta::assert_debug_snapshot!(
        ui_stats("reuse/update_moves_nested_fields.em", "1000 1000\n"),
        @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 13,
        rc_increments: 0,
        rc_decrements: 1006,
        boxes: 1000,
        unboxes: 0,
        allocations: 1007,
        reuses: 2000,
        peak_objects: 1005,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    "
    );
}

/// 分けた後のフィールドの式が分岐すると、tokenは合流で消え、`con`は毎回確保する。分けることの引き換えである
/// (docs/spec/core-ir.mdの「変換の規則」)。
#[test]
fn update_split_before_a_branch() {
    insta::assert_debug_snapshot!(
        ui_stats("reuse/update_split_before_a_branch.em", "3 bb\n"),
        @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 4,
        rc_increments: 0,
        rc_decrements: 1002,
        boxes: 0,
        unboxes: 0,
        allocations: 1003,
        reuses: 0,
        peak_objects: 3,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    "
    );
}

/// 分岐する式を読む式より前に書くと、分けるのは合流の後なので、箱は毎回使い回される。前のテストと合わせて、分ける
/// 位置の両側を固定する (docs/spec/core-ir.mdの「変換の規則」)。
#[test]
fn update_branch_before_the_read() {
    let stats = ui_stats("reuse/update_branch_before_the_read.em", "36 1 base\n");
    insta::assert_debug_snapshot!(stats, @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 10,
        rc_increments: 0,
        rc_decrements: 1004,
        boxes: 1000,
        unboxes: 1,
        allocations: 1005,
        reuses: 1000,
        peak_objects: 1004,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
    assert!(stats.reuses >= 1000, "{stats:?}");
    assert_eq!(stats.rc_increments, 0, "{stats:?}");
}

/// 分ける位置から後のフィールドの式に、分けない同じ道の更新がある。その`unpack`が古い値を使うので、古い値はそこまで
/// 要り、それより前で消費する`items`は一意な値でも毎回`dup`される (docs/spec/core-ir.mdの「変換の規則」)。
#[test]
fn update_with_a_same_path_update_after_the_split_dups() {
    let text = "data S = | S { items : List Int, log : List Int, name : String, n : Int, a : Int, b : Int, c : Int }\n\nf : S -> Int -> <Panic> S\nf s x = { s | items = x :: s.items, n = ({ s | log = 0 :: s.log }).n }\n\ngo : Int -> S -> <Panic> S\ngo k s = if k == 0 then s else go (k - 1) (f s k)\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let s = go 1000 (S { items = [], log = [], name = \"x\", n = 0, a = 0, b = 0, c = 0 })\n  println \"\\{s.n} \\{s.name}\"";
    let (out, result) = run_stats_on(text, capture());
    assert_eq!(out, "0 x\n", "{result:?}");
    let stats = result.unwrap_or_else(|error| panic!("{error}"));
    insta::assert_debug_snapshot!(stats, @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 3,
        rc_increments: 999,
        rc_decrements: 2001,
        boxes: 1000,
        unboxes: 0,
        allocations: 1003,
        reuses: 1000,
        peak_objects: 1003,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn records_wide() {
    insta::assert_debug_snapshot!(
        stats("records_wide", "100000 49764648 999 223 33086607712 50000 678\n"),
        @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 78,
        rc_increments: 0,
        rc_decrements: 11,
        boxes: 0,
        unboxes: 0,
        allocations: 12,
        reuses: 100000,
        peak_objects: 5,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    "
    );
}

#[test]
fn empty() {
    insta::assert_debug_snapshot!(stats("empty", ""), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 0,
        rc_increments: 0,
        rc_decrements: 0,
        boxes: 0,
        unboxes: 0,
        allocations: 1,
        reuses: 0,
        peak_objects: 1,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn fib() {
    insta::assert_debug_snapshot!(stats("fib", "75025\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 5,
        rc_increments: 0,
        rc_decrements: 1,
        boxes: 0,
        unboxes: 0,
        allocations: 2,
        reuses: 0,
        peak_objects: 2,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn fold_state() {
    insta::assert_debug_snapshot!(stats("fold_state", "5000050000\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 10,
        rc_increments: 0,
        rc_decrements: 1,
        boxes: 0,
        unboxes: 0,
        allocations: 2,
        reuses: 0,
        peak_objects: 2,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn list() {
    insta::assert_debug_snapshot!(stats("list", "10000100000\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 11,
        rc_increments: 0,
        rc_decrements: 100001,
        boxes: 200000,
        unboxes: 200000,
        allocations: 100002,
        reuses: 100000,
        peak_objects: 100001,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn loop_() {
    insta::assert_debug_snapshot!(stats("loop", "125000250000\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 12,
        rc_increments: 0,
        rc_decrements: 1,
        boxes: 0,
        unboxes: 0,
        allocations: 2,
        reuses: 0,
        peak_objects: 2,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn state() {
    insta::assert_debug_snapshot!(stats("state", "100000\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 6,
        rc_increments: 0,
        rc_decrements: 1,
        boxes: 0,
        unboxes: 0,
        allocations: 2,
        reuses: 0,
        peak_objects: 2,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn state_loop() {
    insta::assert_debug_snapshot!(stats("state_loop", "5000050000\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 10,
        rc_increments: 0,
        rc_decrements: 1,
        boxes: 0,
        unboxes: 0,
        allocations: 2,
        reuses: 0,
        peak_objects: 2,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn state_loop_by_hand() {
    insta::assert_debug_snapshot!(stats("state_loop_by_hand", "5000050000\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 10,
        rc_increments: 0,
        rc_decrements: 1,
        boxes: 0,
        unboxes: 0,
        allocations: 2,
        reuses: 0,
        peak_objects: 2,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn state_nested() {
    insta::assert_debug_snapshot!(stats("state_nested", "5000050000 100000\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 23,
        rc_increments: 0,
        rc_decrements: 3,
        boxes: 0,
        unboxes: 0,
        allocations: 4,
        reuses: 0,
        peak_objects: 4,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn tree() {
    insta::assert_debug_snapshot!(stats("tree", "14898 7454478318\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 37,
        rc_increments: 0,
        rc_decrements: 14902,
        boxes: 14898,
        unboxes: 251563,
        allocations: 14903,
        reuses: 236665,
        peak_objects: 14900,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn iter_generate() {
    insta::assert_debug_snapshot!(stats("iter_generate", "5000050000\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 10,
        rc_increments: 0,
        rc_decrements: 1,
        boxes: 0,
        unboxes: 0,
        allocations: 2,
        reuses: 0,
        peak_objects: 2,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

/// 融合の確かめ (docs/implementation/benchmarks.md の「回数のテスト」)。`Iter.generate` を `Iter.fold` で引く形は、
/// 融合で1要素ごとの確保がなくなり、確保の数は入力の 10 万要素に比例しない。`Iter.filter` を重ねた形は、
/// 残した要素ごとに4つを確保する。`filter` が要素を飛ばすループは再帰する複製になり、作った `Some ((x, Iter k))`
/// を相手の分からない呼ぶ側へ返すためである。これをなくすには再帰する呼び出し先の継続についての特殊化が要り、後に回した
/// (ユーザーが決めた)。ここでは、残した要素ごとの4つの確保の上限 (200,100) を固定する。
#[test]
fn iter_allocations_do_not_grow_with_the_input() {
    let generate = stats("iter_generate", "5000050000\n");
    assert!(generate.allocations < 1000, "{generate:?}");
    for name in ["iter_pipeline", "iter_pipeline_by_hand"] {
        let stats = stats(name, "166671666700000\n");
        assert!(stats.allocations <= 200_100, "{name}: {stats:?}");
    }
}

/// 融合の後は、`Iter.fold` で引く形は1要素ごとに何も確保せず、確保の数は直接のループ `sum_loop` と同じ
/// になる。残りは結果を表示する分である (docs/implementation/benchmarks.md の「回数のテスト」)。
#[test]
fn iter_generate_allocates_as_much_as_the_direct_loop() {
    let generate = stats("iter_generate", "5000050000\n");
    let direct = stats("sum_loop", "5000050000\n");
    assert_eq!(generate.allocations, direct.allocations, "{generate:?}");
    assert_eq!(generate.yields, 0, "{generate:?}");
}

/// handler の特殊化の確かめ (docs/implementation/benchmarks.md の「回数のテスト」)。`Iter.generate` で引く形は yield せず、push の
/// 形と状態の handler は evidence を引かない。
#[test]
fn handler_specialization_removes_yields_and_evidence() {
    let generate = stats("iter_generate", "5000050000\n");
    assert_eq!(generate.yields, 0, "{generate:?}");
    let push = stats("push_fold", "5000050000\n");
    assert_eq!(push.evidence_steps, 0, "{push:?}");
    let fold = stats("fold_state", "5000050000\n");
    assert_eq!(fold.evidence_steps, 0, "{fold:?}");
    let pipeline = stats("iter_pipeline", "166671666700000\n");
    assert_eq!(pipeline.yields, 0, "{pipeline:?}");
    // 状態を渡す形への特殊化の確かめ (docs/implementation/benchmarks.md の「回数のテスト」)。末尾でない `put` のループと、状態つきの
    // handler を2つ重ねたループも、状態を渡す形に特殊化されて evidence を引かない
    let state_loop = stats("state_loop", "5000050000\n");
    assert_eq!(state_loop.evidence_steps, 0, "{state_loop:?}");
    let nested = stats("state_nested", "5000050000 100000\n");
    assert_eq!(nested.evidence_steps, 0, "{nested:?}");
}

#[test]
fn iter_pipeline() {
    insta::assert_debug_snapshot!(stats("iter_pipeline", "166671666700000\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 15,
        rc_increments: 0,
        rc_decrements: 200001,
        boxes: 50000,
        unboxes: 50000,
        allocations: 200002,
        reuses: 0,
        peak_objects: 5,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn iter_pipeline_by_hand() {
    insta::assert_debug_snapshot!(stats("iter_pipeline_by_hand", "166671666700000\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 15,
        rc_increments: 0,
        rc_decrements: 200001,
        boxes: 50000,
        unboxes: 50000,
        allocations: 200002,
        reuses: 0,
        peak_objects: 5,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn orders() {
    insta::assert_debug_snapshot!(stats("orders", "150308561\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 9,
        rc_increments: 0,
        rc_decrements: 139831,
        boxes: 39830,
        unboxes: 39830,
        allocations: 200002,
        reuses: 159320,
        peak_objects: 200001,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn orders_by_hand() {
    insta::assert_debug_snapshot!(stats("orders_by_hand", "150308561\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 9,
        rc_increments: 0,
        rc_decrements: 139831,
        boxes: 39830,
        unboxes: 39830,
        allocations: 200002,
        reuses: 159320,
        peak_objects: 200001,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn push_fold() {
    insta::assert_debug_snapshot!(stats("push_fold", "5000050000\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 10,
        rc_increments: 0,
        rc_decrements: 1,
        boxes: 0,
        unboxes: 0,
        allocations: 2,
        reuses: 0,
        peak_objects: 2,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn push_fold_by_hand() {
    insta::assert_debug_snapshot!(stats("push_fold_by_hand", "5000050000\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 10,
        rc_increments: 0,
        rc_decrements: 1,
        boxes: 0,
        unboxes: 0,
        allocations: 2,
        reuses: 0,
        peak_objects: 2,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn sum_loop() {
    insta::assert_debug_snapshot!(stats("sum_loop", "5000050000\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 10,
        rc_increments: 0,
        rc_decrements: 1,
        boxes: 0,
        unboxes: 0,
        allocations: 2,
        reuses: 0,
        peak_objects: 2,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn tree_by_hand() {
    insta::assert_debug_snapshot!(stats("tree_by_hand", "14898 7454478318\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 37,
        rc_increments: 0,
        rc_decrements: 14902,
        boxes: 14898,
        unboxes: 251563,
        allocations: 14903,
        reuses: 236665,
        peak_objects: 14900,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn upsert() {
    insta::assert_debug_snapshot!(stats("upsert", "2000 k1182 23\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 157580,
        rc_increments: 0,
        rc_decrements: 46003,
        boxes: 22000,
        unboxes: 58815,
        allocations: 46004,
        reuses: 312764,
        peak_objects: 6002,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn upsert_by_hand() {
    insta::assert_debug_snapshot!(stats("upsert_by_hand", "2000 k1182 23\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 157580,
        rc_increments: 0,
        rc_decrements: 46003,
        boxes: 22000,
        unboxes: 58815,
        allocations: 46004,
        reuses: 312764,
        peak_objects: 6002,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn words_loop() {
    insta::assert_debug_snapshot!(stats("words_loop", "30000\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 90005,
        rc_increments: 0,
        rc_decrements: 16,
        boxes: 0,
        unboxes: 0,
        allocations: 17,
        reuses: 0,
        peak_objects: 3,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn records() {
    insta::assert_debug_snapshot!(stats("records", "100000 49764648 999 223\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 37,
        rc_increments: 0,
        rc_decrements: 6,
        boxes: 0,
        unboxes: 0,
        allocations: 7,
        reuses: 0,
        peak_objects: 4,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

const LOGSTAT: &str = "lines 19786\n\
malformed 3\n\
status 200 11925\n\
status 201 983\n\
status 204 1008\n\
status 301 986\n\
status 304 989\n\
status 400 993\n\
status 404 1923\n\
status 500 976\n\
path /api/v1/items/106 129\n\
path /api/v1/items/172 125\n\
path /api/v1/items/91 125\n\
duration avg 998 max 2000\n";

#[test]
fn script_logstat() {
    let stats = script_stats("logstat", &["-n", "3"], LOGSTAT);
    insta::assert_debug_snapshot!(stats, @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 1949475,
        rc_increments: 401,
        rc_decrements: 317845,
        boxes: 79359,
        unboxes: 139084,
        allocations: 317445,
        reuses: 295633,
        peak_objects: 1010,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
    // 上限は、1行あたりの値か入力のバイトの数に対する比を小数1桁に丸めて比べる (docs/implementation/benchmarks.mdの「回数のテスト」)
    assert!(20 * stats.allocations < 341 * LOG_LINES, "{stats:?}");
    assert!(20 * stats.rc_increments < 21 * LOG_LINES, "{stats:?}");
    assert!(20 * stats.string_bytes_copied < 41 * LOG_BYTES, "{stats:?}");
}

#[test]
fn script_logstat_whole() {
    let stats = script_stats("logstat", &["--whole", "-n", "3"], LOGSTAT);
    insta::assert_debug_snapshot!(stats, @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 2953722,
        rc_increments: 401,
        rc_decrements: 317847,
        boxes: 79359,
        unboxes: 139084,
        allocations: 317447,
        reuses: 315419,
        peak_objects: 39995,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
    // 1行あたりの値を小数1桁に丸めて比べる上限 (docs/implementation/benchmarks.mdの「回数のテスト」)
    assert!(20 * stats.allocations < 341 * LOG_LINES, "{stats:?}");
    assert!(20 * stats.rc_increments < 21 * LOG_LINES, "{stats:?}");
}

#[test]
fn script_grep_numbered() {
    let stats = script_stats("grep", &["-n", "エラー"], "");
    insta::assert_debug_snapshot!(stats, @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 1,
        string_bytes_copied: 1024037,
        rc_increments: 2,
        rc_decrements: 39589,
        boxes: 1,
        unboxes: 1,
        allocations: 39588,
        reuses: 0,
        peak_objects: 8,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
    // 上限は、1行あたりの値か入力のバイトの数に対する比を小数1桁に丸めて比べる (docs/implementation/benchmarks.mdの「回数のテスト」)
    assert!(20 * stats.allocations < 41 * LOG_LINES, "{stats:?}");
    assert!(20 * stats.string_bytes_copied < 23 * LOG_BYTES, "{stats:?}");
}

/// 行を1行ずつ読むプログラム。行の数と、行の終わりを除いたバイトの数を出す。
const READ_LINES: &str = r#"import std.Stdin
import std.String

count : Int -> Int -> Stdin.Stdin -> <IO, Panic> Unit
count lines bytes h =
  match Stdin.read_line h with
    | (Some line, h) -> count (lines + 1) (bytes + String.byte_length line) h
    | (None, h) ->
      Stdin.close h
      println "\{lines} \{bytes}"

main : Unit -> <IO, Panic> Unit
main () = count 0 0 (Stdin.open ())
"#;

/// 全体を読んでから`String.lines`で分けるプログラム。出力は`READ_LINES`と同じである。
const SPLIT_LINES: &str = r#"import std.List
import std.Stdin
import std.String

main : Unit -> <IO, Panic> Unit
main () =
  let (text, h) = Stdin.read_all (Stdin.open ())
  Stdin.close h
  let lines = String.lines text
  println "\{List.length lines} \{List.fold (fn n l -> n + String.byte_length l) 0 lines}"
"#;

/// `\n`と`\r\n`で終わる行を交互に1000行。
fn line_input() -> Vec<u8> {
    let mut text = String::new();
    for i in 0..1000 {
        text.push_str(&format!("line {i}"));
        text.push_str(if i % 2 == 0 { "\n" } else { "\r\n" });
    }
    text.into_bytes()
}

/// 読んだ行は、読みの1回のほかに写さない。`read_line`は行の終わりをその場で落とし、`lines`は行ごとに1回だけ写す。
#[test]
fn reading_a_line_copies_it_once() {
    let input = line_input();
    let n = input.len() as u64;
    let (out, result) = run_stats_on(READ_LINES, capture().with_stdin(input.clone()));
    assert_eq!(out, "1000 7890\n", "{result:?}");
    let read = result.unwrap();
    assert!(10 * read.string_bytes_copied < 11 * n, "{read:?}");
    insta::assert_debug_snapshot!(read, @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 9403,
        rc_increments: 0,
        rc_decrements: 2005,
        boxes: 0,
        unboxes: 0,
        allocations: 2006,
        reuses: 0,
        peak_objects: 4,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
    let (out, result) = run_stats_on(SPLIT_LINES, capture().with_stdin(input));
    assert_eq!(out, "1000 7890\n", "{result:?}");
    let split = result.unwrap();
    assert!(10 * split.string_bytes_copied < 21 * n, "{split:?}");
    insta::assert_debug_snapshot!(split, @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 17793,
        rc_increments: 0,
        rc_decrements: 2005,
        boxes: 0,
        unboxes: 0,
        allocations: 2006,
        reuses: 1000,
        peak_objects: 2002,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn rbtree() {
    insta::assert_debug_snapshot!(stats("rbtree", "9997\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 4,
        rc_increments: 0,
        rc_decrements: 24497,
        boxes: 0,
        unboxes: 0,
        allocations: 24498,
        reuses: 128498,
        peak_objects: 9998,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn tree_map() {
    insta::assert_debug_snapshot!(stats("tree_map", "33714156\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 8,
        rc_increments: 0,
        rc_decrements: 8192,
        boxes: 0,
        unboxes: 0,
        allocations: 8193,
        reuses: 163820,
        peak_objects: 8192,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn std_list() {
    insta::assert_debug_snapshot!(stats("std_list", "887099805\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 9,
        rc_increments: 0,
        rc_decrements: 5715,
        boxes: 91430,
        unboxes: 148574,
        allocations: 20002,
        reuses: 257148,
        peak_objects: 20001,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn std_map() {
    insta::assert_debug_snapshot!(stats("std_map", "2000 k1182 23\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 157580,
        rc_increments: 0,
        rc_decrements: 48003,
        boxes: 22000,
        unboxes: 58777,
        allocations: 48004,
        reuses: 250381,
        peak_objects: 8001,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn mandelbrot() {
    insta::assert_debug_snapshot!(stats("mandelbrot", "6518\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 4,
        rc_increments: 0,
        rc_decrements: 1,
        boxes: 0,
        unboxes: 0,
        allocations: 2,
        reuses: 0,
        peak_objects: 2,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn nbody() {
    insta::assert_debug_snapshot!(stats("nbody", "-0.169075164\n-0.169087605\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 24,
        rc_increments: 50076,
        rc_decrements: 75126,
        boxes: 5,
        unboxes: 5,
        allocations: 25051,
        reuses: 0,
        peak_objects: 22,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn spectral_norm() {
    insta::assert_debug_snapshot!(stats("spectral_norm", "1.274219991\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 11,
        rc_increments: 1,
        rc_decrements: 43,
        boxes: 0,
        unboxes: 0,
        allocations: 43,
        reuses: 0,
        peak_objects: 6,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn uf_var() {
    insta::assert_debug_snapshot!(stats("uf_var", "388\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 3,
        rc_increments: 0,
        rc_decrements: 3,
        boxes: 59225,
        unboxes: 274234,
        allocations: 4,
        reuses: 0,
        peak_objects: 3,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn vec_mut() {
    insta::assert_debug_snapshot!(stats("vec_mut", "100000 0 50000 99999\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 81,
        rc_increments: 0,
        rc_decrements: 24,
        boxes: 100014,
        unboxes: 3,
        allocations: 25,
        reuses: 0,
        peak_objects: 6,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn uf() {
    insta::assert_debug_snapshot!(stats("uf", "388\n"), @"
    RunStats {
        evidence_steps: 40000,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 3,
        rc_increments: 40001,
        rc_decrements: 40026,
        boxes: 119225,
        unboxes: 567138,
        allocations: 26,
        reuses: 0,
        peak_objects: 24,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn uf_one_cell() {
    insta::assert_debug_snapshot!(stats("uf_one_cell", "388\n"), @"
    RunStats {
        evidence_steps: 2,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 3,
        rc_increments: 412130,
        rc_decrements: 412140,
        boxes: 59227,
        unboxes: 235011,
        allocations: 11,
        reuses: 0,
        peak_objects: 9,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn uf_poly() {
    insta::assert_debug_snapshot!(stats("uf_poly", "388\n"), @"
    RunStats {
        evidence_steps: 40000,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 3,
        rc_increments: 40001,
        rc_decrements: 40026,
        boxes: 119225,
        unboxes: 567138,
        allocations: 26,
        reuses: 0,
        peak_objects: 24,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn vec_swap() {
    insta::assert_debug_snapshot!(stats("vec_swap", "100000 0 50000 99999\n"), @"
    RunStats {
        evidence_steps: 1,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 81,
        rc_increments: 100003,
        rc_decrements: 100034,
        boxes: 100015,
        unboxes: 3,
        allocations: 32,
        reuses: 0,
        peak_objects: 12,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

/// 倍々に伸ばす2つのベクタは、pushの回数を2倍にすると確保がちょうど1つ増える。増えるのは伸ばした配列1つで、
/// pushごとの確保はない (docs/implementation/benchmarks.mdの「回数のテスト」)
#[test]
fn vectors_allocate_logarithmically() {
    for name in ["vec_mut", "vec_swap"] {
        let n = stats_with_args(name, &["50000"], "50000 0 25000 49999\n");
        let two_n = stats_with_args(name, &["100000"], "100000 0 50000 99999\n");
        assert_eq!(
            two_n.allocations,
            n.allocations + 1,
            "{name}: {n:?} {two_n:?}"
        );
    }
}

#[test]
fn sieve_var() {
    insta::assert_debug_snapshot!(stats("sieve_var", "2262\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 4,
        rc_increments: 0,
        rc_decrements: 2,
        boxes: 0,
        unboxes: 39996,
        allocations: 3,
        reuses: 0,
        peak_objects: 2,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn sieve_by_hand() {
    insta::assert_debug_snapshot!(stats("sieve_by_hand", "2262\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 4,
        rc_increments: 0,
        rc_decrements: 2,
        boxes: 0,
        unboxes: 39996,
        allocations: 3,
        reuses: 0,
        peak_objects: 2,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn fannkuch_var() {
    insta::assert_debug_snapshot!(stats("fannkuch_var", "228\nPfannkuchen(7) = 16\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 25,
        rc_increments: 0,
        rc_decrements: 9,
        boxes: 12293,
        unboxes: 40868,
        allocations: 10,
        reuses: 0,
        peak_objects: 5,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn fannkuch_by_hand() {
    insta::assert_debug_snapshot!(stats("fannkuch_by_hand", "228\nPfannkuchen(7) = 16\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 25,
        rc_increments: 0,
        rc_decrements: 8,
        boxes: 20947,
        unboxes: 40866,
        allocations: 9,
        reuses: 0,
        peak_objects: 4,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

/// `par` の fork と join の仕事。右の子は共有になった木から新しく作り、左の子と join の後の親はその場で作り直す。
/// 逐次の回数を固定し、2つの seed でもスケジュールによらない欄が同じことを確かめる
/// (docs/implementation/testing.md の「重複させない」)。
#[test]
fn par_tree() {
    let sequential = stats("par_tree", "8394750\n");
    let text = std::fs::read_to_string(bench_dir().join("par_tree.em")).unwrap();
    let program = lir(&text);
    for seed in [1, 2026] {
        let config = RunConfig::new(Clock::virtual_time())
            .with_mode(CompileMode::Debug)
            .with_sched(Sched::Seeded(seed));
        let host = capture();
        let out = host.output();
        let result = execute(&program, &link(&program), &config, host.into_ref())
            .map(|finished| finished.stats);
        assert_eq!(out.contents(), "8394750\n", "seed {seed}: {result:?}");
        assert_eq!(
            schedule_independent(result.unwrap_or_else(|error| panic!("seed {seed}: {error}"))),
            schedule_independent(sequential),
            "seed {seed}"
        );
    }
    insta::assert_debug_snapshot!(sequential, @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 7,
        rc_increments: 0,
        rc_decrements: 4141,
        boxes: 0,
        unboxes: 0,
        allocations: 4142,
        reuses: 8190,
        peak_objects: 4101,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

/// 箱に入った配列に軽い関数で`Par.map`を使う。forkと塊と、それを結ぶ`Array.concat`の回数を確かめる。
#[test]
fn par_map() {
    insta::assert_debug_snapshot!(stats("par_map", "200001\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 6,
        rc_increments: 685,
        rc_decrements: 1870,
        boxes: 200000,
        unboxes: 100002,
        allocations: 1186,
        reuses: 194,
        peak_objects: 294,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 41,
        promotions: 40,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

/// `par_map`の箱のない側。`Par.for_mut_unboxed`は配列を1回コピーする。
#[test]
fn par_map_unboxed() {
    insta::assert_debug_snapshot!(stats("par_map_unboxed", "200001\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 6,
        rc_increments: 685,
        rc_decrements: 1870,
        boxes: 0,
        unboxes: 0,
        allocations: 1186,
        reuses: 194,
        peak_objects: 294,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 41,
        promotions: 40,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

/// `Par.reduce_range`は配列を作らない。forkとコールバックの回数だけを確かめる。
#[test]
fn par_reduce() {
    insta::assert_debug_snapshot!(stats("par_reduce", "12.090146130\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 12,
        rc_increments: 0,
        rc_decrements: 584,
        boxes: 542,
        unboxes: 542,
        allocations: 585,
        reuses: 0,
        peak_objects: 21,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 20,
        promotions: 20,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn par_tabulate_float() {
    insta::assert_debug_snapshot!(stats("par_tabulate_float", "4095.5\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 6,
        rc_increments: 24,
        rc_decrements: 77,
        boxes: 0,
        unboxes: 0,
        allocations: 54,
        reuses: 7,
        peak_objects: 24,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 1,
        promotions: 1,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

#[test]
fn par_tabulate_int() {
    insta::assert_debug_snapshot!(stats("par_tabulate_int", "24573\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 5,
        rc_increments: 24,
        rc_decrements: 77,
        boxes: 0,
        unboxes: 0,
        allocations: 54,
        reuses: 7,
        peak_objects: 24,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 1,
        promotions: 1,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

/// `Par.tabulate_unboxed`は`Float`の要素ごとに箱を作らない。長さを2倍にして増える確保の数は`Int`の要素と同じで、
/// 箱の数も等しい (docs/implementation/benchmarks.mdの「回数のテスト」)。
#[test]
fn par_tabulate_unboxed_does_not_box_floats() {
    let float = stats_with_args("par_tabulate_float", &["8192"], "4095.5\n");
    let float_twice = stats_with_args("par_tabulate_float", &["16384"], "8191.5\n");
    let int = stats_with_args("par_tabulate_int", &["8192"], "24573\n");
    let int_twice = stats_with_args("par_tabulate_int", &["16384"], "49149\n");
    assert_eq!(
        float_twice.allocations - float.allocations,
        int_twice.allocations - int.allocations,
        "{float:?}\n{float_twice:?}\n{int:?}\n{int_twice:?}"
    );
    assert_eq!(
        (float.boxes, float_twice.boxes),
        (int.boxes, int_twice.boxes)
    );
}

/// forkごとの仕事がほとんどない`par`の再帰。forkとjoinの回数を確かめる。
#[test]
fn pfib() {
    insta::assert_debug_snapshot!(stats("pfib", "6765\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 4,
        rc_increments: 0,
        rc_decrements: 32836,
        boxes: 32836,
        unboxes: 32836,
        allocations: 32837,
        reuses: 0,
        peak_objects: 21,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 4,
        promotions: 4,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

/// 定数の2つの子を持つ平らな`par`のループ。forkとjoinの回数を確かめる。
#[test]
fn par_flat() {
    insta::assert_debug_snapshot!(stats("par_flat", "300000\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 6,
        rc_increments: 0,
        rc_decrements: 100001,
        boxes: 200000,
        unboxes: 200000,
        allocations: 100002,
        reuses: 0,
        peak_objects: 2,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

/// `par`の行ごとの昇格の数。昇格の集合はプログラムだけで決まり (docs/spec/native.mdの「時計」)、ほかの欄は各プログラムの
/// テストが固定する。forkの数より少ないのは、左の子が`BEAT`回の入口より前に戻ったforkが昇格しないからである。葉で
/// Cの関数を呼ぶ`pfib_cos`では、どのforkも昇格する。
#[test]
fn promotions_of_the_par_programs() {
    let seen = [
        ("par_flat", "300000\n"),
        ("par_map", "200001\n"),
        ("par_map_unboxed", "200001\n"),
        ("par_reduce", "12.090146130\n"),
        ("par_tabulate_float", "4095.5\n"),
        ("par_tabulate_int", "24573\n"),
        ("par_tree", "8394750\n"),
        ("pfib", "6765\n"),
        ("pfib_coarse", "6765\n"),
        ("pfib_cos", "7836.145\n"),
    ]
    .map(|(name, out)| (name, stats(name, out).promotions));
    assert_eq!(
        seen,
        [
            ("par_flat", 0),
            ("par_map", 40),
            ("par_map_unboxed", 40),
            ("par_reduce", 20),
            ("par_tabulate_float", 1),
            ("par_tabulate_int", 1),
            ("par_tree", 0),
            ("pfib", 4),
            ("pfib_coarse", 1),
            ("pfib_cos", 10945),
        ]
    );
}

/// 葉でCの`cos`を呼ぶ`pfib`。Cを呼ぶ前に輪のforkをすべて昇格するので、どのforkも昇格する
/// (docs/spec/native.mdの「時計」)。
#[test]
fn pfib_cos() {
    insta::assert_debug_snapshot!(stats("pfib_cos", "7836.145\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 8,
        rc_increments: 0,
        rc_decrements: 54726,
        boxes: 21890,
        unboxes: 21890,
        allocations: 54727,
        reuses: 0,
        peak_objects: 22,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 10945,
        promotions: 10945,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

/// `pfib`の`par`の再帰をカットオフ20で動かす。大きさ20ではforkは1回である。
#[test]
fn pfib_coarse() {
    insta::assert_debug_snapshot!(stats("pfib_coarse", "6765\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 4,
        rc_increments: 0,
        rc_decrements: 4,
        boxes: 4,
        unboxes: 4,
        allocations: 5,
        reuses: 0,
        peak_objects: 3,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 1,
        promotions: 1,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

/// 1つの`Counter`に`Atomic.add`を繰り返す末尾再帰のループ。
#[test]
fn atomic() {
    insta::assert_debug_snapshot!(stats("atomic", "5000050000\n"), @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 10,
        rc_increments: 0,
        rc_decrements: 1,
        boxes: 0,
        unboxes: 0,
        allocations: 2,
        reuses: 0,
        peak_objects: 2,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
}

/// `var` の確かめ (docs/implementation/benchmarks.md の「回数のテスト」)。`var` で書いたプログラムと、`MutArray` を線形に
/// 受け渡して手で書いたプログラムの組と、両方の出力。
const VAR_PAIRS: [(&str, &str, &str); 2] = [
    ("sieve_var", "sieve_by_hand", "2262\n"),
    (
        "fannkuch_var",
        "fannkuch_by_hand",
        "228\nPfannkuchen(7) = 16\n",
    ),
];

/// `var` のプログラムが手書きのプログラムより多く確保する数。経路の関数の末尾でない呼び出しから2つ以上の値が戻る所のタプルは、
/// 構造体になり、確保しなくなった。fannkuch-redux に残る 1 は、`main` が受ける 8 つの値の組で、6 語を
/// 超えるので構造体にしない (docs/spec/core-ir.md の「構造体にする型」)。
const RESIDUAL: [(&str, u64); 2] = [("sieve_var", 0), ("fannkuch_var", 1)];

#[test]
fn var_matches_hand_written_work() {
    for (name, by_hand, output) in VAR_PAIRS {
        let written = stats(name, output);
        let hand = stats(by_hand, output);
        assert_eq!(written.evidence_steps, 0, "{name}: {written:?}");
        assert_eq!(written.yields, 0, "{name}: {written:?}");
        let residual = RESIDUAL
            .iter()
            .find(|(program, _)| *program == name)
            .map(|(_, residual)| *residual)
            .expect("a residual for every pair");
        assert_eq!(
            written.allocations,
            hand.allocations + residual,
            "{name} against {by_hand}: allocations"
        );
    }
}

/// reuse の確かめ (docs/implementation/benchmarks.md の「回数のテスト」)。関数の中で手放して作り直す8つのプログラムで、
/// `con` が手放した箱を使い回す (docs/spec/lir.md の「reuse」)。
#[test]
fn rebuilding_programs_reuse_boxes() {
    for (name, output) in [
        ("list", "10000100000\n"),
        ("tree", "14898 7454478318\n"),
        ("upsert", "2000 k1182 23\n"),
        ("orders", "150308561\n"),
        (
            "records_wide",
            "100000 49764648 999 223 33086607712 50000 678\n",
        ),
        ("rbtree", "9997\n"),
        ("tree_map", "33714156\n"),
        ("std_list", "887099805\n"),
        ("std_map", "2000 k1182 23\n"),
    ] {
        let stats = stats(name, output);
        assert!(stats.reuses > 0, "{name}: {stats:?}");
    }
}

/// 確保の数は検査モードの `Stats::allocations` から来る。`list` は `range` が 100000 個の `Cons` を作り、`map` はその箱を
/// 使い回す (docs/spec/lir.md の「reuse」)。
#[test]
fn allocations_are_counted_in_checked_mode() {
    let stats = stats("list", "10000100000\n");
    assert!(stats.allocations >= 100_000, "{stats:?}");
}

/// 既知の閉包の確かめ (docs/implementation/benchmarks.md の「回数のテスト」)。既知の閉包を渡すプログラムと手で特殊化したプログラムで、
/// 確保と `box` / `unbox` の回数が同じになる。RC の回数は、本体を埋め込む融合で揃うので、下の
/// `specialization_matches_hand_written_rc` が比べる。
#[test]
fn specialization_matches_hand_written_work() {
    for (name, by_hand, output) in PAIRS {
        let written = stats(name, output);
        let hand = stats(by_hand, output);
        assert_eq!(
            (written.allocations, written.boxes, written.unboxes),
            (hand.allocations, hand.boxes, hand.unboxes),
            "{name} against {by_hand}: (allocations, boxes, unboxes)"
        );
    }
}

/// インライン化と融合の確かめ (docs/implementation/benchmarks.md の「回数のテスト」)。インライン化と融合の後は、自動に任せたプログラムと
/// `_by_hand` のプログラムの6つの組で、RC の回数も同じになる。
#[test]
fn specialization_matches_hand_written_rc() {
    for (name, by_hand, output) in PAIRS {
        let written = stats(name, output);
        let hand = stats(by_hand, output);
        assert_eq!(
            (written.rc_increments, written.rc_decrements),
            (hand.rc_increments, hand.rc_decrements),
            "{name} against {by_hand}: (rc_increments, rc_decrements)"
        );
    }
}

/// 巻き戻しの地点の総数。値に依存する実行時エラーを `Panic` に移すと、地点の数が動く。
fn unwind_point_count(program: &eml_lir::Trusted) -> usize {
    program
        .unwinds()
        .iter()
        .map(|unwinds| unwinds.points.len())
        .sum()
}

#[test]
fn unwind_points() {
    let scripts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/ui/run/scripts");
    let mut lines = Vec::new();
    for name in PROGRAMS {
        let text = std::fs::read_to_string(bench_dir().join(format!("{name}.em"))).unwrap();
        lines.push(format!("{name}: {}", unwind_point_count(&lir(&text))));
    }
    for name in ["wc", "grep", "logstat", "csv2jsonl", "deploy"] {
        let text = std::fs::read_to_string(scripts.join(name).join("main.em")).unwrap();
        lines.push(format!(
            "scripts/{name}: {}",
            unwind_point_count(&lir(with_modules(&text, &[])))
        ));
    }
    insta::assert_snapshot!(lines.join("\n"), @"
    apply_float: 11
    apply_int: 13
    atomic: 6
    byte_loop: 7
    bytes_loop: 7
    char_loop: 8
    empty: 0
    ep_float: 15
    fannkuch_by_hand: 39
    fannkuch_var: 83
    fib: 7
    fold_state: 4
    iter_generate: 5
    iter_pipeline: 11
    iter_pipeline_by_hand: 11
    list: 9
    loop: 4
    mandelbrot: 29
    nbody: 93
    orders: 13
    orders_by_hand: 13
    par_flat: 11
    par_map: 182
    par_map_unboxed: 182
    par_reduce: 60
    par_tabulate_float: 113
    par_tabulate_int: 118
    par_tree: 35
    pfib: 21
    pfib_coarse: 21
    pfib_cos: 12
    push_fold: 4
    push_fold_by_hand: 4
    rbtree: 15
    records: 9
    records_shared: 9
    records_wide: 13
    sieve_by_hand: 14
    sieve_var: 36
    spectral_norm: 73
    state: 4
    state_loop: 4
    state_loop_by_hand: 4
    state_nested: 5
    std_list: 13
    std_map: 29
    sum_loop: 4
    tree: 18
    tree_by_hand: 18
    tree_map: 20
    uf: 75
    uf_one_cell: 65
    uf_poly: 75
    uf_var: 71
    upsert: 31
    upsert_by_hand: 31
    vec_mut: 39
    vec_swap: 50
    words_loop: 11
    scripts/wc: 56
    scripts/grep: 61
    scripts/logstat: 125
    scripts/csv2jsonl: 174
    scripts/deploy: 139
    ");
}

/// `$owned`の写しの名前。写しは借用パラメータを持つ関数の値参照と末尾呼びのために作られる
/// (docs/spec/lir.mdの「関数の ABI」)。
fn owned_names(program: &eml_lir::Program) -> Vec<&str> {
    let mut names: Vec<&str> = program
        .functions
        .iter()
        .map(|function| function.name.as_str())
        .filter(|name| name.ends_with("$owned"))
        .collect();
    names.sort_unstable();
    names
}

/// `$owned`の写しの一覧。写しはプログラムのコードを増やすので、一覧がその増え方の尺度になる。
#[test]
fn owned_variants() {
    let scripts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/ui/run/scripts");
    let mut lines = Vec::new();
    let mut total = 0;
    let mut push = |name: String, program: &eml_lir::Program| {
        let names = owned_names(program);
        total += names.len();
        let listed: String = names.iter().map(|owned| format!(" {owned}")).collect();
        lines.push(format!("{name}:{listed}"));
    };
    for name in PROGRAMS {
        let text = std::fs::read_to_string(bench_dir().join(format!("{name}.em"))).unwrap();
        push(name.to_string(), &lir(&text));
    }
    for name in ["wc", "grep", "logstat", "csv2jsonl", "deploy"] {
        let text = std::fs::read_to_string(scripts.join(name).join("main.em")).unwrap();
        push(format!("scripts/{name}"), &lir(with_modules(&text, &[])));
    }
    lines.push(format!("total: {total}"));
    insta::assert_snapshot!(lines.join("\n"), @"
    apply_float:
    apply_int:
    atomic:
    byte_loop:
    bytes_loop:
    char_loop:
    empty:
    ep_float:
    fannkuch_by_hand:
    fannkuch_var:
    fib:
    fold_state:
    iter_generate:
    iter_pipeline:
    iter_pipeline_by_hand:
    list:
    loop:
    mandelbrot:
    nbody:
    orders:
    orders_by_hand:
    par_flat:
    par_map:
    par_map_unboxed:
    par_reduce:
    par_tabulate_float:
    par_tabulate_int:
    par_tree:
    pfib:
    pfib_coarse:
    pfib_cos:
    push_fold:
    push_fold_by_hand:
    rbtree:
    records:
    records_shared:
    records_wide:
    sieve_by_hand:
    sieve_var:
    spectral_norm:
    state:
    state_loop:
    state_loop_by_hand:
    state_nested:
    std_list:
    std_map:
    sum_loop:
    tree:
    tree_by_hand:
    tree_map:
    uf:
    uf_one_cell:
    uf_poly:
    uf_var:
    upsert:
    upsert_by_hand:
    vec_mut:
    vec_swap:
    words_loop:
    scripts/wc:
    scripts/grep:
    scripts/logstat:
    scripts/csv2jsonl: convert$handle0$yield@#c81e0c50e090d076bad92b61ce29c12e$owned convert$handle0$yield@#d0303c006a32e94aa7a5e6a665293645$owned rows$let$after_quote{H=convert$handle0$return@{} via convert{1=main$lambda0/1}}$h0$owned rows$let$after_quote{H=convert$handle0$return@{} via convert{1=main$lambda0/1}}$owned rows$let$field{H=convert$handle0$return@{} via convert{1=main$lambda0/1}}$h0$owned rows$let$field{H=convert$handle0$return@{} via convert{1=main$lambda0/1}}$hj13$owned rows$let$field{H=convert$handle0$return@{} via convert{1=main$lambda0/1}}$owned rows$let$in_quotes{H=convert$handle0$return@{} via convert{1=main$lambda0/1}}$owned rows$let$row_start{H=convert$handle0$return@{} via convert{1=main$lambda0/1}}$owned
    scripts/deploy:
    total: 9
    ");
}

/// 呼び出しの規約と構造体の表現の引き換え (docs/implementation/benchmarks.md の「呼び出しの規約の引き換え」と「構造体の表現の引き換え」)。特殊化されない `List.map` が呼ぶ関数の値は結果が一様なので、
/// 受けた `Float` をそのまま返すラムダの変種が、要素ごとに結果の `Float` の箱を1つ作る。組を入れ替える関数の値を渡すと、ラムダが要素の組を箱から
/// 取り出して入れ替え、新しい箱に入れて返す。その回数を固定して記録する。特殊化される組の入れ替えと、RC の葉を3つ持つ組を展開しない関数に通す形も
/// 固定する。
#[test]
fn trade_offs() {
    insta::assert_debug_snapshot!(
        ui_stats("functions/unspecialized_map_passes_floats.em", "49.5\n"),
        @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 4,
        rc_increments: 0,
        rc_decrements: 21,
        boxes: 20,
        unboxes: 20,
        allocations: 22,
        reuses: 20,
        peak_objects: 21,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    "
    );
    insta::assert_debug_snapshot!(
        ui_stats("records/swap_map_unspecialized.em", "192.5\n"),
        @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 5,
        rc_increments: 0,
        rc_decrements: 41,
        boxes: 50,
        unboxes: 50,
        allocations: 42,
        reuses: 50,
        peak_objects: 31,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    "
    );
    let specialized = ui_stats("records/swap_map_specialized.em", "192.5\n");
    assert_eq!(
        (specialized.allocations, specialized.reuses),
        SWAP_MAP_BEFORE_STRUCTS,
        "{specialized:?}"
    );
    insta::assert_debug_snapshot!(specialized, @"
    RunStats {
        evidence_steps: 0,
        yields: 0,
        yield_frames: 0,
        unwound_frames: 0,
        string_bytes_copied: 5,
        rc_increments: 0,
        rc_decrements: 31,
        boxes: 30,
        unboxes: 30,
        allocations: 32,
        reuses: 50,
        peak_objects: 31,
        tasks: 0,
        parks: 0,
        dropped_failures: 0,
        cancels: 0,
        timers: 0,
        shared_objects: 0,
        promotions: 0,
        channel_ops: 0,
        channel_waits: 0,
        channels_swept: 0,
        completions: 0,
    }
    ");
    insta::assert_debug_snapshot!(
        ui_stats(
            "records/three_rc_leaves_through_a_call.em",
            "123459\n9,12,345\n"
        )
        .rc_increments,
        @"3"
    );
}

/// 構造体の確かめ (docs/implementation/benchmarks.md の「回数のテスト」)。nbody を1回
/// 進めるごとの確保は、配列に書く `Vec3` の箱の 25 (速度に 20、位置に 5) である。計算の途中の `Vec3` と、状態を渡す形の
/// 複製が返す `(MutArray, MutArray)` の組は確保しない。
#[test]
fn nbody_allocates_25_per_step() {
    let one = stats_with_args("nbody", &["1"], "-0.169075164\n-0.169074954\n");
    let thousand = stats_with_args("nbody", &["1000"], "-0.169075164\n-0.169087605\n");
    let two_thousand = stats_with_args("nbody", &["2000"], "-0.169075164\n-0.169071607\n");
    assert_eq!(
        thousand.allocations - one.allocations,
        999 * 25,
        "{one:?}\n{thousand:?}"
    );
    assert_eq!(
        two_thousand.allocations - thousand.allocations,
        1000 * 25,
        "{thousand:?}\n{two_thousand:?}"
    );
}

/// mandelbrot の `Complex` は構造体なので、格子点ごとの確保も、まわすたびの reuse もない。確保は
/// 格子の大きさによらない定数だけである。
#[test]
fn mandelbrot_does_not_allocate_complex() {
    let small = stats_with_args("mandelbrot", &["64"], "1626\n");
    let large = stats_with_args("mandelbrot", &["128"], "6518\n");
    assert_eq!(large.reuses, 0, "{large:?}");
    assert_eq!(small.reuses, 0, "{small:?}");
    assert_eq!(small.allocations, large.allocations, "{small:?}\n{large:?}");
}

/// `UnboxedArray Float` の要素は生の語なので、大きさによらず要素の箱を作らない
/// (docs/implementation/benchmarks.md の「配列の `Float` の要素の箱」)。
#[test]
fn spectral_norm_does_not_box_elements() {
    let small = stats_with_args("spectral_norm", &["20"], "1.273839841\n");
    let large = stats_with_args("spectral_norm", &["40"], "1.274167288\n");
    assert!(small.boxes <= 1, "{small:?}");
    assert_eq!(small.boxes, large.boxes, "{small:?}\n{large:?}");
    assert_eq!(small.allocations, large.allocations, "{small:?}\n{large:?}");
}

/// 組の要素を入れ替える特殊化された `map` (`records/swap_map_specialized.em`) の、構造体の表現の前
/// の `allocations` と `reuses`。葉の単位の覗き穴と reuse で、構造体の後も同じ数になる
/// (docs/implementation/benchmarks.md の「構造体の表現の引き換え」)。
const SWAP_MAP_BEFORE_STRUCTS: (u64, u64) = (32, 50);

/// 基準のプログラムを、どれも両方のモードで、出どころの表を求めて読み込む。debugビルドの読み込みは、表を作るときに
/// 関数ごとにコードをもう一度コンパイルして比べるので、それが通ることを確かめる。プログラムごとに、行の数、点の数
/// (値の違う点)、コードのバイト数、文と終端の数、関数のスコープの表の大きさの最大と和、符号にした表のバイト数と
/// そのプログラムの関数のコードに対する比と、補助の関数も含めて読み込みが出すコード全体に対する比を書き、最後に
/// それぞれの最大を書く。コード全体に対する比はどれも0.6以下である
/// (docs/implementation/testing.mdの「ネイティブのコードの検証」)。
#[test]
#[ignore = "a sweep over every bench program in both modes; run by hand in the dev profile (docs/implementation/testing.mdの「ネイティブのコードの検証」)"]
fn origins_do_not_change_the_code() {
    // 比べるのはdebugビルドの読み込みだけなので、releaseで流しても何も確かめない
    if !cfg!(debug_assertions) {
        panic!("the code check runs only in debug builds");
    }
    let mut maxima = [0usize; 6];
    let mut largest_ratio = 0f64;
    let mut largest_ratio_all = 0f64;
    for name in PROGRAMS {
        let path = bench_dir().join(format!("{name}.em"));
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let program = lir(text.as_str());
        let statements: usize = program
            .functions
            .iter()
            .flat_map(|function| &function.blocks)
            .map(|block| block.stmts.len() + 1)
            .sum();
        let largest_scopes = program
            .functions
            .iter()
            .map(|function| function.scopes.len())
            .max()
            .unwrap_or(0);
        let scopes: usize = program
            .functions
            .iter()
            .map(|function| function.scopes.len())
            .sum();
        for mode in [CompileMode::Release, CompileMode::Debug] {
            let config = RunConfig::new(Clock::virtual_time())
                .with_mode(mode)
                .with_origins(true);
            let mut machine = eml_jit::NativeMachine::new(&config, capture().into_ref());
            machine
                .load(&program, &link(&program))
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            let origins = &machine.origins()[0];
            let mut rows = 0;
            let mut points = 0;
            for function in origins.functions() {
                let mut seen = std::collections::HashSet::new();
                for (_, point) in function.rows() {
                    rows += 1;
                    let frames: Vec<_> = point
                        .frames()
                        .map(|frame| {
                            (
                                std::ptr::from_ref(frame.source),
                                frame.at.map(|at| (at.path, at.line, at.column)),
                            )
                        })
                        .collect();
                    seen.insert((point.role as u8, frames));
                }
                points += seen.len();
            }
            let code: usize = machine
                .symbols()
                .iter()
                .filter(|symbol| origins.function(&symbol.name).is_some())
                .map(|symbol| symbol.size as usize)
                .sum();
            let encoded = origins.encode();
            assert!(
                eml_native::Origins::decode(&encoded).is_ok(),
                "{name}: the encoding reads back"
            );
            let all: usize = machine
                .symbols()
                .iter()
                .map(|symbol| symbol.size as usize)
                .sum();
            let ratio = encoded.len() as f64 / code as f64;
            let ratio_all = encoded.len() as f64 / all as f64;
            let figures = [rows, points, code, statements, largest_scopes, scopes];
            println!(
                "{name} mode={mode:?}: rows {rows}, points {points}, code bytes {code}, statements {statements}, largest scope table {largest_scopes}, scope tables {scopes}, table bytes {}, table/code {ratio:.3}, all code bytes {all}, table/all code {ratio_all:.3}",
                encoded.len()
            );
            for (max, figure) in maxima.iter_mut().zip(figures) {
                *max = (*max).max(figure);
            }
            largest_ratio = largest_ratio.max(ratio);
            largest_ratio_all = largest_ratio_all.max(ratio_all);
            machine.close();
        }
    }
    let [rows, points, code, statements, largest_scopes, scopes] = maxima;
    println!(
        "max: rows {rows}, points {points}, code bytes {code}, statements {statements}, largest scope table {largest_scopes}, scope tables {scopes}, table/code {largest_ratio:.3}, table/all code {largest_ratio_all:.3}"
    );
    // 上限は、読み込みが出すコード全体に対して置く。表は自分の中に文字列の表を持つので、小さいプログラムでは
    // プログラムの関数のコードだけに対する比が上限を超えうる (docs/implementation/testing.mdの「ネイティブのコードの検証」)
    assert!(
        largest_ratio_all <= 0.6,
        "table/all code {largest_ratio_all:.3}"
    );
}
