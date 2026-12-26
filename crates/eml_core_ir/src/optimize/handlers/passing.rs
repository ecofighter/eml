//! 状態を渡す形のhandlerの複製 (docs/spec/core-ir.mdの「handler の複製」)。どの節もすぐに再開するhandlerの
//! 経路の関数fを、状態を変数で持ち回る1つの関数`f{H}`に写す。H宛ての`perform`には節の本体を展開し、その`resume`を
//! `perform`の後ろのブロックへのジャンプにする。地点ごとに写さない節は、`resume`を`return`に替えた関数`<g>{r}`にして
//! 呼び、結果を下の複製の呼び出しと同じ形で受ける。経路の関数の呼び出しは、末尾かどうかによらず複製の
//! 呼び出しにし、次の状態を結果の値の並び (`Returned`)で受ける。Hに触れない関数の呼び出しはそのまま残す。継続の
//! 関数と合流のブロックの関数は作らない。

use super::super::blocks;
use super::super::specialize::limited;
use super::touch::Touching;
use super::{ClauseUse, Copies, KnownFn, Perform, Shape, Table, piece};
use crate::tail::tail_position_call;
use crate::translate::tuple_struct;
use crate::{Block, Call, CoreFn, Program, Rhs, Stmt, StmtKind, Term, TermKind};
use eml_lir::push_var;
use eml_lir::{
    At, Atom, BlockId, Ctor, Fields, FnIdx, LayoutId, Mark, Repr, ScopeId, Structs, TUPLE, VarId,
    VarInfo,
};
use rustc_hash::{FxHashMap, FxHashSet};
use std::rc::Rc;

/// 複製`f{H}`が返す値の並び。複製の元の名前とhandlerで決まるので、名前が同じ複製はいつも同じ形の結果を返す
/// (docs/spec/core-ir.mdの「handler の複製」)。元が基の関数なら、並びはfの結果(Reprが`unit`でなければ)で、元が
/// 内側のhandlerのために作った状態を渡す形の複製なら、その複製の並びである。状態つきのhandlerは、それに状態を1つ足す。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Returned {
    pub(super) values: Vec<(Repr, Mark)>,
}

impl Returned {
    /// Reprと印が`repr`と`mark`の1つの結果を返す関数の並び。`Unit`の結果は並びに入れない。
    pub(super) fn one(repr: Repr, mark: Mark) -> Returned {
        Returned {
            values: match repr {
                Repr::Unit => Vec::new(),
                _ => vec![(repr, mark)],
            },
        }
    }

    /// 並びを返す結果の Repr と印。値がなければ `()` を、1つならその値を返す。`Unit` を返す関数が、呼ばれるたびに
    /// 組を確保しないためである。2つ以上なら、その大きさのタプルを1つ作って返す。外側の handler ごとに組を重ねない
    /// ためである。タプルの Repr は `Tuples` が値の Repr と印から決める。
    pub(super) fn info(&self, tuples: &Tuples) -> VarInfo {
        let (repr, mark) = match self.values[..] {
            [] => (Repr::Unit, Mark::Unr),
            [value] => value,
            _ => (
                tuples.repr(&self.values),
                self.values
                    .iter()
                    .fold(Mark::Unr, |joined, &(_, mark)| joined.join(mark)),
            ),
        };
        VarInfo {
            name: "t".to_string(),
            repr,
            mark,
        }
    }
}

/// `function` を元にした複製の並び。`state` は状態つきの handler の状態の Repr と印で、`None` なら元の並びを返す。
/// 末尾の経路の形の複製は、`return` の節の結果を返すので、基の関数と同じに扱う。
pub(super) fn returned(
    table: &Table,
    function: FnIdx,
    program: &Program,
    state: Option<(Repr, Mark)>,
) -> Returned {
    let mut returned = match table.returns.get(&function) {
        Some(copy) => copy.clone(),
        None => {
            let function = program.function(function);
            Returned::one(function.ret, function.ret_mark)
        }
    };
    returned.values.extend(state);
    returned
}

