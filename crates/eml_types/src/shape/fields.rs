//! レコードのフィールドの型とKind(docs/spec/types.mdの「フィールドの解決」)。射影と更新は、値の型の節点の引数を
//! 宣言のフィールドの型に代入して、読むフィールドの型だけを作る。コンストラクタの全体を具体化すると、n個のフィールドの
//! レコードのn個の値を1回ずつ射影する本体が、nの2乗の大きさの型とKindの問題を作るからである。

use eml_hir::{ItemMap, TypeDef};
use rustc_hash::FxHashMap;

use super::{Shape, ShapeId, ShapeLin, ShapeNode};
use crate::data::DataKind;
use crate::kind::Bound;
use crate::table::{Row, Table, Tail, Ty, TyShape};
use crate::ty::Linearity;
use crate::walk::{PostOrder, Step, any_preorder};

/// コンストラクタのフィールドの型の場所と、Kindの決まり方。宣言だけで決まるので、段0で1回だけ作る。
pub(crate) struct FieldTable {
    /// フィールドごとの型の節点。
    roots: Box<[ShapeId]>,
    /// Kindに効く位置の葉ごとの、その葉を持つフィールド。番号の順に並ぶ。`LIN_LEAF`は定数の`Lin`、`1 + p`は
    /// `Shape::rigids`の`p`番の型変数である。フィールドのKindの上限は持つ葉の上限のjoinなので、どの葉も`Unr`のときにだけ
    /// `Unr`である。
    leaves: Box<[Vec<u32>]>,
}

/// `FieldTable::leaves`の中の、定数の`Lin`の番号。
const LIN_LEAF: usize = 0;

/// 値の型の節点に代入して作ったもの。どの表も引くだけで回らないので、ハッシュの順は結果に届かない。
#[derive(Default)]
pub(crate) struct FieldNodes {
    /// フィールドの型の節点。値の型の節点と、宣言の型の節点の組ごとに1つである。同じ値の型の同じフィールドを読むたびに
    /// 型を作り直すと、大きさnの型のフィールドのn個の射影が、nの2乗の大きさの型を作るからである。
    types: FxHashMap<(Ty, ShapeId), Ty>,
    /// 値の型の節点のrowの引数。ラベルを持つ引数は、それに束縛した1つのrow変数(`Table::row_alias`)に替えてある。
    /// ラベルをフィールドごとに写すと、m個のラベルを持つ値のn個のフィールドの型が、m×n個のラベルを持つからである。
    rows: FxHashMap<Ty, Box<[Row]>>,
    /// 更新した値の型の節点の、すべてのフィールドの型。更新はどれもすべてのフィールドの型を持つので、同じ節点の
    /// 2度目からの更新は、フィールドごとに表を引かずにこの並びを写す。
    all: FxHashMap<Ty, Box<[Ty]>>,
}

/// コンストラクタが1つのレコードのフィールド。
#[derive(Clone, Copy)]
pub(crate) struct Fields<'a> {
    pub shape: &'a Shape,
    pub table: &'a FieldTable,
}

