//! 既知のコンストラクタ (docs/spec/core-ir.mdの「既知のコンストラクタ」)。
//! 同じ関数の中の`con`で作った値への`switch`と`unpack`をその場で解き、合流のブロックの引数を通って届く場合は
//! `jump`の側で決める。解いた`con`の
//! フィールドにある既知の閉包への`apply`は、既知の閉包と同じ規則 (docs/spec/core-ir.mdの「既知の閉包」) で
//! 直接の呼び出しにする。
//!
//! `con`の変数を開くのは、その`switch`か`unpack`が唯一の使いのときだけである。translateが`Unr`でない`con`の
//! 変数を開く規則と同じで (docs/spec/core-ir.md)、引数の所有権はちょうど1回だけ移る。`switch`では、選ばれない
//! 行き先のブロックの使いも許す。その使いは、`switch`を解くと届かなくなって消えるためである (`scrutinee_skipped`)。
//! どの規則も関数自身のコードだけを読むので、書き換えた後のコードは名前で決まる (docs/spec/lir.mdの「追記」)。

use crate::optimize::known::{Callee, KnownClosure, known_closures, replace, rewritable};
use crate::{Block, Call, CoreFn, Rhs, Stmt, StmtKind, Term, TermKind};
use eml_lir::{
    At, Atom, BlockId, Case, CasePattern, Ctor, Fields, Mark, ScopeId, Structs, VarId, push_var,
};
use rustc_hash::{FxHashMap, FxHashSet};

/// `con` が束縛した変数と、そのコンストラクタと引数。
pub(super) fn known_cons(function: &CoreFn) -> FxHashMap<VarId, (Ctor, Vec<Atom>)> {
    function
        .blocks
        .iter()
        .flat_map(|block| &block.stmts)
        .filter_map(|stmt| match &stmt.kind {
            StmtKind::Let {
                var,
                rhs: Rhs::Con { ctor, args },
            } => Some((*var, (*ctor, args.clone()))),
            _ => None,
        })
        .collect()
}

/// 変数ごとの、値として使う所の数。
pub(super) fn uses(function: &CoreFn) -> Vec<usize> {
    let mut uses = vec![0usize; function.vars.len()];
    let mut count = |atom: Atom| {
        if let Atom::Var(var) = atom {
            uses[var.0 as usize] += 1;
        }
    };
    for block in &function.blocks {
        block
            .stmts
            .iter()
            .for_each(|stmt| stmt.kind.for_each_atom(&mut count));
        block.term.kind.for_each_atom(&mut count);
    }
    uses
}

/// 唯一の使いが開く所である、既知の `con` の変数。
fn single_con<'a>(
    known: &'a FxHashMap<VarId, (Ctor, Vec<Atom>)>,
    uses: &[usize],
    atom: Atom,
) -> Option<(VarId, &'a (Ctor, Vec<Atom>))> {
    let Atom::Var(var) = atom else {
        return None;
    };
    (uses[var.0 as usize] == 1)
        .then(|| known.get(&var).map(|con| (var, con)))
        .flatten()
}

/// `pattern` の値で `switch` が進む行き先と、その case のフィールド。`default` のフィールドは空である。
fn decide(
    cases: &[Case],
    default: Option<BlockId>,
    pattern: CasePattern,
) -> Option<(BlockId, Vec<VarId>)> {
    match cases.iter().find(|case| case.patterns.contains(&pattern)) {
        Some(case) => Some((case.target, case.fields.clone())),
        None => default.map(|target| (target, Vec::new())),
    }
}

/// `arg` を `param` へ渡してよいか (docs/spec/lir.md の「構造の規則」の R7 と「Kind の印の検査」の V2)。定数の印は
/// どの受け手とも互換である。構造体は verifier と同じく `Structs::compatible` で比べる。
fn passes(function: &CoreFn, structs: &Structs, arg: Atom, param: VarId) -> bool {
    let repr = function.repr(param);
    match arg {
        Atom::Var(var) => {
            structs.compatible(function.repr(var), repr)
                && Mark::passes_to(function.mark(var), function.mark(param))
        }
        constant => constant.fits_compatible(&function.vars, structs, repr),
    }
}

fn non_unr(function: &CoreFn, atom: Atom) -> bool {
    matches!(atom, Atom::Var(var) if function.mark(var) != Mark::Unr)
}

/// `con`の引数を、開いた先のフィールドに移してよいか。フィールドを持たない行き先では引数を捨てることになる。
/// 開く前はPerceusが`con`の値を親から手放せたが、開いた後に残るのは引数の変数だけで、`Unr`でない変数は
/// `decref`できない (docs/spec/lir.mdの「Kind の印の検査」のV1)。そこで、`Unr`でない引数は使われるフィールドに
/// 移るときだけ開く。使いの数は道を区別しないが、それで足りる。`con`の唯一の使いはこの`switch`か`unpack`なので、
/// 持ち主を受け取る道はない。translateの葉の規則により、どの道も`Unr`でない欄を受け取るか、dropするか、さらに分ける
/// (docs/spec/core-ir.mdの「決定木の葉の`drop`」)。どの道も触らない欄は使いがなく、`con`を開かない。
fn opens(
    function: &CoreFn,
    structs: &Structs,
    uses: &[usize],
    args: &[Atom],
    fields: &[VarId],
) -> bool {
    if fields.is_empty() {
        return !args.iter().any(|&arg| non_unr(function, arg));
    }
    fields.len() == args.len()
        && args.iter().zip(fields).all(|(&arg, &field)| {
            passes(function, structs, arg, field)
                && (!non_unr(function, arg) || uses[field.0 as usize] > 0)
        })
}

