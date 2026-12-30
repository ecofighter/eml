//! 既知の閉包をフィールドに持つ`con`を受ける呼び出しと閉包の、鍵ごとの複製
//! (docs/spec/core-ir.mdの「`con`の値の形についての特殊化」)。
//!
//! 複製は、呼び出し先の書き換えた後のコードの引数を、`con`のフィールドの閉包の捕獲と値のフィールドに開いたもので、
//! エントリで`closure`と`con`を作り直す。作り直した値は同じ関数の中の既知の`con`と既知の閉包なので、既知の
//! コンストラクタの規則がその`match`を解き、使われなくなった値は純粋な`let`として消える。値そのものが要る所では、
//! 作り直した値がそのまま残る。複製は作ったときに同じ規則で1回だけ書き換えるので、コードは鍵だけで決まる
//! (docs/spec/lir.mdの「追記」)。

use super::known_con::{known_cons, uses};
use super::{Fuser, Status};
use crate::bound::listable;
use crate::optimize::known::{Callee, KnownClosure, known_closures};
use crate::optimize::specialize::{
    ArgShape, ClosureShape, FieldShape, Key, MAX_KEY_DEPTH, copy_name, key_depth,
};
use crate::{Call, CoreFn, Rhs, Stmt, StmtKind, TermKind};
use eml_lir::{At, Atom, CasePattern, Ctor, FnIdx, Mark, Repr, ScopeId, VarId, VarInfo, push_var};
use rustc_hash::{FxHashMap, FxHashSet};

/// 鍵の位置ごとの形と、その位置の値の代わりに複製へ渡す実引数。
type Plan = Vec<(usize, ArgShape, Vec<Atom>)>;

/// 関数の引数のうち、`con` の形について特殊化してよい位置 (`con_params`)。
#[derive(Debug, Clone, Default)]
pub(super) struct ConParams {
    /// 値のまま直接の呼び出しに渡すか、`closure` で捕まえる引数の位置。渡した先で何に使うかは見えないので、どの
    /// フィールドの閉包も使いうるとする。
    passed: Vec<bool>,
    /// `switch` か `unpack` で開いた引数の、閉包として使うフィールド (引数の位置、タグ、フィールドの添字)。閉包として
    /// 使うとは、`apply` するか、直接の呼び出しに渡すか、`closure` で捕まえることである。
    fields: FxHashSet<(usize, u32, usize)>,
}

impl ConParams {
    /// `position` の引数に `shape` の値を渡すとき、特殊化して何かが減るか。開いた後に閉包として使うフィールドに、
    /// 既知の閉包があるときである。データに入れるか返すだけの引数や、閉包を使わないフィールドしか読まない引数
    /// (`display` の関数の値の `<fn>`) を特殊化しても、値を作り直すだけで何も減らないためである (既知の閉包の
    /// `passed_params` と同じ考え方)。
    fn opens(&self, position: usize, shape: &ArgShape) -> bool {
        let ArgShape::Con { ctor, fields } = shape else {
            return false;
        };
        self.passed.get(position).copied().unwrap_or(false)
            || fields.iter().enumerate().any(|(field, shape)| {
                matches!(shape, FieldShape::Closure(_))
                    && self.fields.contains(&(position, ctor.tag, field))
            })
    }
}