impl FieldTable {
    /// `shape`は`arity`個のフィールドのコンストラクタの形である。`data_kinds`は不動点に達したものを渡す。
    pub fn new(shape: &Shape, arity: usize, data_kinds: &ItemMap<TypeDef, DataKind>) -> FieldTable {
        let mut roots = Vec::with_capacity(arity);
        let mut spine = shape.root;
        for _ in 0..arity {
            let ShapeNode::Fn { param, ret, .. } = shape.node(spine) else {
                unreachable!("a constructor takes one argument per field");
            };
            roots.push(*param);
            spine = *ret;
        }
        debug_assert!(
            arrows_are_constant(shape, &roots),
            "a field's type holds an inferred arrow"
        );
        let mut leaves = vec![Vec::new(); 1 + shape.rigids.len()];
        // 節点を最後に見たフィールドの番号 + 1
        let mut seen = vec![0; shape.nodes.len()];
        for (field, &root) in (0..).zip(&roots) {
            let mut hold = |leaf: usize| {
                if leaves[leaf].last() != Some(&field) {
                    leaves[leaf].push(field);
                }
            };
            // 見る節点と場合分けは`Table::kind_bound`と同じである。型の表に置く前なので、変数は型引数の番号のまま集める
            let mut stack = vec![root];
            while let Some(id) = stack.pop() {
                if std::mem::replace(&mut seen[id.index()], field + 1) == field + 1 {
                    continue;
                }
                match shape.node(id) {
                    ShapeNode::Con(def, args, _) => {
                        let kind = &data_kinds[*def];
                        if kind.lin {
                            hold(LIN_LEAF);
                            continue;
                        }
                        let effective = args.iter().zip(&kind.params);
                        stack.extend(
                            effective
                                .filter(|(_, effective)| **effective)
                                .map(|(&arg, _)| arg),
                        );
                    }
                    ShapeNode::Tuple(elements) => stack.extend(elements),
                    ShapeNode::Fn { lin, .. } => {
                        if *lin == ShapeLin::Known(Linearity::Lin) {
                            hold(LIN_LEAF);
                        }
                    }
                    ShapeNode::Rigid(param) => hold(1 + *param),
                    ShapeNode::Error => {}
                }
            }
        }
        FieldTable {
            roots: roots.into(),
            leaves: leaves.into(),
        }
    }

    /// `Fields::held`が返す番号の葉を持つフィールド。番号の順に並ぶ。
    pub fn leaf(&self, leaf: u32) -> &[u32] {
        &self.leaves[leaf as usize]
    }
}

/// `roots`の下の矢印がどれも定数か。宣言に書いたフィールドの型の矢印は推論しない(docs/spec/types.mdの「関数型」)。
fn arrows_are_constant(shape: &Shape, roots: &[ShapeId]) -> bool {
    let mut seen = vec![false; shape.nodes.len()];
    !roots.iter().any(|&root| {
        any_preorder(root, |id, stack| {
            if std::mem::replace(&mut seen[id.index()], true) {
                return false;
            }
            let node = shape.node(id);
            node.for_each_child(|child| stack.push(child));
            matches!(
                node,
                ShapeNode::Fn {
                    lin: ShapeLin::Var(_),
                    ..
                }
            )
        })
    })
}