/// `opens`の`unpack`の版。場所の形が束縛しない引数は、変数を持たないので捨てることになる。
fn opens_unpack(
    function: &CoreFn,
    structs: &Structs,
    uses: &[usize],
    args: &[Atom],
    fields: &Fields,
) -> bool {
    let Some(slot) = fields.slot() else {
        return opens(function, structs, uses, args, fields.vars());
    };
    let field = fields.vars()[0];
    (slot as usize) < args.len()
        && args.iter().enumerate().all(|(at, &arg)| {
            if at == slot as usize {
                passes(function, structs, arg, field)
                    && (!non_unr(function, arg) || uses[field.0 as usize] > 0)
            } else {
                !non_unr(function, arg)
            }
        })
}

/// `con`の引数のうち、`unpack`が束縛するフィールドへ移るもの。
fn bound_args(args: &[Atom], fields: &Fields) -> Vec<Atom> {
    fields.bound().map(|(slot, _)| args[slot]).collect()
}

/// 同じ関数の中の既知の`con`への`switch`と`unpack`を解く。`switch`は選ばれる行き先への`jump`にし、行き先の
/// ブロックの引数をcaseのフィールドにする。`unpack`はブロックをそこで分け、残りを`con`の引数を受ける新しい
/// ブロックにする。値の置き換えは`merge_jumps`に任せる。Reprが違うか、印が仮引数の印を超えるか、仮引数を分解して
/// 得る変数の印より小さい引数は、置き換えずに`jump`で渡すので、どちらの形もverifierの検査をそのまま通る。開いた`con`の`let`は消す。何か解いたかを返す。
///
/// `switch` の値は、jump threading と同じく、選ばれない行き先のブロックで使われていてもよい (`scrutinee_skipped`)。
/// `merge_jumps` は jump threading より先に動くので、`jump` の側で解くはずだった `switch` は、合流のブロックを
/// つなぐと `con` の変数を直接分ける `switch` になるためである。選ばれない行き先は届かなくなるので、呼ぶ側が
/// `prune` で落とす。
pub(super) fn resolve_known(function: &mut CoreFn, structs: &Structs) -> bool {
    let known = known_cons(function);
    if known.is_empty() {
        return false;
    }
    let uses = uses(function);
    let mut opened = FxHashSet::default();
    for index in 0..function.blocks.len() {
        let TermKind::Switch {
            scrutinee,
            layout,
            cases,
            default,
        } = &function.blocks[index].term.kind
        else {
            continue;
        };
        let Atom::Var(var) = *scrutinee else {
            continue;
        };
        let Some((ctor, args)) = known.get(&var) else {
            continue;
        };
        if *layout != Some(ctor.layout) {
            continue;
        }
        let Some((target, fields)) = decide(cases, *default, CasePattern::Tag(ctor.tag)) else {
            continue;
        };
        if !scrutinee_skipped(function, &uses, index, target)
            || !opens(function, structs, &uses, args, &fields)
        {
            continue;
        }
        // 行き先は `switch` の行き先でなくなり、入る辺はこの `jump` の1本だけになる (R3 と R4)
        let args = if fields.is_empty() {
            Vec::new()
        } else {
            args.clone()
        };
        function.blocks[target.0 as usize].params = fields;
        function.blocks[index].term.kind = TermKind::Jump { target, args };
        opened.insert(var);
    }
    let mut splits: Vec<Vec<(usize, Vec<Atom>)>> = vec![Vec::new(); function.blocks.len()];
    for (index, block) in function.blocks.iter().enumerate() {
        for (position, stmt) in block.stmts.iter().enumerate() {
            let StmtKind::Unpack {
                value,
                ctor,
                fields,
            } = &stmt.kind
            else {
                continue;
            };
            let Some((var, (built, args))) = single_con(&known, &uses, Atom::Var(*value)) else {
                continue;
            };
            if built == ctor && opens_unpack(function, structs, &uses, args, fields) {
                splits[index].push((position, bound_args(args, fields)));
                opened.insert(var);
            }
        }
    }
    if opened.is_empty() {
        return false;
    }
    if splits.iter().any(|block| !block.is_empty()) {
        split_at_unpacks(function, splits);
    }
    drop_cons(function, &opened);
    true
}

