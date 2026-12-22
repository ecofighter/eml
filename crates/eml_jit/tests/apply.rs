//! 関数の値と`apply` (docs/spec/native.md の「関数の値」)。JITしたコードにエントリのstubを通して入るので、Miriでは
//! 流さない。
#![cfg(not(miri))]
use eml_cabi::Linked;
use eml_jit::Arg;
use eml_runtime::image::{DATUM_FN, Options};

use eml_heap::{Ctx, Fast, Word, layout};

use crate::common::native::{
    Lin, Visit, agree, call, call_visited, clif, lin_bit, machine, native, options, program, visit,
};

#[test]
fn a_static_function_value_takes_no_rc() {
    // `&inc`は不死の静的なクロージャで、`twice`はそれを`dup`して2回適用し、`main`はそれを落とす。runは漏れなく終わる。
    // 不死の物体の数の操作は0の数の枝を通るので、このテストは数の動きそのものは見ない。見るのは下の`Image`の行である
    let text = "\
entry entry$main
fn inc(x.0: tobj) -> tobj {
  let n.1: int = unbox x.0
  decref x.0
  let m.2: int = extern \"core.Prelude.Num Int.+\"(n.1, 1)
  let r.3: tobj = box m.2
  return r.3
}
fn twice(f.0: tobj, x.1: tobj) -> tobj {
  dup f.0
  let y.2: tobj = apply f.0(x.1)
  tail apply f.0(y.2)
}
fn entry$main() -> unit {
  let b.0: tobj = box 5
  let r.1: tobj = call twice(&inc, b.0)
  let s.2: tobj = call twice(&inc, r.1)
  let n.3: int = unbox s.2
  decref s.2
  let t.4: obj = extern \"core.Prelude.Show Int.show\"(n.3)
  let u.5: unit = extern std.Prelude.println(t.4)
  let d.6: unit = drop &inc
  return u.5
}
";
    agree(text);
    assert_eq!(native(text), ("9\n".to_string(), Ok(None)));

    // 静的なクロージャは`v:inc`の読み込み時の値1つで、`inc`の行の`value`がそのslotを指す。コードは`c0:inc`である
    let program = program(text);
    let mut m = machine();
    m.load(&program, &Linked::default())
        .unwrap_or_else(|error| panic!("{error:?}"));
    let image = m.image().expect("a program is loaded");
    // SAFETY: 表はマシンのもので、マシンが生きている間変わらない
    let data = unsafe { image.data.as_slice() };
    let [datum] = data else {
        panic!("{} data rows", data.len())
    };
    assert_eq!((datum.kind, datum.bits), (DATUM_FN, 1));
    // SAFETY: 上と同じ
    let rows = unsafe { image.functions.as_slice() };
    for row in rows {
        // SAFETY: 上と同じ
        let name = unsafe { row.name.as_str() };
        let expected = if name == "inc" {
            datum.slot
        } else {
            std::ptr::null_mut()
        };
        assert_eq!(row.value, expected, "{name}");
    }
    let symbol = |name: &str| {
        m.symbols()
            .iter()
            .find(|symbol| symbol.name == name)
            .unwrap_or_else(|| panic!("no symbol `{name}`"))
            .address
    };
    assert_eq!(datum.code, symbol("c0:inc"));
    symbol("eml$apply$1");
    m.close();
}

#[test]
fn a_tail_apply_runs_in_constant_stack() {
    // 10^6回の、自分の関数の値への末尾の`apply`。workerのスタックは8 MiBなので、フレームが積み重なれば数十万回で
    // 深さの上限に当たる
    let text = "\
layout core.Prelude.Bool { False, True }
entry entry$main
fn count(n.0: tobj, acc.1: tobj) -> tobj {
  let k.2: int = unbox n.0
  decref n.0
  let z.3: enum = extern \"core.Prelude.Eq Int.==\"(k.2, 0)
  switch z.3 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
b1:
  let a.4: int = unbox acc.1
  decref acc.1
  let m.5: int = extern \"core.Prelude.Num Int.-\"(k.2, 1)
  let c.6: int = extern \"core.Prelude.Num Int.+\"(a.4, 2)
  let p.7: tobj = box m.5
  let q.8: tobj = box c.6
  tail apply &count(p.7, q.8)
b2:
  return acc.1
}
fn start(n.0: int) -> int {
  let b.1: tobj = box n.0
  let z.2: tobj = box 0
  let r.3: tobj = apply &count(b.1, z.2)
  let k.4: int = unbox r.3
  decref r.3
  return k.4
}
fn entry$main() -> unit {
  return ()
}
";
    assert_eq!(count_in_8_mib(text), 2_000_000);
    // 引数が余る末尾の`apply`の輪。`count`は`&pick`を3つの引数に適用する。`eml$apply$3`は`eml$apply$2`を、それは
    // `eml$apply$1`を末尾でなく呼び、`pick`の結果の`&count`を1つ目の残りに適用して、一時の1引数のPAPを作る。入れ子の
    // 段はそこで戻り、外の段がそのPAPと最後の引数で`eml$apply$1`へ末尾で飛び、`eml$pap$1`が`count`を末尾で呼ぶ。
    // 入れ子のフレームは`count`に入る前に消えているので、スタックは伸びない
    let over = text.replace(
        "tail apply &count(p.7, q.8)",
        "let u.9: unit = drop ()\n  tail apply &pick(u.9, p.7, q.8)",
    ) + "\
fn pick(u.0: unit) -> tobj {
  return &count
}
";
    assert_eq!(count_in_8_mib(&over), 2_000_000);
}

/// `text`のプログラムの`start`を、10^6を引数に、8 MiBのworkerのスタックで呼ぶ。
fn count_in_8_mib(text: &str) -> i64 {
    let mut m = machine();
    m.load(&program(text), &Linked::default())
        .unwrap_or_else(|error| panic!("{error:?}"));
    let options = Options {
        stack: 8 << 20,
        ..options()
    };
    // SAFETY: R-5: `start`はエフェクトを使わず、`int`の引数に前提はない
    let result = unsafe { m.call("start", &[Arg::I64(1_000_000)], options) }
        .unwrap_or_else(|error| panic!("{error}"));
    m.close();
    let [Arg::I64(n)] = result[..] else {
        panic!("{result:?}")
    };
    n
}

#[test]
fn an_apply_result_is_checked_for_an_abort() {
    // `leave`の`exit`が始めた中断を`apply`の後の確かめが見て、`apply`をまたいで持つ`s.0`を手放す。漏れればcensusが
    // 誤りにする
    let text = "\
entry entry$main
fn leave(x.0: tobj) -> tobj {
  let z.1: unit = extern std.Prelude.exit(3)
  return x.0
}
fn entry$main() -> unit {
  let s.0: obj = extern \"core.Prelude.Show Int.show\"(5)
  let b.1: tobj = box 1
  let r.2: tobj = apply &leave(b.1)
  decref r.2
  let u.3: unit = extern std.Prelude.println(s.0)
  return u.3
}
";
    agree(text);
    assert_eq!(native(text), (String::new(), Ok(Some(3))));
}