/// 元の並びが`base`の複製の結果を、呼ぶ側の変数`var`で受けるときの並び。長さは`base`と同じで、Reprと印は`var`の部分の
/// ものである。呼ぶ相手が一様なinstanceか、結果の矢印の線形性を呼ぶ側に任せる関数なら、`base`と違う。違いは、呼び出しの結果の
/// 位置で、boxの挿入と印の規則が直す。受けたタプルを開く`unpack`のフィールドは正確な位置なので、そこでは直せない
/// (docs/spec/core-ir.mdの「handler の複製」)。
pub(super) fn taken(structs: &Structs, var: &VarInfo, base: &Returned) -> Returned {
    let whole = [(var.repr, var.mark)];
    let parts = match (&base.values[..], var.repr) {
        ([], _) => &[],
        ([_], _) => &whole[..],
        (_, Repr::Struct(id)) => &structs.shape(id).fields[..],
        // 6語を超えて構造体にしない組は、変数がフィールドのReprと印を持たない
        (values, _) => values,
    };
    debug_assert_eq!(parts.len(), base.values.len());
    Returned {
        values: parts
            .iter()
            .map(|&(repr, mark)| (repr, mark.meet(var.mark)))
            .collect(),
    }
}

/// 状態を渡す形の複製が開くか返すタプル。成分の複製を作る前に、複製が借りる前の`program`に配置と形を足しておく。
pub(super) struct Tuples {
    /// 大きさごとの配置。
    layouts: FxHashMap<usize, LayoutId>,
    /// 値の並びごとのタプルの Repr。値の Repr と印から作る形の構造体で、6 語を超える並びは `obj` である
    /// (docs/spec/core-ir.md の「handler の複製」)。並びは複製の元の名前と
    /// handler で決まるので、名前が同じ複製はいつも同じ形を返す。
    reprs: FxHashMap<Vec<(Repr, Mark)>, Repr>,
}

impl Tuples {
    /// 値の並び `lists` のうち2つ以上の値を持つものの、配置と Repr を決める。
    pub(super) fn new(program: &mut Program, lists: Vec<Vec<(Repr, Mark)>>) -> Tuples {
        let mut tuples = Tuples {
            layouts: FxHashMap::default(),
            reprs: FxHashMap::default(),
        };
        for values in lists {
            if values.len() < 2 || tuples.reprs.contains_key(&values) {
                continue;
            }
            let layout = *tuples
                .layouts
                .entry(values.len())
                .or_insert_with(|| program.tuple_layout(values.len()));
            let repr = tuple_struct(&mut program.structs, layout, values.clone());
            tuples.reprs.insert(values, repr);
        }
        tuples
    }

    fn ctor(&self, size: usize) -> Ctor {
        Ctor {
            layout: *self
                .layouts
                .get(&size)
                .expect("the step adds the tuple layouts its copies use"),
            tag: TUPLE,
        }
    }

    fn repr(&self, values: &[(Repr, Mark)]) -> Repr {
        *self
            .reprs
            .get(values)
            .expect("the step adds the tuple reprs its copies use")
    }
}

/// `return` の節の状態の引数。複製はこの Repr と印で状態を持ち回る。
pub(super) fn state_info(ret: &CoreFn) -> VarInfo {
    ret.vars[ret.params()[ret.params().len() - 1].0 as usize].clone()
}

