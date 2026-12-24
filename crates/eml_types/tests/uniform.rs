//! 一様な位置のグラフ (docs/spec/core-ir.md の「一様な位置と制約付きの多相再帰」)。

use eml_test_support::check;
use eml_types::InstanceNode;

fn uniform_functions(text: &str) -> Vec<(String, usize)> {
    let checked = check(text);
    assert!(
        checked.diagnostics.iter().all(|d| !d.is_error()),
        "{:?}",
        checked.diagnostics
    );
    let program = &checked.program;
    let mut found: Vec<(String, usize)> = program
        .functions()
        .flat_map(|(id, function)| {
            let count = function
                .signature
                .as_ref()
                .map_or(0, |s| s.generics.type_vars().len());
            let uniform = &checked.typed.uniform;
            (0..count)
                .filter(move |&i| uniform.function(id, i))
                .map(move |i| (function.name.clone(), i))
        })
        .collect();
    found.sort();
    found
}

#[test]
fn polymorphic_recursion_without_constraints_is_uniform() {
    let text = "depth : Int -> a -> <Panic> Int\ndepth n x = if n == 0 then 0 else 1 + depth (n - 1) (x, x)";
    assert_eq!(uniform_functions(text), [("depth".to_string(), 0)]);
}

#[test]
fn another_method_of_the_same_instance_at_a_larger_type_is_not_a_cycle() {
    // メソッドの参照は解決先の関数にだけ辺を引くので、`!=` から `==` への参照は循環にならない
    // (docs/spec/core-ir.md の「一様な位置と制約付きの多相再帰」の辺の 2.)
    let text = "class Same a where\n  same : a -> a -> Bool\n  differ : a -> a -> Bool\n\ndata Box a = | Box a\n\ninstance Same a => Same (Box a) where\n  same (Box x) (Box y) = same x y\n  differ p q = not (same (Box p) (Box q))";
    assert_eq!(uniform_functions(text), Vec::<(String, usize)>::new());
}

#[test]
fn growth_through_a_method_variable_is_found() {
    // instance が `b` の値を写すか捨てると E2011 になるので、`b` によらず `Unr` な `Proxy b` を大きくする
    let text = "data Proxy b = | Proxy\n\ngrow : Proxy b -> Proxy (b, b)\ngrow _ = Proxy\n\nclass C a where\n  m : a -> Int -> Proxy b -> <Panic> Int\n\ninstance C Int where\n  m x n p = if n == 0 then 0 else m x (n - 1) (grow p)";
    assert_eq!(uniform_functions(text), [("C Int.m".to_string(), 0)]);
}

#[test]
fn growth_through_a_constrained_call_is_found() {
    // `g` の制約 `Show2 (Box (Box a))` を解くと、instance の節点へ大きくなる辺が引かれ、instance のメソッドから `f` に
    // 戻る。単相化すると `f@[T]`、`g@[Box (Box T)]`、`Show2 Box.show2@[Box T]`、`f@[Box T]` と止まらない
    // 大きくなる成分は instance の頭と `f` で制約を持つ。報告は成分ごとに1つで、プログラムの順で最初の位置を指す
    let text = "class Show2 a where\n  show2 : a -> Int\n\ndata Box a = | Box a\n\ninstance Show2 a => Show2 (Box a) where\n  show2 (Box x) = f x\n\nf : Show2 a => a -> Int\nf x = g (Box (Box x))\n\ng : Show2 a => a -> Int\ng x = show2 x";
    let checked = check(text);
    insta::assert_snapshot!(eml_test_support::full(checked.files(), &checked.diagnostics), @"
    E2012 6:27 `Show2 (Box a)` would need an instance of `Show2` at infinitely many types
      6:27 a constrained type variable grows on each recursive call
      9:1 also grows here
      note: instances are chosen at compile time, so a constraint cannot follow polymorphic recursion
    ");
}

#[test]
fn growing_components_at_one_instance_head_are_reported_in_a_fixed_order() {
    // `a` と `b` は別の成分で大きくなり、どちらも instance の頭を指す。制約のクラスが違うので両方を報告し、
    // 何度検査しても同じ順にする
    let text = "class Sh a where\n  sh : a -> Int\n\ndata Box a = | Box a\n\ninstance Sh a => Sh (Box a) where\n  sh (Box x) = sh x\n\ninstance Eq b => Eq (Box b) where\n  (Box x) == (Box y) = x == y\n\ndata N a b =\n  | F a b\n  | NA (N (Box a) b)\n  | NB (N a (Box b))\n\ninstance (Sh a, Eq b) => Sh (N a b) where\n  sh n = match n with\n    | F _ _ -> 0\n    | NA m -> sh m\n    | NB m -> sh m";
    let render = || {
        let checked = check(text);
        eml_test_support::full(checked.files(), &checked.diagnostics)
    };
    let first = render();
    for _ in 0..20 {
        assert_eq!(render(), first);
    }
    insta::assert_snapshot!(first, @"
    E2012 17:29 `Sh (N a b)` would need an instance of `Eq` at infinitely many types
      17:29 a constrained type variable grows on each recursive call
      note: instances are chosen at compile time, so a constraint cannot follow polymorphic recursion
    E2012 17:29 `Sh (N a b)` would need an instance of `Sh` at infinitely many types
      17:29 a constrained type variable grows on each recursive call
      note: instances are chosen at compile time, so a constraint cannot follow polymorphic recursion
    ");
}

#[test]
fn a_default_method_reaches_the_instance_it_was_resolved_from() {
    // 既定のメソッドの `differ` は、与えられた `Same a` の証拠として同じ instance の `same` を呼ぶ。単相化すると
    // `Same Box.same@[T]`、`differ@[Box (Box T)]`、`Same Box.same@[Box T]` と止まらない
    let text = "class Same a where\n  same : a -> a -> Bool\n  differ : a -> a -> Bool\n  differ x y = not (same x y)\n\ndata Box a = | Box a\n\ninstance Same a => Same (Box a) where\n  same (Box x) (Box y) = differ (Box (Box x)) (Box (Box y))";
    let checked = check(text);
    insta::assert_snapshot!(eml_test_support::full(checked.files(), &checked.diagnostics), @"
    E2012 8:25 `Same (Box a)` would need an instance of `Same` at infinitely many types
      8:25 a constrained type variable grows on each recursive call
      note: instances are chosen at compile time, so a constraint cannot follow polymorphic recursion
    ");
}

#[test]
fn a_derived_nested_type_is_a_growing_instance_node() {
    // フィールド `Nested (a, a)` の制約を解くと、導出した instance の節点から自分へ大きくなる辺が引かれる
    // (docs/spec/core-ir.md の「一様な位置と制約付きの多相再帰」の辺の 5.)。文脈 `Show a` を持つ位置なので E2012 に
    // なり、`deriving` のクラス名を指す
    let text = "data Nested a =\n  | Flat a\n  | Nest (Nested (a, a))\n  deriving Show";
    let checked = check(text);
    let program = &checked.program;
    let (instance, _) = program
        .instances()
        .find(|(_, def)| program.names.view(None).ty(def.head) == "Nested")
        .expect("the derived instance");
    assert!(
        checked
            .typed
            .uniform
            .instance(InstanceNode::Declared(instance), 0)
    );
    insta::assert_snapshot!(eml_test_support::full(checked.files(), &checked.diagnostics), @"
    E2012 4:12 `Show (Nested a)` would need an instance of `Show` at infinitely many types
      4:12 a constrained type variable grows on each recursive call
      note: instances are chosen at compile time, so a constraint cannot follow polymorphic recursion
    ");
}