#[test]
fn an_entry_named_only_by_function_value_code_resolves() {
    // `eml_rt_pap`を名指すのは、プログラムのすべての関数の後で下ろす`eml$apply$1`だけなので、エントリはそこで宣言する。
    // runはそれを解決してPAPを作り、`eml$pap$1`が2つの引数で`add`を呼ぶ (docs/spec/native.mdの「関数の形」)
    let text = "\
entry entry$main
fn add(a.0: tobj, b.1: tobj) -> tobj {
  let x.2: int = unbox a.0
  decref a.0
  let y.3: int = unbox b.1
  decref b.1
  let z.4: int = extern \"core.Prelude.Num Int.+\"(x.2, y.3)
  let r.5: tobj = box z.4
  return r.5
}
fn entry$main() -> unit {
  let a.0: tobj = box 2
  let p.1: tobj = apply &add(a.0)
  let b.2: tobj = box 3
  let r.3: tobj = apply p.1(b.2)
  let n.4: int = unbox r.3
  decref r.3
  let t.5: obj = extern \"core.Prelude.Show Int.show\"(n.4)
  let u.6: unit = extern std.Prelude.println(t.5)
  return u.6
}
";
    for function in ["add", "entry$main"] {
        assert!(!clif(text, function).contains("%eml_rt_pap"), "{function}");
    }
    assert!(clif(text, "eml$apply$1").contains("%eml_rt_pap"));
    agree(text);
    assert_eq!(native(text), ("5\n".to_string(), Ok(None)));
}

/// 引数を1つ取り、2つの引数を待つ関数の値を返す`make`と、その値の`add`。`add`の最初の引数は`++`で作る文字列で、
/// `make`の結果と残りの引数がそろわなければ、それが漏れる。
const MAKE: &str = "\
fn make(x.0: tobj) -> tobj {
  let n.1: int = unbox x.0
  decref x.0
  let s.2: obj = extern \"core.Prelude.Show Int.show\"(n.1)
  let u.3: unit = extern std.Prelude.println(s.2)
  return &add
}
fn add(s.0: obj, b.1: tobj) -> unit {
  let y.2: int = unbox b.1
  decref b.1
  let m.3: obj = extern \"core.Prelude.Show Int.show\"(y.2)
  let r.4: obj = extern \"core.Prelude.++\"(s.0, m.3)
  let u.5: unit = extern std.Prelude.println(r.4)
  return u.5
}
fn leave(x.0: tobj) -> tobj {
  let z.1: unit = extern std.Prelude.exit(3)
  decref x.0
  return &add
}
";

/// `main`の本体。`++`で文字列`s.2`を作り、`callee`を`(1, s.2, 2)`に適用して、その結果を`ending`で返す。
fn excess(callee: &str, ending: Ending) -> String {
    let apply = format!("apply &{callee}(x.3, s.2, y.4)");
    let tail = match ending {
        Ending::Let => format!("  let u.5: unit = {apply}\n  return u.5\n"),
        Ending::Tail => format!("  tail {apply}\n"),
    };
    format!(
        "\
entry entry$main
{MAKE}fn entry$main() -> unit {{
  let a.0: obj = const \"sum\"
  let b.1: obj = const \" \"
  let s.2: obj = extern \"core.Prelude.++\"(a.0, b.1)
  let x.3: tobj = box 1
  let y.4: tobj = box 2
{tail}}}
"
    )
}

#[derive(Clone, Copy)]
enum Ending {
    Let,
    Tail,
}

#[test]
fn an_excess_application_applies_the_result() {
    // `apply`は`make`に1つ目の引数を渡し、その結果の`&add`に残りの2つを渡す
    for ending in [Ending::Let, Ending::Tail] {
        let text = excess("make", ending);
        agree(&text);
        assert_eq!(native(&text), ("1\nsum 2\n".to_string(), Ok(None)));
    }
}

#[test]
fn an_abort_inside_an_excess_application_drops_the_rest() {
    // `leave`は最初の部分の中で`exit`する。残りの引数のうち`s.2`は`++`で作った文字列で、`apply`がそれを1回だけ
    // 手放さなければ、censusが漏れか二重の解放を見つける
    for ending in [Ending::Let, Ending::Tail] {
        let text = excess("leave", ending);
        agree(&text);
        assert_eq!(native(&text), (String::new(), Ok(Some(3))));
    }
}

/// 捕まえた文字列`s.0`と`int`の`n.1`に、引数の`b.2`を足して出力する`greet`。`s.0`は`++`の受け取る参照で、`greet`が
/// 1回呼ばれるごとに1つを手放す。
const GREET: &str = "\
fn greet(s.0: obj, n.1: int, t.2: tobj, b.3: tobj) -> unit {
  let k.4: int = unbox b.3
  decref b.3
  let j.5: int = unbox t.2
  decref t.2
  let m.6: int = extern \"core.Prelude.Num Int.+\"(n.1, k.4)
  let p.7: int = extern \"core.Prelude.Num Int.+\"(m.6, j.5)
  let q.8: obj = extern \"core.Prelude.Show Int.show\"(p.7)
  let r.9: obj = extern \"core.Prelude.++\"(s.0, q.8)
  let u.10: unit = extern std.Prelude.println(r.9)
  return u.10
}
";