/// 複製の呼び出し`call`の結果を受ける文。`base`は元の結果を受ける並び (`taken`) で、`state`は状態つきのhandlerの状態の
/// 引数である。返すのは、文と、元の関数の結果を束縛した変数と、次の状態である。元の結果は`value`が作る変数に
/// 束縛し、並びが空なら束縛しない (結果は`()`である)。並びが2つ以上なら、受けたタプルを開いてから元の結果の
/// タプルを作り直す。作り直したタプルは、そのすぐ後ろで内側のhandlerのコードが開くので、融合の既知の
/// コンストラクタで消える。
pub(super) fn receive(
    vars: &mut Vec<VarInfo>,
    call: Rhs,
    base: &Returned,
    value: impl FnOnce(&mut Vec<VarInfo>) -> VarId,
    state: Option<&VarInfo>,
    tuples: &Tuples,
) -> (Vec<StmtKind>, Option<VarId>, Option<VarId>) {
    let Some(state) = state else {
        let value = value(vars);
        return (
            vec![StmtKind::Let {
                var: value,
                rhs: call,
            }],
            Some(value),
            None,
        );
    };
    let count = base.values.len();
    if count == 0 {
        let next = push_var(vars, state.clone());
        return (
            vec![StmtKind::Let {
                var: next,
                rhs: call,
            }],
            None,
            Some(next),
        );
    }
    let mut values = base.values.clone();
    values.push((state.repr, state.mark));
    let received = push_var(vars, Returned { values }.info(tuples));
    let mut stmts = vec![StmtKind::Let {
        var: received,
        rhs: call,
    }];
    if count == 1 {
        let value = value(vars);
        let next = push_var(vars, state.clone());
        stmts.push(StmtKind::Unpack {
            value: received,
            ctor: tuples.ctor(2),
            fields: Fields::every(vec![value, next]),
        });
        return (stmts, Some(value), Some(next));
    }
    let fields: Vec<VarId> = base
        .values
        .iter()
        .map(|&(repr, mark)| {
            push_var(
                vars,
                VarInfo {
                    name: "t".to_string(),
                    repr,
                    mark,
                },
            )
        })
        .collect();
    let next = push_var(vars, state.clone());
    let mut unpacked = fields.clone();
    unpacked.push(next);
    stmts.push(StmtKind::Unpack {
        value: received,
        ctor: tuples.ctor(count + 1),
        fields: Fields::every(unpacked),
    });
    let value = value(vars);
    stmts.push(StmtKind::Let {
        var: value,
        rhs: Rhs::Con {
            ctor: tuples.ctor(count),
            args: fields.into_iter().map(Atom::Var).collect(),
        },
    });
    (stmts, Some(value), Some(next))
}

/// 節`clause`の末尾の`resume k(v, s)`の値を、`perform`の後ろへそのまま渡せるか。展開した節 (`inlined`)の`resume`は、
/// `perform`の後ろのブロックへのジャンプになる。ジャンプの実引数にはboxの挿入が変換を入れないので
/// (docs/spec/lir.mdの「位置の規則」)、vは`perform`の結果の変数と、sは状態の引数と、Reprも印も互換でなければならない。
/// vが操作の引数なら、置き換える`perform`の実引数で比べる。`<g>{r}`の`return`にも同じ条件を求め、節の引数で比べる。
pub(super) fn resumes_fit(
    program: &Program,
    clause: &KnownFn,
    perform: &Perform,
    inlined: bool,
    state: Option<&VarInfo>,
) -> bool {
    let source = program.function(clause.function);
    let params = source.params();
    let operation = &params[clause.captures.len()..params.len() - 2];
    let fits = |atom: Atom, expected: &VarInfo| {
        let (vars, atom) = match atom {
            Atom::Var(var) if inlined => match operation.iter().position(|&param| param == var) {
                Some(index) => (&perform.function.vars, perform.args[index]),
                None => (&source.vars, atom),
            },
            atom => (&source.vars, atom),
        };
        atom.fits_compatible(vars, &program.structs, expected.repr)
            && match atom {
                Atom::Var(var) => Mark::passes_to(vars[var.0 as usize].mark, expected.mark),
                _ => true,
            }
    };
    source.blocks.iter().all(|block| {
        let Some((
            _,
            Call::Resume {
                arg, state: next, ..
            },
        )) = tail_position_call(block, &program.c_functions)
        else {
            return true;
        };
        fits(*arg, perform.result()) && state.is_none_or(|state| fits(*next, state))
    })
}

/// 節の関数`clause`から作る`<g>{r}`の番号。gから`k`の引数を除き、末尾の`resume k(v, s)`を、vとsの並びの`return`に
/// 替えた関数である。`result`はvだけの並びで、`perform`の結果のものである。節の関数はちょうど1つのhandleに属し、handleが
/// 経路と状態を決めるので、鍵も名前も節の関数だけでよい (docs/spec/core-ir.mdの「handler の複製」)。
fn clause_function(
    copies: &mut Copies,
    clause: FnIdx,
    state: Option<&VarInfo>,
    result: &Returned,
) -> FnIdx {
    if let Some(&function) = copies.table.clause_functions.get(&clause) {
        return function;
    }
    let index = copies.reserve(clause);
    copies.table.clause_functions.insert(clause, index);
    let program = copies.program;
    let mut own = result.clone();
    own.values
        .extend(state.map(|state| (state.repr, state.mark)));
    let info = own.info(copies.tuples);
    copies.table.returns.insert(index, own);
    let mut code = program.function(clause).clone();
    code.name = limited(&code.name, format!("{}{{r}}", code.name));
    code.internal = false;
    code.split = None;
    code.ret = info.repr;
    code.ret_mark = info.mark;
    let k = code.params().len() - 2;
    code.blocks[0].params.remove(k);
    let next = code.blocks.len() as u32;
    let mut extra = Vec::new();
    for number in 0..code.blocks.len() {
        let block = &mut code.blocks[number];
        let Some((at, &Call::Resume { arg, state: s, .. })) =
            tail_position_call(block, &program.c_functions)
        else {
            continue;
        };
        // `return`は、それが代わる`resume`の出どころを持つ (docs/spec/lir.mdの「出どころ」)
        let origin = block.stmts[at].at;
        let mut stmts = std::mem::take(&mut block.stmts);
        stmts.truncate(at);
        let mut block = Block {
            params: std::mem::take(&mut block.params),
            stmts,
            term: placeholder(),
        };
        let returned = finish(
            &mut code,
            &mut block,
            origin,
            result,
            arg,
            state.map(|state| (s, state)),
            copies.tuples,
            &program.structs,
            (&mut extra, next),
        );
        block.term = Term::new(origin, returned);
        code.blocks[number] = block;
    }
    code.blocks.append(&mut extra);
    copies.place(index, code);
    index
}