impl Fields<'_> {
    /// 値の型の節点`node`の、`field`番のフィールドの型。`node`の型引数とrowの引数を宣言の型に代入する。未束縛の
    /// 変数も制約も作らず、`node`から届く未束縛の変数と定数だけを持つ。
    pub fn ty(self, table: &mut Table<'_>, node: Ty, field: u32, nodes: &mut FieldNodes) -> Ty {
        let root = self.table.roots[field as usize];
        let FieldNodes { types, rows, .. } = nodes;
        if let Some(&ty) = types.get(&(node, root)) {
            return ty;
        }
        let rows = rows.entry(node).or_insert_with(|| shared_rows(table, node));
        let mut walk = PostOrder::new(root);
        let mut children = Vec::new();
        while let Some(step) = walk.next() {
            match step {
                Step::Enter(id) => {
                    if !types.contains_key(&(node, id)) {
                        self.shape
                            .node(id)
                            .for_each_child(|child| children.push(child));
                        walk.expand(id, children.drain(..));
                    }
                }
                Step::Leave(id) => {
                    let ty = super::build_node(
                        table,
                        self.shape.node(id),
                        |child| types[&(node, child)],
                        |table, param| arguments(table, node).0[param],
                        |_, param| rows[param].clone(),
                        |_| unreachable!("a field's arrows are constants"),
                    );
                    types.insert((node, id), ty);
                }
            }
        }
        types[&(node, root)]
    }

    /// 値の型の節点`node`の、すべてのフィールドの型。フィールドの番号の順に並ぶ。
    pub fn all<'n>(self, table: &mut Table<'_>, node: Ty, nodes: &'n mut FieldNodes) -> &'n [Ty] {
        if !nodes.all.contains_key(&node) {
            let types = (0..self.table.roots.len() as u32)
                .map(|field| self.ty(table, node, field, nodes))
                .collect();
            nodes.all.insert(node, types);
        }
        &nodes.all[&node]
    }

    /// 値の型の節点`node`のフィールドが持つ葉のうち、Kindの上限が定数の`Unr`でないものの番号(`FieldTable::leaf`)と上限。
    /// フィールドのKindが`Unr`以下であることは、そのどの葉も`Unr`以下であることと同じなので、フィールドごとの上限は
    /// 要らない。手間は型引数の数に比例し、フィールドの数にも、フィールドが持つ型変数の組の数にもよらない。
    pub fn held(self, table: &mut Table<'_>, node: Ty) -> Vec<(u32, Bound<Linearity>)> {
        let mut held = Vec::new();
        for (leaf, fields) in self.table.leaves.iter().enumerate() {
            if fields.is_empty() {
                continue;
            }
            let bound = match leaf {
                LIN_LEAF => Bound::Const(Linearity::Lin),
                _ => {
                    let arg = arguments(table, node).0[leaf - 1];
                    table.kind_bound(arg)
                }
            };
            if bound != Bound::Const(Linearity::Unr) {
                held.push((leaf as u32, bound));
            }
        }
        if cfg!(debug_assertions) && self.table.roots.len() <= 64 {
            self.check_held(table, node, &held);
        }
        held
    }

    /// `held`の葉を持つフィールドが、フィールドの型を1つずつ作って調べたものと一致することを確かめる。
    fn check_held(self, table: &mut Table<'_>, node: Ty, held: &[(u32, Bound<Linearity>)]) {
        let mut listed: Vec<u32> = held
            .iter()
            .flat_map(|&(leaf, _)| self.table.leaf(leaf))
            .copied()
            .collect();
        listed.sort_unstable();
        listed.dedup();
        let mut nodes = FieldNodes::default();
        let found: Vec<u32> = (0..self.table.roots.len() as u32)
            .filter(|&field| {
                let ty = self.ty(table, node, field, &mut nodes);
                table.kind_bound(ty) != Bound::Const(Linearity::Unr)
            })
            .collect();
        assert_eq!(listed, found, "the field table misjudges a field");
    }
}

/// 値の型の節点`node`のrowの引数。ラベルを持つ引数は、それに束縛したrow変数だけのrowに替える。
fn shared_rows(table: &mut Table<'_>, node: Ty) -> Box<[Row]> {
    let rows = arguments(table, node).1.to_vec();
    rows.into_iter()
        .map(|row| {
            if row.labels.is_empty() {
                return row;
            }
            Row {
                labels: Vec::new(),
                tail: Tail::Var(table.row_alias(row)),
            }
        })
        .collect()
}