/// ブロックを、開く `unpack` の位置で分ける。前の部分は `con` の引数を渡す `jump` で終わり、後ろの部分はフィールドを
/// 引数に持つ新しいブロックになる。新しいブロックは元のブロックの直後に並べるので、辺はどれも番号の大きいブロックへ
/// 向かう (R2)。後ろの部分は元のブロックが支配していた所なので、元の定義はそのまま見える (R6)。
fn split_at_unpacks(function: &mut CoreFn, splits: Vec<Vec<(usize, Vec<Atom>)>>) {
    let mut starts = Vec::with_capacity(splits.len());
    let mut next = 0u32;
    for block in &splits {
        starts.push(next);
        next += 1 + block.len() as u32;
    }
    let old = std::mem::take(&mut function.blocks);
    let mut out = Vec::with_capacity(next as usize);
    for ((index, block), splits) in old.into_iter().enumerate().zip(splits) {
        let Block {
            params,
            stmts,
            mut term,
        } = block;
        term.kind
            .for_each_successor_mut(|target| *target = BlockId(starts[target.0 as usize]));
        let mut current = Block {
            params,
            stmts: Vec::new(),
            term: Term::new(At::unplaced(ScopeId::ROOT), TermKind::Return(Atom::Unit)),
        };
        let mut piece = starts[index];
        let mut splits = splits.into_iter().peekable();
        for (position, stmt) in stmts.into_iter().enumerate() {
            match splits.next_if(|(at, _)| *at == position) {
                Some((_, args)) => {
                    let at = stmt.at;
                    let StmtKind::Unpack { fields, .. } = stmt.kind else {
                        unreachable!("a split is at an unpack");
                    };
                    let fields = fields.vars().to_vec();
                    piece += 1;
                    current.term = Term::new(
                        at,
                        TermKind::Jump {
                            target: BlockId(piece),
                            args,
                        },
                    );
                    out.push(std::mem::replace(
                        &mut current,
                        Block {
                            params: fields,
                            stmts: Vec::new(),
                            term: Term::new(
                                At::unplaced(ScopeId::ROOT),
                                TermKind::Return(Atom::Unit),
                            ),
                        },
                    ));
                }
                None => current.stmts.push(stmt),
            }
        }
        current.term = term;
        out.push(current);
    }
    function.blocks = out;
}

/// 開いた `con` の `let` を消す。唯一の使いが開く所だったので、値はもう使われない。
fn drop_cons(function: &mut CoreFn, opened: &FxHashSet<VarId>) {
    for block in &mut function.blocks {
        block.stmts.retain(
            |stmt| !matches!(&stmt.kind, StmtKind::Let { var, rhs: Rhs::Con { .. } } if opened.contains(var)),
        );
    }
}

/// 合流のブロック `M(p…)` の始まりの形。
enum Entry {
    /// 文を持たず、`i` 番目の引数で分ける `switch` で終わる。ほかの引数は使われない。`i` 番目の引数は、`switch` の
    /// ほかに行き先のブロックで使われていてもよい (`thread_switch`)。
    Switch(usize),
    /// `i` 番目の引数の `unpack` で始まる。
    Unpack(usize),
}

fn entry(uses: &[usize], block: &Block) -> Option<Entry> {
    let only_use = |atom: Atom| match atom {
        Atom::Var(var) if uses[var.0 as usize] == 1 => {
            block.params.iter().position(|&param| param == var)
        }
        _ => None,
    };
    match (block.stmts.first().map(|stmt| &stmt.kind), &block.term.kind) {
        (None, TermKind::Switch { scrutinee, .. }) => {
            let Atom::Var(scrutinee) = *scrutinee else {
                return None;
            };
            let position = block.params.iter().position(|&param| param == scrutinee)?;
            let others_unused = block
                .params
                .iter()
                .enumerate()
                .all(|(at, &param)| at == position || uses[param.0 as usize] == 0);
            others_unused.then_some(Entry::Switch(position))
        }
        (Some(StmtKind::Unpack { value, .. }), _) => only_use(Atom::Var(*value)).map(Entry::Unpack),
        _ => None,
    }
}