/// 引数ごとの、`con` の形について特殊化してよい位置。判断は関数の書き換えた後のコードだけで決まる。`own` は関数
/// 自身の番号である。自分を呼ぶときに渡すだけの引数は、渡した先でも同じ判断になるので、渡したとは数えない。
pub(super) fn con_params(function: &CoreFn, own: FnIdx, callees: &[Callee]) -> ConParams {
    let params = function.params();
    let position = |var: VarId| params.iter().position(|&param| param == var);
    let mut passed = vec![false; params.len()];
    // 開いたフィールドの変数から、(引数の位置、タグ、フィールドの添字) へ
    let mut opened: FxHashMap<VarId, (usize, u32, usize)> = FxHashMap::default();
    for block in &function.blocks {
        for stmt in &block.stmts {
            if let StmtKind::Unpack {
                value,
                ctor,
                fields,
            } = &stmt.kind
                && let Some(at) = position(*value)
            {
                for (slot, field) in fields.bound() {
                    opened.insert(field, (at, ctor.tag, slot));
                }
            }
        }
        if let TermKind::Switch {
            scrutinee: Atom::Var(scrutinee),
            cases,
            ..
        } = &block.term.kind
            && let Some(at) = position(*scrutinee)
        {
            for case in cases {
                if let [CasePattern::Tag(tag)] = case.patterns[..] {
                    for (index, &field) in case.fields.iter().enumerate() {
                        opened.insert(field, (at, tag, index));
                    }
                }
            }
        }
    }
    let mut fields = FxHashSet::default();
    for stmt in function.blocks.iter().flat_map(|block| &block.stmts) {
        match &stmt.kind {
            StmtKind::Let {
                var: _,
                rhs:
                    Rhs::Call {
                        call: Call::Apply { callee, .. },
                        mask: _,
                    },
            } => {
                if let Atom::Var(var) = callee
                    && let Some(&field) = opened.get(var)
                {
                    fields.insert(field);
                }
            }
            StmtKind::Let {
                var: _,
                rhs:
                    Rhs::Call {
                        call: Call::Direct(target, args),
                        mask: _,
                    }
                    | Rhs::MakeClosure(target, args),
            } if *target != own && callees[target.0 as usize].wrapper.is_none() => {
                for &arg in args {
                    let Atom::Var(var) = arg else {
                        continue;
                    };
                    if let Some(&field) = opened.get(&var) {
                        fields.insert(field);
                    }
                    if let Some(at) = position(var) {
                        passed[at] = true;
                    }
                }
            }
            _ => {}
        }
    }
    ConParams { passed, fields }
}

/// 既知の閉包をフィールドに持つ `con` を受ける直接の呼び出しと `closure` を、鍵ごとの複製に向ける。複製に向けた
/// 直接の呼び出しの結果の変数を集め、呼ぶ側がインライン化の候補にする。
///
/// `Unr` でない `con` は、使う所がすべて開ける位置のときだけ開く。`Unr` でない値は経路ごとにちょうど1回使われるので、
/// どの経路でも捕獲とフィールドの所有権が複製の引数へ1回だけ移り、使われなくなった `con` と閉包の `let` は消える。
/// 開けない使う所が残ると、捕獲を `con` と複製の引数の2か所で消費することになる (`unr` でない既知の閉包と同じ
/// 規則)。フィールドの `Unr` でない閉包も、使う所がその `con` だけのときに限る。
///
/// 文はブロックの番号の順、ブロックの中の順に見る。定義は使う所を支配し、辺は番号の大きいブロックへ向かうので、
/// `con` のフィールドの閉包を複製に向ける `closure` は、その `con` を使う所より先に見る。そのため `con` の形は使う所に
/// よらず1つに決まり、`Iter.map f (Iter.filter p it)` のように重ねた閉包にも、内側から順に複製が届く。
///
/// 新しい複製は、作ったその場で、続きの文を見る前に書き換える。その書き換えがまた複製を作るので、文の位置を
/// カーソルに持ち、複製を作ったら止まる(`step`)。呼び手が複製を書き換え終えたら、止まった文を複製に向けて
/// 続ける(`resume`)。
pub(super) struct Redirect {
    cons: FxHashMap<VarId, (Ctor, Vec<Atom>)>,
    closures: FxHashMap<VarId, KnownClosure>,
    uses: Vec<usize>,
    sites: FxHashMap<VarId, Vec<(FnIdx, usize)>>,
    /// `con`の変数ごとの形。開かない`con`は`None`で、最初に使う所で決める
    shapes: FxHashMap<VarId, Option<(ArgShape, Vec<Atom>)>>,
    produced: Vec<VarId>,
    /// 次に見る文のブロックと、ブロックの中の位置。
    block: usize,
    index: usize,
    /// 新しい複製の書き換えを待っている文。
    waiting: Option<Waiting>,
}

/// 複製に向ける文と、その複製と実引数。
struct Waiting {
    block: usize,
    index: usize,
    var: VarId,
    copy: FnIdx,
    opened: Vec<Atom>,
    closure: bool,
}

/// `Redirect::step`の止まり方。
pub(super) enum Step {
    /// 新しい複製を作った。呼び手が先に書き換える。
    Copy(usize),
    /// どの文も見終えた。複製に向けた直接の呼び出しの結果の変数である。
    Done(Vec<VarId>),
}

