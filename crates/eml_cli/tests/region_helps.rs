//! 領域のE1070とE2027のhelpは、値の型を書くか、効かないラベルを除くだけで、計算を変えない。helpのとおりに直したプログラムが
//! 動き、直す前の書き方が求めていた値を出すことを確かめる (docs/spec/types.mdの「推論」)。

use eml_test_support::{check, run};

const HEAD: &str = "\
import std.Arena as Arena
import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, ref, get)

";

/// 5を持つセルに`top`を使う。
const MAIN: &str = "

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn g -> top (ref g 5))))
";

/// helpの1つと、それが出る本文、そのとおりに直した本文、出力。
struct Help {
    help: &'static str,
    before: &'static str,
    after: &'static str,
    prints: &'static str,
}

#[track_caller]
fn followed(shared: &str, cases: &[Help]) {
    for case in cases {
        let program = |body: &str| format!("{HEAD}{shared}{body}{MAIN}");
        let helps: Vec<String> = (check(&program(case.before)).diagnostics.iter())
            .flat_map(|diagnostic| diagnostic.help.clone())
            .collect();
        assert!(
            helps.iter().any(|help| help == case.help),
            "{}\n{helps:#?}",
            case.help
        );
        let (out, result) = run(&program(case.after));
        assert_eq!(result, Ok(()), "{}", case.after);
        assert_eq!(out.trim_end(), case.prints, "{}", case.after);
    }
}

const WALK: &str = "\
walk : List (Ref x Int) -> (Unit -> <Heap x, Panic> Int) -> <Heap x, Panic> Int
walk seen f = match seen with
  | [] -> f ()
  | r :: rest -> get r + walk rest f

top : Ref h Int -> <Heap h, Panic> Int
";

#[test]
fn an_argument_gets_its_type() {
    followed(
        WALK,
        &[Help {
            help: "write the type of argument 1 of `walk`, as in `let x : List (Ref h Int) = ..`",
            before: "top r = walk [] (fn () -> get r)",
            after: "top r =\n  let x : List (Ref h Int) = []\n  walk x (fn () -> get r)",
            prints: "5",
        }],
    );
}

/// 2つの領域が足りなければ、helpはそれぞれの引数に別の領域を書く。
#[test]
fn two_arguments_get_the_two_missing_regions() {
    const TWO: &str = "\
two : Option (Ref x Int) -> Option (Ref y Int) -> (Unit -> <Heap x, Heap y, Panic> Int) -> <Heap x, Heap y, Panic> Int
two _ _ f = f ()

both : Ref h Int -> Ref k Int -> <Heap h, Heap k, Panic> Int
";
    let after = "both r s =\n  let x : Option (Ref h Int) = None\n  let y : Option (Ref k Int) = None\n  two x y (fn () -> get r + get s)\n\ntop : Ref h Int -> <Heap h, Panic> Int\ntop r = both r r";
    let before = "both r s = two None None (fn () -> get r + get s)\n\ntop : Ref h Int -> <Heap h, Panic> Int\ntop r = both r r";
    followed(
        TWO,
        &[
            Help {
                help: "write the type of argument 1 of `two`, as in `let x : Option (Ref h Int) = ..`",
                before,
                after,
                prints: "10",
            },
            Help {
                help: "write the type of argument 2 of `two`, as in `let x : Option (Ref k Int) = ..`",
                before,
                after,
                prints: "10",
            },
        ],
    );
}

#[test]
fn a_call_in_the_scope_of_an_opened_region_moves_to_a_function() {
    followed(
        WALK,
        &[Help {
            help: "the region opened here has no name; move this into a top-level function whose signature names the region, and write the type of argument 1 of `walk` there",
            before: "top _ =\n  let New a = Arena.new ()\n  finish a (fn g ->\n    let r = ref g 5\n    walk [] (fn () -> get r))",
            after: "top _ =\n  let New a = Arena.new ()\n  finish a (fn g ->\n    let r = ref g 5\n    start r)\n\nstart : Ref h Int -> <Heap h, Panic> Int\nstart r =\n  let x : List (Ref h Int) = []\n  walk x (fn () -> get r)",
            prints: "5",
        }],
    );
}