/// `jump` の実引数で解ける合流のブロックのエントリを、`jump` の側で決める (docs/spec/core-ir.md の
/// 「既知のコンストラクタ」)。`jump M(a…)` の行き先 `M(p…)` が `switch p_i` か `unpack p_i` で始まり、
/// `a_i` が `Tag` や `Int` の定数か、唯一の使いがこの `jump` である既知の `con` なら、`switch` か `unpack` を飛ばす。
/// `unpack` で始まる M では、`p_i` をほかで使わない。`switch` で始まる M では、`p_i` を選ばれる行き先の外の、ほかの
/// case の行き先で使っていてもよい (`scrutinee_skipped`)。
///
/// ブロックの分け方は「R3 を守る作り方」に従う。`switch` で選ばれる行き先 C は、`jump N(f')` だけを持つ辺のブロック
/// と、元の本体と case のフィールドを引数に持つ合流のブロック N に分け、`jump` を `jump N(fs)` に付け替える。C は
/// `switch` の行き先のまま引数を持たず (R3)、N は C の直後に置く (R2)。N の本体が使う値は、C のフィールドのほかは
/// M を支配するブロックの定義なので、`jump` のブロックでも見える (R6)。`unpack` で始まる M は、`unpack` と
/// `jump N(…)` だけを残し、残りを M の引数とフィールドを受ける N に移す。M が支配していた所はどれも N が支配するので、
/// N の引数に元の変数を使えば、本体の使いは書き換えなくてよい。
///
/// `jump` だけで終わる C と M のうち、受けた値をその `jump` でしか使わないものは、新しいブロックを作らずに `jump` の
/// 行き先へ直接つなぐ (`forward`)。届かなくなった M と C は、呼ぶ側が `prune` で落とす。何かつなぎ替えたかを返す。
///
/// 使う数 `uses` は、この回の書き換えのたびに合わせ直す。この回で分けた M と C へ向かう別の `jump` も、同じ回で
/// 直接つなぐためである。分けた M と C の新しい変数は、`jump` で1回ずつ使う。
pub(super) fn thread_jumps(function: &mut CoreFn, structs: &Structs) -> bool {
    let known = known_cons(function);
    let mut uses = uses(function);
    let count = function.blocks.len();
    let mut added: Vec<(usize, Block)> = Vec::new();
    let mut opened = FxHashSet::default();
    let mut changed = false;
    for index in 0..count {
        let TermKind::Jump { target, args } = &function.blocks[index].term.kind else {
            continue;
        };
        let (target, args) = (target.0 as usize, args.clone());
        // この回で足したブロックへ向かう `jump` は、次の回で見る
        if target >= count {
            continue;
        }
        let Some(form) = entry(&uses, &function.blocks[target]) else {
            continue;
        };
        let threaded = match form {
            Entry::Switch(position) => thread_switch(
                function, structs, &mut uses, &known, &mut added, target, &args, position,
            ),
            Entry::Unpack(position) => thread_unpack(
                function, structs, &mut uses, &known, &mut added, target, &args, position,
            ),
        };
        if let Some((jump, con)) = threaded {
            // つなぎ替えた`jump`は元の`jump`の出どころを保つ
            let old = std::mem::replace(&mut function.blocks[index].term.kind, jump);
            retally(&mut uses, &old, &function.blocks[index].term.kind);
            opened.extend(con);
            changed = true;
        }
    }
    drop_cons(function, &opened);
    insert_after(function, added);
    changed
}

/// `switch` で始まる `M` への `jump` を、選ばれる行き先の本体へつなぐ。新しい `jump` と、開いた `con` の変数を返す。
#[expect(clippy::too_many_arguments, reason = "the state of one threaded jump")]
fn thread_switch(
    function: &mut CoreFn,
    structs: &Structs,
    uses: &mut Vec<usize>,
    known: &FxHashMap<VarId, (Ctor, Vec<Atom>)>,
    added: &mut Vec<(usize, Block)>,
    target: usize,
    args: &[Atom],
    position: usize,
) -> Option<(TermKind, Option<VarId>)> {
    let TermKind::Switch {
        layout,
        cases,
        default,
        ..
    } = &function.blocks[target].term.kind
    else {
        unreachable!("the entry is a switch");
    };
    let (pattern, con, values) = match args[position] {
        Atom::Tag(tag) => (CasePattern::Tag(tag), None, Vec::new()),
        Atom::Int(value) => (CasePattern::Int(value), None, Vec::new()),
        atom => {
            let (var, (ctor, values)) = single_con(known, uses, atom)?;
            if *layout != Some(ctor.layout) {
                return None;
            }
            (CasePattern::Tag(ctor.tag), Some(var), values.clone())
        }
    };
    let (chosen, fields) = decide(cases, *default, pattern)?;
    if con.is_none() && !fields.is_empty() {
        return None;
    }
    if !scrutinee_skipped(function, uses, target, chosen) {
        return None;
    }
    // フィールドを持たない行き先へ進む `con` は、引数を捨てる (`opens`)
    if fields.is_empty() && values.iter().any(|&value| non_unr(function, value)) {
        return None;
    }
    let values = if fields.is_empty() {
        Vec::new()
    } else {
        values
    };
    let chosen = chosen.0 as usize;
    let block = &function.blocks[chosen];
    if let (
        true,
        TermKind::Jump {
            target: next,
            args: forwarded,
        },
    ) = (block.stmts.is_empty(), &block.term.kind)
        && used_only_in(uses, block, &fields)
    {
        let substitution: FxHashMap<VarId, Atom> =
            fields.iter().copied().zip(values.iter().copied()).collect();
        return forward(
            function,
            structs,
            added,
            *next,
            forwarded,
            &substitution,
            &values,
            con,
        );
    }
    if !fields.is_empty() && !opens(function, structs, uses, &values, &fields) {
        return None;
    }
    let copies: Vec<VarId> = fields
        .iter()
        .map(|&field| jump_arg(function, uses, field))
        .collect();
    let join = BlockId((function.blocks.len() + added.len()) as u32);
    // 辺のブロックの`jump`はブロックの入口に足す終端なので、移す本体の最初の文か終端の出どころを持つ
    // (docs/spec/lir.mdの「出どころ」)
    let moved = &function.blocks[chosen];
    let entered = moved.stmts.first().map_or(moved.term.at, |stmt| stmt.at);
    let body = std::mem::replace(
        &mut function.blocks[chosen],
        Block {
            params: Vec::new(),
            stmts: Vec::new(),
            term: Term::new(
                entered,
                TermKind::Jump {
                    target: join,
                    args: copies.iter().map(|&copy| Atom::Var(copy)).collect(),
                },
            ),
        },
    );
    if let TermKind::Switch { cases, .. } = &mut function.blocks[target].term.kind
        && let Some(case) = cases
            .iter_mut()
            .find(|case| case.target.0 as usize == chosen)
    {
        case.fields = copies;
    }
    added.push((
        chosen,
        Block {
            params: fields,
            stmts: body.stmts,
            term: body.term,
        },
    ));
    Some((
        TermKind::Jump {
            target: join,
            args: values,
        },
        con,
    ))
}