/// `main`の始め。`++`で作った文字列`s.2`を捕まえたクロージャ`c.4`を、印`mark`で束縛する。
fn greeting(mark: &str) -> String {
    format!(
        "\
entry entry$main
{GREET}fn entry$main() -> unit {{
  let a.0: obj = const \"n=\"
  let b.1: obj = extern \"core.Prelude.Show Int.show\"(4)
  let s.2: obj = extern \"core.Prelude.++\"(a.0, b.1)
  let t.3: tobj = box 1000
  let c.4: {mark} = closure greet(s.2, 10, t.3)
"
    )
}

#[test]
fn a_closure_is_freed_on_its_last_use() {
    // ただ1つの参照で適用したクロージャは、エントリが捕まえた値を`greet`へ移して箱を空ける。箱が残ればcensusが漏れを
    // 見つけ、箱を空けるときに捕まえた値も手放せば`s.2`が二重に手放される
    for (mark, ending) in [
        ("tobj", Ending::Let),
        ("tobj", Ending::Tail),
        ("tobj lin", Ending::Let),
    ] {
        let apply = "apply c.4(x.5)";
        let tail = match ending {
            Ending::Let => format!("  let u.6: unit = {apply}\n  return u.6\n"),
            Ending::Tail => format!("  tail {apply}\n"),
        };
        let text = greeting(mark) + "  let x.5: tobj = box 5\n" + &tail + "}\n";
        agree(&text);
        assert_eq!(native(&text), ("n=41015\n".to_string(), Ok(None)));
    }
    // クロージャの`lin`ビットは、束縛する変数の印である
    let text = "\
entry entry$main
fn k(n.0: int, b.1: tobj) -> tobj {
  return b.1
}
fn entry$main() -> unit {
  return ()
}
fn unr(n.0: int) -> tobj {
  let c.1: tobj = closure k(n.0)
  return c.1
}
fn lin(n.0: int) -> tobj lin {
  let c.1: tobj lin = closure k(n.0)
  return c.1
}
";
    for (name, lin) in [("unr", false), ("lin", true)] {
        let (finished, record) = visit(text, name, lin_bit, Lin { seen: None });
        finished.unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(record.seen, Some((lin, true)), "{name}");
    }
}

#[test]
fn a_shared_closure_dups_its_captures() {
    // 1回目の適用ではクロージャが共有なので、エントリは捕まえた値を`dup`してから箱の参照を手放す。`dup`しなければ、
    // `greet`が`s.2`を手放した後の2回目の適用が、解放した文字列を読む
    let text = greeting("tobj")
        + "\
  dup c.4
  let x.5: tobj = box 5
  let u.6: unit = apply c.4(x.5)
  let y.7: tobj = box 6
  let v.8: unit = apply c.4(y.7)
  return v.8
}
";
    agree(&text);
    assert_eq!(native(&text), ("n=41015\nn=41016\n".to_string(), Ok(None)));
}

#[test]
fn raw_captures_keep_their_bits() {
    // 生の捕まえた値 (`int`、`float`、`enum`、`unit`) は、走査する語の後に引数の順で並ぶ生の語である。`int`の`8`は
    // 物体を指す語のように見えるので、エントリがそれを数えれば、共有の道の`dup`がそこを読む
    let text = "\
layout R { R(int, float, enum) }
entry entry$main
fn pack(n.0: int, s.1: obj, x.2: float, u.3: unit, c.4: enum, b.5: tobj) -> obj {
  decref s.1
  decref b.5
  let r.6: obj = con R #0(n.0, x.2, c.4)
  return r.6
}
fn f(n.0: int, x.1: float, c.2: enum) -> (int, float, enum, int, float, enum) {
  let s.3: obj = extern \"core.Prelude.Show Int.show\"(n.0)
  let k.4: tobj = closure pack(n.0, s.3, x.1, (), c.2)
  dup k.4
  let b.5: tobj = box 1
  let r.6: obj = apply k.4(b.5)
  let b.7: tobj = box 2
  let q.8: obj = apply k.4(b.7)
  unpack r.6 R #0(m.9: int, y.10: float, d.11: enum)
  unpack q.8 R #0(m.12: int, y.13: float, d.14: enum)
  decref r.6
  decref q.8
  return (m.9, y.10, d.11, m.12, y.13, d.14)
}
fn entry$main() -> unit {
  return ()
}
";
    let nan = f64::from_bits(0xfff8_0000_dead_beef);
    for (n, x, c) in [
        (8, -0.0, 1),
        (i64::MIN, nan, 2),
        (i64::MAX, f64::INFINITY, 0),
    ] {
        let got = call(text, "f", &[Arg::I64(n), Arg::F64(x), Arg::I64(c)]);
        let [m1, Arg::F64(y1), d1, m2, Arg::F64(y2), d2] = got[..] else {
            panic!("{got:?}")
        };
        assert_eq!([m1, d1, m2, d2], [Arg::I64(n), Arg::I64(c)].repeat(2)[..]);
        assert_eq!([y1.to_bits(), y2.to_bits()], [x.to_bits(); 2]);
    }
}

#[test]
fn a_closure_with_255_captures() {
    // 捕まえた文字列が`count`個のクロージャは、コードの語と合わせて`count + 1`個の走査する語を持つ。254個以上なら
    // ペイロードの先頭に数の語があり、コードの語と捕まえた値は1語ずれる (docs/spec/object-model.md の「語の位置」)。
    // 253個 (走査する語が254個で数の語なし) と254個 (255個で数の語あり) で、共有の道と最後の参照の道の両方を通す
    for count in [253, 254] {
        let text = wide(count);
        let line = format!("0{}{}\n", count / 2, count - 1);
        agree(&text);
        assert_eq!(native(&text), (line.repeat(2), Ok(None)));
    }
}

#[test]
#[should_panic(expected = "waits for more than 65535 arguments")]
fn a_function_value_waits_for_at_most_65535_arguments() {
    // タグは16ビットなので、65536個の引数を待つ関数の値は作れず、下ろしがpanicする
    // (docs/spec/native.md の「関数の値」)
    let params: Vec<String> = (0..65536).map(|i| format!("x.{i}: unit")).collect();
    let text = format!(
        "entry entry$main\nfn entry$main() -> unit {{\n  let u.0: unit = call sink(&wide)\n  return u.0\n}}\n\
         fn sink(f.0: tobj) -> unit {{\n  let u.1: unit = drop f.0\n  return u.1\n}}\n\
         fn wide({}) -> unit {{\n  return x.0\n}}\n",
        params.join(", ")
    );
    let program = program(&text);
    let _ = machine().load(&program, &Linked::default());
}

/// `count`個の文字列を捕まえた`wide`のクロージャを2回適用するプログラム。`wide`は最初、真ん中、最後の文字列をつないで
/// 出力し、ほかを手放す。
fn wide(count: usize) -> String {
    let mid = count / 2;
    let last = count - 1;
    let params: Vec<String> = (0..count).map(|i| format!("s{i}.{i}: obj")).collect();
    let mut text = format!(
        "entry entry$main\nfn wide({}, b.{count}: tobj) -> unit {{\n  decref b.{count}\n",
        params.join(", ")
    );
    for i in (1..count).filter(|&i| i != mid && i != last) {
        text += &format!("  decref s{i}.{i}\n");
    }
    let v = count + 1;
    text += &format!(
        "  let r.{v}: obj = extern \"core.Prelude.++\"(s0.0, s{mid}.{mid})\n\
         \x20 let q.{}: obj = extern \"core.Prelude.++\"(r.{v}, s{last}.{last})\n\
         \x20 let u.{}: unit = extern std.Prelude.println(q.{})\n  return u.{}\n}}\n",
        v + 1,
        v + 2,
        v + 1,
        v + 2
    );
    text += "fn entry$main() -> unit {\n";
    for i in 0..count {
        text += &format!("  let s{i}.{i}: obj = extern \"core.Prelude.Show Int.show\"({i})\n");
    }
    let captures: Vec<String> = (0..count).map(|i| format!("s{i}.{i}")).collect();
    let c = count;
    text += &format!(
        "  let c.{c}: tobj = closure wide({})\n  dup c.{c}\n\
         \x20 let x.{}: tobj = box 1\n  let u.{}: unit = apply c.{c}(x.{})\n\
         \x20 let y.{}: tobj = box 2\n  let w.{}: unit = apply c.{c}(y.{})\n  return w.{}\n}}\n",
        captures.join(", "),
        c + 1,
        c + 2,
        c + 1,
        c + 3,
        c + 4,
        c + 3,
        c + 4
    );
    text
}

#[test]
fn the_fewer_arm_never_raises() {
    // `n < m`の腕と、EPの補助の関数とプログラムのエントリの関数の入口は、失敗を起こさない`eml_rt_safepoint`を呼ぶ。
    // 上限の表はそういう地点 (`Defers`) で起こさず (`eml_steps::limit::hit_keeps_the_rules`)、エントリの関数は
    // 根の項としてだけ動くので、どれもサービスの答えを持たず、失敗を上げる道も後始末の道も持たない
    // (docs/spec/native.mdの「安全点」、「関数の値」)
    let text = "\
entry entry$main
fn entry$main(s.0: obj) -> unit {
  decref s.0
  return ()
}
fn id$(x.0: tobj) -> tobj {
  return x.0
}
fn f(x.0: tobj) -> tobj {
  return x.0
}
fn g(a.0: tobj, b.1: tobj) -> tobj {
  tail apply &f(a.0, b.1)
}
";
    for name in ["eml$apply$2", "id$", "entry$main"] {
        let clif = clif(text, name);
        assert!(!clif.contains("%eml$raise"), "{clif}");
        assert!(!clif.contains("%eml_rt_failed"), "{clif}");
        let lines: Vec<Vec<&str>> = clif.lines().map(tokens).collect();
        // `fnK = %eml_rt_safepoint sigJ`
        let service = lines
            .iter()
            .find(|line| line.get(1) == Some(&"eml_rt_safepoint"))
            .unwrap_or_else(|| panic!("no safepoint service in\n{clif}"))[0];
        // `call fnK(ctx, me)`: 結果がない
        let calls: Vec<&Vec<&str>> = lines
            .iter()
            .filter(|line| line.contains(&service) && line.contains(&"call"))
            .collect();
        let [call] = calls[..] else {
            panic!("{} calls of the safepoint service in\n{clif}", calls.len())
        };
        assert_eq!(
            call.len(),
            4,
            "the call is not `call fnK(ctx, me)`:\n{clif}"
        );
        assert_eq!(
            call[..2],
            ["call", service],
            "the call has a result:\n{clif}"
        );
        // 呼び出しのすぐ後は無条件の`jump`なので、サービスの後に後始末へ分かれる道はない。後始末がどのエントリで
        // 参照を手放すかによらない
        let at = lines
            .iter()
            .position(|line| std::ptr::eq(line, call))
            .expect("the call is a line");
        assert_eq!(
            lines[at + 1].first(),
            Some(&"jump"),
            "the service call is not followed by a jump:\n{clif}"
        );
    }
}

/// パスがエントリの関数の名前から作った関数 (`entry$main$k0`) は、エントリの関数でないので、入口で失敗を起こしうる。
/// 冷たい側は`eml$raise`を呼び、入口で持つ引数を手放す後始末を持つ (docs/spec/native.mdの「安全点」)
#[test]
fn a_function_named_after_the_entry_can_raise() {
    let text = "\
entry entry$main
fn entry$main() -> unit {
  return ()
}
fn entry$main$k0(s.0: obj) -> unit {
  decref s.0
  return ()
}
";
    let clif = clif(text, "entry$main$k0");
    assert!(clif.contains("%eml$raise"), "{clif}");
    assert!(!clif.contains("%eml_rt_safepoint"), "{clif}");
}

/// CLIFの1行の語。`%`、`=`、括弧、読点、型の`.`で区切る。
fn tokens(line: &str) -> Vec<&str> {
    line.split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '$')
        .filter(|token| !token.is_empty())
        .collect()
}