#[test]
fn a_constructed_value_gets_its_type() {
    const MONOID: &str = "\
class Monoid t where
  empty : t
  join : t -> t -> t

data Job h = Job (Unit -> <Heap h, Panic> Int)

instance Monoid (Job h) where
  empty = Job (fn () -> 0)
  join (Job f) (Job g) = Job (fn () -> f () + g ())

concatAll : Monoid t => List t -> <Panic> t
concatAll xs = match xs with
  | [] -> empty
  | x :: rest -> join x (concatAll rest)

top : Ref h Int -> <Heap h, Panic> Int
";
    let help = "only the result names `h`: write the type where the value is bound, as in `let x : Job h = Job ..`, or build it in a function whose signature names the region";
    let before = "top r = match concatAll [Job (fn () -> get r), Job (fn () -> get r + 1)] with\n  | Job f -> f ()";
    followed(
        MONOID,
        &[
            Help {
                help,
                before,
                after: "top r =\n  let x : Job h = Job (fn () -> get r)\n  match concatAll [x, Job (fn () -> get r + 1)] with\n    | Job f -> f ()",
                prints: "11",
            },
            Help {
                help,
                before,
                after: "top r = match concatAll [job r (fn () -> get r), job r (fn () -> get r + 1)] with\n  | Job f -> f ()\n\njob : Ref h Int -> (Unit -> <Heap h, Panic> Int) -> Job h\njob _ f = Job f",
                prints: "11",
            },
        ],
    );
    followed(
        "\
data Conf h = Conf { trace : Option (Ref h Int), onDone : Unit -> <Heap h, Panic> Int }

finishUp : Conf h -> <Heap h, Panic> Int
finishUp c = match c.trace with
  | Some t -> get t + (c.onDone) ()
  | None -> (c.onDone) ()

top : Ref h Int -> <Heap h, Panic> Int
",
        &[Help {
            help: "write the type where the value is bound, as in `let x : Conf h = Conf ..`, or build it in a function whose signature names the region",
            before: "top r = finishUp (Conf { trace = None, onDone = fn () -> get r })",
            after: "top r =\n  let x : Conf h = Conf { trace = None, onDone = fn () -> get r }\n  finishUp x",
            prints: "5",
        }],
    );
}

/// 隠した領域には、参照する側の名前がない。helpは引数の番号を言わない。
#[test]
fn a_field_of_a_hidden_region_gets_its_type() {
    followed(
        "\
data Kept = forall k. Kept (Option (Ref k Int)) (Unit -> <Heap k, Panic> Int)

top : Ref h Int -> <Heap h, Panic> Int
",
        &[Help {
            help: "write the type of the value that names the region where it is bound",
            before: "top r = match Kept None (fn () -> get r) with\n  | Kept _ _ -> get r",
            after: "top r =\n  let x : Option (Ref h Int) = None\n  match Kept x (fn () -> get r) with\n    | Kept _ _ -> get r",
            prints: "5",
        }],
    );
}

#[test]
fn a_result_gets_its_type() {
    followed(
        "\
data Held h = Held (Option (Ref h Int)) (Unit -> <Heap h, Panic> Int)

lift : (Unit -> <Heap x, Panic> Int) -> Held x
lift f = Held None f

go : Held x -> <Heap x, Panic> Int
go (Held r f) = f ()

top : Ref h Int -> <Heap h, Panic> Int
",
        &[Help {
            help: "only the result names `x`: write the type where the value is bound, as in `let x : Held h = lift ..`, or build it in a function whose signature names the region",
            before: "top r = go (lift (fn () -> get r))",
            after: "top r =\n  let x : Held h = lift (fn () -> get r)\n  go x",
            prints: "5",
        }],
    );
}

