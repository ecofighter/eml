use crate::common::{check_full, check_short, check_text};

#[test]
fn operations_have_the_row_of_their_effect() {
    let text = "effect Log where\n  log : String -> String -> Unit\n  never fail : String -> a\n\nwarn : String -> <Log> Unit\nwarn m = log \"warn\" m\n\nstop : Unit -> <Log> Int\nstop () = fail \"no\"";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    log : String -> poly0 String -> <Log> Unit
    fail : String -> <Log> a
    warn : String -> <Log> Unit
      m@6:6 : String
    stop : Unit -> <Log> Int
    ");
}

#[test]
fn an_unhandled_operation_is_not_in_the_row() {
    let text = "effect Ask where\n  ask : Unit -> Int\n\nmain : Unit -> <IO> Unit\nmain () = println (show (ask ()))";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    ask : Unit -> <Ask> Int
    main : Unit -> <IO> Unit
    ---
    E2002 5:26 `ask` performs `Ask`, which the signature of `main` does not allow
      5:26 this call performs `Ask`
      4:8 the row of this signature does not include it
      help: add `Ask` to the row of the signature of `main`, as in `-> <Ask> ...`
    ");
}

#[test]
fn operations_are_values_and_can_be_partially_applied() {
    let text = "effect Log where\n  log : String -> String -> Unit\n\neach : (String -> <e> Unit) -> <e> Unit\neach f = f \"a\"\n\nrun : Unit -> <Log> Unit\nrun () =\n  let info = log \"info\"\n  each info\n  each (log \"warn\")";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    log : String -> poly0 String -> <Log> Unit
    each : (poly0 String -> <e> Unit) -> <e> Unit
      f@5:6 : poly0 String -> <e> Unit
    run : Unit -> <Log> Unit
      info@9:7 : String -> <Log> Unit
    ");
}

#[test]
fn a_handler_removes_its_effect_and_types_the_continuation() {
    let text = "effect Ask where\n  ask : String -> Int\n\nrun : Unit -> <Ask, IO, Panic> Int\nrun () =\n  let n = ask \"n\"\n  println \"asked\"\n  n + 1\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let total =\n    handle run () with\n      | ctl ask key k -> k 41\n      | return x -> show x\n  println total";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    ask : String -> <Ask> Int
    run : Unit -> <Ask, IO, Panic> Int
      n@6:7 : Int
    main : Unit -> <IO, Panic> Unit
      total@12:7 : String
      key@14:17 : String
      k@14:21 : once Int -> <IO, Panic> String
      x@15:16 : Int
    ");
}

