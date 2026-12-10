use eml_cli::prof::{FoldedOptions, folded};
use eml_native::{Callee, Role};
use eml_prof::record::Record;

use super::report::{
    IDLE, ROOT, RUN, RUNTIME, Stream, at, fib_sample, main_enters, mixed, program, ret, sample,
    stream,
};

fn text(stream: &Stream, options: FoldedOptions) -> String {
    folded(&stream.read(), &options)
}

/// 根から葉の順に`;`でつなぎ、重みは刻みの数である。同じスタックの行は1つにまとまる。ランタイムのエントリは葉で、
/// 採取のない時間は1つの行になるので、行の重みは足すと`RUN`の時間になる。
#[test]
fn stacks_are_root_first_with_their_weights() {
    let mut stream = stream();
    stream
        .start(7, 0, 0, RUN)
        .sample(fib_sample(8, 0))
        .sample(fib_sample(10, 0))
        .same(11, 0)
        .sample(sample(
            12,
            0,
            RUNTIME,
            &[main_enters("eml_x_Println"), ROOT],
        ))
        .beat(15);
    insta::assert_snapshot!(text(&stream, FoldedOptions::default()), @"
    [unsampled] 3
    entry$main;main;eml_x_Println [Row] 1
    entry$main;main;fib;fib 4
    ");
}

/// `--lines`は、フレームの名前に`:行`を足す。`--split`は、フレームのある記号を足す。
#[test]
fn lines_are_added_with_the_flag() {
    let mut stream = stream();
    stream
        .start(0, 0, 0, RUN)
        .sample(fib_sample(1, 0))
        .end(1, 0);
    insta::assert_snapshot!(
        text(&stream, FoldedOptions { lines: true, ..FoldedOptions::default() }),
        @"entry$main;main:12;fib:6;fib:6 1"
    );
    insta::assert_snapshot!(
        text(&stream, FoldedOptions { split: true, ..FoldedOptions::default() }),
        @"entry$main (f:entry$main);main (f:entry$main);fib (f:fib);fib (f:fib) 1"
    );
}

/// `--user`は、標準ライブラリと生成したフレームを落とす。標準ライブラリの関数の時間は、それを呼んだ利用者の関数の
/// 行になり、利用者のフレームのない採取は`[no user frame]`の行になる。
#[test]
fn the_user_view_drops_std_frames() {
    let std = at("Std.List.length", |point| point.role == Role::Code);
    let calls_length = ret("entry$main", |point| {
        point.role == Role::Call && super::report::innermost_is(point, "Std.List.length")
    });
    let mut stream = stream();
    stream
        .start(0, 0, 0, RUN)
        .sample(fib_sample(1, 0))
        .sample(sample(3, 0, std, &[calls_length, ROOT]))
        .state(3, 0, IDLE)
        .end(3, 0);
    let user = FoldedOptions {
        user: true,
        ..FoldedOptions::default()
    };
    insta::assert_snapshot!(text(&stream, user), @"
    main 2
    main;fib;fib 1
    ");
    let all = text(&stream, FoldedOptions::default());
    assert!(all.contains("Std.List.length.go 2\n"), "{all}");
}

/// `--user`は、最も内側のフレームを落とすとき、その呼び出し点の葉も落とす。最も内側が利用者のフレームなら、
/// 葉は残る。
#[test]
fn the_user_view_keeps_a_leaf_only_with_its_frame() {
    // 標準ライブラリの関数の呼び出し点で、ランタイムのエントリを呼ぶもの
    let program = program();
    let (address, range, symbol) = program
        .symbols
        .iter()
        .find_map(|symbol| {
            let function = program.origins.function(&symbol.name)?;
            if !function.root().std {
                return None;
            }
            let (range, point) = function
                .rows()
                .find(|(_, point)| matches!(point.callee, Some(Callee::Entry(_))))?;
            let Some(Callee::Entry(entry)) = point.callee else {
                return None;
            };
            Some((symbol.address, range, entry.to_string()))
        })
        .expect("a std function enters the runtime");
    let std_enters = address + u64::from(range.end);
    let calls_length = ret("entry$main", |point| {
        point.role == Role::Call && super::report::innermost_is(point, "Std.List.length")
    });
    assert_ne!(symbol, "eml_x_Println");
    let mut stream = stream();
    stream
        .start(0, 0, 0, RUN)
        // 利用者の関数が呼んだ標準ライブラリの関数がエントリを呼ぶ
        .sample(sample(1, 0, RUNTIME, &[std_enters, calls_length, ROOT]))
        .sample(sample(2, 0, RUNTIME, &[main_enters("eml_x_Println"), ROOT]))
        // 利用者のフレームが1つもない
        .sample(sample(3, 0, RUNTIME, &[std_enters, ROOT]));
    let user = text(
        &stream,
        FoldedOptions {
            user: true,
            ..FoldedOptions::default()
        },
    );
    insta::assert_snapshot!(user, @"
    [no user frame] 1
    main 1
    main;eml_x_Println [Row] 1
    ");
}

/// 根に着かなかった採取、信じられない採取、workerの採取、`lost`の増えた間は、1つのフレームだけの行になり、
/// 行の重みは足すと`RUN`の時間になる。
#[test]
fn the_specials_are_one_frame_lines_that_sum_to_the_run_time() {
    let recorded = mixed().read();
    let run = eml_cli::prof::account(&recorded).run();
    let folded = folded(&recorded, &FoldedOptions::default());
    insta::assert_snapshot!(folded, @"
    [broken] 1
    [lost] 2
    [unsampled] 7
    [untrusted] 3
    [worker] 2
    entry$main;main 6
    entry$main;main;Std.List.length;Std.List.length.go 2
    entry$main;main;eml_x_Println [Row] 2
    entry$main;main;fib;fib 1
    ");
    let total: u64 = folded
        .lines()
        .map(|line| line.rsplit(' ').next().unwrap().parse::<u64>().unwrap())
        .sum();
    assert_eq!(total, run);
}

/// 名前の中の`;`と改行は、行の区切りとぶつからないよう`,`にする。名前はLoadの記録の中にしかないので、記録の中の
/// 同じ長さの名前を書き換えて作る。
#[test]
fn separators_in_a_name_are_replaced() {
    let payload = program().encode().unwrap();
    let mut stream = Stream::new();
    for (name, expected) in [(&b"f;b"[..], "f,b"), (&b"f\nb"[..], "f,b")] {
        let mut payload = payload.clone();
        let mut count = 0;
        for at in 0..payload.len().saturating_sub(2) {
            if &payload[at..at + 3] == b"fib" {
                payload[at..at + 3].copy_from_slice(name);
                count += 1;
            }
        }
        assert!(count > 0);
        stream = Stream::new();
        stream
            .push(Record::Load(&payload))
            .start(0, 0, 0, RUN)
            .sample(fib_sample(1, 0));
        let text = text(&stream, FoldedOptions::default());
        assert_eq!(text, format!("entry$main;main;{expected};{expected} 1\n"));
    }
    drop(stream);
}

/// 上限を超えるスタックは、根の側と最も内側の側を残し、間を`[...]`にする。上限を超えない。
#[test]
fn a_deep_stack_keeps_its_root_and_its_innermost_frames() {
    let mut deep = fib_sample(1, 0);
    deep.slots[0].count = 10;
    let mut stream = stream();
    stream.start(0, 0, 0, RUN).sample(deep);
    let capped = |max_depth| {
        text(
            &stream,
            FoldedOptions {
                max_depth,
                ..FoldedOptions::default()
            },
        )
    };
    assert_eq!(
        capped(100),
        "entry$main;main;fib;fib;fib;fib;fib;fib;fib;fib;fib;fib;fib 1\n"
    );
    assert_eq!(capped(7), "entry$main;main;fib;[...];fib;fib;fib 1\n");
    // 上限のフレームの数は`[...]`も含めて上限に収まる
    for max_depth in 1..=14 {
        let frames = capped(max_depth)
            .split(' ')
            .next()
            .unwrap()
            .split(';')
            .count();
        assert!(frames <= max_depth, "{max_depth}: {frames}");
    }
}

/// 読み手が先に閉じても、`eml prof folded`は静かに成功で終わる。出力はパイプの容量より大きい。
#[cfg(unix)]
#[test]
fn a_closed_stdout_ends_quietly() {
    use std::io::Read;
    use std::process::{Command, Stdio};

    let mut stream = stream();
    stream.start(0, 0, 0, RUN);
    for depth in 1..=400u32 {
        let mut deep = fib_sample(u64::from(depth), 0);
        deep.slots[0].count = depth;
        stream.sample(deep);
    }
    let dir = crate::common::temp_project("folded-pipe", &[]);
    let file = dir.join("deep.prof");
    std::fs::write(&file, &stream.0).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_eml"))
        .args(["prof", "folded"])
        .arg(&file)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut first = [0u8; 1];
    child.stdout.take().unwrap().read_exact(&mut first).unwrap();
    // 読み手を閉じる (上の`take`の値はここで捨てられた)
    let output = child.wait_with_output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{stderr}");
    assert!(stderr.is_empty(), "{stderr}");
}