/// 手書きのLIRの関数の本体。変数に番号を振りながら文を足す。
struct Body {
    text: String,
    next: usize,
}

impl Body {
    /// 番号`next`から変数を振る本体。
    fn new(next: usize) -> Body {
        Body {
            text: String::new(),
            next,
        }
    }

    /// `let <name>.<k>: <repr> = <rhs>`を足し、その変数を返す。
    fn bind(&mut self, name: &str, repr: &str, rhs: &str) -> String {
        let var = format!("{name}.{}", self.next);
        self.next += 1;
        self.line(&format!("let {var}: {repr} = {rhs}"));
        var
    }

    fn line(&mut self, line: &str) {
        self.text += &format!("  {line}\n");
    }

    fn label(&mut self, label: &str) {
        self.text += &format!("{label}:\n");
    }

    /// `int`の`n`を出力する。
    fn print_int(&mut self, n: &str) {
        let t = self.bind(
            "t",
            "obj",
            &format!("extern \"core.Prelude.Show Int.show\"({n})"),
        );
        self.bind("u", "unit", &format!("extern std.Prelude.println({t})"));
    }
}

const BOOL: &str = "layout core.Prelude.Bool { False, True }\n";

/// 値として`k`個の引数を待つ`g<k>`。`acc`に引数の箱の中身を足し、`left`から`k`を引く。`left`が0になれば和の箱を、
/// そうでなければ次の`k`個を待つ`g<k>`のクロージャを返す。
fn counter(k: usize) -> String {
    let xs: Vec<String> = (0..k).map(|i| format!("x{i}.{}", i + 2)).collect();
    let params: Vec<String> = xs.iter().map(|x| format!("{x}: tobj")).collect();
    let mut body = Body::new(k + 2);
    let mut sum = "acc.0".to_string();
    for x in &xs {
        let n = body.bind("n", "int", &format!("unbox {x}"));
        body.line(&format!("decref {x}"));
        sum = body.bind(
            "s",
            "int",
            &format!("extern \"core.Prelude.Num Int.+\"({sum}, {n})"),
        );
    }
    let l = body.bind(
        "l",
        "int",
        &format!("extern \"core.Prelude.Num Int.-\"(left.1, {k})"),
    );
    let z = body.bind(
        "z",
        "enum",
        &format!("extern \"core.Prelude.Eq Int.==\"({l}, 0)"),
    );
    body.line(&format!(
        "switch {z} core.Prelude.Bool {{ #0 -> b1, #1 -> b2 }}"
    ));
    body.label("b1");
    let c = body.bind("c", "tobj", &format!("closure g{k}({sum}, {l})"));
    body.line(&format!("return {c}"));
    body.label("b2");
    let r = body.bind("r", "tobj", &format!("box {sum}"));
    body.line(&format!("return {r}"));
    format!(
        "fn g{k}(acc.0: int, left.1: int, {}) -> tobj {{\n{}}}\n",
        params.join(", "),
        body.text
    )
}

/// 所を1つ持つ関数`name(p.0: unit) -> tobj`。`callee`で作る値を`1..=m`の箱に1つの`apply`で当て、`tail`なら
/// 末尾で当てる。
fn site(name: &str, callee: &str, m: usize, tail: bool) -> String {
    let mut body = Body::new(1);
    let c = body.bind("c", "tobj", callee);
    let args: Vec<String> = (1..=m)
        .map(|i| body.bind("a", "tobj", &format!("box {i}")))
        .collect();
    let apply = format!("apply {c}({})", args.join(", "));
    if tail {
        body.line(&format!("tail {apply}"));
    } else {
        let r = body.bind("r", "tobj", &apply);
        body.line(&format!("return {r}"));
    }
    format!("fn {name}(p.0: unit) -> tobj {{\n{}}}\n", body.text)
}

/// `entry$main`。`calls`の`(name, m, total)`ごとに`name`を呼び、結果に`m + 1..=total`の箱を当てて、その`int`を
/// 出力する。
fn printing(calls: &[(&str, usize, usize)]) -> String {
    let mut body = Body::new(0);
    for &(name, m, total) in calls {
        let mut r = body.bind("r", "tobj", &format!("call {name}(())"));
        if total > m {
            let args: Vec<String> = (m + 1..=total)
                .map(|i| body.bind("a", "tobj", &format!("box {i}")))
                .collect();
            r = body.bind("q", "tobj", &format!("apply {r}({})", args.join(", ")));
        }
        let n = body.bind("n", "int", &format!("unbox {r}"));
        body.line(&format!("decref {r}"));
        body.print_int(&n);
    }
    body.line("return ()");
    format!("fn entry$main() -> unit {{\n{}}}\n", body.text)
}

/// `g<k>`の値を、合わせて`total`個の引数に、まず`m`個を1つの`apply`で、残りをもう1つの`apply`で当てる。
/// 末尾でない所と末尾の所の両方で、和が出力される。
fn counts_through(k: usize, m: usize, total: usize) {
    let callee = format!("closure g{k}(0, {total})");
    let text = format!(
        "{BOOL}entry entry$main\n{}{}{}{}",
        counter(k),
        site("plain", &callee, m, false),
        site("last", &callee, m, true),
        printing(&[("plain", m, total), ("last", m, total)])
    );
    agree(&text);
    let sum = total * (total + 1) / 2;
    assert_eq!(
        native(&text),
        (format!("{sum}\n{sum}\n"), Ok(None)),
        "k = {k}, m = {m}"
    );
}