#[test]
fn an_operation_gets_its_region_from_the_function_around_it() {
    followed(
        "\
effect Steps h where
  step : (Unit -> <Heap h, Panic> Int) -> Int

top : Ref h Int -> <Heap h, Panic> Int
",
        &[Help {
            help: "write the type of the local function around this call, with the region in its entry `Steps`",
            before: "top r = handle step (fn () -> get r) with\n  | fn step g -> g ()",
            after: "top r =\n  let around : Unit -> <Steps h> Int = fn () -> step (fn () -> get r)\n  handle around () with\n    | fn step g -> g ()",
            prints: "5",
        }],
    );
    followed(
        "",
        &[Help {
            help: "make the region a parameter of the effect, as in `effect Act x`: the entry `Act x` then names it",
            before: "effect Act where\n  act : (Unit -> <Heap x, Panic> Int) -> Int\n\nwithAct : Ref x Int -> (Unit -> <Act, Heap x, Panic> Int) -> <Heap x, Panic> Int\nwithAct _ f = handle f () with\n  | fn act g -> g ()\n\ntop : Ref h Int -> <Heap h, Panic> Int\ntop r = withAct r (fn () -> act (fn () -> get r) + 1)",
            after: "effect Act x where\n  act : (Unit -> <Heap x, Panic> Int) -> Int\n\nwithAct : Ref x Int -> (Unit -> <Act x, Heap x, Panic> Int) -> <Heap x, Panic> Int\nwithAct _ f = handle f () with\n  | fn act g -> g ()\n\ntop : Ref h Int -> <Heap h, Panic> Int\ntop r = withAct r (fn () -> act (fn () -> get r) + 1)",
            prints: "6",
        }],
    );
}

#[test]
fn a_declaration_names_its_region() {
    let drop = "drop the entry if the function touches no cell of `h`";
    let take = "or take a value whose type names the region, such as a `Ref h a` or a `Region h`";
    let size = "size : Int -> <Heap h, Panic> Int\nsize n = n + 1\n\ntop : Ref h Int -> <Heap h, Panic> Int\ntop r = size (get r)";
    let handled = "effect Pick where\n  multi pick : Unit -> Int\n\nhandled : (Unit -> <Heap h, Panic> Int) -> <Heap h, Panic> Int\nhandled f =\n  handle pick () + f () with\n    | ctl pick () k -> k 1 + k 2\n\ntop : Ref h Int -> <Heap h, Panic> Int\ntop r = handled (fn () -> get r)";
    let boxed = "data Box = forall k. Box (Unit -> <Heap k, Panic> Int)\n\ntop : Ref h Int -> <Heap h, Panic> Int\ntop r = match Box (fn () -> 5) with\n  | Box f -> f ()";
    followed(
        "",
        &[
            Help {
                help: drop,
                before: size,
                after: "size : Int -> <Panic> Int\nsize n = n + 1\n\ntop : Ref h Int -> <Heap h, Panic> Int\ntop r = size (get r)",
                prints: "6",
            },
            Help {
                help: take,
                before: size,
                after: "size : Ref h Int -> Int -> <Heap h, Panic> Int\nsize _ n = n + 1\n\ntop : Ref h Int -> <Heap h, Panic> Int\ntop r = size r (get r)",
                prints: "6",
            },
            Help {
                help: "write a row variable for these effects, such as `<e>`",
                before: handled,
                after: "effect Pick where\n  multi pick : Unit -> Int\n\nhandled : (Unit -> <Panic | e> Int) -> <Panic | e> Int\nhandled f =\n  handle pick () + f () with\n    | ctl pick () k -> k 1 + k 2\n\ntop : Ref h Int -> <Heap h, Panic> Int\ntop r = handled (fn () -> get r)",
                prints: "13",
            },
            Help {
                help: take,
                before: handled,
                after: "effect Pick where\n  multi pick : Unit -> Int\n\nhandled : Ref h Int -> (Unit -> <Heap h, Panic> Int) -> <Heap h, Panic> Int\nhandled _ f =\n  handle pick () + f () with\n    | ctl pick () k -> k 1 + k 2\n\ntop : Ref h Int -> <Heap h, Panic> Int\ntop r = handled r (fn () -> get r)",
                prints: "13",
            },
            Help {
                help: "hide no region and give `Box` a row parameter for these effects, as in `data Box <e>`",
                before: boxed,
                after: "data Box <e> = Box (Unit -> <e> Int)\n\ntop : Ref h Int -> <Heap h, Panic> Int\ntop r = match Box (fn () -> get r) with\n  | Box f -> f ()",
                prints: "5",
            },
            Help {
                help: "or add a field of type `Arena k`, which alone lets an opened `Box` touch the cells of the region",
                before: boxed,
                after: "data Box = forall k. Box (Arena k) (Unit -> <Heap k, Panic> Int)\n\ntop : Ref h Int -> <Heap h, Panic> Int\ntop r =\n  let New a = Arena.new ()\n  let (c, a) = Arena.within a (fn g -> ref g 5)\n  match Box a (fn () -> get c) with\n    | Box b f -> finish b (fn _ -> f ())",
                prints: "5",
            },
        ],
    );
}
