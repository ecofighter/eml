//! 呼ぶ行の下ろしと、行の失敗の道 (docs/spec/native.md の「externの失敗」、docs/spec/native.md の「巻き戻しの地点」)。
//! JITしたコードにエントリのstubを通して入るので、Miriでは流さない。
#![cfg(not(miri))]
use eml_extern::{Extern, OpRet};
use eml_jit::Arg;
use eml_lir::Repr;
use eml_native::rows::{Atomic, Body, Cell, Elem, Guarded, INLINE, Inline, Lowering, lowering};
use eml_runtime::{Kind, RunFault};

use crate::common::native::{agree, clif, machine, native, options, program};

const MAIN: &str = "entry entry$main\nfn entry$main() -> unit {\n  return ()\n}\n";

fn kind_of(repr: Repr) -> Kind {
    match repr {
        Repr::Float => Kind::F64,
        _ => Kind::I64,
    }
}

/// どの行も家を1つだけ持つ。`INLINE`の49の行はインラインに展開し、`ATOMIC`の3つの行 (`std.Atomic`の`add`、`load`、
/// `store`) はアトミックな命令に下ろし、`GUARDED`の24の行は見張りと速い道に下ろし、`CELL`の3つの行 (`std.Arena`の`get`、
/// `set`、`swap`) はslotの読み書きに下ろし、`Par`はexternの文にならず、ほかの266の行は呼ぶ。`Par`のほかのどの行も、記述子の種類が行の種類と等しいエントリ`eml_x_<Variant>`をちょうど1つ持ち、
/// 生成したコードはそのエントリを通ってだけ行の本体に届く。インラインの行、アトミックな行、セルの行のエントリは、生成した速い
/// コードは呼ばず、ガードした行のエントリは遅い道でだけ呼ぶ (docs/spec/native.mdの「行の下ろし方」)。
#[test]
fn the_rows_are_partitioned() {
    let (mut inline, mut called, mut par, mut atomic, mut guarded, mut cell) = (0, 0, 0, 0, 0, 0);
    let entries: Vec<_> = eml_runtime::entries::<eml_runtime::mode::Fast>().collect();
    for &row in Extern::ALL {
        let symbol = format!("eml_x_{row:?}");
        let found: Vec<_> = entries.iter().filter(|e| e.symbol == symbol).collect();
        match lowering(row) {
            Lowering::Par => {
                assert_eq!(row, Extern::Par);
                assert!(found.is_empty(), "{symbol}");
                par += 1;
                continue;
            }
            Lowering::Inline(_) => inline += 1,
            Lowering::Atomic(_) => atomic += 1,
            Lowering::Called => called += 1,
            Lowering::Guarded(_) => guarded += 1,
            Lowering::Cell(_) => cell += 1,
        }
        assert_eq!(found.len(), 1, "{symbol}");
        let desc = row.row();
        let params: Vec<Kind> = desc.params.iter().map(|&r| kind_of(r)).collect();
        let result = match desc.ret {
            OpRet::Never => None,
            OpRet::Repr(r) => Some(kind_of(r)),
        };
        assert_eq!(
            (found[0].params, found[0].result),
            (&params[..], result),
            "{symbol}"
        );
    }
    assert_eq!(
        (inline, called, par, atomic, guarded, cell),
        (49, 266, 1, 3, 24, 3)
    );
    let rows = entries
        .iter()
        .filter(|e| e.symbol.starts_with("eml_x_") && !e.symbol.starts_with("eml_x_c_"))
        .count();
    assert_eq!(rows, 345);
}