/// 関数`function`のCLIFで、記号`symbol`を名指す呼び出しの参照`fnK`。
fn func_ref(clif: &str, symbol: &str) -> Option<String> {
    clif.lines().map(tokens).find_map(|line| {
        (line.len() >= 2 && line[0].starts_with("fn") && line.contains(&symbol))
            .then(|| line[0].to_string())
    })
}

/// CLIFの行のうち、命令`op`で`callee`を呼ぶものの添字。
fn calls_of(clif: &str, op: &str, callee: &str) -> Vec<usize> {
    clif.lines()
        .map(tokens)
        .enumerate()
        .filter(|(_, line)| {
            line.iter()
                .position(|&t| t == op)
                .is_some_and(|at| line.get(at + 1) == Some(&callee))
        })
        .map(|(i, _)| i)
        .collect()
}

#[test]
fn a_wide_over_application_applies_in_chunks() {
    // 引数が16より多い所は、補助の関数`eml$apply$16`を区切りごとに呼び、最後の区切りの残り (ここでは8個) を
    // `eml$apply$8`で当てる。補助の関数は16までしかできない。末尾の所では最後の区切りが末尾呼び出しである
    // (docs/spec/native.mdの「関数の値」)
    let ids = vec!["&id"; 39].join(", ");
    let text = format!(
        "\
entry entry$main
fn id(x.0: tobj) -> tobj {{
  return x.0
}}
fn plain(p.0: unit) -> tobj {{
  let b.1: tobj = box 5
  let r.2: tobj = apply &id({ids}, b.1)
  return r.2
}}
fn last(p.0: unit) -> tobj {{
  let b.1: tobj = box 5
  tail apply &id({ids}, b.1)
}}
{}",
        printing(&[("plain", 0, 0), ("last", 0, 0)])
    );
    agree(&text);
    assert_eq!(native(&text), ("5\n5\n".to_string(), Ok(None)));

    for name in ["plain", "last"] {
        let clif = clif(&text, name);
        for helper in ["eml$apply$16", "eml$apply$8"] {
            assert!(func_ref(&clif, helper).is_some(), "{helper} in\n{clif}");
        }
        let last = func_ref(&clif, "eml$apply$8").expect("a reference to the last chunk");
        let tail = calls_of(&clif, "return_call", &last).len();
        assert_eq!(tail, usize::from(name == "last"), "{clif}");
    }
    let mut m = machine();
    m.load(&program(&text), &Linked::default())
        .unwrap_or_else(|error| panic!("{error:?}"));
    let names: Vec<&str> = m.symbols().iter().map(|s| s.name.as_str()).collect();
    assert!(names.contains(&"eml$apply$16"), "{names:?}");
    assert!(!names.contains(&"eml$apply$17"), "{names:?}");
    m.close();
}

#[test]
fn a_wide_callee_over_applied_goes_through_paps() {
    // 20個を待つ値を40個に当てる。最初の区切りは16個なのでPAPを作り、次の区切りがそれを満たして残りをPAPに入れ、
    // 最後の区切りがそれを満たす
    counts_through(20, 40, 40);
}

#[test]
fn a_wide_under_application_makes_one_pap() {
    // 50個を待つ値を40個に当てると、所は`eml_rt_pap`を1回呼んでPAPを作り、区切りを通らない。残りの10個を当てた
    // 結果は、50個の和である
    counts_through(50, 40, 50);
    let text = format!(
        "{BOOL}entry entry$main\n{}{}{}",
        counter(50),
        site("plain", "closure g50(0, 50)", 40, false),
        printing(&[("plain", 40, 50)])
    );
    let clif = clif(&text, "plain");
    let pap = func_ref(&clif, "eml_rt_pap").expect("a reference to `eml_rt_pap`");
    let chunk = func_ref(&clif, "eml$apply$16").expect("a reference to `eml$apply$16`");
    let paps = calls_of(&clif, "call", &pap);
    let [made] = paps[..] else {
        panic!("{} calls of `eml_rt_pap` in\n{clif}", paps.len())
    };
    let first = calls_of(&clif, "call", &chunk)[0];
    assert!(made < first, "{clif}");
}

#[test]
fn chunk_boundaries_at_sixteen_and_seventeen() {
    // 16個を待つ値は最初の区切りでちょうど満たされ、17個を待つ値は最初の区切りでPAPになる。17個の引数の所は、16個の
    // 区切りと1個の最後の区切りを持つ
    counts_through(16, 40, 48);
    counts_through(17, 40, 51);
    counts_through(1, 17, 17);
}

/// `k`が`stop`ならpanicし、そうでなければ`x`を返す`tick`。
const TICK: &str = "\
fn tick(stop.0: int, k.1: int, x.2: tobj) -> tobj {
  let z.3: enum = extern \"core.Prelude.Eq Int.==\"(k.1, stop.0)
  switch z.3 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
b1:
  return x.2
b2:
  decref x.2
  let m.4: obj = const \"stop\"
  let r.5: tobj = extern core.Prelude.panic(m.4)
  return r.5
}
";

/// `tick`の連なりの`apply`。呼ぶ値は`closure tick(stop.0, 0)`で、引数は`closure tick(stop.0, i)` (`i`は1から
/// `m - 1`) と、`last`で作る最後の引数である。`j`番目の矢印は`tick(stop.0, j - 1)`を当てるので、`stop.0`が`j - 1`
/// ならそこでpanicする。引数はどれもヒープの物体なので、中断が手放し損ねればcensusが漏れを見つける。
fn ticks(body: &mut Body, m: usize, last: &str) -> String {
    let c = body.bind("c", "tobj", "closure tick(stop.0, 0)");
    let mut args: Vec<String> = (1..m)
        .map(|i| body.bind("k", "tobj", &format!("closure tick(stop.0, {i})")))
        .collect();
    args.push(body.bind("b", "tobj", last));
    format!("apply {c}({})", args.join(", "))
}

/// `try_panic`の下で`closure <name>(stop)`を呼び、その`int`か`float`の結果を出力する`entry$main`。panicすれば
/// 0を出力する。
fn catching(runs: &[(&str, &str)], stop: i64) -> String {
    let mut body = Body::new(0);
    for &(name, repr) in runs {
        let f = body.bind("f", "tobj", &format!("closure {name}({stop})"));
        let zero = if repr == "float" { "0.0" } else { "0" };
        let c = body.bind("c", "tobj", &format!("box {zero}"));
        let r = body.bind("r", "tobj", &format!("call try_panic({f}, {c})"));
        let n = body.bind("n", repr, &format!("unbox {r}"));
        body.line(&format!("decref {r}"));
        if repr == "float" {
            let t = body.bind(
                "t",
                "obj",
                &format!("extern \"core.Prelude.Show Float.show\"({n})"),
            );
            body.bind("u", "unit", &format!("extern std.Prelude.println({t})"));
        } else {
            body.print_int(&n);
        }
    }
    body.line("return ()");
    format!(
        "{BOOL}effect core.Prelude.Panic {{ never panicked(obj) -> never }}\nentry main\nfn main() -> unit {{\n{}}}\n{TICK}{}",
        body.text,
        crate::raise::TRY_PANIC
    )
}