impl Redirect {
    pub(super) fn new(function: &CoreFn) -> Redirect {
        let cons = known_cons(function);
        let mut redirect = Redirect {
            cons: FxHashMap::default(),
            closures: FxHashMap::default(),
            uses: Vec::new(),
            sites: FxHashMap::default(),
            shapes: FxHashMap::default(),
            produced: Vec::new(),
            block: 0,
            index: 0,
            waiting: None,
        };
        if cons.is_empty() {
            redirect.block = function.blocks.len();
            return redirect;
        }
        redirect.closures = known_closures(function);
        redirect.uses = uses(function);
        redirect.sites = sites(function, &cons);
        redirect.cons = cons;
        redirect
    }

    /// カーソルの文から見ていき、新しい複製を作ったらそこで止まる。
    pub(super) fn step(&mut self, function: &mut CoreFn, cx: &mut Fuser) -> Step {
        debug_assert!(self.waiting.is_none(), "a copy is still being rewritten");
        while self.block < function.blocks.len() {
            let (block, index) = (self.block, self.index);
            if index >= function.blocks[block].stmts.len() {
                self.block += 1;
                self.index = 0;
                continue;
            }
            self.index += 1;
            let StmtKind::Let { var, rhs } = &function.blocks[block].stmts[index].kind else {
                continue;
            };
            let (var, target, args, closure) = match rhs {
                Rhs::Call {
                    call: Call::Direct(target, args),
                    mask: _,
                } => (*var, *target, args, false),
                Rhs::MakeClosure(target, args) => (*var, *target, args, true),
                _ => continue,
            };
            let mut plan: Plan = Vec::new();
            for (position, &arg) in args.iter().enumerate() {
                let Atom::Var(con) = arg else {
                    continue;
                };
                let Some((ctor, fields)) = self.cons.get(&con) else {
                    continue;
                };
                let shape = self.shapes.entry(con).or_insert_with(|| {
                    let reprs = cx.field_reprs(function.repr(con), *ctor);
                    let (shape, values) =
                        cx.con_shape(function, *ctor, fields, &reprs, &self.closures, &self.uses)?;
                    // `Unr` でない `con` は、使う所がすべて開けるときだけ開く
                    let repr = function.repr(con);
                    let everywhere = self.sites[&con].len() == self.uses[con.0 as usize]
                        && self.sites[&con]
                            .iter()
                            .all(|&(target, position)| cx.opens_at(target, position, repr, &shape));
                    (function.mark(con) == Mark::Unr || everywhere).then_some((shape, values))
                });
                if let Some((shape, values)) = shape
                    && cx.opens_at(target, position, function.repr(con), shape)
                {
                    plan.push((position, shape.clone(), values.clone()));
                }
            }
            if plan.is_empty() {
                continue;
            }
            let opened = open(args, &plan);
            let key = Key {
                callee: target,
                args: plan
                    .into_iter()
                    .map(|(position, shape, _)| (position, shape))
                    .collect(),
                owner: None,
            };
            let waiting = |copy| Waiting {
                block,
                index,
                var,
                copy,
                opened,
                closure,
            };
            match cx.lookup_or_create(key) {
                Lookup::Known(copy) => self.place(function, waiting(copy)),
                Lookup::Created(copy) => {
                    self.waiting = Some(waiting(copy));
                    return Step::Copy(copy.0 as usize);
                }
            }
        }
        Step::Done(std::mem::take(&mut self.produced))
    }

    /// `step`が作った複製を書き換え終えた後に、止まった文を複製に向ける。返した複製は、いま書き換えている関数から
    /// 参照する(`refer`)。
    pub(super) fn resume(&mut self, function: &mut CoreFn, cx: &mut Fuser) {
        let waiting = self.waiting.take().expect("a copy was being rewritten");
        cx.refer(waiting.copy.0 as usize);
        self.place(function, waiting);
    }

    fn place(&mut self, function: &mut CoreFn, waiting: Waiting) {
        let Waiting {
            block,
            index,
            var,
            copy,
            opened,
            closure,
        } = waiting;
        match &mut function.blocks[block].stmts[index].kind {
            StmtKind::Let {
                var: _,
                rhs:
                    Rhs::Call {
                        call: Call::Direct(target, args),
                        mask: _,
                    }
                    | Rhs::MakeClosure(target, args),
            } => {
                *target = copy;
                *args = opened.clone();
            }
            _ => unreachable!("the statement is a call or a closure"),
        }
        if closure {
            // 開いた捕獲が並べる上限を超えると、もう既知の閉包でない
            match KnownClosure::of(copy, &opened) {
                Some(known) => self.closures.insert(var, known),
                None => self.closures.remove(&var),
            };
        } else {
            self.produced.push(var);
        }
    }
}

