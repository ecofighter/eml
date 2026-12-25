//! `exit`と`panic`の行が始める中断と、その地点の後始末 (docs/spec/native.md の「巻き戻しの地点」)。JITしたコードに
//! エントリのstubを通して入るので、Miriでは流さない。
#![cfg(not(miri))]
use eml_io::Clock;
use eml_lir::{Rhs, StmtKind};
use eml_runtime::CompileMode;
use eml_runtime::{RunConfig, Seat};
use eml_test_support::{capture, execute};

use crate::common::c::{calls, dtors, freed_where_made, linked, rs_frees};
use crate::common::native::{agree, native, program};

#[test]
fn exit_in_the_entry_gives_its_code() {
    let text = "\
entry entry$main
fn entry$main() -> unit {
  let z.0: unit = extern std.Prelude.exit(3)
  return z.0
}
";
    agree(text);
    assert_eq!(native(text), (String::new(), Ok(Some(3))));
}

#[test]
fn exit_drops_what_the_frame_owns() {
    // `s.1`は`exit`をまたいで持つ文字列で、地点の後始末が手放す。漏れればcensusが誤りにする
    let text = "\
entry entry$main
fn entry$main() -> unit {
  let s.0: obj = extern \"core.Prelude.Show Int.show\"(5)
  let t.1: obj = extern \"core.Prelude.Show Int.show\"(6)
  let u.2: unit = extern std.Prelude.println(s.0)
  let z.3: unit = extern std.Prelude.exit(4)
  let v.4: unit = extern std.Prelude.println(t.1)
  return v.4
}
";
    agree(text);
    assert_eq!(native(text), ("5\n".to_string(), Ok(Some(4))));
}

/// `program`の関数`name`の、ただ1つの直接の呼び出しの巻き戻しの地点で、その鎖が手放す参照とtoken。
fn call_point(
    program: &eml_lir::Trusted,
    name: &str,
) -> (Vec<(eml_lir::VarId, u32)>, Vec<eml_lir::VarId>) {
    let index = program
        .functions
        .iter()
        .position(|function| function.name == name)
        .unwrap_or_else(|| panic!("no function `{name}`"));
    let function = &program.functions[index];
    let unwinds = &program.unwinds()[index];
    let calls: Vec<_> = unwinds
        .points
        .iter()
        .filter(|point| {
            matches!(
                function.blocks[point.block.0 as usize].stmts[point.stmt].kind,
                StmtKind::Let {
                    rhs: Rhs::Call(_),
                    ..
                }
            )
        })
        .collect();
    let [point] = calls[..] else {
        panic!("`{name}` has {} call points", calls.len())
    };
    unwinds.released(point)
}

#[test]
fn exit_unwinds_two_frames_holding_owned_values_and_a_token() {
    // `g`の`exit`は`f`と`main`の地点の後始末を通る。`f`は`call g`をまたいで文字列2つと生きたtokenを持ち、`main`は
    // `call f`をまたいで文字列を持つ。後始末が参照かtokenの箱を残せば、censusが漏れを見つける
    let text = "\
layout P { P(obj, int) }
entry entry$main
fn g() -> unit {
  let z.0: unit = extern std.Prelude.exit(3)
  return z.0
}
fn f(x.0: obj) -> obj {
  unpack x.0 P #0(s.1: obj, n.2: int)
  let t.3: obj = extern \"core.Prelude.Show Int.show\"(n.2)
  let r.4: token = release x.0 P #0(s.1, _)
  let u.5: unit = call g()
  decref s.1
  let d.6: obj = con P #0(t.3, n.2) reuse r.4 in place
  return d.6
}
fn entry$main() -> unit {
  let a.0: obj = extern \"core.Prelude.Show Int.show\"(1)
  let p.1: obj = con P #0(a.0, 2)
  let k.2: obj = extern \"core.Prelude.Show Int.show\"(7)
  dup k.2
  let u.3: unit = extern std.Prelude.println(k.2)
  let q.4: obj = call f(p.1)
  decref q.4
  decref k.2
  return u.3
}
";
    let program = program(text);
    let (owned, tokens) = call_point(&program, "f");
    assert!(
        !owned.is_empty() && !tokens.is_empty(),
        "{owned:?} {tokens:?}"
    );
    let (owned, _) = call_point(&program, "entry$main");
    assert!(!owned.is_empty(), "{owned:?}");
    agree(text);
    assert_eq!(native(text), ("7\n".to_string(), Ok(Some(3))));
}

#[test]
fn exit_inside_an_over_application_releases_the_last_argument() {
    // `f`は引数を1つ取るので、`apply &f(a.0, s.1)`は`eml$apply$2`へ行く。その`n < m`の腕は`f`を`a.0`に適用し、
    // `exit`が始めた中断を見る。その冷たいブロックは最後の引数`s.1`を1回手放す。文字列が漏れればcensusが誤りにする。
    // 最後の引数を文字列にするのは、小さな整数の箱は即値で、censusに見えないからである
    let text = "\
entry entry$main
fn f(x.0: tobj) -> tobj {
  let z.1: unit = extern std.Prelude.exit(3)
  return x.0
}
fn entry$main() -> unit {
  let a.0: tobj = box 1
  let s.1: obj = extern \"core.Prelude.Show Int.show\"(2)
  let r.2: tobj = apply &f(a.0, s.1)
  decref r.2
  return ()
}
";
    agree(text);
    assert_eq!(native(text), (String::new(), Ok(Some(3))));
}