#[test]
fn wide_applies_return_every_repr() {
    // 区切る所を、結果が`int`、`float`、平らにした構造 (`int`と`float`) の関数の末尾でない所と、末尾の所に置き、
    // 真ん中の区切りの20番目の矢印で中断させる。手放しの鎖の終わりは、末尾でない所では所の結果の仮の値を持って
    // 合流へ飛び、末尾の所では関数の結果の仮の値を返す。devのCraneliftのverifierが、その型を確かめる
    let mut functions = String::new();
    for (name, ret, last, unboxed, returned) in [
        ("as_int", "int", "box 5", "int", "{n}"),
        ("as_float", "float", "box 2.5", "float", "{n}"),
        ("as_pair", "(int, float)", "box 5", "int", "({n}, 0.5)"),
    ] {
        let mut body = Body::new(1);
        let apply = ticks(&mut body, 40, last);
        let r = body.bind("r", "tobj", &apply);
        let n = body.bind("n", unboxed, &format!("unbox {r}"));
        body.line(&format!("decref {r}"));
        body.line(&format!("return {}", returned.replace("{n}", &n)));
        functions += &format!("fn {name}(stop.0: int) -> {ret} {{\n{}}}\n", body.text);
    }
    let mut body = Body::new(1);
    let apply = ticks(&mut body, 40, "box 5");
    body.line(&format!("tail {apply}"));
    functions += &format!("fn as_tail(stop.0: int) -> tobj {{\n{}}}\n", body.text);
    functions += "\
fn run_int(stop.0: int, u.1: unit) -> tobj {
  let n.2: int = call as_int(stop.0)
  let r.3: tobj = box n.2
  return r.3
}
fn run_float(stop.0: int, u.1: unit) -> tobj {
  let x.2: float = call as_float(stop.0)
  let r.3: tobj = box x.2
  return r.3
}
fn run_pair(stop.0: int, u.1: unit) -> tobj {
  let (n.2: int, x.3: float) = call as_pair(stop.0)
  let r.4: tobj = box n.2
  return r.4
}
fn run_tail(stop.0: int, u.1: unit) -> tobj {
  tail call as_tail(stop.0)
}
";
    let runs = [
        ("run_int", "int"),
        ("run_float", "float"),
        ("run_pair", "int"),
        ("run_tail", "int"),
    ];
    for (stop, out) in [(99, "5\n2.5\n5\n5\n"), (19, "0\n0.0\n0\n0\n")] {
        let text = catching(&runs, stop) + &functions;
        agree(&text);
        assert_eq!(native(&text), (out.to_string(), Ok(None)), "stop = {stop}");
    }
}

#[test]
fn an_abort_in_any_chunk_releases_the_unpassed_arguments() {
    // 40個の引数の所で、10番目 (最初の区切り)、20番目 (真ん中の区切り)、35番目 (最後の区切り) の矢印がpanicし、
    // `try_panic`が捕まえる。区切りの後の手放しの鎖が渡していない引数を手放すので、censusはきれいである。
    // 巻き戻すフレームは、`yield_abort`の地点で中断を始めた節`panicked$entry`、panicした`tick`、入れ子の
    // `eml$apply$k`のうち矢印より外の段 (最初の区切りで6段、真ん中の区切りで12段、最後の8個の区切りで5段)、所の
    // `chain`である。末尾の所の`chain`は、最後でない区切りの間はスタックにあるので鎖の終わりで数え、最後の区切りの
    // 中では末尾呼び出しで置き換わっているので数えない。末尾でない所では、地点の後始末がいつも数える
    // (docs/spec/native.mdの「検査モード」)
    for (tail, frames) in [(false, [9, 15, 8]), (true, [9, 15, 7])] {
        let mut body = Body::new(2);
        let apply = ticks(&mut body, 40, "box 5");
        if tail {
            body.line(&format!("tail {apply}"));
        } else {
            let r = body.bind("r", "tobj", &apply);
            body.line(&format!("return {r}"));
        }
        let chain = format!(
            "fn chain(stop.0: int, u.1: unit) -> tobj {{\n{}}}\n",
            body.text
        );
        for (stop, frames) in [9, 19, 34].into_iter().zip(frames) {
            let text = catching(&[("chain", "int")], stop) + &chain;
            let (out, stats) = crate::common::native::run_lir_stats(&text);
            let stats =
                stats.unwrap_or_else(|error| panic!("tail = {tail}, stop = {stop}: {error}"));
            assert_eq!(out, "0\n", "tail = {tail}, stop = {stop}");
            assert_eq!(
                stats.unwound_frames, frames,
                "tail = {tail}, stop = {stop}: {stats:?}"
            );
        }
    }
}

/// `s.0`、`t.1`、`b.2`をつないで出力する`join3`。2つの文字列は`++`が受け取る参照である。
const JOIN3: &str = "\
fn join3(s.0: obj, t.1: obj, b.2: tobj) -> unit {
  let y.3: int = unbox b.2
  decref b.2
  let m.4: obj = extern \"core.Prelude.Show Int.show\"(y.3)
  let r.5: obj = extern \"core.Prelude.++\"(s.0, t.1)
  let q.6: obj = extern \"core.Prelude.++\"(r.5, m.4)
  let u.7: unit = extern std.Prelude.println(q.6)
  return u.7
}
";

#[test]
fn a_partial_application_waits_for_the_rest() {
    // `apply &join3(s.2)`は、静的なクロージャを呼ぶ値に持ち、さらに2つを待つPAPを作る。それを呼ぶのは`eml$pap$2`である。
    // `closure greet(s.2, 10)`を`t.3`に適用すると、捕まえた値を持つクロージャを呼ぶ値に持ち、さらに1つを待つPAPが
    // できる。1回だけ適用したPAPは最後の参照なので、アダプタは欄の参照を呼ぶ先へ移して箱を空ける。2回適用したPAPは
    // 1回目に共有なので、アダプタは`callee`と引数を`dup`してからPAPを手放す。どちらを誤っても、`++`で作った`s.2`か
    // クロージャが漏れるか二重に手放され、censusか検査モードと速いモードの比べが見つける
    let head = "\
fn entry$main() -> unit {
  let a.0: obj = const \"a\"
  let b.1: obj = const \"b\"
  let s.2: obj = extern \"core.Prelude.++\"(a.0, b.1)
";
    let first = "\
  let c.4: obj = const \"c\"
  let x.5: tobj = box 1
";
    let second = "\
  let d.7: obj = const \"d\"
  let y.8: tobj = box 2
  let v.9: unit = apply p.3(d.7, y.8)
  return v.9
}
";
    let made = "  let p.3: tobj = apply &join3(s.2)\n";
    for ending in [Ending::Let, Ending::Tail] {
        let apply = "apply p.3(c.4, x.5)";
        let tail = match ending {
            Ending::Let => format!("  let u.6: unit = {apply}\n  return u.6\n}}\n"),
            Ending::Tail => format!("  tail {apply}\n}}\n"),
        };
        let text = format!("entry entry$main\n{JOIN3}{head}{made}{first}{tail}");
        agree(&text);
        assert_eq!(native(&text), ("abc1\n".to_string(), Ok(None)));
    }
    let text = format!(
        "entry entry$main\n{JOIN3}{head}{made}  dup p.3\n{first}  let u.6: unit = apply p.3(c.4, x.5)\n{second}"
    );
    agree(&text);
    assert_eq!(native(&text), ("abc1\nabd2\n".to_string(), Ok(None)));

    // 引数`t.3`は即値なので、共有の道の`dup`はそれを数えない
    let closure = "\
  let t.3: tobj = box 1000
  let c.4: tobj = closure greet(s.2, 10)
  let p.5: tobj = apply c.4(t.3)