/// 複製`f{H}`を作る。引数はfの引数、操作の節の捕獲 (操作の順)、状態つきなら状態の順にする。`return`の節は
/// handleの地点で呼ぶので、その捕獲は受けない。受けると、末尾でない呼び出しのたびに渡し、`unr`でない捕獲を
/// 2か所で使うことになるためである。
///
/// fのブロックを順に写す。ブロックごとに、H宛ての`perform`の数だけ、節のエントリより後ろのブロックと、続きの
/// ブロックCを足すので、写す前に、元のブロックが新しい並びのどこから始まるかを決めておく。状態は今の値を表す
/// 変数で持ち回り、`jump`の行き先には状態の引数を足して今の状態を渡す。`switch`の行き先は入る辺が1本なので、
/// `switch`の地点の状態で始まる(docs/spec/lir.mdの「構造の規則」のR3)。作った複製の並びは、外側のhandlerの複製のために
/// 表に残す。
pub(super) fn build(copies: &mut Copies, index: FnIdx, function: FnIdx, shape: &Rc<Shape>) {
    let program = copies.program;
    let source = program.function(function);
    let ret = program.function(shape.ret());
    let state = shape.stateful.then(|| state_info(ret));
    let base = returned(copies.table, function, program, None);
    let own = returned(
        copies.table,
        function,
        program,
        state.as_ref().map(|state| (state.repr, state.mark)),
    );
    let result = own.info(copies.tuples);
    copies.table.returns.insert(index, own);
    let touching = Touching::new(copies.touches, shape.effect);
    let tuples = copies.tuples;
    let mut code = CoreFn {
        name: copies.name(function, shape),
        internal: false,
        split: None,
        yields: source.yields,
        clause: None,
        vars: source.vars.clone(),
        ret: result.repr,
        ret_mark: result.mark,
        blocks: Vec::new(),
        scopes: source.scopes.clone(),
    };
    let (_, operations) = shape
        .clauses
        .split_last()
        .expect("a handler has a return clause");
    let captures: Vec<Vec<Atom>> = operations
        .iter()
        .map(|&(clause, count)| {
            let clause = program.function(clause);
            clause.params()[..count]
                .iter()
                .map(|&param| {
                    Atom::Var(push_var(
                        &mut code.vars,
                        clause.vars[param.0 as usize].clone(),
                    ))
                })
                .collect()
        })
        .collect();
    let all_captures: Vec<Atom> = captures.iter().flatten().copied().collect();
    // 操作の節の捕獲は、展開したどの節の本体にも、経路の関数の複製のどの呼び出しにも渡す。何度も使ってよいのは、
    // 操作の節の捕獲が `Unr` に限られるためである (E3001、docs/spec/linearity.md)
    debug_assert!(
        all_captures
            .iter()
            .all(|atom| matches!(atom, Atom::Var(var) if code.mark(*var) == Mark::Unr)),
        "an operation clause captures only `unr` values"
    );
    let initial = state.clone().map(|info| push_var(&mut code.vars, info));

    let clause_of = |op: usize| program.function(operations[op].0);
    let mut added = vec![0; source.blocks.len()];
    for (op, perform) in Perform::of(source, shape.effect) {
        if shape.uses[op] == ClauseUse::Inlined {
            added[perform.block.0 as usize] += clause_of(op).blocks.len() as u32;
        }
    }
    let mut starts = Vec::with_capacity(source.blocks.len());
    let mut next = 0;
    for added in added {
        starts.push(BlockId(next));
        next += 1 + added;
    }
    let mut jumped = vec![false; source.blocks.len()];
    for block in &source.blocks {
        if let TermKind::Jump { target, args: _ } = block.term.kind {
            jumped[target.0 as usize] = true;
        }
    }

    // 並びが空の複製の結果の値は `()` なので、受けた変数の使いを `()` にする。使う所は定義より後ろにある
    let mut units: FxHashSet<VarId> = FxHashSet::default();
    let mut entered: Vec<Option<VarId>> = vec![None; source.blocks.len()];
    let mut blocks: Vec<Block> = Vec::with_capacity(next as usize);
    let mut extra: Vec<Block> = Vec::new();
    for (number, original) in source.blocks.iter().enumerate() {
        debug_assert_eq!(BlockId(blocks.len() as u32), starts[number]);
        let mut params = original.params.clone();
        let mut current_state = if number == 0 {
            params.extend(all_captures.iter().map(|atom| match atom {
                Atom::Var(var) => *var,
                _ => unreachable!("captures are parameters"),
            }));
            params.extend(initial);
            initial
        } else if jumped[number] {
            let param = state.clone().map(|info| push_var(&mut code.vars, info));
            params.extend(param);
            param
        } else {
            entered[number]
        };
        debug_assert_eq!(current_state.is_some(), shape.stateful);
        let mut current = Block {
            params,
            stmts: Vec::new(),
            term: placeholder(),
        };
        let tail = tail_position_call(original, &program.c_functions).map(|(at, _)| at);
        let mut ended = false;
        for (at, stmt) in original.stmts.iter().enumerate() {
            let mut stmt = stmt.clone();
            if let StmtKind::Let { var: _, rhs } = &mut stmt.kind {
                rhs.for_each_atom_mut(|atom| unit(&units, atom));
            }
            // 呼び出しか`perform`に代わる文と終端は、その出どころを持つ(docs/spec/lir.mdの「出どころ」)
            let origin = stmt.at;
            let StmtKind::Let {
                var,
                rhs: Rhs::Call { call, mask },
            } = &stmt.kind
            else {
                current.stmts.push(stmt);
                continue;
            };
            let var = *var;
            // 結果を並びで受ける呼び出しの、呼ぶ関数、引数、元の結果の並び
            let (callee, mut args, values) = match call {
                Call::Perform {
                    effect, op, args, ..
                } if *effect == shape.effect => {
                    let op = *op as usize;
                    let mut clause_args = captures[op].clone();
                    clause_args.extend(args.iter().copied());
                    if let ClauseUse::Called(repr, mark) = shape.uses[op] {
                        let values = Returned::one(repr, mark);
                        let callee =
                            clause_function(copies, operations[op].0, state.as_ref(), &values);
                        // 節は状態のないhandlerでも状態の引数を受ける
                        if !shape.stateful {
                            clause_args.push(Atom::Unit);
                        }
                        (callee, clause_args, values)
                    } else {
                        let clause = clause_of(op);
                        let here = blocks.len() as u32;
                        let rest = BlockId(here + clause.blocks.len() as u32);
                        let stateful = shape.stateful;
                        let copied = piece::clause_blocks(
                            (&mut code.vars, &mut code.scopes),
                            origin,
                            clause,
                            &clause_args,
                            current_state.map_or(Atom::Unit, Atom::Var),
                            here + 1,
                            &program.c_functions,
                            |_, value, next| {
                                let mut args = vec![value];
                                if stateful {
                                    args.push(next);
                                }
                                (Vec::new(), TermKind::Jump { target: rest, args })
                            },
                        );
                        let mut copied = copied.into_iter();
                        let entry = copied.next().expect("a function has an entry block");
                        current.stmts.extend(entry.stmts);
                        current.term = entry.term;
                        blocks.push(current);
                        blocks.extend(copied);
                        debug_assert_eq!(BlockId(blocks.len() as u32), rest);
                        current_state = state.clone().map(|info| push_var(&mut code.vars, info));
                        let mut params = vec![var];
                        params.extend(current_state);
                        current = Block {
                            params,
                            stmts: Vec::new(),
                            term: placeholder(),
                        };
                        continue;
                    }
                }
                // H に触れない関数は経路の外なので、呼び出しをそのまま残す (`path`)
                Call::Direct(target, args) if touching.follows(program, *target) => {
                    debug_assert!(mask.is_none(), "a path has no masked call");
                    let values = returned(copies.table, *target, program, None);
                    let mut args = args.clone();
                    args.extend(all_captures.iter().copied());
                    // 状態のない handler の複製は元の結果をそのまま返す。状態つきでは、並びが違う末尾の呼び出しを
                    // 末尾でない呼び出しとして受け直し、下の `return` で f の並びにする。タプルの形は値の Repr と印で
                    // 決まるので、大きさが同じでも並びが違えば結果の形が違う
                    ended = tail == Some(at) && (!shape.stateful || values == base);
                    (copies.copy(*target, shape), args, values)
                }
                _ => {
                    current.stmts.push(stmt);
                    continue;
                }
            };
            args.extend(current_state.map(Atom::Var));
            let call = Rhs::call(Call::Direct(callee, args));
            if ended {
                let returned = push_var(&mut code.vars, result.clone());
                current.stmts.push(Stmt::new(
                    origin,
                    StmtKind::Let {
                        var: returned,
                        rhs: call,
                    },
                ));
                current.term = Term::new(origin, TermKind::Return(Atom::Var(returned)));
                break;
            }
            let taken = taken(&program.structs, &code.vars[var.0 as usize], &values);
            let (stmts, value, next) = receive(
                &mut code.vars,
                call,
                &taken,
                |_| var,
                state.as_ref(),
                tuples,
            );
            current
                .stmts
                .extend(stmts.into_iter().map(|kind| Stmt::new(origin, kind)));
            if value.is_none() {
                debug_assert_eq!(
                    code.vars[var.0 as usize].repr,
                    Repr::Unit,
                    "only a `()` result has no values"
                );
                units.insert(var);
            }
            if next.is_some() {
                current_state = next;
            }
        }
        if !ended {
            let mut term = original.term.clone();
            term.kind.for_each_atom_mut(|atom| unit(&units, atom));
            match &mut term.kind {
                TermKind::Return(value) => {
                    let value = *value;
                    term.kind = finish(
                        &mut code,
                        &mut current,
                        term.at,
                        &base,
                        value,
                        current_state.map(Atom::Var).zip(state.as_ref()),
                        tuples,
                        &program.structs,
                        (&mut extra, next),
                    );
                }
                TermKind::Jump { target, args } => {
                    *target = starts[target.0 as usize];
                    args.extend(current_state.map(Atom::Var));
                }
                TermKind::Switch { .. } => term.kind.for_each_successor_mut(|target| {
                    entered[target.0 as usize] = current_state;
                    *target = starts[target.0 as usize];
                }),
            }
            current.term = term;
        }
        blocks.push(current);
    }
    blocks.append(&mut extra);
    code.blocks = blocks;
    blocks::prune(&mut code);
    copies.place(index, code);
}