/// `jump`が`M`の`switch`を飛ばして`chosen`の本体へ進むとき、`switch`の値を使う所がほかの行き先のブロックに
/// しかないか。行き先へ入る辺は`switch`の辺1本だけなので (docs/spec/lir.mdの「構造の規則」のR3)、ほかの行き先の
/// 使いは`M`を通る経路にしか現れない。translateは、葉がまるごと受け取らない`Unr`でない値を、根でも欄でも`drop`
/// するので (docs/spec/core-ir.mdの「決定木の葉の `drop`」)、`None`の葉が`Option`の値を捨てていても`Some`の`con`を
/// `jump`の側で解けるように、ほかの行き先の使いは許す。
fn scrutinee_skipped(function: &CoreFn, uses: &[usize], target: usize, chosen: BlockId) -> bool {
    let block = &function.blocks[target];
    let TermKind::Switch {
        scrutinee: Atom::Var(scrutinee),
        cases,
        default,
        ..
    } = &block.term.kind
    else {
        return false;
    };
    let mut targets: Vec<BlockId> = cases
        .iter()
        .map(|case| case.target)
        .chain(*default)
        .collect();
    targets.sort_unstable_by_key(|target| target.0);
    targets.dedup();
    let mut elsewhere = 0;
    for other in targets {
        let used = uses_in(&function.blocks[other.0 as usize], *scrutinee);
        if other == chosen && used > 0 {
            return false;
        }
        elsewhere += used;
    }
    uses[scrutinee.0 as usize] == 1 + elsewhere
}

/// ブロックの文と終端が `var` を使う数。
fn uses_in(block: &Block, var: VarId) -> usize {
    let mut count = 0;
    let mut add = |atom: Atom| count += usize::from(atom == Atom::Var(var));
    block
        .stmts
        .iter()
        .for_each(|stmt| stmt.kind.for_each_atom(&mut add));
    block.term.kind.for_each_atom(&mut add);
    count
}

/// `unpack` で始まる `M` への `jump` を、`unpack` の後ろの部分へつなぐ。
#[expect(clippy::too_many_arguments, reason = "the state of one threaded jump")]
fn thread_unpack(
    function: &mut CoreFn,
    structs: &Structs,
    uses: &mut Vec<usize>,
    known: &FxHashMap<VarId, (Ctor, Vec<Atom>)>,
    added: &mut Vec<(usize, Block)>,
    target: usize,
    args: &[Atom],
    position: usize,
) -> Option<(TermKind, Option<VarId>)> {
    let (var, (ctor, values)) = single_con(known, uses, args[position])?;
    let block = &function.blocks[target];
    let StmtKind::Unpack {
        ctor: unpacked,
        fields,
        ..
    } = &block.stmts[0].kind
    else {
        unreachable!("the entry is an unpack");
    };
    if unpacked != ctor {
        return None;
    }
    if let (
        1,
        TermKind::Jump {
            target: next,
            args: forwarded,
        },
    ) = (block.stmts.len(), &block.term.kind)
        && used_only_in(uses, block, fields.vars())
        && used_only_in(uses, block, &block.params)
    {
        let substitution: FxHashMap<VarId, Atom> = block
            .params
            .iter()
            .copied()
            .zip(args.iter().copied())
            .chain(fields.bound().map(|(slot, field)| (field, values[slot])))
            .collect();
        return forward(
            function,
            structs,
            added,
            *next,
            forwarded,
            &substitution,
            values,
            Some(var),
        );
    }
    if !opens_unpack(function, structs, uses, values, fields) {
        return None;
    }
    let values = bound_args(values, fields);
    let fields = fields.clone();
    // 作り直す`unpack`と、ブロックをそこで分ける`jump`は、元の`unpack`の出どころを持つ
    let unpacked_at = block.stmts[0].at;
    let join = BlockId((function.blocks.len() + added.len()) as u32);
    let params = function.blocks[target].params.clone();
    let renamed: Vec<VarId> = params
        .iter()
        .enumerate()
        .map(|(at, &param)| {
            if at == position {
                param
            } else {
                jump_arg(function, uses, param)
            }
        })
        .collect();
    let mut copies = fields.clone();
    for copy in copies.vars_mut() {
        *copy = jump_arg(function, uses, *copy);
    }
    let mut body = std::mem::replace(
        &mut function.blocks[target],
        Block {
            params: renamed.clone(),
            stmts: vec![Stmt::new(
                unpacked_at,
                StmtKind::Unpack {
                    value: params[position],
                    ctor: *ctor,
                    fields: copies.clone(),
                },
            )],
            term: Term::new(
                unpacked_at,
                TermKind::Jump {
                    target: join,
                    args: renamed
                        .iter()
                        .enumerate()
                        .filter(|&(at, _)| at != position)
                        .map(|(_, &param)| Atom::Var(param))
                        .chain(copies.vars().iter().map(|&copy| Atom::Var(copy)))
                        .collect(),
                },
            ),
        },
    );
    body.stmts.remove(0);
    let others = args
        .iter()
        .enumerate()
        .filter(|&(at, _)| at != position)
        .map(|(_, &arg)| arg);
    let mut join_params: Vec<VarId> = params
        .iter()
        .enumerate()
        .filter(|&(at, _)| at != position)
        .map(|(_, &param)| param)
        .collect();
    join_params.extend(fields.vars());
    added.push((
        target,
        Block {
            params: join_params,
            stmts: body.stmts,
            term: body.term,
        },
    ));
    let jumped = others.chain(values).collect();
    Some((
        TermKind::Jump {
            target: join,
            args: jumped,
        },
        Some(var),
    ))
}