";
    let main = |shared: &str, rest: &str| {
        format!(
            "entry entry$main\n{GREET}{}{closure}{shared}  let x.6: tobj = box 5\n  let u.7: unit = apply p.5(x.6)\n{rest}",
            head.replace("const \"a\"", "const \"n=\"")
                .replace("const \"b\"", "const \"4\"")
        )
    };
    let text = main("", "  return u.7\n}\n");
    agree(&text);
    assert_eq!(native(&text), ("n=41015\n".to_string(), Ok(None)));
    let text = main(
        "  dup p.5\n",
        "  let y.8: tobj = box 6\n  let v.9: unit = apply p.5(y.8)\n  return v.9\n}\n",
    );
    agree(&text);
    assert_eq!(native(&text), ("n=41015\nn=41016\n".to_string(), Ok(None)));
}

/// 3つの文字列と`d.3`をつないで出力する`join4`。
const JOIN4: &str = "\
fn join4(a.0: obj, b.1: obj, c.2: obj, d.3: tobj) -> unit {
  let y.4: int = unbox d.3
  decref d.3
  let m.5: obj = extern \"core.Prelude.Show Int.show\"(y.4)
  let r.6: obj = extern \"core.Prelude.++\"(a.0, b.1)
  let q.7: obj = extern \"core.Prelude.++\"(r.6, c.2)
  let z.8: obj = extern \"core.Prelude.++\"(q.7, m.5)
  let u.9: unit = extern std.Prelude.println(z.8)
  return u.9
}
";

#[test]
fn a_partial_application_of_a_partial_application() {
    // PAPを部分適用したPAPの呼ぶ値はPAPなので、外のアダプタは内のPAPのコードを`closure_code`で読んで呼び、内の
    // アダプタが`join4`を呼ぶ。外のPAPを2回適用するので、1回目はどのPAPも共有の道を、2回目はどれも最後の参照の道を
    // 通る。`ones`は`apply`を1つずつ重ね、さらに3つ、2つを待つPAP (`eml$pap$3`、`eml$pap$2`) を作る。`twos`は2つの
    // 引数を1つの`apply`で渡し、`eml_rt_pap`が2つのPAPの鎖を作って、その上にさらに1つを待つPAPを重ねる
    let head = "\
fn entry$main() -> unit {
  let a.0: obj = const \"a\"
  let b.1: obj = const \"b\"
  let s.2: obj = extern \"core.Prelude.++\"(a.0, b.1)
  let c.3: obj = const \"c\"
  let e.4: obj = const \"d\"
  let t.5: obj = extern \"core.Prelude.++\"(c.3, e.4)
";
    let tail = "\
  dup q.7
  let x.9: tobj = box 1
  let u.10: unit = apply q.7({first}x.9)
  let y.11: tobj = box 2
  let v.12: unit = apply q.7({second}y.11)
  return v.12
}
";
    let ones = "\
  let p.6: tobj = apply &join4(s.2)
  let q.7: tobj = apply p.6(t.5)
  let f.8: obj = const \"e\"
  let g.13: obj = const \"f\"
";
    let twos = "\
  let p.6: tobj = apply &join4(s.2, t.5)
  let f.8: obj = const \"!\"
  let q.7: tobj = apply p.6(f.8)
";
    for (made, first, second, out) in [
        (ones, "f.8, ", "g.13, ", "abcde1\nabcdf2\n"),
        (twos, "", "", "abcd!1\nabcd!2\n"),
    ] {
        let text = format!(
            "entry entry$main
{JOIN4}{head}{made}{}",
            tail.replace("{first}", first).replace("{second}", second)
        );
        agree(&text);
        assert_eq!(native(&text), (out.to_string(), Ok(None)));
    }
}

#[test]
fn a_lin_closure_stays_lin_through_a_partial_application() {
    // 鎖のどのPAPの`lin`ビットも、`callee`のものである。代役は関数の結果から呼ぶ値の欄をたどり、PAPの`lin`ビットを
    // 外から順に、最後にクロージャのものを記録する。`lin`のクロージャから作ったどのPAPも`lin`のままで、`lin`でない
    // ものはそうでない
    let text = "\
entry entry$main
fn k(n.0: int, a.1: tobj, b.2: tobj, c.3: tobj) -> tobj {
  decref a.1
  decref b.2
  return c.3
}
fn entry$main() -> unit {
  return ()
}
fn unr(n.0: int) -> tobj {
  let c.1: tobj = closure k(n.0)
  let a.2: tobj = box 1
  let p.3: tobj = apply c.1(a.2)
  let b.4: tobj = box 2
  let q.5: tobj = apply p.3(b.4)
  return q.5
}
fn lin(n.0: int) -> tobj lin {
  let c.1: tobj lin = closure k(n.0)
  let a.2: tobj = box 1
  let p.3: tobj lin = apply c.1(a.2)
  let b.4: tobj = box 2
  let q.5: tobj lin = apply p.3(b.4)
  return q.5
}
fn once(n.0: int) -> tobj lin {
  let c.1: tobj lin = closure k(n.0)
  let a.2: tobj = box 1
  let p.3: tobj lin = apply c.1(a.2)
  return p.3
}
fn both(n.0: int) -> tobj lin {
  let c.1: tobj lin = closure k(n.0)
  let a.2: tobj = box 1
  let b.3: tobj = box 2
  let p.4: tobj lin = apply c.1(a.2, b.3)
  return p.4
}
";
    for (name, lin, links) in [
        ("unr", false, 2),
        ("lin", true, 2),
        ("once", true, 1),
        ("both", true, 2),
    ] {
        let (finished, record) = visit(text, name, chain_lins, Vec::<bool>::new());
        finished.unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(record, vec![lin; links + 1], "{name}");
    }
    // `lin`のPAPを最後まで適用すると、`k`の結果が返る
    let text = "\
entry entry$main
fn k(s.0: obj, a.1: tobj, b.2: obj) -> unit {
  decref a.1
  let r.3: obj = extern \"core.Prelude.++\"(s.0, b.2)
  let u.4: unit = extern std.Prelude.println(r.3)
  return u.4
}
fn entry$main() -> unit {
  let a.0: obj = const \"l\"
  let b.1: obj = const \"in\"
  let s.2: obj = extern \"core.Prelude.++\"(a.0, b.1)
  let c.3: tobj lin = closure k(s.2)
  let x.4: tobj = box 1
  let p.5: tobj lin = apply c.3(x.4)
  let e.6: obj = const \"!\"
  tail apply p.5(e.6)
}
";
    agree(text);
    assert_eq!(native(text), ("lin!\n".to_string(), Ok(None)));
}