/// 値の型の節点の型引数とrowの引数。
fn arguments<'t>(table: &'t Table<'_>, node: Ty) -> (&'t [Ty], &'t [Row]) {
    match table.shape(node) {
        TyShape::Con(_, args, rows) => (args, rows),
        _ => unreachable!("a record's type is a data type"),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fmt::Write as _;

    use eml_hir::{EffectId, TypeDefId};
    use rustc_hash::FxHashSet;

    use super::*;
    use crate::check::Signatures;
    use crate::context::Context;
    use crate::kind::Provenance;
    use crate::kind::problem::{Bounds, OwnVars};
    use crate::store::TypeStore;
    use crate::table::{ArrowLin, Exporter, Label, VarNames};

    const TOTAL: usize = 4_000;
    const PREFIX: usize = 200;
    /// 1つのプログラムにまとめるレコードの数。
    const BATCH: usize = 200;

    /// `Lin`の型、Kindに効く型引数と効かない型引数、rowの引数を持つ宣言。
    const DECLARATIONS: &str = "\
effect Tick where
  tick : Unit -> Int

effect Put s where
  put : s -> Unit

data L : Lin = | L
data Box a = | Box a
data Ghost a = | Ghost (Unit -> a)
data Mixed a b = | Mixed (Unit -> a) b
data H a <e> = | H (Unit -> <e> a)

";

    /// SplitMix64。依存を増やさず、どの環境でも同じ列を得るために持つ。
    struct Rng(u64);

    impl Rng {
        fn below(&mut self, n: usize) -> usize {
            self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            ((z ^ (z >> 31)) % n as u64) as usize
        }
    }

    /// フィールドに書く型。
    fn written(rng: &mut Rng, depth: usize) -> String {
        if depth == 0 || rng.below(4) == 0 {
            return ["Int", "a", "b", "c", "a", "b", "L"][rng.below(7)].to_string();
        }
        let row = |rng: &mut Rng, arg: &str| {
            ["<e>", "<Tick | e>", "<Tick>", "<IO | e>", "<>"]
                .get(rng.below(6))
                .map_or(format!("<Put ({arg}) | e>"), |row| row.to_string())
        };
        let first = written(rng, depth - 1);
        let second = written(rng, depth - 1);
        match rng.below(9) {
            0 => format!("(Box {first})"),
            1 => format!("(List {first})"),
            2 => format!("(Ghost {first})"),
            3 | 4 => format!("(Mixed {first} {second})"),
            5 => format!("({first}, {second})"),
            6 => format!("(once {first} -> {second})"),
            7 => format!("({first} -> {} {second})", row(rng, &first)),
            _ => format!("(H {first} {})", row(rng, &second)),
        }
    }

    /// 値の型の引数。
    fn argument(
        rng: &mut Rng,
        table: &mut Table<'_>,
        list: TypeDefId,
        rigid: Ty,
        depth: usize,
    ) -> Ty {
        if depth > 0 && rng.below(3) == 0 {
            let first = argument(rng, table, list, rigid, depth - 1);
            let second = argument(rng, table, list, rigid, depth - 1);
            return match rng.below(2) {
                0 => table.alloc(TyShape::Tuple(vec![first, second])),
                _ => table.alloc(TyShape::Con(list, vec![first], Vec::new())),
            };
        }
        let unit = table.unit;
        match rng.below(6) {
            0 | 1 => unit,
            2 => rigid,
            3 => table.fresh_var(),
            4 => table.function_with(unit, ArrowLin::Known(Linearity::Lin), Row::pure(), unit),
            _ => table.function_with(unit, ArrowLin::Known(Linearity::Unr), Row::pure(), unit),
        }
    }

    /// 値の型のrowの引数。
    fn row_argument(rng: &mut Rng, table: &mut Table<'_>, tick: EffectId) -> Row {
        let labels = match rng.below(2) {
            0 => Vec::new(),
            _ => vec![Label {
                effect: tick,
                args: Vec::new(),
            }],
        };
        let tail = match rng.below(3) {
            0 => Tail::Closed,
            1 => Tail::Var(table.fresh_row_var()),
            _ => Tail::Var(table.fresh_rigid_row("r")),
        };
        Row { labels, tail }
    }

    /// n個のフィールドの型がm個のラベルのrowの引数を写すと、m×n個のラベルを持つ。読む型は同じなので、書き出した型の
    /// 比べでは分からない。
    #[test]
    fn the_fields_of_a_value_share_the_labels_of_a_row_argument() {
        let (program, _) = crate::test_program_with_files(
            "\
effect Tick where
  tick : Unit -> Int

data F <e> = | F { run : Unit -> <e> Int }
data R <e> <f> = | R { a : Unit -> <e> Int, b : Unit -> <Tick | e> Int, c : F <e>, d : Unit -> <f> Int }
",
        );
        let context = Context::new(&program);
        let signatures: Signatures = crate::check::signatures(&program, &context);
        let (tick, _) = program
            .effects()
            .find(|(_, effect)| effect.name == "Tick")
            .unwrap();
        let find = |name: &str| {
            let mut constructors = program.constructors();
            let (id, constructor) = constructors.find(|(_, c)| c.name == name).unwrap();
            (id, constructor.ty)
        };
        let ((id, def), (inner, _)) = (find("R"), find("F"));
        let mut table = Table::new(&context);
        let label = Label {
            effect: tick,
            args: Vec::new(),
        };
        let open = Tail::Var(table.fresh_row_var());
        let labelled = Row {
            labels: vec![label.clone(), label],
            tail: open,
        };
        let bare = Row {
            labels: Vec::new(),
            tail: open,
        };
        let node = table.alloc(TyShape::Con(def, Vec::new(), vec![labelled, bare.clone()]));
        let mut nodes = FieldNodes::default();
        let types = signatures
            .fields(id)
            .all(&mut table, node, &mut nodes)
            .to_vec();
        let run = signatures
            .fields(inner)
            .ty(&mut table, types[2], 0, &mut nodes);
        let row = |ty: Ty| match table.shape(ty) {
            TyShape::Fn { row, .. } => row.clone(),
            TyShape::Con(_, _, rows) => rows[0].clone(),
            _ => unreachable!("the fields are arrows and data types"),
        };
        let shared = row(types[0]);
        assert!(shared.labels.is_empty());
        assert_ne!(shared.tail, open);
        assert_eq!(table.resolve_row(&shared).labels.len(), 2);
        assert_eq!(row(types[1]).labels.len(), 1);
        assert_eq!(row(types[1]).tail, shared.tail);
        assert_eq!(row(types[2]), shared);
        assert_eq!(row(run), shared);
        // ラベルのない引数は、変数を挟まずに末尾を渡す
        assert_eq!(row(types[3]), bare);
    }

    /// 同じフィールドを読むたびに型を作り直すと、大きさnの型のフィールドのn個の射影がnの2乗の大きさの型を作る。読む型は
    /// 同じなので、書き出した型の比べでは分からない。
    #[test]
    fn a_field_read_twice_is_one_node() {
        let (program, _) =
            crate::test_program_with_files("data R a = | R { pair : (a, a), x : Int }\n");
        let context = Context::new(&program);
        let signatures: Signatures = crate::check::signatures(&program, &context);
        let (id, constructor) = (program.constructors())
            .find(|(_, c)| c.name == "R")
            .unwrap();
        let mut table = Table::new(&context);
        let node = table.alloc(TyShape::Con(constructor.ty, vec![table.unit], Vec::new()));
        let (fields, mut nodes) = (signatures.fields(id), FieldNodes::default());
        let first = fields.ty(&mut table, node, 0, &mut nodes);
        assert_eq!(fields.ty(&mut table, node, 0, &mut nodes), first);
    }

    /// 上限`bound`の下の、joinでない上限の集まり。
    fn joined(lin: &Bounds<Linearity>, bound: Bound<Linearity>) -> FxHashSet<Bound<Linearity>> {
        let mut leaves = FxHashSet::default();
        let mut stack = vec![bound];
        while let Some(bound) = stack.pop() {
            let before = stack.len();
            let edges = lin.constraints.iter().zip(&lin.origins);
            stack.extend(
                edges
                    .filter(|&(&(_, upper), origin)| upper == bound && *origin == Provenance::Join)
                    .map(|(&(lower, _), _)| lower),
            );
            if stack.len() == before {
                leaves.insert(bound);
            }
        }
        leaves
    }

    /// 種から決まるレコードの値の型ごとに、代入で作ったフィールドの型と`held`を、コンストラクタの全体を具体化して
    /// 結果の型を値の型と単一化したものと比べる。`held`のフィールドの数と、残りのフィールドの数を返す。
    fn compare(from: usize, to: usize) -> (usize, usize) {
        let mut text = DECLARATIONS.to_string();
        for index in from..to {
            let mut rng = Rng(index as u64);
            let fields: Vec<String> = (0..1 + rng.below(6))
                .map(|field| format!("f{field} : {}", written(&mut rng, 3)))
                .collect();
            let fields = fields.join(", ");
            writeln!(text, "data R{index} a b c <e> = | R{index} {{ {fields} }}").unwrap();
        }
        let (program, _) = crate::test_program_with_files(&text);
        let context = Context::new(&program);
        let signatures: Signatures = crate::check::signatures(&program, &context);
        let mut types = TypeStore::for_program(&program);
        let names = VarNames::default();
        let (tick, _) = program
            .effects()
            .find(|(_, effect)| effect.name == "Tick")
            .unwrap();
        let mut counts = (0, 0);
        for (id, constructor) in program.constructors() {
            let Some(index) = constructor.name.strip_prefix('R') else {
                continue;
            };
            let Ok(index) = index.parse::<u64>() else {
                continue;
            };
            assert_eq!(
                constructor.field_names.as_ref().map(Vec::len),
                Some(constructor.fields.len())
            );
            let shape = signatures.fields(id).shape;
            assert!(
                !shape.nodes.contains(&ShapeNode::Error),
                "the generator made an ill-formed declaration: R{index}"
            );
            let mut rng = Rng(!index);
            for _ in 0..4 {
                let mut table = Table::new(&context);
                let (rigid, _) = table.fresh_rigid("t");
                let args = (0..3)
                    .map(|_| argument(&mut rng, &mut table, context.lang.list, rigid, 2))
                    .collect();
                let rows = vec![row_argument(&mut rng, &mut table, tick)];
                let node = table.alloc(TyShape::Con(constructor.ty, args, rows));
                let fields = signatures.fields(id);
                let mut nodes = FieldNodes::default();
                let count = constructor.fields.len() as u32;
                let substituted: Vec<Ty> = (0..count)
                    .map(|field| fields.ty(&mut table, node, field, &mut nodes))
                    .collect();
                let mut spine = fields.shape.instantiate(&mut table).ty;
                let mut instantiated = Vec::new();
                for _ in 0..count {
                    let &TyShape::Fn { param, ret, .. } = table.shape(spine) else {
                        unreachable!("a constructor takes one argument per field");
                    };
                    instantiated.push(param);
                    spine = ret;
                }
                assert_eq!(table.unify(spine, node), Ok(()));
                // Kindを問うのは、型引数を束ね終えてからである
                table.solve_kinds();
                let held = fields.held(&mut table, node);
                let mut expected = Vec::new();
                for (field, (&new, &old)) in (0..).zip(substituted.iter().zip(&instantiated)) {
                    let mut exporter = Exporter::named(&table, &mut types, &names);
                    assert_eq!(
                        exporter.export(new),
                        exporter.export(old),
                        "R{index}.f{field}"
                    );
                    let bound = table.kind_bound(old);
                    if bound != Bound::Const(Linearity::Unr) {
                        expected.push((field, bound));
                    }
                }
                let problem = table.into_problem(Vec::new(), OwnVars::default());
                // joinの変数は作るたびに違うので、上限はjoinの下の葉で比べる
                let mut found: BTreeMap<u32, FxHashSet<_>> = BTreeMap::new();
                for &(leaf, bound) in &held {
                    for &field in fields.table.leaf(leaf) {
                        let bounds = found.entry(field).or_default();
                        bounds.extend(joined(&problem.lin, bound));
                    }
                }
                let expected: BTreeMap<u32, FxHashSet<_>> = expected
                    .into_iter()
                    .map(|(field, bound)| (field, joined(&problem.lin, bound)))
                    .collect();
                assert_eq!(found, expected, "R{index}");
                counts.0 += found.len();
                counts.1 += count as usize - found.len();
            }
        }
        counts
    }

    fn compare_all(total: usize) {
        for from in (0..total).step_by(BATCH) {
            let (held, unr) = compare(from, from + BATCH);
            // どちらかに偏った種では、比べても何も確かめない
            assert!(
                held > BATCH && unr > BATCH,
                "{held} held, {unr} unrestricted"
            );
        }
    }

    #[test]
    fn fields_agree_with_the_instantiated_constructor() {
        compare_all(PREFIX);
    }

    #[test]
    #[ignore = "full differential set"]
    fn all_fields_agree_with_the_instantiated_constructor() {
        compare_all(TOTAL);
    }
}
