//! 領域の診断のhelpは、値の型を書く、効かないラベルを除く、持ち主と一緒に返すのように、計算を変えずに直す。helpのとおりに直した
//! プログラムが動き、直す前の書き方が求めていた値を出すことを確かめる (docs/implementation/diagnostics.md)。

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

/// 2つのラムダがそれぞれ別の領域を求めるなら、helpはそれぞれの引数に別の領域を書く。
#[test]
fn two_arguments_get_the_two_missing_regions() {
    const TWO: &str = "\
two : Option (Ref x Int) -> Option (Ref y Int) -> (Unit -> <Heap x, Panic> Int) -> (Unit -> <Heap y, Panic> Int) -> <Heap x, Heap y, Panic> Int
two _ _ f g = f () + g ()

both : Ref h Int -> Ref k Int -> <Heap h, Heap k, Panic> Int
";
    let after = "both r s =\n  let x : Option (Ref h Int) = None\n  let y : Option (Ref k Int) = None\n  two x y (fn () -> get r) (fn () -> get s)\n\ntop : Ref h Int -> <Heap h, Panic> Int\ntop r = both r r";
    let before = "both r s = two None None (fn () -> get r) (fn () -> get s)\n\ntop : Ref h Int -> <Heap h, Panic> Int\ntop r = both r r";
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

/// instanceのメソッドの領域はクラスのシグネチャが名付けるので、本体の型には書けない。
#[test]
fn a_call_in_an_instance_method_moves_to_a_function() {
    followed(
        WALK.trim_end_matches("top : Ref h Int -> <Heap h, Panic> Int\n"),
        &[Help {
            help: "the region has no name here; move this into a top-level function whose signature names the region, and write the type of argument 1 of `walk` there",
            before: "class Peek t where\n  peek : t -> Ref q Int -> <Heap q, Panic> Int\n\ninstance Peek Int where\n  peek _ r = walk [] (fn () -> get r)\n\ntop : Ref h Int -> <Heap h, Panic> Int\ntop r = peek 1 r",
            after: "class Peek t where\n  peek : t -> Ref q Int -> <Heap q, Panic> Int\n\ninstance Peek Int where\n  peek _ r = start r\n\nstart : Ref h Int -> <Heap h, Panic> Int\nstart r =\n  let x : List (Ref h Int) = []\n  walk x (fn () -> get r)\n\ntop : Ref h Int -> <Heap h, Panic> Int\ntop r = peek 1 r",
            prints: "5",
        }],
    );
}

#[test]
fn a_call_in_the_scope_of_an_opened_region_moves_to_a_function() {
    followed(
        WALK,
        &[Help {
            help: "the region has no name here; move this into a top-level function whose signature names the region, and write the type of argument 1 of `walk` there",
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

/// 隠した領域は、コンストラクタの作る値の型に現れない。作る値でなく、引数の型を書く。
#[test]
fn a_field_of_a_hidden_region_gets_its_type() {
    followed(
        "\
data Kept = forall k. Kept (Option (Ref k Int)) (Unit -> <Heap k, Panic> Int)

top : Ref h Int -> <Heap h, Panic> Int
",
        &[Help {
            help: "write the type of argument 1 of `Kept`, as in `let x : Option (Ref h Int) = ..`",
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

/// 関数を受け取る呼び出しを指し、渡したラムダの中の`get`は指さない。
#[test]
fn a_callback_gets_its_type() {
    followed(
        "each : (Ref x Int -> <Heap x, Panic> Int) -> List (Ref x Int) -> <Heap x, Panic> Int\neach f cs = match cs with\n  | [] -> 0\n  | c :: rest -> f c + each f rest\n\ntop : Ref h Int -> <Heap h, Panic> Int\n",
        &[Help {
            help: "write the type of argument 1 of `each`, as in `let x : Ref h Int -> <Heap h, Panic> Int = ..`",
            before: "top r = each (fn c -> get c + get r) []",
            after: "top r =\n  let x : Ref h Int -> <Heap h, Panic> Int = fn c -> get c + get r\n  each x []",
            prints: "0",
        }],
    );
    followed(
        "data Reader = forall k. Reader (Ref k Int -> <Heap k, Panic> Int)\n\ntop : Ref h Int -> <Heap h, Panic> Int\n",
        &[Help {
            help: "write the type of argument 1 of `Reader`, as in `let x : Ref h Int -> <Heap h, Panic> Int = ..`",
            before: "top r = match Reader (fn c -> get c + get r) with\n  | Reader _ -> get r",
            after: "top r =\n  let x : Ref h Int -> <Heap h, Panic> Int = fn c -> get c + get r\n  match Reader x with\n    | Reader _ -> get r",
            prints: "5",
        }],
    );
}

#[test]
fn a_cell_leaves_its_pattern_with_its_arena() {
    followed(
        "",
        &[
            Help {
                help: "return it together with its `Arena`, in a `data` that hides the region",
                before: "made : Unit -> Ref h Int\nmade () =\n  let New a = Arena.new ()\n  let (r, a) = Arena.within a (fn g -> ref g 7)\n  Arena.close a\n  r\n\ntop : Ref h Int -> <Heap h, Panic> Int\ntop _ = get (made ())",
                after: "data Kept = forall k. Kept (Arena k) (Ref k Int)\n\nmade : Unit -> Kept\nmade () =\n  let New a = Arena.new ()\n  let (r, a) = Arena.within a (fn g -> ref g 7)\n  Kept a r\n\ntop : Ref h Int -> <Heap h, Panic> Int\ntop _ = match made () with\n  | Kept a r -> finish a (fn _ -> get r)",
                prints: "7",
            },
            Help {
                help: "return it together with its `Arena`, in a `data` that hides the region",
                before: "data Kept = forall k. Kept (Arena k) (Ref k Int)\n\ntop : Ref h Int -> <Heap h, Panic> Int\ntop _ =\n  let r = (let New a = Arena.new () in finish a (fn g -> ref g 7))\n  get r",
                after: "data Kept = forall k. Kept (Arena k) (Ref k Int)\n\ntop : Ref h Int -> <Heap h, Panic> Int\ntop _ =\n  let Kept a r = (let New a = Arena.new () in let (r, a) = Arena.within a (fn g -> ref g 7) in Kept a r)\n  finish a (fn _ -> get r)",
                prints: "7",
            },
        ],
    );
}

#[test]
fn a_cell_is_read_while_its_arena_is_open() {
    followed(
        "top : Ref h Int -> <Heap h, Panic> Int\n",
        &[
            Help {
                help: "only `within` and `finish` of the region's own `Arena` allow `Heap h1`, as in `within a (fn _ -> …)`, and nothing allows it once that arena is closed",
                before: "top _ =\n  let New a = Arena.new ()\n  let (r, a) = Arena.within a (fn g -> ref g 7)\n  let n = get r\n  Arena.close a\n  n",
                after: "top _ =\n  let New a = Arena.new ()\n  let (r, a) = Arena.within a (fn g -> ref g 7)\n  let (n, a) = Arena.within a (fn _ -> get r)\n  Arena.close a\n  n",
                prints: "7",
            },
            Help {
                help: "`NewArena` hides its region; open it with a pattern first, as in `let New … = …`",
                before: "top _ =\n  let a = Arena.new ()\n  Arena.close a\n  7",
                after: "top _ =\n  let New a = Arena.new ()\n  Arena.close a\n  7",
                prints: "7",
            },
            Help {
                help: "`NewArena` hides its region; open it with a pattern first, as in `let New … = …`",
                before: "top _ =\n  let a = Arena.new ()\n  finish a (fn g -> get (ref g 7))",
                after: "top _ =\n  let New a = Arena.new ()\n  finish a (fn g -> get (ref g 7))",
                prints: "7",
            },
        ],
    );
    followed(
        "",
        &[Help {
            help: "the caller of `withCell` chooses `h`, and only a callback mentions a cell of it, so no arena opened here can allow `Heap h`; let the caller open the region and pass the value that holds its cells",
            before: "withCell : Int -> (Ref h Int -> <Heap h | e> b) -> <e> b\nwithCell n f =\n  let New a = Arena.new ()\n  finish a (fn g -> f (ref g n))\n\ntop : Ref h Int -> <Heap h, Panic> Int\ntop _ = withCell 7 get",
            after: "withCell : Arena h -> Int -> (Ref h Int -> <Heap h | e> b) -> <e> b\nwithCell a n f = finish a (fn g -> f (ref g n))\n\ntop : Ref h Int -> <Heap h, Panic> Int\ntop _ =\n  let New a = Arena.new ()\n  withCell a 7 get",
            prints: "7",
        }],
    );
}

#[test]
fn an_entry_is_added_to_the_signature() {
    followed(
        "top : Ref h Int -> <Heap h, Panic> Int\ntop r = through get r + peek 1 r\n\n",
        &[
            Help {
                help: "add `Heap h` to the row of the signature of `through`, as in `-> <Heap h> ...`",
                before: "through : (Ref h Int -> <Heap h> Int) -> Ref h Int -> Int\nthrough f c = f c\n\npeek : Int -> Ref h Int -> <Heap h> Int\npeek n r = get r",
                after: "through : (Ref h Int -> <Heap h> Int) -> Ref h Int -> <Heap h> Int\nthrough f c = f c\n\npeek : Int -> Ref h Int -> <Heap h> Int\npeek n r = get r",
                prints: "10",
            },
            Help {
                help: "the signature of `peek` comes from the class `Peek`; add `Heap h` to its row there, as in `-> <Heap h> ...`",
                before: "through : (Ref h Int -> <Heap h> Int) -> Ref h Int -> <Heap h> Int\nthrough f c = f c\n\nclass Peek t where\n  peek : t -> Ref h Int -> Int\n\ninstance Peek Int where\n  peek _ r = get r",
                after: "through : (Ref h Int -> <Heap h> Int) -> Ref h Int -> <Heap h> Int\nthrough f c = f c\n\nclass Peek t where\n  peek : t -> Ref h Int -> <Heap h> Int\n\ninstance Peek Int where\n  peek _ r = get r",
                prints: "10",
            },
        ],
    );
}

#[test]
fn an_arena_survives_a_failure_inside_within() {
    followed(
        "",
        &[
            Help {
                help: "a failure inside this lambda frees the arena of `a`; to keep it, catch the failure inside `within` and return the arena together with the result",
                before: "top : Ref h Int -> <Heap h, Panic> Int\ntop _ =\n  let New a = Arena.new ()\n  let (r, a) = Arena.within a (fn g -> ref g 7)\n  match try_panic (fn () -> finish a (fn _ -> get r / 0)) with\n    | Ok n -> n\n    | Err _ -> finish a (fn _ -> get r)",
                after: "top : Ref h Int -> <Heap h, Panic> Int\ntop _ =\n  let New a = Arena.new ()\n  let (r, a) = Arena.within a (fn g -> ref g 7)\n  let (n, a) = Arena.within a (fn _ -> try_panic (fn () -> get r / 0))\n  match n with\n    | Ok n ->\n      Arena.close a\n      n\n    | Err _ -> finish a (fn _ -> get r)",
                prints: "7",
            },
            Help {
                help: "a failure inside this lambda frees the arena of `k`; to keep it, catch the failure inside `within` and return the arena together with the result",
                before: "data Kept = forall k. Kept (Arena k) (Ref k Int)\n\nhalf : Kept -> <Panic> Int\nhalf (Kept a r) = finish a (fn _ -> get r / 0)\n\nread : Kept -> Int\nread (Kept a r) = finish a (fn _ -> get r)\n\ntop : Ref h Int -> <Heap h, Panic> Int\ntop _ =\n  let New a = Arena.new ()\n  let (r, a) = Arena.within a (fn g -> ref g 7)\n  let k = Kept a r\n  match try_panic (fn () -> half k) with\n    | Ok n -> n\n    | Err _ -> read k",
                after: "data Kept = forall k. Kept (Arena k) (Ref k Int)\n\nhalf : Kept -> (Result String Int, Kept)\nhalf (Kept a r) =\n  let (n, a) = Arena.within a (fn _ -> try_panic (fn () -> get r / 0))\n  (n, Kept a r)\n\nread : Kept -> Int\nread (Kept a r) = finish a (fn _ -> get r)\n\ntop : Ref h Int -> <Heap h, Panic> Int\ntop _ =\n  let New a = Arena.new ()\n  let (r, a) = Arena.within a (fn g -> ref g 7)\n  let (n, k) = half (Kept a r)\n  let m = read k\n  match n with\n    | Ok n -> n\n    | Err _ -> m",
                prints: "7",
            },
        ],
    );
}

#[test]
fn a_type_in_a_body_does_not_name_an_opened_region() {
    followed(
        "top : Ref h Int -> <Heap h, Panic> Int\n",
        &[
            Help {
                help: "a type in a body can name only the variables of the signature; if `k` stands for a region that a pattern opens, leave the type out, take the part with a pattern, or move this code into a top-level function with the region in its signature",
                before: "top _ =\n  let New a = Arena.new ()\n  finish a (fn g ->\n    let r : Ref k Int = ref g 7\n    get r)",
                after: "top _ =\n  let New a = Arena.new ()\n  finish a (fn g ->\n    let r = ref g 7\n    get r)",
                prints: "7",
            },
            Help {
                help: "a type in a body can name only the variables of the signature; if `k` stands for a region that a pattern opens, leave the type out, take the part with a pattern, or move this code into a top-level function with the region in its signature",
                before: "top _ =\n  let New a = Arena.new ()\n  finish a (fn g ->\n    let first = fn (p : (Ref k Int, Int)) -> get (fst p)\n    first (ref g 7, 1))",
                after: "top _ =\n  let New a = Arena.new ()\n  finish a (fn g ->\n    let first = fn (r, _) -> get r\n    first (ref g 7, 1))",
                prints: "7",
            },
            Help {
                help: "a type in a body can name only the variables of the signature; if `k` stands for a region that a pattern opens, leave the type out, take the part with a pattern, or move this code into a top-level function with the region in its signature",
                before: "top _ =\n  let New a = Arena.new ()\n  finish a (fn g ->\n    let r : Ref k Int = ref g 7\n    get r)",
                after: "top _ =\n  let New a = Arena.new ()\n  finish a start\n\nstart : Region k -> <Heap k> Int\nstart g =\n  let r : Ref k Int = ref g 7\n  get r",
                prints: "7",
            },
        ],
    );
    followed(
        "data Cells h = Cells { code : Ref h Int }\n\ntop : Ref h Int -> <Heap h, Panic> Int\n",
        &[
            Help {
                help: "a region opened by a pattern has no name to write in `T`; if `T` needs one, take the field with a pattern, as in `fn (C { code }) -> …`, or move this code into a top-level function with the region in its signature",
                before: "top _ =\n  let New a = Arena.new ()\n  finish a (fn g ->\n    let code = fn c -> get c.code\n    code (Cells { code = ref g 7 }))",
                after: "top _ =\n  let New a = Arena.new ()\n  finish a (fn g ->\n    let code = fn (Cells { code }) -> get code\n    code (Cells { code = ref g 7 }))",
                prints: "7",
            },
            Help {
                help: "a region opened by a pattern has no name to write in `T`; if `T` needs one, take the field with a pattern, as in `fn (C { code }) -> …`, or move this code into a top-level function with the region in its signature",
                before: "top _ =\n  let New a = Arena.new ()\n  finish a (fn g ->\n    let code = fn c -> get c.code\n    code (Cells { code = ref g 7 }))",
                after: "top _ =\n  let New a = Arena.new ()\n  finish a (fn g -> code (Cells { code = ref g 7 }))\n\ncode : Cells h -> <Heap h> Int\ncode c = get c.code",
                prints: "7",
            },
        ],
    );
}

#[test]
fn a_declaration_hides_its_region() {
    followed(
        "top : Ref h Int -> <Heap h, Panic> Int\ntop _ =\n  let New a = Arena.new ()\n  let (r, a) = Arena.within a (fn g -> ref g 7)\n  read (Kept a r) True\n\n",
        &[
            Help {
                help: "to hide a region, write `forall k.` before the constructor",
                before: "data Kept = Kept (Arena k) (Ref k Int)\n\nread : Kept -> Bool -> Int\nread (Kept a r) _ = finish a (fn _ -> get r)",
                after: "data Kept = forall k. Kept (Arena k) (Ref k Int)\n\nread : Kept -> Bool -> Int\nread (Kept a r) _ = finish a (fn _ -> get r)",
                prints: "7",
            },
            Help {
                help: "write one arm for each alternative",
                before: "data Kept = forall k. Kept (Arena k) (Ref k Int)\n\nread : Kept -> Bool -> Int\nread k b = match (k, b) with\n  | (Kept a r, True) | (Kept a r, False) -> finish a (fn _ -> get r)",
                after: "data Kept = forall k. Kept (Arena k) (Ref k Int)\n\nread : Kept -> Bool -> Int\nread k b = match (k, b) with\n  | (Kept a r, True) -> finish a (fn _ -> get r)\n  | (Kept a r, False) -> finish a (fn _ -> get r)",
                prints: "7",
            },
        ],
    );
    followed(
        "top : Ref h Int -> <Heap h, Panic> Int\n",
        &[Help {
            help: "hide no region and let the row parameter `<e>` of `Box` stand for these effects",
            before: "top r = match Box (fn () -> get r) with\n  | Box f -> f ()\n\ndata Box <e> = forall k. Box (Unit -> <Heap k, Panic | e> Int)",
            after: "top r = match Box (fn () -> get r) with\n  | Box f -> f ()\n\ndata Box <e> = Box (Unit -> <e> Int)",
            prints: "5",
        }],
    );
}

#[test]
fn a_variable_is_a_region_or_a_type() {
    followed(
        "top : Ref h Int -> <Heap h, Panic> Int\n",
        &[
            Help {
                help: "use one type variable for the region and another for the type",
                before: "top r = both 1 r\n\nboth : h -> Ref h Int -> <Heap h> Int\nboth _ r = get r",
                after: "top r = both 1 r\n\nboth : t -> Ref h Int -> <Heap h> Int\nboth _ r = get r",
                prints: "5",
            },
            Help {
                help: "a parameter is a region only if a field uses it as one, as in `Ref h Int`",
                before: "top r = tagged (Tag 1) r\n\ndata Tag h = Tag Int\n\ntagged : Tag h -> Ref h Int -> <Heap h, Panic> Int\ntagged (Tag n) r = n + get r",
                after: "top r = tagged (Tag 1 None) r\n\ndata Tag h = Tag Int (Option (Ref h Int))\n\ntagged : Tag h -> Ref h Int -> <Heap h, Panic> Int\ntagged (Tag n _) r = n + get r",
                prints: "6",
            },
            Help {
                help: "name the region with a type variable, such as `h`",
                before: "top r = read r\n\nread : Ref Int Int -> <Heap Int> Int\nread r = get r",
                after: "top r = read r\n\nread : Ref h Int -> <Heap h> Int\nread r = get r",
                prints: "5",
            },
            Help {
                help: "the import only gives it a qualified name; write `Arena.within`",
                before: "top r =\n  let New a = Arena.new ()\n  let (n, a) = within a (fn g -> get (ref g 7))\n  Arena.close a\n  n",
                after: "top r =\n  let New a = Arena.new ()\n  let (n, a) = Arena.within a (fn g -> get (ref g 7))\n  Arena.close a\n  n",
                prints: "7",
            },
        ],
    );
}