/// 鍵の複製を引いた結果。
pub(super) enum Lookup {
    /// 前に作った複製。いま書き換えている関数から参照した。
    Known(FnIdx),
    /// 新しく作り、まだ書き換えていない複製。
    Created(FnIdx),
}

/// 既知の `con` の変数ごとの、直接の呼び出しか `closure` の引数として使う所 (呼び出し先と引数の位置)。
fn sites(
    function: &CoreFn,
    cons: &FxHashMap<VarId, (Ctor, Vec<Atom>)>,
) -> FxHashMap<VarId, Vec<(FnIdx, usize)>> {
    #[expect(
        clippy::disallowed_methods,
        reason = "表に集めるだけで、回る順は結果に届かない"
    )]
    let mut sites: FxHashMap<VarId, Vec<(FnIdx, usize)>> =
        cons.keys().map(|&var| (var, Vec::new())).collect();
    for stmt in function.blocks.iter().flat_map(|block| &block.stmts) {
        let StmtKind::Let {
            var: _,
            rhs:
                Rhs::Call {
                    call: Call::Direct(target, args),
                    mask: _,
                }
                | Rhs::MakeClosure(target, args),
        } = &stmt.kind
        else {
            continue;
        };
        for (position, &arg) in args.iter().enumerate() {
            if let Atom::Var(var) = arg
                && let Some(sites) = sites.get_mut(&var)
            {
                sites.push((*target, position));
            }
        }
    }
    sites
}

/// 鍵の位置の値を、複製へ渡す実引数の並びに開く。
fn open(args: &[Atom], plan: &Plan) -> Vec<Atom> {
    let mut opened = Vec::with_capacity(args.len());
    for (position, &arg) in args.iter().enumerate() {
        match plan.iter().find(|(at, _, _)| *at == position) {
            Some((_, _, values)) => opened.extend(values),
            None => opened.push(arg),
        }
    }
    opened
}