fn unit(units: &FxHashSet<VarId>, atom: &mut Atom) {
    if let Atom::Var(var) = atom
        && units.contains(var)
    {
        *atom = Atom::Unit;
    }
}

/// f の `return value` を、複製の結果の並びの `return` にする。`base` は f の並びである。並びが空なら今の状態を返し、
/// 捨てる `unr` でない値は `drop` する。`unr` でない値には Perceus が `decref` を出せないためである
/// (docs/spec/lir.md の「Kind の印の検査」の V1)。そうでなければ、f の並びと今の状態のタプルを返す。f の並びが2つ
/// 以上なら value はそのタプルなので、開いてから並べ直す。タプルの印は、結果の印に要素の印を結んだものにする。
/// `return` は値と結果の印が互換であればよいので、値の印が結果の印を超えることがあり、タプルを作る所の検査はその
/// 値の印も求めるためである。
///
/// 構造体の `con` の引数は正確な位置だが、`return` の value は f の結果の Repr と互換であればよい (`obj` の変数や
/// `tobj` の位置の `()`)。そのときは、value と状態を、並びの Repr の引数を持つブロックへのジャンプで渡し、そこで
/// タプルを作る。ジャンプの実引数は `return` と同じく互換の位置で、box の挿入が要る変換を入れるので、`return` と
/// 同じ値を渡せる (docs/spec/lir.md の「位置の規則」)。足すブロックは `extra` の並びに積み、番号は `extra` の2つ目の値から振る。
#[allow(clippy::too_many_arguments)]
fn finish(
    code: &mut CoreFn,
    block: &mut Block,
    at: At,
    base: &Returned,
    value: Atom,
    state: Option<(Atom, &VarInfo)>,
    tuples: &Tuples,
    structs: &Structs,
    extra: (&mut Vec<Block>, u32),
) -> TermKind {
    let Some((state, state_info)) = state else {
        return TermKind::Return(value);
    };
    let mark = |code: &CoreFn, atom: Atom| match atom {
        Atom::Var(var) => code.mark(var),
        _ => Mark::Unr,
    };
    let args = match base.values.len() {
        0 => {
            if mark(code, value) != Mark::Unr {
                let dropped = push_var(
                    &mut code.vars,
                    VarInfo {
                        name: "u".to_string(),
                        repr: Repr::Unit,
                        mark: Mark::Unr,
                    },
                );
                block.stmts.push(Stmt::new(
                    at,
                    StmtKind::Let {
                        var: dropped,
                        rhs: Rhs::Drop(value),
                    },
                ));
            }
            return TermKind::Return(state);
        }
        1 => {
            let (repr, _) = base.values[0];
            let exact = |atom: Atom, repr: Repr| match atom {
                Atom::Var(var) => structs.same(code.repr(var), repr),
                constant => constant.fits(&code.vars, repr),
            };
            if matches!(code.ret, Repr::Struct(_))
                && !(exact(value, repr) && exact(state, state_info.repr))
            {
                let (extra, first) = extra;
                let target = BlockId(first + extra.len() as u32);
                let info = VarInfo {
                    name: "t".to_string(),
                    repr,
                    mark: mark(code, value),
                };
                let param = push_var(&mut code.vars, info);
                let next = push_var(&mut code.vars, state_info.clone());
                let mut built = Block {
                    params: vec![param, next],
                    stmts: Vec::new(),
                    term: placeholder(),
                };
                let args = vec![Atom::Var(param)];
                let tuple = build_tuple(code, &mut built, at, args, Atom::Var(next), tuples);
                built.term = Term::new(at, tuple);
                extra.push(built);
                return TermKind::Jump {
                    target,
                    args: vec![value, state],
                };
            }
            vec![value]
        }
        count => {
            let Atom::Var(returned) = value else {
                unreachable!("a copy returns its tuple in a variable");
            };
            let fields: Vec<VarId> = base
                .values
                .iter()
                .map(|&(repr, mark)| {
                    push_var(
                        &mut code.vars,
                        VarInfo {
                            name: "t".to_string(),
                            repr,
                            mark,
                        },
                    )
                })
                .collect();
            block.stmts.push(Stmt::new(
                at,
                StmtKind::Unpack {
                    value: returned,
                    ctor: tuples.ctor(count),
                    fields: Fields::every(fields.clone()),
                },
            ));
            fields.into_iter().map(Atom::Var).collect()
        }
    };
    build_tuple(code, block, at, args, state, tuples)
}

/// f の並び `args` と今の状態のタプルを作って返す。
fn build_tuple(
    code: &mut CoreFn,
    block: &mut Block,
    at: At,
    mut args: Vec<Atom>,
    state: Atom,
    tuples: &Tuples,
) -> TermKind {
    args.push(state);
    let built_mark = args.iter().fold(code.ret_mark, |joined, &arg| {
        joined.join(match arg {
            Atom::Var(var) => code.mark(var),
            _ => Mark::Unr,
        })
    });
    let built = push_var(
        &mut code.vars,
        VarInfo {
            name: "d".to_string(),
            repr: code.ret,
            mark: built_mark,
        },
    );
    block.stmts.push(Stmt::new(
        at,
        StmtKind::Let {
            var: built,
            rhs: Rhs::Con {
                ctor: tuples.ctor(args.len()),
                args,
            },
        },
    ));
    TermKind::Return(Atom::Var(built))
}

/// 置き換えるまでの終端。ブロックを閉じる前に上書きする。
fn placeholder() -> Term {
    Term::new(At::unplaced(ScopeId::ROOT), TermKind::Return(Atom::Unit))
}