/// `jump` だけで終わる C か M へ向かう `jump` を、新しいブロックを作らずにその `jump` の行き先 `next` へ直接つなぐ。
/// `substitution` は、C か M が受け取る値を `jump` の側の値に置き換える。呼ぶ側は、C か M の受けた値をその `jump`
/// でしか使わないことを確かめておく (`used_only_in`)。
#[expect(clippy::too_many_arguments, reason = "the state of one threaded jump")]
fn forward(
    function: &CoreFn,
    structs: &Structs,
    added: &[(usize, Block)],
    next: BlockId,
    forwarded: &[Atom],
    substitution: &FxHashMap<VarId, Atom>,
    values: &[Atom],
    con: Option<VarId>,
) -> Option<(TermKind, Option<VarId>)> {
    let args = substituted(forwarded, substitution);
    let fits = args
        .iter()
        .zip(block_params(function, added, next))
        .all(|(&arg, &param)| passes(function, structs, arg, param))
        && carried(function, values, &args);
    fits.then_some((TermKind::Jump { target: next, args }, con))
}

/// 直接つなぐ `jump` が、`Unr` でない `con` の引数をどれも渡すか。渡さない引数は捨てることになる (`opens`)。
fn carried(function: &CoreFn, values: &[Atom], forwarded: &[Atom]) -> bool {
    values
        .iter()
        .all(|&value| !non_unr(function, value) || forwarded.contains(&value))
}

fn block_params<'a>(function: &'a CoreFn, added: &'a [(usize, Block)], id: BlockId) -> &'a [VarId] {
    let index = id.0 as usize;
    match function.blocks.get(index) {
        Some(block) => &block.params,
        None => &added[index - function.blocks.len()].1.params,
    }
}

/// `vars` をどれも、`block` の中でしか使わないか。C か M を飛ばして行き先へ直接つなぐと、C か M で受けた値は
/// 飛ばした経路で定義されない。そこで、受けた値をその先のブロックで使うときは直接つながず、分ける作り方をとる。
/// `resolve_known` が `unpack` の位置でブロックを分けると、`unpack` と `jump` だけの M ができる。その M の
/// フィールドは、分けた後ろのブロックとその先で使われていることがある。
fn used_only_in(uses: &[usize], block: &Block, vars: &[VarId]) -> bool {
    vars.iter()
        .all(|&var| uses[var.0 as usize] == uses_in(block, var))
}

/// `var` と同じ名前、Repr、印の新しい変数で、分けた C か M の `jump` で1回だけ使うもの。
fn jump_arg(function: &mut CoreFn, uses: &mut Vec<usize>, var: VarId) -> VarId {
    let info = function.vars[var.0 as usize].clone();
    let copy = push_var(&mut function.vars, info);
    debug_assert_eq!(uses.len(), copy.0 as usize);
    uses.push(1);
    copy
}

/// 終端を `old` から `new` に替えたときの、使う数の付け替え。
fn retally(uses: &mut [usize], old: &TermKind, new: &TermKind) {
    old.for_each_atom(|atom| {
        if let Atom::Var(var) = atom {
            uses[var.0 as usize] -= 1;
        }
    });
    new.for_each_atom(|atom| {
        if let Atom::Var(var) = atom {
            uses[var.0 as usize] += 1;
        }
    });
}

