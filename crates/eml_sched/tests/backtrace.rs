//! 誤りのバックトレースの表示 (docs/spec/native.mdの「バックトレース」)。
use eml_sched::error::{
    Backtrace, RunFault, RuntimeError, Slot, SourceLocation, Trace, TraceLine, Trail,
};

fn at(line: u32, column: u32) -> Option<SourceLocation> {
    Some(SourceLocation {
        path: "main.em".to_string(),
        line,
        column,
    })
}

fn frame(name: &str, at: Option<SourceLocation>, user: bool, times: u32) -> TraceLine {
    TraceLine::Frame {
        name: name.to_string(),
        at,
        user,
        times,
    }
}

fn fault(trace: Option<Trail>) -> RuntimeError {
    RuntimeError::Fault {
        fault: RunFault::Panicked("boom".to_string()),
        function: "go".to_string(),
        at: at(6, 36),
        trace: trace.map(Box::new),
    }
}

/// 同じ名前と位置の行は回数を足して1行になり、最初でない最も内側の利用者のフレームに印が付く。
#[test]
fn the_backtrace_folds_repeats_and_marks_the_nearest_user_frame() {
    let lines = [
        frame("std.Char.to_byte", at(13, 51), false, 1),
        frame("go", at(6, 36), true, 1),
        frame("go", at(6, 63), true, 3),
        frame("go", at(6, 63), true, 2),
        frame("main", at(14, 18), true, 1),
    ];
    let trace = Backtrace::new(lines).unwrap();
    assert_eq!(
        trace.to_string(),
        "  at std.Char.to_byte (main.em:13:51)\n  at go (main.em:6:36)  <- nearest user frame\n  at go (main.em:6:63) (5 times)\n  at main (main.em:14:18)"
    );
}

/// 最初の行が利用者のフレームなら、印を付けない。位置のないフレームは名前だけを書く。
#[test]
fn the_marker_is_omitted_when_the_first_frame_is_user() {
    let trace = Backtrace::new([
        frame("go", at(6, 36), true, 1),
        frame("main", None, true, 1),
    ])
    .unwrap();
    assert_eq!(trace.to_string(), "  at go (main.em:6:36)\n  at main");
}

/// 省いたフレームは`...`の1行になり、続く印は1行に、先頭の印は消える。フレームのない行の列は`None`である。
#[test]
fn a_gap_prints_three_dots() {
    let trace = Backtrace::new([
        TraceLine::Gap,
        frame("go", at(6, 36), false, 1),
        TraceLine::Gap,
        TraceLine::Gap,
        frame("main", at(14, 18), true, 1),
    ])
    .unwrap();
    assert_eq!(
        trace.to_string(),
        "  at go (main.em:6:36)\n  ...\n  at main (main.em:14:18)  <- nearest user frame"
    );
    assert_eq!(Backtrace::new([TraceLine::Gap]), None);
    assert_eq!(Backtrace::new([]), None);
}

/// 解いていない記録は、`backtrace`に出ない。印だけの記録は置かない。
#[test]
fn a_recorded_trace_is_not_shown() {
    let raw = Trace::closed(vec![Slot { ra: 0x40, times: 1 }, Slot::MARK]).unwrap();
    assert_eq!(fault(Some(Trail::Raw(raw))).backtrace(), None);
    assert_eq!(Trace::closed(vec![Slot::MARK]), None);
    assert_eq!(Trace::closed(Vec::new()), None);
}

/// 誤りの文は、バックトレースを持っても変わらない。
#[test]
fn the_error_text_has_no_backtrace() {
    let lines = Backtrace::new([frame("go", at(6, 36), true, 1)]).unwrap();
    let with = fault(Some(Trail::Lines(lines.clone())));
    assert_eq!(with.to_string(), fault(None).to_string());
    assert_eq!(with.to_string(), "panicked: boom\n  at main.em:6:36");
    assert_eq!(with.backtrace(), Some(&lines));
}