/// 代役。試す関数を`int`の5で呼んでPAPを1つ受け、走査する語が3つの間は呼ぶ値の欄 (PAPの欄の1番) をたどって、
/// 通ったPAPと最後の呼ぶ値の`lin`ビットを順に記録し、PAPを手放す。手放せなければ記録を空にする。
///
/// # Safety
/// `visit`が走らせる代役である。
unsafe fn chain_lins(ctx: *mut Ctx<Fast>, visit: &mut Visit<Vec<bool>>) {
    // SAFETY: 代役の中で、受け取った`ctx`で呼び、関数の呼び出しをまたいで`ctx`への参照を持たない。たどる語は、
    // 受け取ったPAPが持つ生きている物体である
    unsafe {
        let mut argv = [5u64];
        call_visited(ctx, visit, &mut argv);
        let pap = argv.as_ptr().cast::<Word>().read();
        // 代役の中のpanicはプロセスを止めるので、読めなければ記録をそこで止め、テストが長さの違いで見つける
        let heap = (*ctx).heap();
        let mut w = pap;
        while let Ok(meta) = heap.meta(w) {
            visit.record.push(meta.lin());
            match heap.field(w, layout::data_first(3, false) + 1) {
                Ok(callee) if meta.scan() == 3 => w = callee,
                _ => break,
            }
        }
        if (*ctx).heap_mut().decref(pap).is_err() {
            visit.record.clear();
        }
    }
}

const SHOW_FLOAT: &str = "\
fn show(x.0: float) -> unit {
  let s.1: obj = extern \"core.Prelude.Show Float.show\"(x.0)
  let u.2: unit = extern std.Prelude.println(s.1)
  return u.2
}
";

/// 捕まえた`float`は生の語のまま持つので、箱を作らない。箱は一様な引数と結果の2つだけである
/// (docs/spec/object-model.mdの「クロージャ」)。
#[test]
fn a_closure_keeps_a_float_capture_raw() {
    let text = format!(
        "\
entry main
fn main() -> unit {{
  let c.0: tobj = closure scale(2.5)
  let b.1: tobj = box 4.0
  let r.2: tobj = apply c.0(b.1)
  let x.3: float = unbox r.2
  decref r.2
  tail call show(x.3)
}}
fn scale(k.0: float, x.1: tobj) -> tobj {{
  let y.2: float = unbox x.1
  decref x.1
  let z.3: float = extern \"core.Prelude.Num Float.*\"(k.0, y.2)
  let r.4: tobj = box z.3
  return r.4
}}
{SHOW_FLOAT}"
    );
    let (out, stats) = crate::common::native::run_lir_stats(&text);
    let stats = stats.unwrap();
    assert_eq!(out, "10.0\n");
    assert_eq!(stats.boxes, 2, "{stats:?}");
}

/// 値として使う構築子は型ごとのinstance (`$con$Some@[Int]`) で、一様なABIを持つので、`apply`は変換しない
/// (docs/spec/lir.mdの「関数の ABI」)。`box`は`apply`に渡す`Int`の箱で、`Some`のフィールドはその箱をそのまま受ける。
#[test]
fn a_constructor_value_applied_through_apply_does_not_convert() {
    let text = "data Box a = | Box a\n\nhide : Int -> a -> <Panic> Box a\nhide n x = if n <= 0 then Box x else hide (n - 1) x\n\nget : Option Int -> Int\nget o = match o with\n  | Some n -> n\n  | None -> 0\n\nloop : (Int -> Option Int) -> Int -> Int -> <Panic> Int\nloop f i acc = if i == 0 then acc else loop f (i - 1) (acc + get (f i))\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let Box f = hide 0 Some\n  println (show (loop f 1000 0))";
    let (out, result) = crate::common::native::run_stats(text);
    assert_eq!(out, "500500\n", "{result:?}");
    let stats = result.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!((stats.boxes, stats.unboxes), (1000, 1000), "{stats:?}");
}

/// 構造体を1つ捕まえたクロージャは、その葉を生の語で持つ。捕まえた値より後ろの引数は一様な1語なので、`float`の引数を
/// 箱で受ける。
#[test]
fn a_closure_over_a_struct_capture_takes_a_float_argument() {
    let text = format!(
        "\
layout V {{ V(float, float) }}
entry main
fn main() -> unit {{
  let v.0: V{{float, float}} = con V #0(3.0, 4.0)
  let c.1: tobj = closure dot(v.0)
  let x.2: float = apply c.1(2.0)
  let u.3: unit = call show(x.2)
  return u.3
}}
internal uniform from 1 fn dot(v.0: V{{float, float}}, k.1: float) -> float {{
  unpack v.0 V #0(x.2: float, y.3: float)
  let s.4: float = extern \"core.Prelude.Num Float.+\"(x.2, y.3)
  let p.5: float = extern \"core.Prelude.Num Float.*\"(s.4, k.1)
  return p.5
}}
{SHOW_FLOAT}"
    );
    let (out, stats) = crate::common::native::run_lowered_stats(&text);
    stats.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(out, "14.0\n");
}

/// `MAKE_ADD`の`make`が返すクロージャ。`int`の捕獲を生の語で持ち、後の引数を一様に受ける。
const MAKE_ADD: &str = "\
fn make(x.0: tobj) -> tobj {
  let n.1: int = unbox x.0
  decref x.0
  let c.2: tobj = closure add(n.1)
  return c.2
}
fn add(a.0: int, s.1: obj, b.2: tobj) -> unit {
  let y.3: int = unbox b.2
  decref b.2
  let n.4: int = extern \"core.Prelude.Num Int.+\"(a.0, y.3)
  let m.5: obj = extern \"core.Prelude.Show Int.show\"(n.4)
  let r.6: obj = extern \"core.Prelude.++\"(s.1, m.5)
  let u.7: unit = extern std.Prelude.println(r.6)
  return u.7
}
";

/// 1つの`apply`が`make`と、`make`の返すクロージャの両方に引数を渡す。余る引数は適用が預かる。`leave`の中で`exit`
/// すると、巻き戻しは預かった参照の引数を手放す。参照の引数は`++`で作った文字列なので、手放さなければ検査モードが
/// リークとして報告する。余る引数が2つあるので、巻き戻しは`leave`のフレームと、残る引数ごとの補助のフレーム2つを外す
/// (docs/spec/native.mdの「関数の値」)。
#[test]
fn apply_rest_releases_its_reference_arguments_on_unwinding() {
    let text = format!(
        "\
entry main
fn main() -> unit {{
  let s.0: obj = const \"sum \"
  let a.1: tobj = box 1
  let b.2: tobj = box 2
  let u.3: unit = apply &make(a.1, s.0, b.2)
  return u.3
}}
{MAKE_ADD}"
    );
    let (out, stats) = crate::common::native::run_lir_stats(&text);
    stats.unwrap();
    assert_eq!(out, "sum 3\n");

    let exiting = format!(
        "\
entry main
fn main() -> unit {{
  let a.0: obj = const \"sum\"
  let b.1: obj = const \" \"
  let s.2: obj = extern \"core.Prelude.++\"(a.0, b.1)
  let x.3: tobj = box 1
  let y.4: tobj = box 2
  tail apply &leave(x.3, s.2, y.4)
}}
fn leave(x.0: tobj) -> tobj {{
  let z.1: unit = extern std.Prelude.exit(3)
  let n.2: int = unbox x.0
  decref x.0
  let c.3: tobj = closure add(n.2)
  return c.3
}}
{MAKE_ADD}"
    );
    let (out, stats) = crate::common::native::run_lir_stats(&exiting);
    let stats = stats.unwrap();
    assert_eq!(out, "");
    assert_eq!(stats.unwound_frames, 3, "{stats:?}");
}