fn substituted(atoms: &[Atom], substitution: &FxHashMap<VarId, Atom>) -> Vec<Atom> {
    atoms
        .iter()
        .map(|&atom| match atom {
            Atom::Var(var) => substitution.get(&var).copied().unwrap_or(atom),
            atom => atom,
        })
        .collect()
}

/// 足したブロックを、それぞれの元のブロック (C か M) の直後に入れて番号を振り直す。足したブロックの仮の番号は、元の
/// ブロックの数から足した順に続く。足したブロックへの辺は元のブロックとその前からしか来ず、足したブロックの辺は元の
/// ブロックの後ろへ向かうので、R2 を保つ。
fn insert_after(function: &mut CoreFn, added: Vec<(usize, Block)>) {
    if added.is_empty() {
        return;
    }
    let count = function.blocks.len();
    let mut after: Vec<Vec<usize>> = vec![Vec::new(); count];
    for (position, (anchor, _)) in added.iter().enumerate() {
        after[*anchor].push(position);
    }
    let mut renumber = vec![BlockId(0); count + added.len()];
    let mut next = 0u32;
    for (index, inserted) in after.iter().enumerate() {
        renumber[index] = BlockId(next);
        next += 1;
        for &position in inserted {
            renumber[count + position] = BlockId(next);
            next += 1;
        }
    }
    let mut added: Vec<Option<Block>> = added.into_iter().map(|(_, block)| Some(block)).collect();
    let old = std::mem::take(&mut function.blocks);
    let mut out = Vec::with_capacity(next as usize);
    for (block, inserted) in old.into_iter().zip(&after) {
        out.push(block);
        for &position in inserted {
            out.push(added[position].take().expect("a block is inserted once"));
        }
    }
    for block in &mut out {
        block
            .term
            .kind
            .for_each_successor_mut(|target| *target = renumber[target.0 as usize]);
    }
    function.blocks = out;
}

/// 既知の閉包への `apply` を直接の呼び出しにする (docs/spec/core-ir.md の「既知の閉包」)。解いた `con`
/// のフィールドを置き換えると、`closure` で束縛した変数や関数の値への `apply` が新しく現れるためである。`Unr`
/// でない閉包は、使う所がすべて書き換わるときだけ書き換える。書き換えない使う所が残ると、
/// 捕獲した値を閉包と直接の呼び出しの2か所で消費するためである (既知の閉包の規則と同じ)。書き換えた文の数と、
/// 書き換えで生まれた直接の呼び出しの結果の変数を返す。生まれた呼び出しは、呼ぶ側がインライン化の候補にする。
pub(super) fn call_known_closures(
    function: &mut CoreFn,
    structs: &Structs,
    callees: &[Callee],
) -> (bool, Vec<VarId>) {
    let closures = known_closures(function);
    let mut total: FxHashMap<VarId, usize> = FxHashMap::default();
    let mut applied: FxHashMap<VarId, Vec<bool>> = FxHashMap::default();
    for block in &function.blocks {
        for stmt in &block.stmts {
            stmt.kind.for_each_atom(|atom| {
                if let Atom::Var(var) = atom {
                    *total.entry(var).or_default() += 1;
                }
            });
            if let StmtKind::Let {
                var,
                rhs:
                    Rhs::Call {
                        call:
                            Call::Apply {
                                callee: Atom::Var(callee),
                                args,
                                ..
                            },
                        mask,
                    },
            } = &stmt.kind
                && let Some(closure) = closures.get(callee)
            {
                let known = &callees[closure.function.0 as usize];
                let rewritable =
                    rewritable(&function.vars, structs, closure, known, *var, args, *mask);
                applied.entry(*callee).or_default().push(rewritable);
            }
        }
        block.term.kind.for_each_atom(|atom| {
            if let Atom::Var(var) = atom {
                *total.entry(var).or_default() += 1;
            }
        });
    }
    let known: FxHashMap<VarId, KnownClosure> = closures
        .into_iter()
        .filter(|(var, _)| {
            let Some(applies) = applied.get(var) else {
                return false;
            };
            function.mark(*var) == Mark::Unr
                || (applies.len() == total[var] && applies.iter().all(|&ok| ok))
        })
        .collect();
    let mut changed = false;
    let mut produced = Vec::new();
    for block in &mut function.blocks {
        if !block.stmts.iter().any(|stmt| applies_known(stmt, &known)) {
            continue;
        }
        let mut out = Vec::with_capacity(block.stmts.len());
        for stmt in std::mem::take(&mut block.stmts) {
            let replaced = match &stmt.kind {
                StmtKind::Let { var, rhs } if applies_known(&stmt, &known) => replace(
                    &mut function.vars,
                    structs,
                    &known,
                    callees,
                    stmt.at,
                    *var,
                    rhs,
                ),
                _ => None,
            };
            match replaced {
                Some(stmts) => {
                    changed = true;
                    produced.extend(stmts.iter().filter_map(|stmt| match &stmt.kind {
                        StmtKind::Let {
                            var,
                            rhs:
                                Rhs::Call {
                                    call: Call::Direct(_, _),
                                    mask: _,
                                },
                        } => Some(*var),
                        _ => None,
                    }));
                    out.extend(stmts);
                }
                None => out.push(stmt),
            }
        }
        block.stmts = out;
    }
    (changed, produced)
}