#[test]
fn println_of_a_shown_int() {
    let text = "\
entry entry$main
fn entry$main() -> unit {
  let s.0: obj = extern \"core.Prelude.Show Int.show\"(42)
  let u.1: unit = extern std.Prelude.println(s.0) @\"main.em\":1:1
  let t.2: obj = extern \"core.Prelude.Show Int.show\"(-9223372036854775808)
  let v.3: unit = extern std.Prelude.eprintln(t.2) @\"main.em\":2:1
  let a.4: obj = extern \"core.Prelude.Show Int.show\"(-7)
  let b.5: obj = extern \"core.Prelude.Show Int.show\"(8)
  let c.6: obj = extern core.Prelude.++(a.4, b.5)
  let w.7: unit = extern std.Prelude.println(c.6) @\"main.em\":3:1
  return w.7
}
";
    agree(text);
    let (out, end) = native(text);
    insta::assert_snapshot!(out, @"
    42
    -78
    ");
    insta::assert_debug_snapshot!(end, @"
    Ok(
        None,
    )
    ");
}

#[test]
fn float_show_and_float_mod() {
    let text = "\
entry entry$main
fn entry$main() -> unit {
  let x.0: float = extern \"core.Prelude.Div Float.%\"(7.5, 2.0)
  let s.1: obj = extern \"core.Prelude.Show Float.show\"(x.0)
  let u.2: unit = extern std.Prelude.println(s.1)
  let y.3: float = extern \"core.Prelude.Div Float.%\"(-7.5, 2.0)
  let t.4: obj = extern \"core.Prelude.Show Float.show\"(y.3)
  let v.5: unit = extern std.Prelude.println(t.4)
  let z.6: float = extern \"core.Prelude.Div Float.%\"(1.0, 0.0)
  let r.7: obj = extern \"core.Prelude.Show Float.show\"(z.6)
  let w.8: unit = extern std.Prelude.println(r.7)
  return w.8
}
";
    agree(text);
    let (out, end) = native(text);
    insta::assert_snapshot!(out, @"
    1.5
    -1.5
    nan
    ");
    insta::assert_debug_snapshot!(end, @"
    Ok(
        None,
    )
    ");
}

#[test]
fn string_rows_borrow_their_arguments() {
    // `show`、`==`、`compare`は文字列を借りるので、呼び出しの後も同じ語をまた使える
    let text = "\
layout core.Prelude.Bool { False, True }
layout core.Prelude.Ordering { LT, EQ, GT }
entry entry$main
fn entry$main() -> unit {
  let a.0: obj = extern \"core.Prelude.Show Int.show\"(12)
  let b.1: obj = extern \"core.Prelude.Show Int.show\"(3)
  let q.2: obj = extern \"core.Prelude.Show String.show\"(a.0)
  let u.3: unit = extern std.Prelude.println(q.2)
  let e.4: enum = extern \"core.Prelude.Eq String.==\"(a.0, b.1)
  switch e.4 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
b1:
  let c.5: enum = extern \"core.Prelude.Ord String.compare\"(a.0, b.1)
  switch c.5 core.Prelude.Ordering { #0 -> b3, #1 -> b4, #2 -> b5 }
b2:
  let n.6: obj = extern \"core.Prelude.Show Int.show\"(0)
  let v.7: unit = extern std.Prelude.println(n.6)
  jump b6()
b3:
  let n.8: obj = extern \"core.Prelude.Show Int.show\"(-1)
  let v.9: unit = extern std.Prelude.println(n.8)
  jump b6()
b4:
  let n.10: obj = extern \"core.Prelude.Show Int.show\"(2)
  let v.11: unit = extern std.Prelude.println(n.10)
  jump b6()
b5:
  let n.12: obj = extern \"core.Prelude.Show Int.show\"(1)
  let v.13: unit = extern std.Prelude.println(n.12)
  jump b6()
b6:
  let s.14: obj = extern core.Prelude.++(a.0, b.1)
  let w.15: unit = extern std.Prelude.println(s.14)
  return w.15
}
";
    agree(text);
    let (out, end) = native(text);
    insta::assert_snapshot!(out, @r#"
    "12"
    -1
    123
    "#);
    insta::assert_debug_snapshot!(end, @"
    Ok(
        None,
    )
    ");
}

/// 失敗しうる行と戻らない行を持つ関数。
const SAME: &str = "\
fn f(n.0: int) -> unit {
  let s.1: obj = extern \"core.Prelude.Show Int.show\"(n.0)
  let t.2: obj = extern \"core.Prelude.Show Int.show\"(n.0)
  let u.3: unit = extern std.Prelude.println(s.1) @\"f.em\":1:1
  let z.4: unit = extern std.Prelude.exit(n.0)
  let v.5: unit = extern std.Prelude.println(t.2) @\"f.em\":2:1
  return v.5
}
";

#[test]
fn the_same_function_has_the_same_code_in_two_programs() {
    let alone = format!("{MAIN}{SAME}");
    // ほかの関数は、それぞれ自分の地点と、別のファイルの位置を持つ
    let others: String = (0..10)
        .map(|i| {
            // 行は1から数える
            let line = i + 1;
            format!(
                "fn g{i}(n.0: int) -> unit {{\n  \
                 let s.1: obj = extern \"core.Prelude.Show Int.show\"(n.0)\n  \
                 let u.2: unit = extern std.Prelude.println(s.1) @\"g{i}.em\":{line}:1\n  \
                 return u.2\n}}\n"
            )
        })
        .collect();
    let after = format!("{MAIN}{others}{SAME}");
    assert_eq!(clif(&alone, "f"), clif(&after, "f"));
}

const INTS: [i64; 14] = [
    0,
    1,
    -1,
    2,
    i64::MAX,
    i64::MIN,
    i64::MAX - 1,
    i64::MIN + 1,
    1 << 32,
    -(1 << 32),
    3037000500,
    1 << 31,
    -(1 << 31),
    -3037000500,
];

/// 符号の立った、中身のあるNaN。
const NEGATIVE_NAN: u64 = 0xfff0_0000_0000_1234;

fn floats() -> [f64; 10] {
    [
        0.0,
        -0.0,
        1.5,
        -2.25,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
        f64::from_bits(NEGATIVE_NAN),
        f64::MIN_POSITIVE,
        f64::MAX,
    ]
}

fn repr_text(repr: Repr) -> &'static str {
    match repr {
        Repr::Int => "int",
        Repr::Enum => "enum",
        Repr::Float => "float",
        _ => unreachable!("an inline row takes and gives `int`, `enum` and `float`"),
    }
}

/// `INLINE`のうち、即値と生の数だけを取って返す行とその番号。領域の物体を取る`arenaAfter`は、`std.Arena`のプログラムの
/// テストが流す。
fn word_rows() -> impl Iterator<Item = (usize, Extern)> {
    INLINE
        .iter()
        .map(|&(ext, _)| ext)
        .enumerate()
        .filter(|&(_, ext)| ext != Extern::HeapArenaAfter)
}

/// `word_rows`の行ごとに、その行1つだけを持つ関数`r<i>`を並べたプログラム。行を1回の読み込みにまとめる。
fn one_row_functions() -> String {
    let mut text = MAIN.to_string();
    for (i, ext) in word_rows() {
        let row = ext.row();
        let params: Vec<String> = row
            .params
            .iter()
            .enumerate()
            .map(|(j, &repr)| format!("a.{j}: {}", repr_text(repr)))
            .collect();
        let args: Vec<String> = (0..row.params.len()).map(|j| format!("a.{j}")).collect();
        let OpRet::Repr(ret) = row.ret else {
            panic!("`{ext:?}` returns")
        };
        let n = row.params.len();
        text += &format!(
            "fn r{i}({}) -> {ret} {{\n  let r.{n}: {ret} = extern {}({})\n  return r.{n}\n}}\n",
            params.join(", "),
            eml_lir::syntax::function_name(row.name),
            args.join(", "),
            ret = repr_text(ret),
        );
    }
    text
}

/// 値のビット。`F64`は`to_bits`で比べるので、NaNの中身と`-0.0`も区別する。
fn bits(arg: Arg) -> (bool, u64) {
    match arg {
        Arg::I64(n) => (false, n as u64),
        Arg::F64(x) => (true, x.to_bits()),
    }
}

/// `INLINE`の行の引数の組1つ。
struct Case {
    ext: Extern,
    /// `one_row_functions`の、その行の関数の名前。
    name: String,
    args: Vec<Arg>,
    /// `eml_heap::externs`の答え。
    expected: Result<Arg, RunFault>,
}

/// `Int`と`Float`の行か。1つのテストで全部の組を流すと1秒の条件に近いので、組の数がほぼ半分になるように行を2つに
/// 分ける (docs/implementation/testing.mdの「性能のテスト」)。
fn int_or_float(ext: Extern) -> bool {
    let name = format!("{ext:?}");
    name.starts_with("Int") || name.starts_with("Float")
}

/// runを致命的な誤りで終えるテスト。致命的な誤りの道のテストはmodule `fatal`に置く
/// (docs/implementation/testing.mdの「ネイティブのコードの検証」)。
mod fatal {
    use std::sync::Arc;

    use eml_heap::{Buffering, StdHost};
    use eml_runtime::HostRef;

    use super::Case;
    use crate::common::native::{agree, agree_on, machine, native, options, program};

    #[test]
    fn every_failing_pair_gives_the_eml_heap_fault_text() {
        // `eml_heap::externs`の関数が誤りを返す組では、行は算術の失敗を置いて上げる。関数`r<i>`の行は位置を持たないので、
        // 誤りは関数を名指す
        let mut m = machine();
        m.load(
            &program(&super::one_row_functions()),
            &eml_cabi::Linked::default(),
        )
        .unwrap_or_else(|error| panic!("{error:?}"));
        let mut failed = 0;
        for Case {
            ext,
            name,
            args,
            expected,
        } in super::every_eml_heap_case()
        {
            let Err(fault) = expected else { continue };
            // SAFETY: R-5: `r<i>`は物体を取らないインラインの行を1つ呼ぶだけで、エフェクトを使わない。
            // `Bool`の行には範囲の外の値も渡すが、その行は語を比べるだけで`switch`を持たない
            let got = unsafe { m.call(&name, &args, options()) }.map_err(|error| error.to_string());
            assert_eq!(
                got,
                Err(format!("{fault} in `{name}`")),
                "`{ext:?}` {args:?}"
            );
            failed += 1;
        }
        m.close();
        assert!(failed > 0);
    }

    #[test]
    fn an_overflow_reports_its_position() {
        let text = "\
entry entry$main
fn entry$main() -> unit {
  let n.0: int = extern \"core.Prelude.Num Int.+\"(9223372036854775806, 1) @\"main.em\":2:3
  let m.1: int = extern \"core.Prelude.Num Int.+\"(n.0, 1) @\"main.em\":3:7
  let s.2: obj = extern \"core.Prelude.Show Int.show\"(m.1)
  let u.3: unit = extern std.Prelude.println(s.2)
  return u.3
}
";
        agree(text);
        let (out, result) = native(text);
        assert_eq!(out, "");
        insta::assert_snapshot!(result.unwrap_err(), @"
        integer overflow
          at main.em:3:7
        ");
    }

    #[test]
    fn a_fault_without_a_position_names_the_function() {
        let text = "\
entry entry$main
fn f(a.0: int, b.1: int) -> int {
  let q.2: int = extern \"core.Prelude.Div Int./\"(a.0, b.1)
  return q.2
}
fn entry$main() -> unit {
  let q.0: int = call f(7, 0)
  return ()
}
";
        agree(text);
        let (out, result) = native(text);
        assert_eq!(out, "");
        insta::assert_snapshot!(result.unwrap_err(), @"division by zero in `f`");
    }

    #[test]
    fn an_overflow_drops_what_the_frame_owns() {
        // `s.1`は算術の地点をまたいで持つ文字列で、地点は後始末でそれを手放す。致命的な誤りの後はcensusを流さないので、
        // 確かめるのは誤りだけである
        let text = "\
entry entry$main
fn f(n.0: int) -> int {
  let s.1: obj = extern \"core.Prelude.Show Int.show\"(n.0)
  let m.2: int = extern \"core.Prelude.Num Int.*\"(n.0, n.0) @\"f.em\":4:9
  let u.3: unit = extern std.Prelude.println(s.1)
  return m.2
}
fn entry$main() -> unit {
  let t.0: obj = extern \"core.Prelude.Show Int.show\"(1)
  let m.1: int = call f(4294967296)
  let u.2: unit = extern std.Prelude.println(t.0)
  return u.2
}
";
        let program = program(text);
        let f = &program.unwinds()[0];
        // 掛け算は`f`の入口のブロックの2つ目の文で、その地点は`s.1`を持つ
        let multiply = f
            .points
            .iter()
            .find(|point| point.block == eml_lir::BlockId(0) && point.stmt == 1)
            .unwrap_or_else(|| panic!("no point at the multiply: {f:?}"));
        assert_eq!(
            f.released(multiply).0,
            [(eml_lir::VarId(1), 1)],
            "{multiply:?}"
        );
        agree(text);
        let (out, result) = native(text);
        assert_eq!(out, "");
        insta::assert_snapshot!(result.unwrap_err(), @"
        integer overflow
          at f.em:4:9
        ");
    }

    /// 書けない出力。
    struct Broken;

    impl std::io::Write for Broken {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
    }

    #[test]
    fn a_write_failure_is_fatal_with_its_text() {
        // 行ごとに書くので、`println`の中で書けないことが分かり、その地点の位置を持つ誤りになる
        let host = || {
            HostRef::new(Arc::new(StdHost::new(
                Box::new(Broken),
                Box::new(std::io::sink()),
                std::path::PathBuf::new(),
                Buffering::Line,
            )))
        };
        let result = agree_on(
            "\
entry entry$main
fn entry$main() -> unit {
  let s.0: obj = extern \"core.Prelude.Show Int.show\"(1)
  let t.1: obj = extern \"core.Prelude.Show Int.show\"(2)
  let u.2: unit = extern std.Prelude.println(s.0) @\"main.em\":4:3
  let v.3: unit = extern std.Prelude.println(t.1) @\"main.em\":5:3
  return v.3
}
",
            host,
        );
        insta::assert_snapshot!(result.unwrap_err(), @"
        cannot write the output: broken pipe
          at main.em:4:3
        ");
    }
}

/// 行の家を、`lowering`の表から作らずに手で書いた行で確かめる。`std.Atomic`の`add`、`load`、`store`はアトミックな命令に
/// 下ろし、`new`は呼ぶ。`std.Arena`の`get`はslotの読み書きに下ろし、`ref`は呼ぶ。算術の行と、型を変えずに語を返す移し (`std.Chan`と`std.Async`の`cell`の行を含む) はインラインに展開するが、`FloatMod`は呼ぶ。長さ、バイト、文字、配列の要素を読む行、配列の要素を書く行、添字を確かめる行は見張りと速い道に下ろす。タスクの行も呼び、`Par`はexternの文にならない
/// (docs/spec/native.mdの「行の下ろし方」)。
#[test]
fn inline_and_called_rows_are_supported() {
    let expected = [
        (Extern::IntAdd, Lowering::Inline(Inline::Add)),
        (Extern::ByteMod, Lowering::Inline(Inline::Rem)),
        (Extern::IntNeg, Lowering::Inline(Inline::Neg)),
        (Extern::ChanToCell, Lowering::Inline(Inline::Move)),
        (Extern::FloatAdd, Lowering::Inline(Inline::FAdd)),
        (Extern::FloatMod, Lowering::Called),
        (Extern::AtomicAdd, Lowering::Atomic(Atomic::Add)),
        (Extern::AtomicLoad, Lowering::Atomic(Atomic::Load)),
        (Extern::AtomicStore, Lowering::Atomic(Atomic::Store)),
        (Extern::AtomicNew, Lowering::Called),
        (Extern::HeapNew, Lowering::Called),
        (Extern::HeapGet, Lowering::Cell(Cell::Get)),
        (
            Extern::StrByteLength,
            Lowering::Guarded(Guarded::Length(Body::Text)),
        ),
        (Extern::StrByteAt, Lowering::Guarded(Guarded::Byte)),
        (Extern::StrCharAt, Lowering::Guarded(Guarded::Char)),
        (Extern::CheckIndex, Lowering::Guarded(Guarded::Index)),
        (
            Extern::ArrayGet,
            Lowering::Guarded(Guarded::Get(Elem::Boxed)),
        ),
        (
            Extern::ArraySet,
            Lowering::Guarded(Guarded::Set(Elem::Boxed)),
        ),
        (Extern::IntShow, Lowering::Called),
        (Extern::Println, Lowering::Called),
        (Extern::StreamSource, Lowering::Called),
        (Extern::AsyncStartRaw, Lowering::Called),
        (Extern::Par, Lowering::Par),
    ];
    for (row, lowered) in expected {
        assert_eq!(lowering(row), lowered, "{row:?}");
    }
}

#[test]
fn the_inline_table_is_the_arithmetic_list_and_the_cell_moves() {
    let mut rows: Vec<Extern> = INLINE.iter().map(|&(row, _)| row).collect();
    let mut expected = vec![
        Extern::IntAdd,
        Extern::IntSub,
        Extern::IntMul,
        Extern::IntDiv,
        Extern::ByteDiv,
        Extern::IntMod,
        Extern::ByteMod,
        Extern::IntNeg,
        Extern::IntEq,
        Extern::IntNe,
        Extern::IntLt,
        Extern::IntLe,
        Extern::IntGt,
        Extern::IntGe,
        Extern::CharEq,
        Extern::CharNe,
        Extern::CharLt,
        Extern::CharLe,
        Extern::CharGt,
        Extern::CharGe,
        Extern::ByteEq,
        Extern::ByteNe,
        Extern::ByteLt,
        Extern::ByteLe,
        Extern::ByteGt,
        Extern::ByteGe,
        Extern::IntCompare,
        Extern::CharCompare,
        Extern::ByteCompare,
        Extern::CharToInt,
        Extern::ByteToInt,
        Extern::CharOfByte,
        Extern::ChanToCell,
        Extern::AsyncJobCell,
        Extern::FloatAdd,
        Extern::FloatSub,
        Extern::FloatMul,
        Extern::FloatDiv,
        Extern::FloatNeg,
        Extern::FloatEq,
        Extern::FloatNe,
        Extern::FloatLt,
        Extern::FloatLe,
        Extern::FloatGt,
        Extern::FloatGe,
        Extern::BoolEq,
        Extern::BoolNe,
        Extern::HeapArenaAfter,
        Extern::HeapRefEq,
    ];
    assert_eq!(expected.len(), 49);
    rows.sort_by_key(|row| *row as usize);
    expected.sort_by_key(|row| *row as usize);
    assert_eq!(rows, expected);
}

/// `Bool`、`Ordering`、`IOErrorKind`のタグの定数が`eml_heap::externs`と`eml_lir`で同じであること。比べる行は
/// `eml_heap`の関数が返すタグを返し、ネイティブのコードはそれを`eml_lir`の配置のタグとして`switch`で読むので、これに頼る
/// (docs/spec/object-model.mdの「語の ABI」)。
#[test]
fn the_tag_constants_agree() {
    use eml_heap::externs;
    assert_eq!(externs::FALSE, i64::from(eml_lir::FALSE));
    assert_eq!(externs::TRUE, i64::from(eml_lir::TRUE));
    assert_eq!(externs::LT, i64::from(eml_lir::LT));
    assert_eq!(externs::EQ, i64::from(eml_lir::EQ));
    assert_eq!(externs::GT, i64::from(eml_lir::GT));
    assert_eq!(externs::IO_NOT_FOUND, i64::from(eml_lir::IO_NOT_FOUND));
    assert_eq!(
        externs::IO_PERMISSION_DENIED,
        i64::from(eml_lir::IO_PERMISSION_DENIED)
    );
    assert_eq!(
        externs::IO_NOT_AVAILABLE,
        i64::from(eml_lir::IO_NOT_AVAILABLE)
    );
    assert_eq!(externs::IO_NOT_UTF8, i64::from(eml_lir::IO_NOT_UTF8));
    assert_eq!(externs::IO_OTHER, i64::from(eml_lir::IO_OTHER));
}

/// `INLINE`の行`ext`を引数`args`に当てたときの、`eml_heap::externs`の関数の答え。インラインの行はどれも、その関数の1つか、
/// 引数をそのまま返す移し (実行系の本体もそう返す) である。
fn eml_heap_answer(ext: Extern, args: &[Arg]) -> Result<Arg, RunFault> {
    use eml_heap::externs;
    let int = |i: usize| {
        let Arg::I64(n) = args[i] else {
            panic!("argument {i} of `{ext:?}` is not an int")
        };
        n
    };
    let float = |i: usize| {
        let Arg::F64(x) = args[i] else {
            panic!("argument {i} of `{ext:?}` is not a float")
        };
        x
    };
    let checked = |r: Result<i64, eml_heap::ArithFault>| r.map(Arg::I64).map_err(RunFault::from);
    let word = |n: i64| Ok(Arg::I64(n));
    let real = |x: f64| Ok(Arg::F64(x));
    match ext {
        Extern::IntAdd => checked(externs::int_add(int(0), int(1))),
        Extern::IntSub => checked(externs::int_sub(int(0), int(1))),
        Extern::IntMul => checked(externs::int_mul(int(0), int(1))),
        Extern::IntDiv | Extern::ByteDiv => checked(externs::int_div(int(0), int(1))),
        Extern::IntMod | Extern::ByteMod => checked(externs::int_rem(int(0), int(1))),
        Extern::IntNeg => checked(externs::int_negate(int(0))),
        Extern::IntEq | Extern::CharEq | Extern::ByteEq => word(externs::int_eq(int(0), int(1))),
        Extern::IntNe | Extern::CharNe | Extern::ByteNe => word(externs::int_ne(int(0), int(1))),
        Extern::IntLt | Extern::CharLt | Extern::ByteLt => word(externs::int_lt(int(0), int(1))),
        Extern::IntLe | Extern::CharLe | Extern::ByteLe => word(externs::int_le(int(0), int(1))),
        Extern::IntGt | Extern::CharGt | Extern::ByteGt => word(externs::int_gt(int(0), int(1))),
        Extern::IntGe | Extern::CharGe | Extern::ByteGe => word(externs::int_ge(int(0), int(1))),
        Extern::IntCompare | Extern::CharCompare | Extern::ByteCompare => {
            word(externs::int_compare(int(0), int(1)))
        }
        Extern::CharToInt
        | Extern::ByteToInt
        | Extern::CharOfByte
        | Extern::ChanToCell
        | Extern::AsyncJobCell => word(int(0)),
        Extern::FloatAdd => real(externs::float_add(float(0), float(1))),
        Extern::FloatSub => real(externs::float_sub(float(0), float(1))),
        Extern::FloatMul => real(externs::float_mul(float(0), float(1))),
        Extern::FloatDiv => real(externs::float_div(float(0), float(1))),
        Extern::FloatNeg => real(externs::float_negate(float(0))),
        Extern::FloatEq => word(externs::float_eq(float(0), float(1))),
        Extern::FloatNe => word(externs::float_ne(float(0), float(1))),
        Extern::FloatLt => word(externs::float_lt(float(0), float(1))),
        Extern::FloatLe => word(externs::float_le(float(0), float(1))),
        Extern::FloatGt => word(externs::float_gt(float(0), float(1))),
        Extern::FloatGe => word(externs::float_ge(float(0), float(1))),
        Extern::BoolEq => word(externs::bool_eq(int(0), int(1))),
        Extern::BoolNe => word(externs::bool_ne(int(0), int(1))),
        Extern::HeapRefEq => word(externs::int_eq(int(0), int(1))),
        _ => panic!("`{ext:?}` is not an inline row"),
    }
}

/// 行`ext`の引数の組と、`eml_heap::externs`の答え。組は、`int`と`enum`の引数には`INTS`を、`float`の引数には`floats()`を
/// 並べたすべての組み合わせである。
fn eml_heap_cases(ext: Extern) -> Vec<(Vec<Arg>, Result<Arg, RunFault>)> {
    let mut combos: Vec<Vec<Arg>> = vec![Vec::new()];
    for &repr in ext.row().params {
        let values: Vec<Arg> = match repr {
            Repr::Float => floats().into_iter().map(Arg::F64).collect(),
            _ => INTS.into_iter().map(Arg::I64).collect(),
        };
        combos = combos
            .into_iter()
            .flat_map(|combo| {
                values.iter().map(move |&v| {
                    let mut next = combo.clone();
                    next.push(v);
                    next
                })
            })
            .collect();
    }
    combos
        .into_iter()
        .map(|args| {
            let expected = eml_heap_answer(ext, &args);
            (args, expected)
        })
        .collect()
}

/// `INLINE`のすべての行の、引数の組と`eml_heap::externs`の答え。
fn every_eml_heap_case() -> Vec<Case> {
    let mut all = Vec::new();
    for (i, ext) in word_rows() {
        for (args, expected) in eml_heap_cases(ext) {
            all.push(Case {
                ext,
                name: format!("r{i}"),
                args,
                expected,
            });
        }
    }
    all
}

/// `INLINE`の行のうち`group`が真を返す行の、`eml_heap::externs`の関数が値を返す組をネイティブのコードで流し、同じ値に
/// なることを確かめて、比べた組の数を返す。失敗する組は`fatal::every_failing_pair_gives_the_eml_heap_fault_text`が
/// 確かめる。
fn agree_with_eml_heap(group: impl Fn(Extern) -> bool) -> usize {
    let mut m = machine();
    m.load(&program(&one_row_functions()), &eml_cabi::Linked::default())
        .unwrap_or_else(|error| panic!("{error:?}"));
    let mut compared = 0;
    for Case {
        ext,
        name,
        args,
        expected,
    } in every_eml_heap_case()
    {
        if !group(ext) {
            continue;
        }
        let Ok(expected) = expected else { continue };
        // SAFETY: R-5: `r<i>`は物体を取らないインラインの行を1つ呼ぶだけで、エフェクトを使わない。
        // `Bool`の行には範囲の外の値も渡すが、その行は語を比べるだけで`switch`を持たない
        let got = unsafe { m.call(&name, &args, options()) }
            .unwrap_or_else(|error| panic!("`{ext:?}` {args:?}: {error}"));
        assert_eq!(
            got.iter().copied().map(bits).collect::<Vec<_>>(),
            [bits(expected)],
            "`{ext:?}` {args:?}: {got:?}, expected {expected:?}"
        );
        compared += 1;
    }
    m.close();
    compared
}

/// 2つのテストはどちらも2000より多くの組を比べるので、合わせて4000より多くの組を比べる。
mod every_inline_row_agrees_with_eml_heap {
    use super::{agree_with_eml_heap, int_or_float};

    #[test]
    fn int_and_float_rows() {
        let compared = agree_with_eml_heap(int_or_float);
        assert!(compared > 2000, "{compared}");
    }

    #[test]
    fn char_byte_and_bool_rows() {
        let compared = agree_with_eml_heap(|ext| !int_or_float(ext));
        assert!(compared > 2000, "{compared}");
    }
}