/// 作ったスレッドと手放したスレッドを比べるCのハンドルと、それを作る関数。
const MARKED_HANDLE: &str = "\
extern \"C\" data Handle drop \"rs_handle_free_marked\"
extern \"C\" symbol \"rs_handle_new_marked\" handle_new : Int -> Int -> <IO, Panic> Handle
extern \"C\" symbol \"rs_handle_get\" handle_get : Handle -> <IO> (Int, Handle)
";

/// emlのソース`source`を`config`で1回流し、誤りの文を返す。Cの関数は`common::c`のものでつなぐ。
fn failing(source: &str, config: &RunConfig) -> String {
    let program = eml_test_support::lir(source);
    let linked = linked(&program, &calls(), &dtors());
    let result = execute(&program, &linked, config, capture().into_ref());
    result.map(|_| ()).expect_err("the run fails").to_string()
}

/// `make`の中の`panic`は、ハンドルを持つ`main`のフレームの上で上がり、捕まえるハンドラがない。
fn holding_handle(tag: i64) -> String {
    format!(
        "{MARKED_HANDLE}
boom : Int -> <Panic> Int
boom n = if n > 0 then panic \"boom\" else n

make : Int -> <IO, Panic> Int
make n =
  let s = show n
  let m = boom n
  println s
  m

main : Unit -> <IO, Panic> Unit
main () =
  let h = handle_new {tag} 7
  let n = make 1
  let (v, h) = handle_get h
  drop h
  println (show (v + n))
"
    )
}

/// 捕まえるハンドラのない`Panic`は、`main`の底まで巻き戻る。間のフレームは、誤りを記録する前に、失敗した
/// workerの上で持つ値を手放す。分かれた席では`main`の項はworker 0のスレッドで動き、ヒープを落とすのは呼ぶ
/// スレッドなので、dtorがハンドルを作ったスレッドで走ったことで、フレームが手放したことが分かる。誤りの文と位置は
/// 上げた所のものである (docs/spec/native.mdの「実行の始めと終わり」)。
#[test]
fn an_uncaught_panic_releases_the_frames() {
    let mut config = RunConfig::new(Clock::virtual_time()).with_mode(CompileMode::Debug);
    config.seat = Seat::Separate;
    let error = failing(&holding_handle(100201), &config);
    insta::assert_snapshot!(error, @"
    panicked: boom
      at test.em:6:24
    ");
    assert_eq!(freed_where_made(100201), [true]);
}

/// 何段もの呼び出しの奥で上がった`Panic`も、底で記録する誤りは上げた所の文と位置を持つ。`panic`の行の失敗と
/// 算術の失敗のどちらでも、検査モードと速いモードが同じ誤りで終わる。
#[test]
fn an_uncaught_panic_keeps_its_position() {
    for (body, expected) in [
        ("panic \"deep\"", "panicked: deep\n  at test.em:3:17"),
        ("10 / (n - n)", "division by zero\n  at test.em:3:20"),
    ] {
        let source = format!(
            "\
inner : Int -> <Panic> Int
inner n =
  if n > 0 then {body} else n

middle : Int -> <Panic> Int
middle n = 1 + inner n

main : Unit -> <IO, Panic> Unit
main () =
  println \"before\"
  println (show (middle 3))
"
        );
        for mode in [CompileMode::Debug, CompileMode::Release] {
            let program = eml_test_support::lir(&source);
            let host = capture();
            let out = host.output();
            let config = RunConfig::new(Clock::virtual_time()).with_mode(mode);
            let result = execute(
                &program,
                &eml_test_support::link(&program),
                &config,
                host.into_ref(),
            );
            assert_eq!(out.contents(), "before\n", "{body}, {mode:?}");
            assert_eq!(
                result.map(|_| ()).map_err(|error| error.to_string()),
                Err(expected.to_string()),
                "{body}, {mode:?}"
            );
        }
    }
}

/// panicより上のフレームが持つCのハンドルのdtorは、巻き戻しで1回だけ走る。ヒープを落とすときにもう1度走ることはない。
#[test]
fn an_uncaught_panic_runs_the_destructors_of_its_frames_once() {
    for (mode, tag) in [(CompileMode::Debug, 100202), (CompileMode::Release, 100203)] {
        let config = RunConfig::new(Clock::virtual_time()).with_mode(mode);
        let error = failing(&holding_handle(tag), &config);
        assert!(error.starts_with("panicked: boom"), "{error}");
        assert_eq!(rs_frees(tag), 1, "{mode:?}");
        assert_eq!(freed_where_made(tag).len(), 1, "{mode:?}");
    }
}

/// runを致命的な誤りで終えるテスト。致命的な誤りの道のテストはmodule `fatal`に置く
/// (docs/implementation/testing.mdの「ネイティブのコードの検証」)。
mod fatal {
    use crate::common::native::{agree, native};

    #[test]
    fn an_uncaught_panic_reports_the_message() {
        let text = "\
entry entry$main
fn entry$main() -> unit {
  let m.0: obj = const \"boom\"
  let r.1: unit = extern core.Prelude.panic(m.0) @\"main.em\":3:5
  return r.1
}
";
        agree(text);
        let (out, result) = native(text);
        assert_eq!(out, "");
        insta::assert_snapshot!(result.unwrap_err(), @"
        panicked: boom
          at main.em:3:5
        ");
    }
}