/// 既知の閉包か関数の値への `apply` か。
fn applies_known(stmt: &Stmt, known: &FxHashMap<VarId, KnownClosure>) -> bool {
    match &stmt.kind {
        StmtKind::Let {
            var: _,
            rhs:
                Rhs::Call {
                    call: Call::Apply { callee, .. },
                    mask: _,
                },
        } => match callee {
            Atom::Fn(_) => true,
            Atom::Var(var) => known.contains_key(var),
            _ => false,
        },
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// jump threadingが分けたブロックの`jump`の出どころ。`switch`の行き先Cの`jump N(f')`は、Nへ移す本体の最初の
    /// 文の出どころを受け、文がなければ終端の出どころを受ける。`unpack`で始まるMの`jump N(…)`は、作り直す
    /// `unpack`と同じく元の`unpack`の出どころを持つ。融合は分けたブロックをすぐにつなぎ直すので、パスの出力では
    /// 見えない(docs/spec/core-ir.mdの「既知のコンストラクタ」)。
    #[test]
    fn threading_gives_the_split_blocks_jumps_their_origins() {
        let text = "\
layout Option { None, Some(tobj) }
entry switched
fn switched(x.0: tobj) -> tobj {
  scope s0: function \"switched\" @\"main.em\":1:1..9:9
  let d.1: tobj = con Option #1(x.0) @\"main.em\":2:3
  jump b1(d.1) @\"main.em\":3:3
b1(p.2: tobj):
  switch p.2 Option { #0 -> b2, #1(y.3: tobj) -> b3 } @\"main.em\":4:3
b2:
  return x.0 @\"main.em\":5:5
b3:
  let z.4: tobj = con Option #1(y.3) @\"main.em\":6:5
  return z.4 @\"main.em\":7:5
}
fn bare(x.0: tobj) -> tobj {
  scope s0: function \"bare\" @\"main.em\":1:1..9:9
  let d.1: tobj = con Option #1(x.0) @\"main.em\":2:3
  jump b1(d.1) @\"main.em\":3:3
b1(p.2: tobj):
  switch p.2 Option { #0 -> b2, #1(y.3: tobj) -> b3 } @\"main.em\":4:3
b2:
  return x.0 @\"main.em\":5:5
b3:
  return y.3 @\"main.em\":7:5
}
fn unpacked(x.0: tobj) -> tobj {
  scope s0: function \"unpacked\" @\"main.em\":1:1..9:9
  let d.1: tobj = con Option #1(x.0) @\"main.em\":2:3
  jump b1(d.1) @\"main.em\":3:3
b1(p.2: tobj):
  unpack p.2 Option #1(y.3: tobj) @\"main.em\":4:3
  let z.4: tobj = con Option #1(y.3) @\"main.em\":6:5
  return z.4 @\"main.em\":7:5
}
";
        let mut program = crate::text::read(text).unwrap_or_else(|error| panic!("{error}"));
        for function in &mut program.functions {
            assert!(
                thread_jumps(function, &program.structs),
                "{}",
                function.name
            );
        }
        insta::assert_snapshot!(crate::text::write(&program), @r#"
        layout Option { None, Some(tobj) }
        entry switched
        fn bare(x.0: tobj) -> tobj {
          scope s0: function "bare" @"main.em":1:1..9:9
          jump b4(x.0) @"main.em":3:3
        b1(p.1: tobj):
          switch p.1 Option { #0 -> b2, #1(y.2: tobj) -> b3 } @"main.em":4:3
        b2:
          return x.0 @"main.em":5:5
        b3:
          jump b4(y.2) @"main.em":7:5
        b4(y.3: tobj):
          return y.3 @"main.em":7:5
        }
        fn switched(x.0: tobj) -> tobj {
          scope s0: function "switched" @"main.em":1:1..9:9
          jump b4(x.0) @"main.em":3:3
        b1(p.1: tobj):
          switch p.1 Option { #0 -> b2, #1(y.2: tobj) -> b3 } @"main.em":4:3
        b2:
          return x.0 @"main.em":5:5
        b3:
          jump b4(y.2) @"main.em":6:5
        b4(y.3: tobj):
          let z.4: tobj = con Option #1(y.3) @"main.em":6:5
          return z.4 @"main.em":7:5
        }
        fn unpacked(x.0: tobj) -> tobj {
          scope s0: function "unpacked" @"main.em":1:1..9:9
          jump b2(x.0) @"main.em":3:3
        b1(p.1: tobj):
          unpack p.1 Option #1(y.2: tobj) @"main.em":4:3
          jump b2(y.2) @"main.em":4:3
        b2(y.3: tobj):
          let z.4: tobj = con Option #1(y.3) @"main.em":6:5
          return z.4 @"main.em":7:5
        }
        "#);
    }
}