impl Fuser<'_> {
    /// `target`の`position`の引数を、Reprが`repr`の`con`の形`shape`について特殊化してよいか。判断は呼び出し先の
    /// 書き換えた後のコードだけで決まる。複製はもとの引数の変数を`con`で作り直すので、その変数は`con`のReprを持たなければ
    /// ならない。一様な位置の引数は`tobj`なので開かない(docs/spec/core-ir.mdの「`con`の値の形についての特殊化」)。
    fn opens_at(&self, target: FnIdx, position: usize, repr: Repr, shape: &ArgShape) -> bool {
        let index = target.0 as usize;
        self.copy_source(index)
            && self
                .structs
                .same(self.callees[index].params[position].repr, repr)
            && self.con_params[index].opens(position, shape)
    }

    /// Repr が `repr` の `con` の値の、フィールドの Repr。構造体の `con` の引数は形のフィールドの Repr と比べる正確な
    /// 位置なので、複製の中で作り直す `con` に合わせて形の Repr にする。ほかは配置の宣言した Repr である
    /// (docs/spec/core-ir.md の「`con` の値の形についての特殊化」)。
    fn field_reprs(&self, repr: Repr, ctor: Ctor) -> Vec<Repr> {
        match repr {
            Repr::Struct(id) => self
                .structs
                .shape(id)
                .fields
                .iter()
                .map(|&(repr, _)| repr)
                .collect(),
            _ => self.layouts[ctor.layout.0 as usize].constructors[ctor.tag as usize]
                .fields
                .clone(),
        }
    }

    /// 既知の閉包をフィールドに少なくとも1つ持つ `con` の形と、その値の代わりに渡す実引数。`reprs` はフィールドの
    /// Repr (`field_reprs`) である。閉包でないフィールドは、`Unr` の値か定数のときだけ値のまま渡す。鍵の入れ子の深さが
    /// `MAX_KEY_DEPTH` を超える位置は特殊化しない (docs/spec/core-ir.md の「融合が止まること」)。
    fn con_shape(
        &self,
        function: &CoreFn,
        ctor: Ctor,
        fields: &[Atom],
        reprs: &[Repr],
        closures: &FxHashMap<VarId, KnownClosure>,
        uses: &[usize],
    ) -> Option<(ArgShape, Vec<Atom>)> {
        let mut shapes = Vec::with_capacity(fields.len());
        let mut values = Vec::new();
        for (&field, &repr) in fields.iter().zip(reprs) {
            let closure = match field {
                Atom::Fn(target) => Some(KnownClosure {
                    function: target,
                    captures: Vec::new(),
                }),
                Atom::Var(var) if function.mark(var) == Mark::Unr || uses[var.0 as usize] == 1 => {
                    closures.get(&var).cloned()
                }
                _ => None,
            };
            match closure {
                Some(closure) if self.settled(closure.function.0 as usize) => {
                    let params = &self.callees[closure.function.0 as usize].params;
                    shapes.push(FieldShape::Closure(ClosureShape {
                        function: closure.function,
                        captures: params[..closure.captures.len()]
                            .iter()
                            .map(|param| (param.repr, param.mark))
                            .collect(),
                    }));
                    values.extend(closure.captures);
                }
                _ => {
                    if matches!(field, Atom::Var(var) if function.mark(var) != Mark::Unr) {
                        return None;
                    }
                    shapes.push(FieldShape::Value(repr, Mark::Unr));
                    values.push(field);
                }
            }
        }
        let closures = shapes
            .iter()
            .filter(|shape| matches!(shape, FieldShape::Closure(_)))
            .count();
        // 値が1つもない形は開かない。捕獲のない`closure`は書けないので、`closure`の捕獲の位置では開けず、`Unr`で
        // ない`con`を使う所によって開いたり開かなかったりすることになるためである。フィールドと閉包の捕獲の数の和が
        // 上限を超える形も開かない。閉包の数も足すのは、捕獲のない閉包のフィールドも鍵には並ぶためである
        // (docs/spec/core-ir.mdの「特殊化の上限」)
        if closures == 0 || values.is_empty() || !listable(closures + values.len()) {
            return None;
        }
        let shape = ArgShape::Con {
            ctor,
            fields: shapes,
        };
        let depth = key_depth(
            &self.depths,
            &Key {
                callee: FnIdx(0),
                args: vec![(0, shape.clone())],
                owner: None,
            },
        );
        (depth <= MAX_KEY_DEPTH).then_some((shape, values))
    }

    /// 複製のもとにしてよい関数。融合の段に入った時点の関数で、書き換え終えたもの (`settled`) に限る。複製の複製を
    /// 作らないので、複製のもとのコードはいつも名前で決まる。包む関数と handle を持つ関数は複製しない。
    ///
    /// EP は、節の関数がちょうど1つの handle に属することを前提にする
    /// (`crates/eml_core_ir/src/evidence/handlers.rs` の `entries`)。節の関数の閉包を作るのは、その handle を持つ
    /// 関数だけである。handle を持つ関数は展開も複製もしないので、閉包を作る所は1つのままである。そのため、節の関数を
    /// 複製してよい。閉包の捕獲の `con` について複製すると、その handle は節の複製を使い、複製もその handle だけに属する。
    fn copy_source(&self, index: usize) -> bool {
        if index >= self.base || !self.settled(index) || self.callees[index].wrapper.is_some() {
            return false;
        }
        !self.functions[index]
            .blocks
            .iter()
            .flat_map(|block| &block.stmts)
            .any(|stmt| {
                matches!(
                    &stmt.kind,
                    StmtKind::Let {
                        var: _,
                        rhs: Rhs::Call {
                            call: Call::Handle { .. },
                            mask: _,
                        },
                    }
                )
            })
    }

    /// 鍵の複製。同じ鍵には同じ複製を返し、いま書き換えている関数から参照する(`refer`)。新しい複製は表に足すだけで、
    /// 書き換えは呼び手がその場で始め、書き換え終えてから参照する(`Redirect::resume`)。
    fn lookup_or_create(&mut self, key: Key) -> Lookup {
        if let Some(&copy) = self.copies.get(&key) {
            self.refer(copy.0 as usize);
            return Lookup::Known(copy);
        }
        let name = copy_name(&self.callees, self.layouts, &key);
        let function = self.build(&key, name);
        let copy = FnIdx(self.functions.len() as u32);
        self.callees.push(Callee::of(&function));
        self.functions.push(function);
        self.status.push(Status::Pending);
        self.recursive.push(false);
        self.groups.push(copy.0 as usize);
        self.sizes.push(1);
        self.positions.push(0);
        self.active.push(0);
        self.outermost.push(0);
        self.inlinable.push(false);
        self.con_params.push(ConParams::default());
        self.depths.push(key_depth(&self.depths, &key));
        self.copies.insert(key, copy);
        Lookup::Created(copy)
    }

    /// 呼び出し先の書き換えた後のコードの、鍵の位置の引数を開いた複製。開いた引数の印は、捕獲の位置の印ともとの引数の
    /// 印の小さい方にする。作り直す`con`はもとの引数の印を持ち、作り直す閉包は捕獲の印の結びを持つ。どちらも組み立ての
    /// 検査を通る (docs/spec/lir.mdの「Kind の印の検査」)。複製は呼び出し先の`internal`の印を写す
    /// (docs/spec/core-ir.mdの「鍵と名前」)。
    fn build(&self, key: &Key, name: String) -> CoreFn {
        let mut function = self.functions[key.callee.0 as usize].clone();
        function.name = name;
        // 開いた位置とその前は型どおりにし、後ろの一様な位置だけを保つ (docs/spec/core-ir.md の
        // 「`con` の値の形についての特殊化」)
        let mut widths = Vec::new();
        let mut params = Vec::new();
        let mut rebuilt = Vec::new();
        for (position, param) in function.params().to_vec().into_iter().enumerate() {
            let Some((_, shape)) = key.args.iter().find(|(at, _)| *at == position) else {
                params.push(param);
                continue;
            };
            let ArgShape::Con { ctor, fields } = shape else {
                unreachable!("the fusion keys hold only con shapes");
            };
            let before = params.len();
            let info = function.vars[param.0 as usize].clone();
            let limit = info.mark;
            let capped = |mark: Mark| if mark.at_least(limit) { limit } else { mark };
            let reprs = self.field_reprs(info.repr, *ctor);
            let mut atoms = Vec::with_capacity(fields.len());
            for (field, &repr) in fields.iter().zip(&reprs) {
                match field {
                    FieldShape::Closure(shape) => {
                        let names = &self.callees[shape.function.0 as usize].params;
                        let captures: Vec<Atom> = shape
                            .captures
                            .iter()
                            .zip(names)
                            .map(|(&(repr, mark), name)| {
                                let var = push_var(
                                    &mut function.vars,
                                    VarInfo {
                                        name: name.name.clone(),
                                        repr,
                                        mark: capped(mark),
                                    },
                                );
                                params.push(var);
                                Atom::Var(var)
                            })
                            .collect();
                        if captures.is_empty() {
                            atoms.push(Atom::Fn(shape.function));
                            continue;
                        }
                        let mark = captures
                            .iter()
                            .fold(Mark::Unr, |mark, capture| match capture {
                                Atom::Var(var) => mark.join(function.mark(*var)),
                                _ => mark,
                            });
                        let closure = push_var(
                            &mut function.vars,
                            VarInfo {
                                name: "c".to_string(),
                                repr,
                                mark,
                            },
                        );
                        rebuilt.push(StmtKind::Let {
                            var: closure,
                            rhs: Rhs::MakeClosure(shape.function, captures),
                        });
                        atoms.push(Atom::Var(closure));
                    }
                    &FieldShape::Value(repr, mark) => {
                        let var = push_var(
                            &mut function.vars,
                            VarInfo {
                                name: info.name.clone(),
                                repr,
                                mark: capped(mark),
                            },
                        );
                        params.push(var);
                        atoms.push(Atom::Var(var));
                    }
                }
            }
            widths.push((position, params.len() - before));
            rebuilt.push(StmtKind::Let {
                var: param,
                rhs: Rhs::Con {
                    ctor: *ctor,
                    args: atoms,
                },
            });
        }
        // 作り直す閉包と`con`は根のスコープの、位置のない出どころを持つ(docs/spec/lir.mdの「出どころ」)
        let entry = &mut function.blocks[0];
        entry.params = params;
        let mut stmts: Vec<Stmt> = rebuilt
            .into_iter()
            .map(|kind| Stmt::new(At::unplaced(ScopeId::ROOT), kind))
            .collect();
        stmts.append(&mut entry.stmts);
        entry.stmts = stmts;
        function.split = function.copy_split(&widths);
        function
    }
}