/// 節の `k` は普通の関数型である。状態のある handler では2引数で、row は最後の矢印に付く (docs/spec/effects.md)。
#[test]
fn a_continuation_is_a_function() {
    let stateless = "effect Ask where\n  ask : Unit -> Int\n\nrun : Unit -> <IO> String\nrun () =\n  handle ask () with\n    | ctl ask () k -> k 1\n    | return x -> show x";
    let stateful = "effect Tick where\n  tick : Unit -> Int\n\nrun : Unit -> <Panic> Int\nrun () =\n  handle tick () from \"s\" with\n    | ctl tick () k st -> k 1 st\n    | return x _ -> x";
    insta::assert_snapshot!(check_text(stateless), @"
    -- Main
    ask : Unit -> <Ask> Int
    run : Unit -> <IO> String
      k@7:18 : once Int -> <IO> String
      x@8:14 : Int
    ");
    insta::assert_snapshot!(check_text(stateful), @"
    -- Main
    tick : Unit -> <Tick> Int
    run : Unit -> <Panic> Int
      k@7:19 : once Int -> once String -> <Panic> Int
      st@7:21 : String
      x@8:14 : Int
    ");
}

/// 状態のある `multi` の `k` を部分適用したクロージャは、`Lin` の値を捕まえると1回しか呼べない (docs/spec/effects.md)。
#[test]
fn a_partial_continuation_capturing_a_linear_value_is_linear() {
    let text = "import std.FileIn\neffect Pick where\n  multi pick : Unit -> FileIn.FileIn\n\nrun : Unit -> <IO> Unit\nrun () =\n  handle pick () from () with\n    | ctl pick () k st ->\n        let g = k (FileIn.open \"a\")\n        g st\n        g st\n    | return f _ -> FileIn.close f";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    pick : Unit -> <Pick> FileIn
    run : Unit -> <IO> Unit
      k@8:19 : FileIn -> once Unit -> <IO> Unit
      st@8:21 : Unit
      g@9:13 : once Unit -> <IO> Unit
      f@12:14 : FileIn
    ---
    E3002 11:9 `g` must be used exactly once, but it is used more than once
      11:9 used again here
      10:9 first used here
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
    ");
}

/// 状態のある `once` の操作の `k v` は、状態を受ける関数も `Lin` になるので2回呼べない。`m₂` が `m` を受けることの確認
/// (docs/spec/effects.md)。
#[test]
fn a_partial_continuation_of_a_once_operation_with_a_state_is_linear() {
    let text = "effect Ask where\n  ask : Unit -> Int\n\nrun : Unit -> <Panic> Int\nrun () =\n  handle ask () from 0 with\n    | ctl ask () k st ->\n        let g = k 1\n        let a = g st\n        let b = g st\n        a + b\n    | return x _ -> x";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    ask : Unit -> <Ask> Int
    run : Unit -> <Panic> Int
      k@7:18 : once Int -> once Int -> <Panic> Int
      st@7:20 : Int
      g@8:13 : once Int -> <Panic> Int
      a@9:13 : Int
      b@10:13 : Int
      x@12:14 : Int
    ---
    E3002 10:17 `g` must be used exactly once, but it is used more than once
      10:17 used again here
      9:17 first used here
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
    ");
}

#[test]
fn type_variables_of_an_operation_are_rigid_in_its_clause() {
    let text = "effect Pick where\n  pick : a -> a -> a\n\nfirst : Unit -> Int\nfirst () =\n  handle pick 1 2 with\n    | ctl pick x y k -> k x\n\nwrong : Unit -> Int\nwrong () =\n  handle pick 1 2 with\n    | ctl pick x y k -> k 0";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    pick : a -> poly1 a -> <Pick> a
      kinds: a <= Unr
    first : Unit -> Int
      $r@6:3 : Int
      x@7:16 : a
      y@7:18 : a
      k@7:20 : once a -> Int
    wrong : Unit -> Int
      $r@11:3 : Int
      x@12:16 : a
      y@12:18 : a
      k@12:20 : once a -> Int
    ---
    E2001 12:27 mismatched types
      12:27 expected `a`, found `Int`
      12:25 argument 1 of `k`
    ");
}

#[test]
fn drop_takes_any_value_and_a_non_function_cannot_be_called() {
    let text = "f : Int -> Int\nf n =\n  drop n\n  n 1";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    f : Int -> Int
      n@2:3 : Int
    ---
    E2001 4:5 `n` is not a function
      4:5 unexpected argument
    ");
}

#[test]
fn the_body_of_a_handler_may_perform_only_the_handled_effect_and_the_outer_row() {
    let text = "effect Ask where\n  ask : Unit -> Int\n\nnoisy : Unit -> <IO> Int\nnoisy () =\n  println \"x\"\n  1\n\nf : Unit -> Int\nf () =\n  handle noisy () with\n    | ctl ask () k -> k 1";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    ask : Unit -> <Ask> Int
    noisy : Unit -> <IO> Int
    f : Unit -> Int
      $r@11:3 : Int
      k@12:18 : once Int -> Int
    ---
    E2002 11:10 `noisy` performs `IO`, which the signature of `f` does not allow
      11:10 this call performs `IO`
      9:5 the row of this signature does not include it
      help: add `IO` to the row of the signature of `f`, as in `-> <IO> ...`
    ");
}

#[test]
fn a_continuation_of_a_once_operation_must_be_used_exactly_once() {
    let text = "effect Ask where\n  ask : Unit -> Int\n\ntwice : Unit -> <Panic> Int\ntwice () =\n  handle ask () with\n    | ctl ask () k -> k 1 + k 2\n\nunused : Unit -> Int\nunused () =\n  handle ask () with\n    | ctl ask () k -> 0\n\ndiscarded : Unit -> Int\ndiscarded () =\n  handle ask () with\n    | ctl ask () _ -> 0\n\ncaptured : Unit -> <Ask> Int\ncaptured () =\n  handle ask () with\n    | ctl ask () k ->\n        handle ask () with\n          | ctl ask () inner -> k (inner 1)";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    ask : Unit -> <Ask> Int
    twice : Unit -> <Panic> Int
      $r@6:3 : Int
      k@7:18 : once Int -> <Panic> Int
    unused : Unit -> Int
      $r@11:3 : Int
      k@12:18 : once Int -> Int
    discarded : Unit -> Int
      $r@16:3 : Int
    captured : Unit -> <Ask> Int
      $r@21:3 : Int
      k@22:18 : once Int -> <Ask> Int
      $r@23:9 : Int
      inner@24:24 : once Int -> <Ask> Int
    ---
    E3002 7:29 `k` must be used exactly once, but it is used more than once
      7:29 used again here
      7:23 first used here
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
    E3005 12:5 the continuation `k` of a `once` operation must be called or dropped
      12:5 this clause
      12:18 `k` is bound here
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: call `k` or `drop k` on every path
    E3004 17:18 a linear value cannot be discarded with `_`
      17:18 this pattern discards it
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: bind it to a name and pass the name to `drop`
    E3001 22:18 `k` must be used exactly once, but an operation clause captures it
      22:18 `k` is bound here
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      note: an operation clause runs each time its operation is performed
    ");
}

#[test]
fn a_closure_capturing_a_continuation_cannot_be_used_twice() {
    let text = "effect Ask where\n  ask : Unit -> Int\n\ntwice : (Int -> Int) -> Int\ntwice f = f (f 0)\n\ng : Unit -> Int\ng () =\n  handle ask () with\n    | ctl ask () k -> twice (fn n -> k n)";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    ask : Unit -> <Ask> Int
    twice : (Int -> Int) -> Int
      kinds: (Int -> Int) <= Unr
      f@5:7 : Int -> Int
    g : Unit -> Int
      $r@9:3 : Int
      k@10:18 : once Int -> Int
      n@10:33 : Int
    ---
    E3001 10:23 a linear value is passed to `twice`, which may use it more than once or not at all
      10:23 `twice` is used here
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
    ");
}

#[test]
fn a_body_with_a_reported_error_does_not_report_linear_values() {
    let text = "effect Ask where\n  ask : Unit -> Int\n\nf : Unit -> Int\nf () =\n  handle ask () with\n    | ctl ask () k -> k";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    ask : Unit -> <Ask> Int
    f : Unit -> Int
      $r@6:3 : Int
      k@7:18 : once Int -> Int
    ---
    E2001 7:23 mismatched types
      7:23 expected `Int`, found `once Int -> Int`
      note: each clause of a handler must have the type of the whole `handle` expression
    ");
}

#[test]
fn a_continuation_cannot_pass_through_a_polymorphic_operation_parameter() {
    let text = "effect Ask where\n  ask : Unit -> Int\n\neffect Sink where\n  sink : a -> Unit\n\neffect Pair where\n  pair : a -> (a -> a -> b) -> b\n\nsunk : Unit -> <Sink> Int\nsunk () =\n  handle ask () with\n    | ctl ask () k ->\n        sink k\n        0\n\npaired : Unit -> <Pair, Panic> Int\npaired () =\n  handle ask () with\n    | ctl ask () k ->\n        let f = pair 1 (fn x y -> fn u -> k (x + y))\n        f ()";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    ask : Unit -> <Ask> Int
    sink : a -> <Sink> Unit
      kinds: a <= Unr
    pair : a -> poly1 (a -> a -> b) -> <Pair> b
      kinds: a <= Unr, (a -> a -> b) <= Unr, (a -> b) <= Unr, b <= Unr
    sunk : Unit -> <Sink> Int
      $r@12:3 : Int
      k@13:18 : once Int -> <Sink> Int
    paired : Unit -> <Pair, Panic> Int
      $r@19:3 : Int
      k@20:18 : once Int -> <Pair, Panic> Int
      f@21:13 : once Unit -> <Panic, Pair> Int
      x@21:28 : Int
      y@21:30 : Int
      u@21:38 : Unit
    ---
    E3001 14:9 a linear value is passed to `sink`, which may use it more than once or not at all
      14:9 `sink` is used here
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
    E3001 21:17 a linear value is passed to `pair`, which may use it more than once or not at all
      21:17 `pair` is used here
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
    ");
}

#[test]
fn a_clause_dropped_by_an_error_does_not_cause_linear_misuse() {
    let text = "effect Ask where\n  ask : Unit -> Int\n\neffect Log where\n  log : String -> Unit\n\nf : Unit -> Int\nf () =\n  handle ask () with\n    | ctl ask () k ->\n        handle 1 with\n          | ctl log m k2 -> k2 ()\n          | return x -> x\n          | return y -> k y";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    ask : Unit -> <Ask> Int
    log : String -> <Log> Unit
    f : Unit -> Int
      $r@9:3 : Int
      k@10:18 : once Int -> Int
      m@12:21 : String
      k2@12:23 : once Unit -> Int
      x@13:20 : Int
    ---
    E1014 14:11 this handler has more than one `return` clause
      14:11 another `return` clause
      13:11 the first `return` clause
    ");
}

#[test]
fn type_parameters_of_an_effect_are_not_fixed_to_unr() {
    let text = "effect State s where\n  get : Unit -> s\n  put : s -> Unit\n\neffect Store s where\n  store : a -> s -> Unit\n\ncounter : Unit -> <State Int, Panic> Int\ncounter () =\n  put (get () + 1)\n  get ()";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    get : Unit -> <State s> s
    put : s -> <State s> Unit
    store : a -> poly1 s -> <Store s> Unit
      kinds: a <= Unr
    counter : Unit -> <State Int, Panic> Int
    ");
}

#[test]
fn type_arguments_of_a_performed_effect_must_match_the_row() {
    let text = "effect State s where\n  get : Unit -> s\n  put : s -> Unit\n\nwrong : Unit -> <State Int> Unit\nwrong () = put \"text\"";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    get : Unit -> <State s> s
    put : s -> <State s> Unit
    wrong : Unit -> <State Int> Unit
    ---
    E2001 6:12 `put` performs `State String`, but the row allows `State Int`
      6:12 this call performs `State String`
      note: the type arguments of an effect must match those in the row
    ");
}

#[test]
fn a_handler_takes_the_type_arguments_of_its_effect_from_the_body() {
    let text = "effect Reader r where\n  ask : Unit -> r\n\ngreeting : Unit -> <Reader String> String\ngreeting () = ask ()\n\nrun : Unit -> String\nrun () =\n  handle greeting () with\n    | ctl ask () k -> k \"x\"\n\nwrong : Unit -> String\nwrong () =\n  handle greeting () with\n    | ctl ask () k -> k 1";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    ask : Unit -> <Reader r> r
    greeting : Unit -> <Reader String> String
    run : Unit -> String
      $r@9:3 : String
      k@10:18 : once String -> String
    wrong : Unit -> String
      $r@14:3 : String
      k@15:18 : once String -> String
    ---
    E2001 15:25 mismatched types
      15:25 expected `String`, found `Int`
      15:23 argument 1 of `k`
    ");
}

#[test]
fn a_function_type_with_other_effect_arguments_is_a_mismatch() {
    // `f` を `drop` するのは、使わない引数の `Unr` の制約を `kinds:` の行に出さないため
    let text = "effect Reader r where\n  ask : Unit -> r\n\nrun : (Unit -> <Reader String> Int) -> Int\nrun f =\n  drop f\n  0\n\nnumber : Unit -> <Reader Int> Int\nnumber () = ask ()\n\napply_it : Unit -> Int\napply_it () = run number";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    ask : Unit -> <Reader r> r
    run : (poly0 Unit -> <Reader String> Int) -> Int
      f@5:5 : poly0 Unit -> <Reader String> Int
    number : Unit -> <Reader Int> Int
    apply_it : Unit -> Int
    ---
    E2001 13:19 mismatched types
      13:19 expected `Unit -> <Reader String> Int`, found `Unit -> <Reader Int | _> Int`
      13:15 argument 1 of `run`
    ");
}

#[test]
fn a_continuation_of_a_multi_operation_may_be_called_twice() {
    let text = "effect Choice where\n  multi choose : Unit -> Bool\n\nboth : Unit -> <Panic> Int\nboth () =\n  handle (if choose () then 1 else 2) with\n    | ctl choose () k -> k True + k False";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    choose : Unit -> <Choice> Bool
    both : Unit -> <Panic> Int
      $r@6:3 : Int
      k@7:21 : Bool -> <Panic> Int
    ");
}

#[test]
fn the_return_clause_of_a_multi_handler_cannot_capture_a_linear_value() {
    let text = "effect Ask where\n  ask : Unit -> Int\n\neffect Choice where\n  multi choose : Unit -> Bool\n\ncaptured : Unit -> <Panic> Int\ncaptured () =\n  handle ask () with\n    | ctl ask () k ->\n        handle (if choose () then 1 else 2) with\n          | ctl choose () c -> c True + c False\n          | return n -> k n";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    ask : Unit -> <Ask> Int
    choose : Unit -> <Choice> Bool
    captured : Unit -> <Panic> Int
      $r@9:3 : Int
      k@10:18 : once Int -> <Panic> Int
      c@12:27 : Bool -> <Panic> Int
      n@13:20 : Int
    ---
    E3006 11:9 `k` must be used exactly once, but it is kept alive across a call that may resume more than once
      11:9 this handle may perform `choose`, a `multi` operation
      13:11 the `return` clause captures `k`
      5:9 `choose` is declared `multi` here
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
      help: do not capture `k` in the `return` clause
    ");
}

/// `IO` は2回以上は再開しないエフェクトなので、`multi` の操作の節の中でも、`IO` を起こす呼び出しをまたいで線形の値を
/// 持ち越せる (docs/spec/types.md の「Kind」)。このテストは `Once` と `Never` を見分けない。多重度が `Once` であることは
/// `table` の単体テスト `io_is_once` が確かめる。
#[test]
fn a_linear_value_may_be_kept_across_an_io_call_in_a_multi_clause() {
    let text = "import std.FileIn\neffect Choice where\n  multi choose : Unit -> Bool\n\nsay : String -> <IO> Unit\nsay s = println s\n\nboth : Unit -> <IO, Panic> Int\nboth () =\n  handle (if choose () then 1 else 2) with\n    | ctl choose () k ->\n        let file = FileIn.open \"a\"\n        say \"x\"\n        FileIn.close file\n        k True + k False";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    choose : Unit -> <Choice> Bool
    say : String -> <IO> Unit
      s@6:5 : String
    both : Unit -> <IO, Panic> Int
      $r@10:3 : Int
      k@11:21 : Bool -> <IO, Panic> Int
      file@12:13 : FileIn
    ");
}

#[test]
fn the_return_clause_of_a_multi_handler_may_capture_an_unrestricted_value() {
    let text = "effect Choice where\n  multi choose : Unit -> Bool\n\ncaptured : Int -> <Panic> Int\ncaptured base =\n  handle (if choose () then 1 else 2) with\n    | ctl choose () c -> c True + c False\n    | return n -> n + base";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    choose : Unit -> <Choice> Bool
    captured : Int -> <Panic> Int
      base@5:10 : Int
      c@7:21 : Bool -> <Panic> Int
      n@8:14 : Int
    ");
}

#[test]
fn continuations_of_handlers_with_a_state_carry_the_state() {
    let text = "effect Ask where\n  ask : Unit -> Int\n\nf : Unit -> Int\nf () =\n  handle ask () from \"s\" with\n    | ctl ask () k st -> k 1 st\n    | return x st -> x\n\ng : Unit -> Int\ng () =\n  handle ask () from () with\n    | ctl ask () k st -> k 1 st\n    | return x st -> x";
    let dump = check_text(text);
    assert!(
        dump.contains("k@") && dump.contains(": once Int -> once String -> Int"),
        "{dump}"
    );
    assert!(dump.contains(": once Int -> once Unit -> Int"), "{dump}");
    assert!(!dump.contains("E2"), "{dump}");
}

#[test]
fn a_continuation_with_a_state_is_called_through_a_lambda_and_more_than_once() {
    let text = "effect Choose where\n  multi choose : Unit -> Bool\n\nf : Unit -> <Panic> Int\nf () =\n  handle (if choose () then 1 else 2) from 0 with\n    | ctl choose () k st ->\n        let again = fn c -> c True (st + 1)\n        again k + k False (st + 2)\n    | return x st -> x + st";
    let checked = eml_test_support::check(text);
    assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
}

#[test]
fn the_arity_of_a_continuation_follows_the_state_of_its_handler() {
    let text = "effect Ask where\n  ask : Unit -> Int\n\nmissing : Unit -> Int\nmissing () =\n  handle ask () from 0 with\n    | ctl ask () k st -> k st\n    | return x st -> x\n\nextra : Unit -> Int\nextra () =\n  handle ask () with\n    | ctl ask () k -> k 1 2";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    ask : Unit -> <Ask> Int
    missing : Unit -> Int
      k@7:18 : once Int -> once Int -> Int
      st@7:20 : Int
      x@8:14 : Int
      st@8:16 : Int
    extra : Unit -> Int
      $r@12:3 : Int
      k@13:18 : once Int -> Int
    ---
    E2001 7:26 mismatched types
      7:26 expected `Int`, found `once Int -> Int`
      note: each clause of a handler must have the type of the whole `handle` expression
    E2001 13:27 `k` takes 1 argument but 2 were given
      13:27 unexpected argument
    ");
}

#[test]
fn a_continuation_with_a_state_called_without_it_in_a_lambda_is_a_mismatch() {
    // ラムダの中の `c 1` は `c` に引数を1つだけ渡す。状態のある `k` を渡すと、`again k` が部分適用の関数になり、
    // 節の型と食い違う
    let text = "effect Ask where\n  ask : Unit -> Int\n\nf : Unit -> Int\nf () =\n  handle ask () from 0 with\n    | ctl ask () k st ->\n        let again = fn c -> c 1\n        again k\n    | return x _ -> x";
    insta::assert_snapshot!(check_full(text), @"
    E2001 9:9 mismatched types
      9:9 expected `Int`, found `once Int -> Int`
      note: each clause of a handler must have the type of the whole `handle` expression
    ");
}

#[test]
fn a_handler_of_an_unknown_effect_still_checks_its_initial_state() {
    let text = "f : Unit -> <Panic> Int\nf () =\n  handle 1 from (1 + \"a\") with\n    | ctl nope () k st -> k 1 st\n    | return x st -> x";
    let checked = eml_test_support::check(text);
    let codes: Vec<String> = checked
        .diagnostics
        .iter()
        .map(|d| d.code.to_string())
        .collect();
    assert!(codes.contains(&"E1001".to_string()), "{codes:?}");
    assert!(codes.contains(&"E2001".to_string()), "{codes:?}");
}

#[test]
fn operations_of_a_duplicate_effect_do_not_cascade() {
    // 重複したエフェクトの操作 `y` は使えない印を持つ。使えると、`f` の row にない `E` として E2002 が連鎖する
    let text = "effect E where\n  x : Unit -> Int\neffect E where\n  y : Unit -> Int\n\nf : Unit -> Int\nf () = y ()";
    let checked = eml_test_support::check(text);
    assert_eq!(
        eml_test_support::short(checked.files(), &checked.diagnostics),
        ["E1003 3:8 `E` is defined more than once"]
    );
}

/// 線形性だけが食い違う E2001 は、`Lin` の矢印に `once` を付けて書くので、note を足さなくても食い違いが読める
/// (docs/spec/types.md の「Kind の書き出し」)。
#[test]
fn a_linear_arrow_is_displayed_as_once() {
    let text = "data Box =\n  | Box (Int -> Int)\n  | Done\n\neffect Ask where\n  ask : Unit -> Int\n\npick : Bool -> Box -> Int\npick c b =\n  match b with\n    | Box g ->\n        handle ask () with\n          | ctl ask () k ->\n              match Box k with\n                | Box h -> h 1\n                | Done -> 0\n          | return x -> x\n    | Done -> 0";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    ask : Unit -> <Ask> Int
    pick : Bool -> poly0 Box -> Int
      c@9:6 : Bool
      b@9:8 : Box
      g@11:11 : Int -> Int
      k@13:24 : once Int -> Int
      h@15:23 : Int -> Int
      x@17:20 : Int
    ---
    E2001 14:25 mismatched types
      14:25 expected `Int -> Int`, found `once Int -> Int`
      14:21 argument 1 of `Box`
    ");
}

/// 線形性の食い違いが大きな型の中にあっても、`once` は入れ子の矢印に付く。
#[test]
fn a_linear_arrow_nested_in_a_tuple_is_displayed_as_once() {
    let text = "data Box =\n  | Box (Int -> Int)\n  | Done\n\ndata Pair =\n  | Pair (Int -> Int, Int)\n\neffect Ask where\n  ask : Unit -> Int\n\npick : Bool -> Box -> Int\npick c b =\n  match b with\n    | Box g ->\n        handle ask () with\n          | ctl ask () k ->\n              match Pair (k, 1) with\n                | Pair (f, n) -> f n\n          | return x -> x\n    | Done -> 0";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    ask : Unit -> <Ask> Int
    pick : Bool -> poly0 Box -> Int
      c@12:6 : Bool
      b@12:8 : Box
      g@14:11 : Int -> Int
      k@16:24 : once Int -> Int
      f@18:25 : Int -> Int
      n@18:28 : Int
      x@19:20 : Int
    ---
    E2001 17:26 mismatched types
      17:26 expected `(Int -> Int, Int)`, found `(once Int -> Int, Int)`
      17:21 argument 1 of `Pair`
    ");
}

#[test]
fn once_arrows_in_argument_position_are_parenthesized() {
    let text = "effect Ask where\n  ask : Unit -> Int\n\nkeep : ((once Int -> Int) -> Int) -> Int\nkeep g = handle ask () with\n  | ctl ask () k -> g k\n  | return x -> x";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    ask : Unit -> <Ask> Int
    keep : ((once Int -> Int) -> Int) -> Int
      kinds: ((once Int -> Int) -> Int) <= Unr
      g@5:6 : (once Int -> Int) -> Int
      k@6:16 : once Int -> Int
      x@7:12 : Int
    ");
}

// 操作の引数の型に現れない操作ごとの型変数は、操作を呼ぶ側が `Lin` の型で具体化できるので、節ではその型の値を線形に
// 扱う (docs/spec/effects.md の「handler の意味」)
const BOX: &str = "data Box a =\n  | Box (a -> (a, a))\n\ndata Sink a =\n  | Sink (a -> Unit)\n\n";

#[test]
fn a_clause_cannot_copy_a_value_of_a_result_only_operation_variable() {
    let text = format!(
        "{BOX}effect Mk where\n  mk : Unit -> Box a\n\nmain : Unit -> <IO> Unit\nmain () =\n  handle (match mk () with\n    | Box _ -> ()) with\n    | ctl mk () k -> k (Box (fn x -> (x, x)))"
    );
    insta::assert_snapshot!(check_text(&text), @"
    -- Main
    mk : Unit -> <Mk> Box a
    main : Unit -> <IO> Unit
      $r@12:3 : Unit
      k@14:17 : once Box a:poly -> <IO> Unit
      x@14:33 : a:poly
    ---
    E3002 14:42 `x` must be used exactly once, but it is used more than once
      14:42 used again here
      14:39 first used here
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
    ");
}

#[test]
fn a_clause_cannot_discard_a_value_of_a_result_only_operation_variable() {
    let text = format!(
        "{BOX}effect Mk where\n  sink : Unit -> Sink a\n\nmain : Unit -> <IO> Unit\nmain () =\n  handle (match sink () with\n    | Sink _ -> ()) with\n    | ctl sink () k -> k (Sink (fn _ -> ()))"
    );
    insta::assert_snapshot!(check_text(&text), @"
    -- Main
    sink : Unit -> <Mk> Sink a
    main : Unit -> <IO> Unit
      $r@12:3 : Unit
      k@14:19 : once Sink a:poly -> <IO> Unit
    ---
    E3004 14:36 a linear value cannot be discarded with `_`
      14:36 this pattern discards it
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: bind it to a name and pass the name to `drop`
    ");
}

#[test]
fn a_clause_may_copy_a_value_of_an_operation_variable_in_a_parameter() {
    let text = "effect Put where\n  put : a -> Unit\n\nmain : Unit -> <IO> Unit\nmain () =\n  handle put 1 with\n    | ctl put x k ->\n        let p = (x, x)\n        k ()";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    put : a -> <Put> Unit
      kinds: a <= Unr
    main : Unit -> <IO> Unit
      $r@6:3 : Unit
      x@7:15 : a
      k@7:17 : once Unit -> <IO> Unit
      p@8:13 : (a, a)
    ");
}

// 操作の型の矢印は、呼ぶ側から節へ渡る位置 (引数と、結果の中で節が受け取る位置) では宣言で `Unr` に固定し、節が
// 作って渡す位置では節の中で `Unr` にする。操作ごとの row 変数は、節の中では `multi` の操作を含みうる
// (docs/spec/effects.md の「handler の意味」)
const REF: &str = "data Ref a =\n  | Ref (a -> Unit) a\n\n";

#[test]
fn a_linear_closure_cannot_enter_a_contravariant_argument_of_data_in_the_result() {
    let text = "import std.FileIn\ndata Sink a =\n  | Sink (a -> <IO> Unit)\n\neffect Mk where\n  mk : Unit -> Sink (Unit -> <IO> Unit)\n\nmain : Unit -> <IO> Unit\nmain () =\n  let h = FileIn.open \"a\"\n  handle (match mk () with\n    | Sink put -> put (fn () -> FileIn.close h)) with\n    | ctl mk () k ->\n        k (Sink (fn f ->\n          f ()\n          f ()))";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    mk : Unit -> <Mk> Sink (Unit -> <IO> Unit)
    main : Unit -> <IO> Unit
      h@10:7 : FileIn
      $r@11:3 : Unit
      put@12:12 : (Unit -> <IO> Unit) -> <IO> Unit
      k@13:17 : once Sink (Unit -> <IO> Unit) -> <IO> Unit
      f@14:21 : Unit -> <IO> Unit
    ---
    E3001 12:24 a lambda that captures a linear value is used where it may be called any number of times
      12:24 this lambda
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
    ");
}

#[test]
fn the_performer_may_call_a_function_the_clause_gives_more_than_once() {
    let text = "effect Mk where\n  mk : Unit -> (Unit -> <IO> Unit, Int)\n\nmain : Unit -> <IO> Unit\nmain () =\n  handle (match mk () with\n    | (g, _) ->\n        g ()\n        g ()) with\n    | ctl mk () k -> k (fn () -> println \"g\", 1)";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    mk : Unit -> <Mk> (poly0 Unit -> <IO> Unit, Int)
    main : Unit -> <IO> Unit
      $r@6:3 : Unit
      g@7:8 : Unit -> <IO> Unit
      k@10:17 : once (Unit -> <IO> Unit, Int) -> <IO> Unit
    ");
}

#[test]
fn a_clause_cannot_give_a_linear_closure_through_two_contravariant_data_arguments() {
    let text = "import std.FileIn\ndata Sink a =\n  | Sink (a -> <IO> Unit)\n\neffect Mk where\n  mk : Unit -> (Sink (Sink (Unit -> <IO> Unit)), Int)\n\nmain : Unit -> <IO> Unit\nmain () =\n  handle (match mk () with\n    | (Sink s, _) -> s (Sink (fn g -> g ()))) with\n    | ctl mk () k -> k (Sink (fn sk ->\n        let f = FileIn.open \"a\"\n        match sk with\n          | Sink h -> h (fn () -> FileIn.close f)), 0)";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    mk : Unit -> <Mk> (Sink (Sink (poly0 Unit -> <IO> Unit)), Int)
    main : Unit -> <IO> Unit
      $r@10:3 : Unit
      s@11:13 : Sink (Unit -> <IO> Unit) -> <IO> Unit
      g@11:34 : Unit -> <IO> Unit
      k@12:17 : once (Sink (Sink (once Unit -> <IO> Unit)), Int) -> <IO> Unit
      sk@12:34 : Sink (once Unit -> <IO> Unit)
      f@13:13 : FileIn
      h@15:18 : (once Unit -> <IO> Unit) -> <IO> Unit
    ---
    E3001 12:5 a linear value is used where the type of `mk` requires a value that may be used any number of times
      12:5 this clause handles `mk`
      15:26 this lambda captures a linear value
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      note: the code that performs `mk` may call the functions in its result any number of times
    ");
}

#[test]
fn a_twice_flipped_arrow_is_produced_by_the_clause() {
    // `inner` は、呼ぶ側の関数の引数の引数なので、向きが2回反転して節が作って渡す位置にある
    let text = "import std.FileIn\neffect Mk where\n  mk : Unit -> (((Unit -> <IO> Unit) -> <IO> Unit) -> <IO> Unit, Int)\n\nmain : Unit -> <IO> Unit\nmain () =\n  handle (match mk () with\n    | (run, _) -> run (fn inner ->\n        inner ()\n        inner ())) with\n    | ctl mk () k ->\n        let h = FileIn.open \"a\"\n        k (fn cb -> cb (fn () -> FileIn.close h), 0)";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    mk : Unit -> <Mk> (poly0 ((poly1 Unit -> <IO> Unit) -> <IO> Unit) -> <IO> Unit, Int)
    main : Unit -> <IO> Unit
      $r@7:3 : Unit
      run@8:8 : ((Unit -> <IO> Unit) -> <IO> Unit) -> <IO> Unit
      inner@8:27 : Unit -> <IO> Unit
      k@11:17 : once (once ((once Unit -> <IO> Unit) -> <IO> Unit) -> <IO> Unit, Int) -> <IO> Unit
      h@12:13 : FileIn
      cb@13:15 : (once Unit -> <IO> Unit) -> <IO> Unit
    ---
    E3001 11:5 a linear value is used where the type of `mk` requires a value that may be used any number of times
      11:5 this clause handles `mk`
      13:12 this lambda captures a linear value
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      note: the code that performs `mk` may call the functions in its result any number of times
    E3001 11:5 a linear value is used where the type of `mk` requires a value that may be used any number of times
      11:5 this clause handles `mk`
      13:25 this lambda captures a linear value
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      note: the code that performs `mk` may call the functions in its result any number of times
    ");
}

#[test]
fn a_linear_closure_cannot_enter_an_arrow_in_a_row_label_of_the_result() {
    // ラベルの型引数の矢印は両方の向きとして `Unr` に固定するので、`mk` の節が渡す `twice` はそれを2回呼べ、`ask`
    // の答えに線形なクロージャは渡せない
    let text = "import std.FileIn\neffect Ask a where\n  ask : Unit -> a\n\neffect Mk where\n  mk : Unit -> (Unit -> <Ask (Unit -> <IO> Unit), IO> Unit, Int)\n\ntwice : Unit -> <Ask (Unit -> <IO> Unit), IO> Unit\ntwice () =\n  let f = ask ()\n  f ()\n  f ()\n\nmain : Unit -> <IO> Unit\nmain () =\n  handle (match mk () with\n    | (g, _) ->\n        handle g () with\n          | ctl ask () k ->\n              let h = FileIn.open \"a\"\n              k (fn () -> FileIn.close h)) with\n    | ctl mk () k -> k (twice, 0)";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    ask : Unit -> <Ask a> a
    mk : Unit -> <Mk> (poly0 Unit -> <Ask (Unit -> <IO> Unit), IO> Unit, Int)
    twice : Unit -> <Ask (Unit -> <IO> Unit), IO> Unit
      kinds: (Unit -> <IO> Unit) <= Unr
      f@10:7 : Unit -> <IO> Unit
    main : Unit -> <IO> Unit
      $r@16:3 : Unit
      g@17:8 : Unit -> <Ask (Unit -> <IO> Unit), IO> Unit
      $r@18:9 : Unit
      k@19:24 : once (Unit -> <IO> Unit) -> <Mk, IO> Unit
      h@20:19 : FileIn
      k@22:17 : once (Unit -> <Ask (Unit -> <IO> Unit), IO> Unit, Int) -> <IO> Unit
    ---
    E3001 21:18 a lambda that captures a linear value is used where it may be called any number of times
      21:18 this lambda
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
    ");
}

#[test]
fn a_clause_cannot_keep_a_file_across_a_function_with_an_operation_row_variable() {
    let text = "import std.FileIn\neffect Mk where\n  mk : Unit -> ((Unit -> <IO | e> Int) -> <IO | e> Int, Int)\n\nmain : Unit -> <IO> Unit\nmain () =\n  handle (match mk () with\n    | (run, _) -> println (show (run (fn () -> 1)))) with\n    | ctl mk () k ->\n        k (fn g ->\n          let h = FileIn.open \"a\"\n          let x = g ()\n          FileIn.close h\n          x, 0)";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    mk : Unit -> <Mk> (poly0 (Unit -> <IO | e> Int) -> <IO | e> Int, Int)
    main : Unit -> <IO> Unit
      $r@7:3 : Unit
      run@8:8 : (Unit -> <IO> Int) -> <IO> Int
      k@9:17 : once ((Unit -> <IO | e> Int) -> <IO | e> Int, Int) -> <IO> Unit
      g@10:15 : Unit -> <IO | e> Int
      h@11:15 : FileIn
      x@12:15 : Int
    ---
    E3006 12:19 `h` must be used exactly once, but it is kept alive across a call that may resume more than once
      12:19 this call may perform `multi` operations
      11:15 `h` is bound here
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
      help: finish using `h` before this call
    ");
}

#[test]
fn a_clause_cannot_resume_with_a_linear_closure_where_the_result_has_an_arrow() {
    let text = "import std.FileIn\neffect Mk where\n  mk : Unit -> (Unit -> <IO> Unit, Int)\n\nmain : Unit -> <IO> Unit\nmain () =\n  handle (match mk () with\n    | (g, _) -> g ()) with\n    | ctl mk () k ->\n        let h = FileIn.open \"a\"\n        k (fn () -> FileIn.close h, 1)";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    mk : Unit -> <Mk> (poly0 Unit -> <IO> Unit, Int)
    main : Unit -> <IO> Unit
      $r@7:3 : Unit
      g@8:8 : Unit -> <IO> Unit
      k@9:17 : once (once Unit -> <IO> Unit, Int) -> <IO> Unit
      h@10:13 : FileIn
    ---
    E3001 9:5 a linear value is used where the type of `mk` requires a value that may be used any number of times
      9:5 this clause handles `mk`
      11:12 this lambda captures a linear value
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      note: the code that performs `mk` may call the functions in its result any number of times
    ");
}

/// 捕まえた値の上限がjoinの変数になっても、違反はそのラムダを名指す。ファイルと閉包の2つを捕まえる。
#[test]
fn a_clause_cannot_resume_with_a_closure_over_a_file_and_a_closure() {
    let text = "import std.FileIn\neffect Mk where\n  mk : Unit -> (Unit -> <IO> Unit, Int)\n\nmain : Unit -> <IO> Unit\nmain () =\n  handle (match mk () with\n    | (g, _) -> g ()) with\n    | ctl mk () k ->\n        let h = FileIn.open \"a\"\n        let f = fn () -> println \"f\"\n        k (fn () ->\n          f ()\n          FileIn.close h, 1)";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    mk : Unit -> <Mk> (poly0 Unit -> <IO> Unit, Int)
    main : Unit -> <IO> Unit
      $r@7:3 : Unit
      g@8:8 : Unit -> <IO> Unit
      k@9:17 : once (once Unit -> <IO> Unit, Int) -> <IO> Unit
      h@10:13 : FileIn
      f@11:13 : Unit -> <IO> Unit
    ---
    E3001 9:5 a linear value is used where the type of `mk` requires a value that may be used any number of times
      9:5 this clause handles `mk`
      12:12 this lambda captures a linear value
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      note: the code that performs `mk` may call the functions in its result any number of times
    ");
}

/// 捕まえたタプルの上限は、束縛したときに覚えたjoinの変数である。それでも違反はラムダを名指す。
#[test]
fn a_clause_cannot_resume_with_a_closure_over_a_tuple_holding_a_file() {
    let text = "import std.FileIn\neffect Mk where\n  mk : Unit -> (Unit -> <IO> Unit, Int)\n\nmain : Unit -> <IO> Unit\nmain () =\n  handle (match mk () with\n    | (g, _) -> g ()) with\n    | ctl mk () k ->\n        let f = fn () -> println \"f\"\n        let t = (FileIn.open \"a\", f)\n        k (fn () -> match t with\n          | (h, _) -> FileIn.close h, 1)";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    mk : Unit -> <Mk> (poly0 Unit -> <IO> Unit, Int)
    main : Unit -> <IO> Unit
      $r@7:3 : Unit
      g@8:8 : Unit -> <IO> Unit
      k@9:17 : once (once Unit -> <IO> Unit, Int) -> <IO> Unit
      f@10:13 : Unit -> <IO | _> Unit
      t@11:13 : (FileIn, Unit -> <IO | _> Unit)
      h@13:14 : FileIn
    ---
    E3001 9:5 a linear value is used where the type of `mk` requires a value that may be used any number of times
      9:5 this clause handles `mk`
      12:12 this lambda captures a linear value
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      note: the code that performs `mk` may call the functions in its result any number of times
    ");
}

#[test]
fn a_clause_may_use_a_parameter_arrow_as_a_linear_one() {
    let text = "import std.FileIn\neffect Op where\n  op : (Unit -> <IO> Unit) -> Unit\n\nsame : a -> a -> (a, a)\nsame x y = (x, y)\n\nmain : Unit -> <IO> Unit\nmain () =\n  handle op (fn () -> ()) with\n    | ctl op x k ->\n        let h = FileIn.open \"a\"\n        let (p, q) = same x (fn () -> FileIn.close h)\n        p ()\n        q ()\n        k ()";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    op : (Unit -> <IO> Unit) -> <Op> Unit
      kinds: (Unit -> <IO> Unit) <= Unr
    same : a -> poly1 a -> (a, a)
      x@6:6 : a
      y@6:8 : a
    main : Unit -> <IO> Unit
      $r@10:3 : Unit
      x@11:14 : Unit -> <IO> Unit
      k@11:16 : once Unit -> <IO> Unit
      h@12:13 : FileIn
      p@13:14 : once Unit -> <IO> Unit
      q@13:17 : once Unit -> <IO> Unit
    ");
}

#[test]
fn a_clause_may_call_a_closure_it_receives_through_the_result_more_than_once() {
    let text = "effect Mk where\n  mk : Unit -> ((Unit -> <IO> Unit) -> <IO> Unit, Int)\n\nmain : Unit -> <IO> Unit\nmain () =\n  handle (match mk () with\n    | (run, _) -> run (fn () -> ())) with\n    | ctl mk () k ->\n        let run = fn g ->\n          g ()\n          g ()\n        k (run, 1)";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    mk : Unit -> <Mk> (poly0 (Unit -> <IO> Unit) -> <IO> Unit, Int)
    main : Unit -> <IO> Unit
      $r@6:3 : Unit
      run@7:8 : (Unit -> <IO> Unit) -> <IO> Unit
      k@8:17 : once ((Unit -> <IO> Unit) -> <IO> Unit, Int) -> <IO> Unit
      run@9:13 : (Unit -> <IO> Unit) -> <IO> Unit
      g@9:22 : Unit -> <IO> Unit
    ");
}

#[test]
fn a_linear_closure_cannot_be_passed_to_a_function_from_the_result() {
    let text = "import std.FileIn\neffect Mk where\n  mk : Unit -> ((Unit -> <IO> Unit) -> <IO> Unit, Int)\n\nmain : Unit -> <IO> Unit\nmain () =\n  let h = FileIn.open \"a\"\n  handle (match mk () with\n    | (run, _) -> run (fn () -> FileIn.close h)) with\n    | ctl mk () k -> k (fn g -> g (), 1)";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    mk : Unit -> <Mk> (poly0 (Unit -> <IO> Unit) -> <IO> Unit, Int)
    main : Unit -> <IO> Unit
      h@7:7 : FileIn
      $r@8:3 : Unit
      run@9:8 : (Unit -> <IO> Unit) -> <IO> Unit
      k@10:17 : once ((Unit -> <IO> Unit) -> <IO> Unit, Int) -> <IO> Unit
      g@10:28 : Unit -> <IO> Unit
    ---
    E3001 9:24 a lambda that captures a linear value is used where it may be called any number of times
      9:24 this lambda
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
    ");
}

#[test]
fn a_linear_closure_cannot_enter_an_arrow_in_both_directions_of_the_result() {
    let text = format!(
        "import std.FileIn\n{REF}effect Mk where\n  mk : Unit -> Ref (Unit -> <IO> Unit)\n\nmain : Unit -> <IO> Unit\nmain () =\n  let h = FileIn.open \"a\"\n  handle (match mk () with\n    | Ref put v ->\n        put (fn () -> FileIn.close h)\n        v ()) with\n    | ctl mk () k -> k (Ref (fn _ -> ()) (fn () -> ()))"
    );
    insta::assert_snapshot!(check_text(&text), @"
    -- Main
    mk : Unit -> <Mk> Ref (Unit -> <IO> Unit)
    main : Unit -> <IO> Unit
      h@10:7 : FileIn
      $r@11:3 : Unit
      put@12:11 : (Unit -> <IO> Unit) -> Unit
      v@12:15 : Unit -> <IO> Unit
      k@15:17 : once Ref (Unit -> <IO> Unit) -> <IO> Unit
    ---
    E3001 13:14 a lambda that captures a linear value is used where it may be called any number of times
      13:14 this lambda
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
    ");
}

/// 純粋なローカル関数の row は包含を解くときに `<>` に閉じるので、`multi` の操作を起こす関数の中で呼んでも、その呼び出しは
/// 再開しない (docs/spec/types.md の「呼び出しの包含を解く」)。
#[test]
fn a_pure_local_call_inside_multi_keeps_a_file() {
    let text = "import std.FileIn\neffect Choice where\n  multi choose : Unit -> Bool\n\nheld : Unit -> <Choice, IO, Panic> Unit\nheld () =\n  let f = FileIn.open \"a\"\n  let count n = if n == 0 then 0 else count (n - 1)\n  let x = count 3\n  FileIn.close f\n  if choose () then println (show x) else ()";
    assert_eq!(check_short(text), Vec::<String>::new());
}

#[test]
fn a_linear_local_function_held_across_multi_is_e3006() {
    let text = "import std.FileIn\neffect Choice where\n  multi choose : Unit -> Bool\n\nheld : Unit -> <Choice, IO, Panic> Unit\nheld () =\n  let f = FileIn.open \"a\"\n  let close () = FileIn.close f\n  let b = choose ()\n  close ()";
    insta::assert_snapshot!(check_full(text), @"
    E3006 9:11 `close` must be used exactly once, but it is kept alive across a call that may resume more than once
      9:11 this call may perform `choose`, a `multi` operation
      8:7 `close` is bound here
      3:9 `choose` is declared `multi` here
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
      help: finish using `close` before this call
    ");
}

/// `fn` の節の本体の型の誤りは、隠れた `k` の引数ではなく、操作の結果の型との誤りとして本体を指す
/// (docs/spec/expressions.md の「handler」)。
#[test]
fn a_fn_clause_body_mismatch_names_the_operation_result() {
    let text = "effect Ask where\n  ask : Unit -> Int\n\nf : Unit -> Int\nf () =\n  handle ask () with\n    | fn ask () -> \"x\"";
    insta::assert_snapshot!(check_full(text), @"
    E2001 7:20 mismatched types
      7:20 expected `Int`, found `String`
      note: the `fn` clause for `ask` must return the result type of `ask`
    ");
}

/// パラメータ付き handler の `fn` の節の本体は、操作の結果と次の状態の組を返す (docs/spec/expressions.md の
/// 「パラメータ付き handler」)。
#[test]
fn a_stateful_fn_clause_body_mismatch_names_the_pair() {
    let text = "effect Ask where\n  ask : Unit -> Int\n\nf : s -> Int\nf s0 =\n  handle ask () from s0 with\n    | fn ask () st -> st\n    | return x _ -> x";
    insta::assert_snapshot!(check_full(text), @"
    E2001 7:23 mismatched types
      7:23 expected `(Int, s)`, found `s`
      note: the `fn` clause for `ask` must return a pair of the result of `ask` and the next state
    ");
}

/// 組の中の関数が起こすエフェクトは、固定点で、その関数を呼ぶ組のどの関数の row にも入る (docs/spec/types.md の
/// 「呼び出しの包含を解く」)。
#[test]
fn a_group_effect_reaches_every_member() {
    let text = "effect Ask where\n  ask : Unit -> Int\n\nrun : Int -> <Ask, Panic> Int\nrun n =\n  let f x = if x == 0 then 0 else g (x - 1)\n  and g y = ask () + f y\n  f n";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    ask : Unit -> <Ask> Int
    run : Int -> <Ask, Panic> Int
      n@5:5 : Int
      f@6:7 : Int -> <Panic, Ask> Int
      x@6:9 : Int
      g@7:7 : Int -> <Ask, Panic> Int
      y@7:9 : Int
    ");
}

/// 組の関数は関数ごとに row を持つので、`f` の中で張った handler が処理する `Ask` は `f` の row に出ない。
#[test]
fn a_handler_inside_a_group_keeps_its_effect_inside() {
    let text = "effect Ask where\n  ask : Unit -> Int\n\nrun : Int -> <Panic> Int\nrun m =\n  let f n = handle g n with\n    | fn ask () -> 1\n  and g n = if n == 0 then ask () else f (n - 1)\n  f m";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    ask : Unit -> <Ask> Int
    run : Int -> <Panic> Int
      m@5:5 : Int
      f@6:7 : Int -> <Panic> Int
      n@6:9 : Int
      $r@6:13 : Int
      $k@7:5 : once Int -> <Panic> Int
      $r@7:20 : Int
      g@8:7 : Int -> <Ask, Panic> Int
      n@8:9 : Int
    ");
}

/// `h` の `Ask` は、`g` に届いてから `f` に届く。固定点は呼び出しを2回以上たどる。
#[test]
fn a_three_member_fixpoint() {
    let text = "effect Ask where\n  ask : Unit -> Int\n\nrun : Int -> <Ask, Panic> Int\nrun n =\n  let f x = if x == 0 then 0 else g (x - 1)\n  and g x = h x\n  and h x = ask () + f x\n  f n";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    ask : Unit -> <Ask> Int
    run : Int -> <Ask, Panic> Int
      n@5:5 : Int
      f@6:7 : Int -> <Panic, Ask> Int
      x@6:9 : Int
      g@7:7 : Int -> <Ask, Panic> Int
      x@7:9 : Int
      h@8:7 : Int -> <Ask, Panic> Int
      x@8:9 : Int
    ");
}

/// `f` の row には、`g` の `Ask` を足し終えてから `h` の rigid な `e` を末尾に束縛するので、呼ぶ順序によらず通る
/// (docs/spec/types.md の「推論」)。
#[test]
fn a_rigid_ambient_takes_the_labels_of_a_group_first() {
    let text = "effect Ask where\n  ask : Unit -> Int\n\nrun : (Unit -> <e> Int) -> <Ask, Panic | e> Int\nrun h =\n  let f n = h () + g n\n  and g n = ask () + n\n  f 1";
    insta::assert_snapshot!(check_full(text), @"");
}

/// 自分を呼ぶローカル関数 `walk` の本体の中の組が `walk` を呼ぶ。`walk` の `Ask` は、`walk` を直接呼ぶ `even` だけでなく、
/// `even` を呼ぶ `odd` にも届く。`odd` の row を内側の組で先に閉じると、`walk` の `Ask` が入らない。
#[test]
fn a_nested_group_calls_the_enclosing_recursive_function() {
    let text = "effect Ask where\n  ask : Unit -> Int\n\nrun : Int -> <Ask, Panic> Int\nrun m =\n  let walk n =\n    let even k = if k == 0 then walk (n - 1) else odd (k - 1)\n    and odd k = if k == 0 then 0 else even (k - 1)\n    if n == 0 then ask () else even n\n  walk m";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    ask : Unit -> <Ask> Int
    run : Int -> <Ask, Panic> Int
      m@5:5 : Int
      walk@6:7 : Int -> <Ask, Panic> Int
      n@6:12 : Int
      even@7:9 : Int -> <Panic, Ask> Int
      k@7:14 : Int
      odd@8:9 : Int -> <Panic, Ask> Int
      k@8:13 : Int
    ");
}

/// `run_ask g` で `g` の row が `<Ask | ρ>` (`ρ` は `f` の row) になる。`f` の中の `g ()` の位置で足りない `Ask` を `f` の
/// row に足すと、`g` の row も伸びる。有限の row の解はないので、固定点は足すのをやめ、包含が E2002 を報告する。
#[test]
fn a_group_member_sharing_its_tail_with_the_caller_stops_the_fixpoint() {
    let text = "effect Ask where\n  ask : Unit -> Int\n\nrun_ask : (Unit -> <Ask | e> Int) -> <e> Int\nrun_ask action = handle action () with\n  | fn ask () -> 1\n\nrun : Unit -> <Panic> Int\nrun () =\n  let f n = run_ask g + g ()\n  and g () = ask () + f 0\n  f 1";
    insta::assert_snapshot!(check_full(text), @"
    E2002 12:3 `f` performs `Ask`, which the signature of `run` does not allow
      12:3 this call performs `Ask`
      8:7 the row of this signature does not include it
      help: add `Ask` to the row of the signature of `run`, as in `-> <Ask> ...`
    ");
}

/// `wrap` の外に出る `Ask` が、`g` を通って `f` に戻るたびに1つずつ増える。足すラベルの数は始めたときの数で抑えるので、
/// 固定点は止まり、包含が E2002 を報告する。
#[test]
fn a_growing_cycle_of_calls_stops_the_fixpoint() {
    let text = "effect Ask where\n  ask : Unit -> Int\n\nwrap : (Unit -> <e> Int) -> <Ask, Panic | e> Int\nwrap action = ask () + action ()\n\nrun : Int -> <Ask, Panic> Int\nrun m =\n  let f n = wrap (fn () -> g n)\n  and g n = f n\n  f m";
    insta::assert_snapshot!(check_full(text), @"
    E2002 9:13 `wrap` performs `Ask`, which this lambda does not allow
      9:13 this call performs `Ask`
    E2002 11:3 `f` performs `Ask`, which the signature of `run` does not allow
      11:3 this call performs `Ask`
      7:7 the row of this signature does not include it
      help: add `Ask` to the row of the signature of `run`, as in `-> <Ask> ...`
    ");
}

/// Prelude の `for` は本体のエフェクトを通し、添字の足し算の `Panic` を足す
/// (docs/spec/stdlib.md の「`for` と `while`」)。
#[test]
fn for_passes_the_body_effects_and_adds_panic() {
    let text = "show_all : Int -> <IO, Panic> Unit\nshow_all n = for 0 n (fn i -> println (show i))\n\nno_panic : Int -> <IO> Unit\nno_panic n = for 0 n (fn i -> println (show i))";
    insta::assert_snapshot!(check_short(text).join("\n"), @"E2002 5:14 `for` performs `Panic`, which the signature of `no_panic` does not allow");
}

/// `while` は条件と本体のエフェクトだけを通す。
#[test]
fn while_passes_the_condition_and_body_effects() {
    let text = "effect Ask where\n  ask : Unit -> Bool\n\nloud : Unit -> <Ask, IO> Unit\nloud () = while (fn () -> ask ()) (fn () -> println \"again\")\n\nspin : Unit -> Unit\nspin () = while (fn () -> False) (fn () -> ())";
    assert_eq!(check_short(text), Vec::<String>::new());
}

/// ガードの例が使う`multi`と`once`の操作。
const GUARD_OPS: &str = "import std.FileIn\neffect Choice where\n  multi choose : Unit -> Bool\n\neffect Ask where\n  ask : Unit -> Bool\n\n";

/// ガードの呼び出しの間、照合している値はまだ腕に渡っていない (docs/spec/effects.mdの「継続の多重度と持ち越し規則」)
#[test]
fn linear_scrutinee_held_across_a_multi_guard_is_e3006() {
    let text = format!(
        "{GUARD_OPS}held : Unit -> <Choice, IO> Unit\nheld () =\n  let h = FileIn.open \"a\"\n  match h with\n    | g when choose () -> FileIn.close g\n    | g -> FileIn.close g"
    );
    insta::assert_snapshot!(check_full(&text), @"
    E3006 12:14 `g` must be used exactly once, but it is kept alive across a call that may resume more than once
      12:14 this call may perform `choose`, a `multi` operation
      12:7 `g` is bound here
      3:9 `choose` is declared `multi` here
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
      help: finish using `g` before this call
    E3006 12:14 `h` must be used exactly once, but it is kept alive across a call that may resume more than once
      12:14 this call may perform `choose`, a `multi` operation
      10:7 `h` is bound here
      3:9 `choose` is declared `multi` here
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
      help: finish using `h` before this call
    ");
}

/// ガードが偽なら後の腕へ進むので、後の腕が使う値もガードの呼び出しをまたぐ
#[test]
fn later_arms_value_held_across_a_multi_guard_is_e3006() {
    let text = format!(
        "{GUARD_OPS}held : Int -> <Choice, IO> Unit\nheld n =\n  let f = FileIn.open \"a\"\n  match n with\n    | 0 when choose () -> ()\n    | _ -> FileIn.close f"
    );
    insta::assert_snapshot!(check_full(&text), @"
    E3003 10:7 `f` must be used exactly once, but some paths do not use it
      10:7 `f` is bound here
      12:27 this branch does not use `f`
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: pass `f` to `drop`
    E3006 12:14 `f` must be used exactly once, but it is kept alive across a call that may resume more than once
      12:14 this call may perform `choose`, a `multi` operation
      10:7 `f` is bound here
      3:9 `choose` is declared `multi` here
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
      help: finish using `f` before this call
    ");
}

#[test]
fn once_op_in_a_guard_is_fine() {
    let text = format!(
        "{GUARD_OPS}held : Int -> <Ask, IO> Unit\nheld n =\n  let f = FileIn.open \"a\"\n  match f with\n    | g when ask () -> FileIn.close g\n    | g -> FileIn.close g"
    );
    insta::assert_snapshot!(check_full(&text), @"");
}

#[test]
fn a_multi_guard_over_unr_values_is_fine() {
    let text = format!(
        "{GUARD_OPS}held : Int -> <Choice, Panic> Int\nheld n =\n  let m = n + 1\n  match n with\n    | 0 when choose () -> m\n    | k -> k + m"
    );
    insta::assert_snapshot!(check_full(&text), @"");
}

/// 操作のrow変数は、handleの場所のrowの末尾としても節の外へ出る。推論中のラムダの中で、節が`e`の関数を呼ぶと、
/// ラムダのrowの末尾が`e`になる (docs/spec/types.mdの「操作の型変数の範囲」)。
#[test]
fn an_operation_row_variable_escapes_as_the_tail_of_the_outer_row() {
    let text = "\
effect Run where
  run : (Unit -> <e> Int) -> Int

body : Unit -> <Run> Int
body () = run (fn () -> 1)

main : Unit -> <IO> Unit
main () =
  let g = fn u ->
    handle body () with
      | fn run f -> f ()
  println \"done\"
";
    insta::assert_snapshot!(check_short(text).join("\n"), @"E2026 11:21 the row variable `e` of the operation `run` can escape its clause");
}

/// 節の中で入れ子にしたhandlerの状態と型、節の中の局所変数は、操作の型変数を持ってよい。`k`は、同じ`perform`に
/// 値を戻すだけである (docs/spec/types.mdの「操作の型変数の範囲」)。
#[test]
fn an_operation_type_variable_may_live_anywhere_in_its_clause() {
    let text = "\
effect Keep where
  keep : a -> a

body : Unit -> <Keep> (Int, String)
body () = (keep 1, keep \"s\")

main : Unit -> <IO> Unit
main () =
  let n = handle body () with
    | ctl keep x k ->
      let pair = (x, x)
      let y = handle keep x from pair with
        | fn keep z st -> (z, st)
        | return v st -> v
      k y
  println \"done\"
";
    assert_eq!(check_short(text), Vec::<String>::new());
}

/// 操作のrow変数が節の外の関数の型に出ると、E2026を1つだけ出す。脱出した束縛では、その変数が誤りの跡に置き換わる
/// ので、書けない変数を勧めるE2002は続かない (docs/spec/types.mdの「操作の型変数の範囲」)。
#[test]
fn an_operation_row_variable_escaping_into_an_outer_function_is_one_e2026() {
    let text = "\
effect Run where
  run : (Unit -> <e> Int) -> Int

body : Unit -> <Run> Int
body () = run (fn () -> 1)

main : Unit -> <IO, Panic> Unit
main () =
  let f u =
    handle body () with
      | fn run c -> call c
  and call c = c ()
  println (show (f ()))
";
    insta::assert_snapshot!(check_short(text).join("\n"), @"E2026 11:26 the row variable `e` of the operation `run` can escape its clause");
}
