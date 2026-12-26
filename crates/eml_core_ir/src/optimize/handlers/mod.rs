//! handlerへの特殊化 (docs/spec/core-ir.mdの「handlerへの特殊化」)。本体が既知の関数になった`handle`を、経路の
//! 関数のhandlerごとの複製の呼び出しに替える。形はhandlerの節の形で決まり、2つある (`Form`)。
//!
//! - 状態を渡す形 (`passing`): どの操作も再開し、どの節もすぐに再開するhandlerの形。経路は、末尾かどうかによらず
//!   Hに触れる (`touch`) `yields`の関数の直接の呼び出しでたどる。複製は状態を変数で持ち回り、`perform`には節の
//!   本体を展開して、その`resume`を`perform`の後ろのブロックへのジャンプにする。`return`の節はhandleの地点で
//!   呼ぶ
//! - 末尾の経路の形: それ以外のhandlerの形。経路は末尾の呼び出しだけでたどる。複製の中の`perform`は、すぐに
//!   再開する節なら節の本体をその場に展開した形にする。それ以外の節なら、節の写し`<g>{k}`をその地点の継続の関数に
//!   ついて複製したものを末尾で呼ぶ形にし、`never`の操作なら、後ろを捨てて節の関数を末尾で呼ぶ形にする
//!
//! どちらの形でも、大きい節の本体は`perform`ごとに写さず、どの地点からも1つの関数を呼ぶ (`copyable`)。状態を渡す形では
//! `resume`を`return`に替えた`<g>{r}`を、末尾の経路の形では継続の閉包を受ける`<g>{k}`を呼ぶ。
//!
//! 入れ子のhandlerは内側から特殊化する。関数の依存の強連結成分を、依る先の成分から順に1度ずつ扱い、どのhandleも
//! 1度だけ決める (`handlers`)。複製と継続の関数は、もう書き換わらないコードから作る。そのコードは名前ごとに決まって
//! いるので、どのhandleを特殊化するかも、複製のコードも、handleを含む関数とそれが依る関数のコードだけで決まる
//! (docs/spec/lir.mdの「追記」)。

mod passing;
mod piece;
mod settle;
#[cfg(test)]
mod tests;
mod touch;

use std::collections::BTreeSet;
use std::ops::Range;
use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};

use super::blocks;
use super::known::{Callee, KnownClosure, Wrapper, known_closures, wrapper};
use super::specialize::limited;
use super::yields;
use crate::bound::{listable, small};
use crate::liveness::{join_live, live_before_term, step_back};
use crate::scc::components;
use crate::tail::tail_position_call;
use crate::{Call, CoreFn, Program, Rhs, Stmt, StmtKind, Term, TermKind};
use eml_extern::CFunction;
use eml_lir::{Atom, BlockId, FnIdx, Mark, OperationInfo, Repr, VarId, VarInfo, push_var};

use passing::{Returned, Tuples};
use touch::{Touched, Touching};

/// `let x = handle …` の文で、本体が既知の閉包か関数の値であるもの。
#[derive(Debug, Clone, Copy)]
struct Site {
    owner: FnIdx,
    block: BlockId,
    stmt: usize,
}

/// 節の本体を`perform`の地点でどう使うか。節の関数のコードと、経路にあるその操作の`perform`の数で決まり、`fn`と
/// `ctl`の書き方には依らない (docs/spec/core-ir.mdの「handler の節の形」)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClauseUse {
    /// すぐに再開する節 (`resumes_at_once`)の本体を、地点ごとに展開する。
    Inlined,
    /// すぐに再開する節で、どの地点からも1つの関数`<g>{r}`を呼ぶ。状態を渡す形だけが使う。値は、`perform`の結果の
    /// Reprと印である。
    Called(Repr, Mark),
    /// 地点から後ろの継続の関数を`k`に渡し、節の写しを末尾で呼ぶ。末尾の経路の形だけが使う。写しが地点ごとの
    /// `<g>{k}{…}`か、どの地点も分け合う`<g>{k}`かは、g自身のhandleを決めた後のgで決める (`Copies::shared`)。値は、
    /// そのときに使う、経路にある`perform`の数である。`never`の操作の節は`k`を受けないので、写さずに節の関数gその
    /// ものを末尾で呼ぶ。
    Continued { performs: usize },
}

/// 再開する操作の節`clause`がすぐに再開するか。本体に`handle`がなく、`k`の使いが、末尾の位置の`mask`のない
/// `resume k(v, s)`だけで、どの`return`もその結果を返す節である。
fn resumes_at_once(clause: &CoreFn, c_functions: &[CFunction]) -> bool {
    if handles(clause) {
        return false;
    }
    let params = clause.params();
    let k = params[params.len() - 2];
    let mut returns = 0;
    for block in &clause.blocks {
        if let TermKind::Return(_) = block.term.kind {
            let resumed = tail_position_call(block, c_functions).is_some_and(|(at, call)| {
                matches!(call, Call::Resume { k: Atom::Var(var), .. } if *var == k)
                    && matches!(&block.stmts[at].kind, StmtKind::Let {
                        var: _,
                        rhs: Rhs::Call { call: _, mask },
                    } if mask.is_none())
            });
            if !resumed {
                return false;
            }
            returns += 1;
        }
    }
    let mut uses = 0;
    let mut count = |atom: Atom| uses += usize::from(atom == Atom::Var(k));
    for block in &clause.blocks {
        block
            .stmts
            .iter()
            .for_each(|stmt| stmt.kind.for_each_atom(&mut count));
        block.term.kind.for_each_atom(&mut count);
    }
    uses == returns
}

/// 経路にある`performs`個の`perform`の地点が、それぞれ節の本体を持ってよいか。地点が多くとも1つなら、写してもコードは
/// 増えない。2つ以上なら、1つの所に書いてよい大きさの本体に限る (docs/spec/core-ir.mdの「特殊化の上限」)。`handle`を
/// 持つ本体は写さない。写した所ごとにその`handle`が写り、節の関数がちょうど1つの`handle`に属するというEPの前提
/// (`crates/eml_core_ir/src/evidence/handlers.rs`の`entries`)に反するためである。
fn copyable(clause: &CoreFn, performs: usize) -> bool {
    // スコープを継ぐ所は、経路の関数の複製と、この後の融合だけである。節の関数はどちらの写しでもないので、鎖は根だけに
    // なる
    debug_assert_eq!(clause.scopes.len(), 1, "a clause holds no expanded body");
    performs == 0 || (!handles(clause) && (performs == 1 || small(clause)))
}

/// 本体に `handle` を持つか。
fn handles(function: &CoreFn) -> bool {
    function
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

/// 特殊化の形。handler の節の形だけで決まるので、1つの handle はいつも1つの形になる
/// (docs/spec/core-ir.md の「handler への特殊化」)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    /// 経路を末尾の呼び出しでたどり、`perform` ごとに続きを継続の関数に切り出す形。
    Tail,
    /// どの操作も再開し、どの節もすぐに再開する handler の形。経路を末尾かどうかによらずたどり、状態を変数で持ち回る
    /// (`passing`)。
    Passing,
}

/// 再開する操作の、それ以外の節の `k` の出現が、`resume k(..)` の呼ばれる値、`k` を包む `$cont$` か `$cont$state` の
/// 捕獲 (`stateful` と合う方)、`drop k` だけか。この3つは、`k` を継続の関数の閉包に替えた写し (`piece::clause_with_k`)
/// でもそのまま書ける。生の継続を入れ子の関数が捕獲する形は、その関数の `resume` も書き換えることになるので扱わない。
fn keeps_k(program: &Program, clause: &CoreFn, stateful: bool) -> bool {
    let params = clause.params();
    let k = Atom::Var(params[params.len() - 2]);
    let mut uses = 0;
    let mut fitting = 0;
    for block in &clause.blocks {
        for stmt in &block.stmts {
            stmt.kind
                .for_each_atom(|atom| uses += usize::from(atom == k));
            let StmtKind::Let { var: _, rhs } = &stmt.kind else {
                continue;
            };
            fitting += usize::from(match rhs {
                Rhs::Call {
                    call: Call::Resume { k: callee, .. },
                    mask: _,
                } => *callee == k,
                Rhs::MakeClosure(function, captures) => {
                    captures[..] == [k] && resumes(program, *function) == Some(stateful)
                }
                Rhs::Drop(atom) => *atom == k,
                _ => false,
            });
        }
        block
            .term
            .kind
            .for_each_atom(|atom| uses += usize::from(atom == k));
    }
    uses == fitting
}

/// `function` が生の継続を包む関数 (`$cont$` か `$cont$state`) なら、状態つきの方か。
fn resumes(program: &Program, function: FnIdx) -> Option<bool> {
    match wrapper(program.function(function)) {
        Some(Wrapper::Resume { stateful }) => Some(stateful),
        _ => None,
    }
}

/// 特殊化する handle。節と `return` の節の捕獲は、handle を含む関数の値である。
struct Handler {
    site: Site,
    effect: u32,
    init: Atom,
    body: KnownFn,
    /// 操作の順の節と、最後に `return` の節。
    clauses: Vec<KnownFn>,
    /// handle のためだけに作られた `closure` の変数。handle を消すと使われなくなる。
    closures: Vec<VarId>,
    /// 操作の順の、節の使い方。
    uses: Vec<ClauseUse>,
    form: Form,
    /// 経路の関数。最初が本体である。
    path: Vec<FnIdx>,
}

impl Handler {
    /// 状態のない handler の `init` は `()` である (docs/spec/core-ir.md)。`from ()` の状態つきの handler も、状態の
    /// ない handler と同じに扱う。状態の値が `()` なので、渡しても省いても同じである。
    fn stateful(&self) -> bool {
        self.init != Atom::Unit
    }
}

/// handle に渡された関数と捕獲。
#[derive(Clone)]
struct KnownFn {
    function: FnIdx,
    captures: Vec<Atom>,
}

/// 複製が受ける handler の形。複製の名前の鍵は `return` の節の関数 (`ret`) である。translate は handle ごとに
/// `return` の節を作り、既知の閉包の複製は持ち主の名前を鍵に入れて複製するので、`ret` が handle を1つに決める。
struct Shape {
    effect: u32,
    /// 操作の順の節と、最後に`return`の節の関数と、`captures`の中のその節の捕獲。
    clauses: Vec<(FnIdx, Range<usize>)>,
    /// 複製が受ける、節の捕獲の引数。節の順に1列に並べる。状態を渡す形の複製は、最後の`return`の節の分を受けない。
    /// 経路の関数ごとに節から並べ直すと、捕獲のない節も数えるので、操作の数と経路の関数の数の積の手間になる。
    captures: Vec<VarInfo>,
    /// 操作の順の、節の使い方。
    uses: Vec<ClauseUse>,
    stateful: bool,
    form: Form,
}

impl Shape {
    fn of(program: &Program, handler: &Handler) -> Shape {
        let mut captures = Vec::new();
        let clauses = handler
            .clauses
            .iter()
            .map(|clause| {
                let start = captures.len();
                let function = program.function(clause.function);
                let params = &function.params()[..clause.captures.len()];
                captures.extend(
                    params
                        .iter()
                        .map(|param| function.vars[param.0 as usize].clone()),
                );
                (clause.function, start..captures.len())
            })
            .collect();
        Shape {
            effect: handler.effect,
            clauses,
            captures,
            uses: handler.uses.clone(),
            stateful: handler.stateful(),
            form: handler.form,
        }
    }

    fn ret(&self) -> FnIdx {
        self.return_clause().0
    }

    fn return_clause(&self) -> &(FnIdx, Range<usize>) {
        self.clauses.last().expect("a handler has a return clause")
    }
}

/// 複製が受ける捕獲の引数`captures`を、変数の表`vars`に足す。
fn capture_params(vars: &mut Vec<VarInfo>, captures: &[VarInfo]) -> Vec<VarId> {
    captures
        .iter()
        .map(|info| push_var(vars, info.clone()))
        .collect()
}

/// handle を特殊化する。handle を含む関数はその場で書き換え、複製と継続の関数は後ろに足す。`translated` は、
/// `yields` の印を付け直す前の、関数ごとの印である (`path`)。作った関数には、もとの関数の印を足していく。
///
/// 経路はどの`handle`も断るので、入れ子のhandlerは内側から特殊化する。関数は、直接呼ぶ関数と、各handleの本体、節、
/// `return`の節に依る。パスに入るときのプログラムでこの依存の強連結成分を求め、依る先の成分から順に、成分ごとに1度
/// だけ印とHに触れるかを落ち着かせ(`settle`)、handleを決めて書き換える(`step`)。書き換えた後は、成分と作った関数と、
/// 特殊化したhandleの節と`return`の節を、もう一度落ち着かせる。それより後は、どの関数も書き換えず、印も求め直さない
/// (docs/spec/core-ir.mdの「入れ子の handler」)。返すのは、末尾の経路の形の複製ごとの一族(`Table::families`)である。
///
/// 手間は、成分ごとに、その関数と作った関数のコードの大きさに、Hに触れるかの集合の幅(エフェクトの数)を掛けたもので
/// ある。handleを含む関数は1度だけ歩いて書き換え、どの地点も1度だけ決める。長い経路を共有する地点がそれぞれその
/// 経路をたどって写すことだけが、地点の数と経路の長さの積になる。
pub(crate) fn handlers(program: &mut Program, translated: &mut Vec<bool>) -> Vec<Vec<FnIdx>> {
    let mut table = Table::default();
    let mut kept = yields::kept_marks(program);
    let mut touches = vec![Touched::default(); program.functions.len()];
    for component in components(&settle::dependencies(program)) {
        let mut members: Vec<FnIdx> = component
            .into_iter()
            .map(|index| FnIdx(index as u32))
            .collect();
        members.sort_unstable_by_key(|function| function.0);
        settle::settle(program, &kept, &mut touches, &members);
        let count = program.functions.len();
        let specialized = step(program, translated, &mut table, &touches, &members);
        if specialized.is_empty() {
            continue;
        }
        let inherited: Vec<bool> = table
            .sources
            .drain(..)
            .map(|source| translated[source.0 as usize])
            .collect();
        translated.extend(inherited);
        debug_assert_eq!(translated.len(), program.functions.len());
        touches.resize(program.functions.len(), Touched::default());
        // 特殊化したhandleの節と`return`の節は、これより後は直接呼ばれるだけなので、ほかの関数と同じく固定点で印を
        // 決める。作った関数は包む関数の形にならない。`internal`なのは`k`として渡す継続の関数だけで、どれも直接の
        // 呼び出しの結果を返して終わるためである。そのため、印を保つ関数はパスの中で減るだけである
        // (docs/spec/core-ir.mdの「入れ子の handler」)
        let mut settled = members;
        for handler in &specialized {
            for clause in &handler.clauses {
                kept.remove(&clause.function);
                settled.push(clause.function);
            }
        }
        for index in count..program.functions.len() {
            let function = FnIdx(index as u32);
            debug_assert!(
                wrapper(program.function(function)).is_none(),
                "a function the pass created has the wrapper shape"
            );
            settled.push(function);
        }
        settled.sort_unstable_by_key(|function| function.0);
        settled.dedup();
        settle::settle(program, &kept, &mut touches, &settled);
    }
    // 成分ごとに求めたHに触れるかは、終わりのプログラム全体から求め直した値と同じである。印は比べない。付け直しの
    // 固定点は今の印で抑えられるので、低すぎる印を見つけられないためである
    debug_assert!(
        touches == touch::whole(program),
        "the touching of the pass differs from a whole recompute"
    );
    table.families
}

/// 成分をまたいで持つ複製の表。同じ鍵の複製は一度だけ作る。経路の関数は `handle` を持たないので書き換えられる
/// ことはなく、前の成分で作った複製はそのまま使える。
#[derive(Default)]
struct Table {
    /// 経路の関数と `return` の節の関数ごとの複製 `f{H}`。
    copies: FxHashMap<(FnIdx, FnIdx), FnIdx>,
    /// 節の関数ごとの、`k`を閉包で受ける写し`<g>{k}`。地点ごとに写す節では`None`である (`Copies::shared`)。
    clause_copies: FxHashMap<FnIdx, Option<FnIdx>>,
    /// 節の関数ごとの、`resume`を`return`に替えた関数`<g>{r}`。
    clause_functions: FxHashMap<FnIdx, FnIdx>,
    /// その成分で作った関数ごとの、もとの関数。番号を取った順に並ぶ。`f{H}`、`$hN`、`$hjJ`はfから、`<g>{k}`と
    /// `<g>{r}`はgから作る。
    sources: Vec<FnIdx>,
    /// 状態を渡す形の複製ごとの、返す値の並び。外側のhandlerの複製の並びは、内側の複製の並びから決まる。
    returns: FxHashMap<FnIdx, Returned>,
    /// 末尾の経路の形の複製ごとの一族。複製 `f{H}` と、それを作るときに作った継続の関数 `f{H}$hN`、合流のブロックの
    /// 関数 `f{H}$hjJ`、節の写しの複製 `<g>{k}{…}` である。どれも `f{H}` の名前で決まるので、一族も名前で決まる。
    /// `k` として渡す継続の関数の値の参照は、この一族の中にしか生まれない (`direct::type_direct_only`)。
    families: Vec<Vec<FnIdx>>,
}

/// 成分`members`(番号の順)のhandleを決め、特殊化してよいものを特殊化する。返すのは特殊化したhandleである。判断は
/// どれも、書き換える前のコードと、`settle`が落ち着かせた印とHに触れるかで行う。複製と継続の関数は番号を先に取り、
/// handleを含む関数を書き換えてから組む。節gがそのhandlerと同じ成分にあっても、写し`<g>{k}`を、g自身のhandleを
/// 決めた後のgから作るためである(docs/spec/core-ir.mdの「入れ子の handler」)。
fn step(
    program: &mut Program,
    translated: &[bool],
    table: &mut Table,
    touches: &[Touched],
    members: &[FnIdx],
) -> Vec<Handler> {
    let handlers: Vec<Handler> = members
        .iter()
        .filter(|&&owner| handles(program.function(owner)))
        .flat_map(|&owner| specializable(program, translated, owner, touches))
        .collect();
    if handlers.is_empty() {
        return handlers;
    }
    // タプルの配置と形は、複製が`program`を借りる前に足しておく。状態を渡す形のhandlerの経路の関数ごとに、元の
    // 並びと、状態つきなら状態を足した並びを使う。状態つきの呼び出しは、結果を呼ぶ側の変数の並び (`passing::taken`) に状態を
    // 足した並びで受ける。`<g>{r}`は、状態つきなら`perform`の結果に状態を足した並びを返す
    let mut lists = Vec::new();
    for handler in &handlers {
        if handler.form != Form::Passing {
            continue;
        }
        let state = handler.stateful().then(|| {
            let ret = handler
                .clauses
                .last()
                .expect("a handler has a return clause");
            let ret = passing::state_info(program.function(ret.function));
            (ret.repr, ret.mark)
        });
        if let Some(state) = state {
            for use_ in &handler.uses {
                if let &ClauseUse::Called(repr, mark) = use_ {
                    let mut own = Returned::one(repr, mark).values;
                    own.push(state);
                    lists.push(own);
                }
            }
        }
        let touching = Touching::new(touches, handler.effect);
        for &function in &handler.path {
            if let Some(state) = state {
                let function = program.function(function);
                for stmt in function.blocks.iter().flat_map(|block| &block.stmts) {
                    if let StmtKind::Let {
                        var,
                        rhs:
                            Rhs::Call {
                                call: Call::Direct(target, _),
                                mask: _,
                            },
                    } = &stmt.kind
                        && touching.follows(program, *target)
                    {
                        let base = passing::returned(table, *target, program, None);
                        let var = &function.vars[var.0 as usize];
                        let mut own = passing::taken(&program.structs, var, &base).values;
                        own.push(state);
                        lists.push(own);
                    }
                }
            }
            let base = passing::returned(table, function, program, None).values;
            if let Some(state) = state {
                let mut own = base.clone();
                own.push(state);
                lists.push(own);
            }
            lists.push(base);
        }
    }
    let tuples = Tuples::new(program, lists);
    let mut copies = Copies {
        program,
        table,
        created: Vec::new(),
        pending: Vec::new(),
        touches,
        tuples: &tuples,
        family: Vec::new(),
    };
    let calls: Vec<FnIdx> = handlers
        .iter()
        .map(|handler| {
            let shape = Rc::new(Shape::of(program, handler));
            copies.copy(handler.body.function, &shape)
        })
        .collect();
    // 番号だけを取り、作る関数はhandleを含む関数を書き換えた後で組む(`step`の注)
    let Copies {
        created, pending, ..
    } = copies;
    let mut rewrites: Vec<Rewritten> = handlers
        .iter()
        .zip(calls)
        .map(|(handler, copy)| {
            // handleの文に代わる文は、その出どころを持つ(docs/spec/lir.mdの「出どころ」)
            let site = handler.site;
            let at = program.function(site.owner).block(site.block).stmts[site.stmt].at;
            let stmts = site_stmts(program, table, handler, copy, &tuples)
                .into_iter()
                .map(|kind| Stmt::new(at, kind))
                .collect();
            Rewritten {
                site,
                stmts,
                closures: &handler.closures,
            }
        })
        .collect();
    rewrites.sort_by_key(|rewritten| {
        let site = rewritten.site;
        (site.owner.0, site.block.0, site.stmt)
    });
    for group in rewrites.chunk_by_mut(|a, b| a.site.owner == b.site.owner) {
        let owner = group[0].site.owner;
        replace_sites(&mut program.functions[owner.0 as usize], group);
    }
    let mut copies = Copies {
        program,
        table,
        created,
        pending,
        touches,
        tuples: &tuples,
        family: Vec::new(),
    };
    while let Some((index, function, shape)) = copies.pending.pop() {
        copies.build(index, function, &shape);
    }
    let created = copies.created;
    program.functions.extend(
        created
            .into_iter()
            .map(|function| function.expect("every reserved copy is built")),
    );
    handlers
}

/// handleの地点を置き換える文と、そのhandleのためだけに作られた`closure`の変数(`Handler::closures`)。
struct Rewritten<'a> {
    site: Site,
    stmts: Vec<Stmt>,
    closures: &'a [VarId],
}

/// 1つの関数の地点を代わりの文に替え、地点のhandleのためだけに作られた`closure`の文を消す。`sites`はその関数の
/// 地点で、ブロックと文の順に並ぶ。どのブロックも1度だけ作り直す。地点ごとにブロックへつなぎ、handlerごとにすべての
/// ブロックから閉包を消すと、1つの関数がn個のhandleを持つとき、nの2乗の手間になるためである。代わりの文も消す
/// 対象から外さないので、結果は、地点を1つずつつないでから閉包を消すのと同じになる。
fn replace_sites(function: &mut CoreFn, sites: &mut [Rewritten]) {
    let closures: FxHashSet<VarId> = sites
        .iter()
        .flat_map(|rewritten| rewritten.closures.iter().copied())
        .collect();
    let unused = |stmt: &Stmt| {
        matches!(&stmt.kind, StmtKind::Let {
            var,
            rhs: Rhs::MakeClosure(..),
        } if closures.contains(var))
    };
    let mut sites = sites.iter_mut().peekable();
    for (index, block) in function.blocks.iter_mut().enumerate() {
        let old = std::mem::take(&mut block.stmts);
        block.stmts.reserve(old.len());
        for (at, stmt) in old.into_iter().enumerate() {
            match sites.next_if(|rewritten| {
                rewritten.site.block.0 as usize == index && rewritten.site.stmt == at
            }) {
                Some(rewritten) => block.stmts.extend(
                    std::mem::take(&mut rewritten.stmts)
                        .into_iter()
                        .filter(|stmt| !unused(stmt)),
                ),
                None if unused(&stmt) => {}
                None => block.stmts.push(stmt),
            }
        }
    }
    debug_assert!(sites.next().is_none(), "every site is in the function");
}

/// handle の地点 `let x = handle …` を置き換える文。末尾の経路の形では、本体の複製の結果がそのまま x になる。
/// 状態を渡す形では、複製は `return` の節を呼ばないので、複製の結果の並び (`passing::Returned`) を開いてから、
/// ここで `return` の節を本体の結果と状態で呼ぶ。
fn site_stmts(
    program: &mut Program,
    table: &Table,
    handler: &Handler,
    copy: FnIdx,
    tuples: &Tuples,
) -> Vec<StmtKind> {
    let owner = &program.functions[handler.site.owner.0 as usize];
    let StmtKind::Let { var: x, rhs: _ } =
        owner.blocks[handler.site.block.0 as usize].stmts[handler.site.stmt].kind
    else {
        unreachable!("a site is a `let`");
    };
    let (ret, operations) = handler
        .clauses
        .split_last()
        .expect("a handler has a return clause");
    let mut args = handler.body.captures.clone();
    args.push(Atom::Unit);
    let call = |function, args| Rhs::call(Call::Direct(function, args));
    if handler.form == Form::Tail {
        args.extend(handler.clauses.iter().flat_map(|clause| &clause.captures));
        if handler.stateful() {
            args.push(handler.init);
        }
        return vec![StmtKind::Let {
            var: x,
            rhs: call(copy, args),
        }];
    }
    args.extend(operations.iter().flat_map(|clause| &clause.captures));
    let stateful = handler.stateful();
    if stateful {
        args.push(handler.init);
    }
    let base = passing::returned(table, handler.body.function, program, None);
    let state = stateful.then(|| passing::state_info(program.function(ret.function)));
    let body = program.function(handler.body.function);
    let body_result = VarInfo {
        name: "t".to_string(),
        repr: body.ret,
        mark: body.ret_mark,
    };
    let vars = &mut program.functions[handler.site.owner.0 as usize].vars;
    let (mut stmts, value, state) = passing::receive(
        vars,
        call(copy, args),
        &base,
        |vars| push_var(vars, body_result),
        state.as_ref(),
        tuples,
    );
    let mut ret_args = ret.captures.clone();
    ret_args.extend([
        value.map_or(Atom::Unit, Atom::Var),
        state.map_or(Atom::Unit, Atom::Var),
    ]);
    stmts.push(StmtKind::Let {
        var: x,
        rhs: call(ret.function, ret_args),
    });
    stmts
}

/// handleを含む関数の、`eligible`が読む事実。関数を1度だけ歩いて集め、その関数のどの地点の判断にも使う。地点ごとに
/// 関数全体を調べ直すと、1つの関数がn個のhandleを持つとき、nの2乗の手間になるためである。
struct Holder {
    /// 本体が既知のhandle。ブロックと文の順に並ぶ。
    sites: Vec<Site>,
    /// `known_closures`の閉包。
    known: FxHashMap<VarId, KnownClosure>,
    /// 変数ごとの、文と終端での出現の数。
    uses: FxHashMap<VarId, usize>,
}

impl Holder {
    fn of(program: &Program, owner: FnIdx) -> Holder {
        let function = program.function(owner);
        let known = known_closures(function);
        let mut uses: FxHashMap<VarId, usize> = FxHashMap::default();
        let mut count = |atom: Atom| {
            if let Atom::Var(var) = atom {
                *uses.entry(var).or_default() += 1;
            }
        };
        let mut sites = Vec::new();
        for (index, block) in function.blocks.iter().enumerate() {
            for (stmt, statement) in block.stmts.iter().enumerate() {
                statement.kind.for_each_atom(&mut count);
                if let StmtKind::Let {
                    var: _,
                    rhs:
                        Rhs::Call {
                            call: Call::Handle { body, .. },
                            mask: _,
                        },
                } = &statement.kind
                    && (matches!(body, Atom::Fn(_))
                        || matches!(body, Atom::Var(var) if known.contains_key(var)))
                {
                    sites.push(Site {
                        owner,
                        block: BlockId(index as u32),
                        stmt,
                    });
                }
            }
            block.term.kind.for_each_atom(&mut count);
        }
        Holder { sites, known, uses }
    }
}

/// 関数`owner`の中の、特殊化してよいhandle。地点の順に並ぶ。
fn specializable(
    program: &Program,
    translated: &[bool],
    owner: FnIdx,
    touches: &[Touched],
) -> Vec<Handler> {
    let holder = Holder::of(program, owner);
    holder
        .sites
        .iter()
        .filter_map(|&site| eligible(program, translated, &holder, site, touches))
        .collect()
}

/// `site` の handle を特殊化してよいなら、その中身。判断は handle を含む関数と経路の関数のコードだけで決まる。
fn eligible(
    program: &Program,
    translated: &[bool],
    holder: &Holder,
    site: Site,
    touches: &[Touched],
) -> Option<Handler> {
    let owner = program.function(site.owner);
    let StmtKind::Let {
        var: _,
        rhs:
            Rhs::Call {
                call:
                    Call::Handle {
                        effect,
                        init,
                        body,
                        clauses,
                        ret,
                    },
                mask,
            },
    } = &owner.blocks[site.block.0 as usize].stmts[site.stmt].kind
    else {
        unreachable!("a site is a handle");
    };
    if mask.is_some() {
        return None;
    }
    let Holder { known, uses, .. } = holder;
    // 捕獲を複製の引数に開くので、閉包をほかの所でも使うと、`unr` でない捕獲を2か所で消費することになる
    let mut closures = Vec::new();
    let mut resolve = |atom: Atom| match atom {
        Atom::Fn(function) => Some(KnownFn {
            function,
            captures: Vec::new(),
        }),
        Atom::Var(var) if uses.get(&var) == Some(&1) => {
            let closure = known.get(&var)?;
            closures.push(var);
            Some(KnownFn {
                function: closure.function,
                captures: closure.captures.clone(),
            })
        }
        _ => None,
    };
    let body = resolve(*body)?;
    let clauses = clauses
        .iter()
        .chain([ret])
        .map(|&atom| resolve(atom))
        .collect::<Option<Vec<_>>>()?;

    // 経路のどの呼び出しも、節の捕獲を並べる
    if !listable(clauses.iter().map(|clause| clause.captures.len()).sum()) {
        return None;
    }
    let info = &program.effects[*effect as usize];
    if program.function(body.function).params().len() != body.captures.len() + 1 {
        return None;
    }
    let (ret, operations) = clauses.split_last().expect("a handler has a return clause");
    let ret_fn = program.function(ret.function);
    if ret_fn.params().len() != ret.captures.len() + 2 {
        return None;
    }
    let stateful = *init != Atom::Unit;
    let state = &ret_fn.vars[ret_fn.params()[ret_fn.params().len() - 1].0 as usize];
    let mut form = Form::Passing;
    for (clause, operation) in operations.iter().zip(&info.operations) {
        let function = program.function(clause.function);
        // `never` の操作の節は `k` を受けない (docs/spec/core-ir.md の「`never` の中断」)
        let continuation = usize::from(operation.resumable);
        if function.params().len()
            != clause.captures.len() + operation.params.len() + continuation + 1
        {
            return None;
        }
        // 複製は状態を `return` の節の状態の引数の形で受け、そのまま節に渡す
        let param = &function.vars[function.params()[function.params().len() - 1].0 as usize];
        if stateful && (param.repr, param.mark) != (state.repr, state.mark) {
            return None;
        }
        // すぐに再開する節だけのhandlerは、経路がすべて末尾の呼び出しでも状態を渡す形にする。1つのhandlerに2つの
        // 形を持たないためである
        if !operation.resumable || !resumes_at_once(function, &program.c_functions) {
            form = Form::Tail;
        }
    }
    let touching = (form == Form::Passing).then(|| Touching::new(touches, *effect));
    let path = path(program, translated, body.function, *effect, form, touching)?;
    let mut performs: Vec<Vec<Perform>> = operations.iter().map(|_| Vec::new()).collect();
    for &function in &path {
        for (op, perform) in Perform::of(program.function(function), *effect) {
            performs[op].push(perform);
        }
    }
    let uses = operations
        .iter()
        .zip(&info.operations)
        .zip(&performs)
        .map(|((clause, operation), performs)| {
            clause_use(
                program,
                clause,
                operation,
                performs,
                form,
                ret_fn,
                stateful.then_some(state),
            )
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Handler {
        site,
        effect: *effect,
        init: *init,
        body,
        clauses,
        closures,
        uses,
        form,
        path,
    })
}

/// 経路の関数の、H宛ての`perform`。
struct Perform<'a> {
    function: &'a CoreFn,
    block: BlockId,
    result: VarId,
    args: &'a [Atom],
}

impl<'a> Perform<'a> {
    /// `function`の`effect`の`perform`と、その操作の番号。
    fn of(function: &'a CoreFn, effect: u32) -> impl Iterator<Item = (usize, Perform<'a>)> {
        targeted(function, effect).map(move |(block, stmt)| {
            let StmtKind::Let {
                var: result,
                rhs:
                    Rhs::Call {
                        call: Call::Perform { op, args, .. },
                        mask: _,
                    },
            } = &function.block(block).stmts[stmt].kind
            else {
                unreachable!("a targeted statement is a perform");
            };
            let perform = Perform {
                function,
                block,
                result: *result,
                args,
            };
            (*op as usize, perform)
        })
    }

    fn result(&self) -> &'a VarInfo {
        &self.function.vars[self.result.0 as usize]
    }
}

/// 節`clause`の使い方。`performs`は経路にあるその操作の`perform`で、`state`は状態つきのhandlerの状態の引数である。
/// handleを特殊化できなければ`None`を返す (docs/spec/core-ir.mdの「handler への特殊化」)。
fn clause_use(
    program: &Program,
    clause: &KnownFn,
    operation: &OperationInfo,
    performs: &[Perform],
    form: Form,
    ret: &CoreFn,
    state: Option<&VarInfo>,
) -> Option<ClauseUse> {
    let function = program.function(clause.function);
    let at_once = operation.resumable && resumes_at_once(function, &program.c_functions);
    let use_ = if at_once && copyable(function, performs.len()) {
        ClauseUse::Inlined
    } else if form == Form::Passing {
        // 1つの関数の結果をどの地点も受けるので、結果の形がそろっていなければならない
        let shape = |perform: &Perform| (perform.result().repr, perform.result().mark);
        let (repr, mark) = shape(&performs[0]);
        if performs.iter().any(|other| shape(other) != (repr, mark)) {
            return None;
        }
        ClauseUse::Called(repr, mark)
    } else {
        ClauseUse::Continued {
            performs: performs.len(),
        }
    };
    let fits = match use_ {
        ClauseUse::Inlined if form == Form::Passing => performs
            .iter()
            .all(|perform| passing::resumes_fit(program, clause, perform, true, state)),
        // 節の引数の値が渡るので、どの地点でも答えは同じである
        ClauseUse::Called(..) => passing::resumes_fit(program, clause, &performs[0], false, state),
        ClauseUse::Inlined => true,
        // 節の結果は、そのまま複製の結果になる
        ClauseUse::Continued { .. } => {
            function.ret == ret.ret
                && Mark::passes_to(function.ret_mark, ret.ret_mark)
                && (!operation.resumable || keeps_k(program, function, state.is_some()))
        }
    };
    (fits && performs_fit(function, clause, operation, performs, use_)).then_some(use_)
}

/// handleの本体から、既知の直接の呼び出しでたどれる`yields`の関数 (経路の関数)。末尾の経路の形 (`Form::Tail`) は末尾の
/// 位置の呼び出しだけを、状態を渡す形は末尾かどうかによらず、Hに触れる関数 (`touching`) への呼び出しだけをたどる。Hに
/// 触れない関数はHのevidenceを引かないので、呼び出しをそのまま残してよい。経路の条件 (docs/spec/core-ir.mdの
/// 「handler への特殊化」) に反する関数があれば`None`を返す。
/// 経路の外で`perform`か`mask`がHのevidenceを読むかは、呼ぶ相手と`apply`の`yields`の印で安全側に判断できる。yieldしうる
/// 操作を持つエフェクトの`perform`は、それを含む関数の印に必ず表れ (docs/spec/types.mdの「row の具体化の記録」)、yieldしない
/// 呼び出しの`mask`からは項目を除くためである (docs/spec/core-ir.mdの「`mask`の項目の除去」)。すべての操作が`never`の
/// エフェクト (`IO`を含む) は、中断が巻き戻しで安いので対象にしない。
///
/// ただし、付け直した印は再開する操作の`perform`だけをyieldの地点に数えるので、`never`の操作だけを起こす関数は印を失う。
/// 扱うエフェクトが`never`の操作を持つときは、呼ぶ相手をtranslateの印 (`translated`) で見て、印の立った経路の外の関数を
/// 呼ぶhandleを残す。translateの印は関数のrowから決まり、エフェクトのラベルは再開する操作を持てばyieldしうるので、その
/// `perform`も`mask`も見落とさない。印は名前ごとに決まるので、判断も名前ごとに決まる。
fn path(
    program: &Program,
    translated: &[bool],
    body: FnIdx,
    effect: u32,
    form: Form,
    touching: Option<Touching>,
) -> Option<Vec<FnIdx>> {
    let info = &program.effects[effect as usize];
    if info.operations.iter().all(|operation| !operation.resumable) {
        return None;
    }
    let aborts = info.operations.iter().any(|operation| !operation.resumable);
    let mut path = vec![body];
    let mut seen = FxHashSet::from_iter([body]);
    let mut next = 0;
    while let Some(&function) = path.get(next) {
        next += 1;
        for block in &program.function(function).blocks {
            let tail = tail_position_call(block, &program.c_functions).map(|(at, _)| at);
            for (at, stmt) in block.stmts.iter().enumerate() {
                let StmtKind::Let {
                    var: _,
                    rhs: Rhs::Call { call, mask },
                } = &stmt.kind
                else {
                    continue;
                };
                if mask.is_some() {
                    return None;
                }
                match call {
                    Call::Handle { .. } | Call::Resume { .. } | Call::Clause { .. } => return None,
                    Call::Apply { yields: true, .. } => return None,
                    Call::Direct(target, _)
                        if touching.map_or(program.function(*target).yields, |touching| {
                            touching.follows(program, *target)
                        }) =>
                    {
                        if form == Form::Tail && tail != Some(at) {
                            return None;
                        }
                        if seen.insert(*target) {
                            path.push(*target);
                        }
                    }
                    Call::Direct(target, _) if aborts && translated[target.0 as usize] => {
                        return None;
                    }
                    Call::Direct(..)
                    | Call::Apply { .. }
                    | Call::Perform { .. }
                    | Call::Par { .. } => {}
                }
            }
        }
    }
    Some(path)
}

/// `perform`の引数が、節の引数と同じReprで、印も受け渡せる。節の本体は引数を置き換えて展開するので、Reprが違うと、boxの
/// 挿入が直す呼び出しの境目がないまま、違うReprの値を使うことになるためである。展開する節では、引数の印が節の引数の印を
/// 超えないことも求める。`unr`の引数の所に`poly`の値を置くと、展開した本体がその値を何度も使い、`unr`でない値を写す
/// ことになるためである (docs/spec/lir.mdの「Kind の印の検査」のV1)。ほかの節は呼び出しで引数を渡すので、印は
/// 受け渡せれば足りる。
fn performs_fit(
    function: &CoreFn,
    clause: &KnownFn,
    operation: &OperationInfo,
    performs: &[Perform],
    use_: ClauseUse,
) -> bool {
    let params = &function.params()[clause.captures.len()..];
    performs.iter().all(|perform| {
        perform.args.len() + usize::from(operation.resumable) + 1 == params.len()
            && perform.args.iter().zip(params).all(|(&arg, &param)| {
                let info = &function.vars[param.0 as usize];
                arg.fits(&perform.function.vars, info.repr)
                    && match arg {
                        Atom::Var(var) if use_ == ClauseUse::Inlined => {
                            info.mark.at_least(perform.function.mark(var))
                        }
                        Atom::Var(var) => Mark::passes_to(perform.function.mark(var), info.mark),
                        _ => true,
                    }
            })
    })
}

/// `effect` の `perform` の位置。ブロックと文の順に並ぶ。
fn targeted(function: &CoreFn, effect: u32) -> impl Iterator<Item = (BlockId, usize)> + '_ {
    function
        .blocks
        .iter()
        .enumerate()
        .flat_map(move |(index, block)| {
            block
                .stmts
                .iter()
                .enumerate()
                .filter_map(move |(at, stmt)| match &stmt.kind {
                    StmtKind::Let {
                        var: _,
                        rhs:
                            Rhs::Call {
                                call: Call::Perform { effect: e, .. },
                                mask: _,
                            },
                    } if *e == effect => Some((BlockId(index as u32), at)),
                    _ => None,
                })
        })
}

/// 1つの成分の複製の作り手。複製と継続の関数は、作る前に番号を取っておき、handleを含む関数を書き換えた後の
/// プログラムから作る(`step`)。
struct Copies<'a> {
    program: &'a Program,
    table: &'a mut Table,
    /// `program.functions` の後ろに足す関数。番号を取った順に並ぶ。
    created: Vec<Option<CoreFn>>,
    /// まだ組んでいない複製の番号、経路の関数、handlerの形。形は操作の数に比例して大きいので、複製の間で分け合う。
    pending: Vec<(FnIdx, FnIdx, Rc<Shape>)>,
    /// 関数ごとの、触れるエフェクト(`settle::settle`)。
    touches: &'a [Touched],
    /// 状態を渡す形の複製が使うタプルの配置 (`Program::tuple_layout`)。
    tuples: &'a Tuples,
    /// 作っている末尾の経路の形の複製の一族。
    family: Vec<FnIdx>,
}

impl Copies<'_> {
    /// 番号を取る。`source` は作る関数のもとの関数で、その translate の印を受け継ぐ (`path`)。
    fn reserve(&mut self, source: FnIdx) -> FnIdx {
        self.created.push(None);
        self.table.sources.push(source);
        FnIdx((self.program.functions.len() + self.created.len() - 1) as u32)
    }

    /// 作っている複製 `f{H}` の一族 (`Table::families`) に入る関数の番号を取る。
    fn reserve_member(&mut self, source: FnIdx) -> FnIdx {
        let index = self.reserve(source);
        self.family.push(index);
        index
    }

    /// 作った関数を置く。もとの関数の表を写して書き換えると、消した文だけが使っていた変数とスコープが残る。外側の
    /// handlerはこの関数をまた写すので、残すと、表がhandlerの入れ子の段ごとに育つ (docs/spec/core-ir.mdの
    /// 「入れ子の handler」)。
    fn place(&mut self, index: FnIdx, mut function: CoreFn) {
        function.compact_vars();
        function.compact_scopes();
        let slot = index.0 as usize - self.program.functions.len();
        self.created[slot] = Some(function);
    }

    /// 経路の関数 `function` の、handler `shape` の複製の番号。
    fn copy(&mut self, function: FnIdx, shape: &Rc<Shape>) -> FnIdx {
        let key = (function, shape.ret());
        if let Some(&copy) = self.table.copies.get(&key) {
            return copy;
        }
        let copy = self.reserve(function);
        self.table.copies.insert(key, copy);
        self.pending.push((copy, function, Rc::clone(shape)));
        copy
    }

    /// 節の関数`clause`の、どの地点も分け合う写し`<g>{k}`の番号。本体を地点ごとに写してよい節 (`copyable`)では
    /// `None`である。節の関数はちょうど1つのhandleに属するので、写しの鍵は節の関数だけで、状態つきかどうかも`perform`の
    /// 数もそれで決まる。答えを節ごとに1度だけ決めるのは、地点ごとに節の大きさを数えると、手間が節の大きさと地点の数の
    /// 積になるためである。
    fn shared(&mut self, clause: FnIdx, stateful: bool, performs: usize) -> Option<FnIdx> {
        if let Some(&copy) = self.table.clause_copies.get(&clause) {
            return copy;
        }
        let program = self.program;
        let function = program.function(clause);
        let copy = (!copyable(function, performs)).then(|| {
            let copy = self.reserve(clause);
            let name = limited(&function.name, format!("{}{{k}}", function.name));
            let code = piece::clause_with_k(function, name, stateful, |wrapper| {
                resumes(program, wrapper).is_some()
            });
            self.place(copy, code);
            copy
        });
        self.table.clause_copies.insert(clause, copy);
        copy
    }

    /// 節の関数`clause`の写し`<g>{k}`を、`k`に渡す継続の関数`continuation`の閉包について開いた複製
    /// `<g>{k}{<位置>=<継続の関数>/<捕獲の数>}` (`piece::clause_with_continuation`)。`resume k(v, s)`は継続の関数の
    /// 直接の呼び出しになる。継続の関数は`perform`の地点ごとに1つなので、複製もその地点だけから呼ばれる。名前は既知の
    /// 閉包の複製と同じ書き方で、写しと継続の関数の名前で決まり、コードもそれだけで決まる。複製するのは、本体を
    /// 地点ごとに写してよい節 (`copyable`)だけである (docs/spec/core-ir.mdの「節の写しの、継続についての複製」)。
    fn continued(
        &mut self,
        clause: FnIdx,
        stateful: bool,
        continuation: FnIdx,
        callee: &Callee,
        count: usize,
    ) -> FnIdx {
        let program = self.program;
        let function = program.function(clause);
        let base = limited(&function.name, format!("{}{{k}}", function.name));
        let with_k = piece::clause_with_k(function, base.clone(), stateful, |wrapper| {
            resumes(program, wrapper).is_some()
        });
        let position = with_k.params().len() - 2;
        let closure = match count {
            0 => callee.name.clone(),
            count => format!("{}/{count}", callee.name),
        };
        let name = limited(&base, format!("{base}{{{position}={closure}}}"));
        let code = piece::clause_with_continuation(
            &program.structs,
            &with_k,
            name,
            continuation,
            callee,
            count,
        );
        let copy = self.reserve_member(clause);
        self.place(copy, code);
        copy
    }

    /// `<f>{H=<ret>}`。上限を超えた名前は、既知の閉包の複製と同じくハッシュの形にする。
    fn name(&self, function: FnIdx, shape: &Shape) -> String {
        let name = &self.program.function(function).name;
        let ret = &self.program.function(shape.ret()).name;
        limited(name, format!("{name}{{H={ret}}}"))
    }

    /// 複製 `f{H}` を作る。形は handler の形で決まる。
    fn build(&mut self, index: FnIdx, function: FnIdx, shape: &Rc<Shape>) {
        match shape.form {
            Form::Tail => self.build_tail(index, function, shape),
            Form::Passing => passing::build(self, index, function, shape),
        }
    }

    /// 末尾の経路の形の複製`f{H}`を作る。引数はfの引数、節と`return`の節の捕獲 (節の順)、状態つきなら状態の
    /// 順にする。
    ///
    /// H宛ての`perform`は、どれもそこで複製を終える。再開する操作では、`perform`より後ろを継続の関数`f{H}$hN`
    /// に切り出す。すぐに再開する節は本体を展開して、その`resume`を`f{H}$hN`の末尾呼び出しにする。それ以外の節は、
    /// 節の写し`<g>{k}`を`f{H}$hN`の閉包について複製したものに、閉包の捕獲を渡して末尾で呼ぶ (`continued`)。本体を
    /// 地点ごとに写さない節 (`copyable`)は、`f{H}$hN`の閉包を`k`として1つの`<g>{k}`に渡す。`never`の操作は後ろを捨て、
    /// 節の関数を末尾で呼ぶ。状態をいつも関数の引数で渡すので、ブロックの間で状態を持ち回る必要がなく、組も確保しない。
    /// 展開した節の費用は`perform`ごとの末尾呼び出し1回である。
    ///
    /// `perform`は後ろから順に書き換える。前の`perform`の続きを切り出すときには、その中の後ろの`perform`がすでに
    /// 展開してあるので、継続の関数も同じ番号の継続の関数を呼ぶ。Nはfの中のH宛ての`perform`の、ブロックと文の
    /// 順の通し番号である。接尾辞をEPの`$kN`と分けるのは、`f{H}`がほかのエフェクトでyieldするとき、EPが
    /// `f{H}$kN`を作り、名前が重なるためである。継続の関数は同じ複製の中からだけ、直接呼ばれるか値として使われる。
    /// どちらになるかは`perform`の操作の節の形で決まり、節の形は名前で決まる。`k`として渡す継続の関数は値として
    /// 生まれるので内部の関数にし、末尾で呼ぶだけの継続の関数は内部の関数にしない (docs/spec/lir.mdの「関数の ABI」)。
    ///
    /// 続きは合流のブロックで止め、合流のブロックJからの続きは合流のブロックの関数`f{H}$hjJ`にする
    /// (`piece::region`)。Jはfでのブロックの番号である。接尾辞をEPの`$jJ`と分けるのも、`$hN`と同じ理由で
    /// ある。生存はブロックを後ろから1回だけたどって求め、`perform`はそのたどる途中で書き換える。辺はすべて番号の
    /// 大きいブロックへ向かうので、`perform`の後ろと合流のブロックの生存は、そこへ着いたときには書き換えた後のコード
    /// で決まっている。`perform`ごとに続きを末尾までたどると、`perform`の数の2乗の手間になるためである。
    fn build_tail(&mut self, index: FnIdx, function: FnIdx, shape: &Rc<Shape>) {
        let program = self.program;
        let ret = program.function(shape.ret());
        let mut code = program.function(function).clone();
        code.name = self.name(function, shape);
        code.internal = false;
        code.split = None;
        code.ret = ret.ret;
        code.ret_mark = ret.ret_mark;
        self.family = vec![index];

        let captures = capture_params(&mut code.vars, &shape.captures);
        let state = shape.stateful.then(|| {
            let param = ret.params()[ret.params().len() - 1];
            push_var(&mut code.vars, ret.vars[param.0 as usize].clone())
        });
        let params = &mut code.blocks[0].params;
        params.extend(&captures);
        params.extend(state);
        let captures: Vec<Atom> = captures.into_iter().map(Atom::Var).collect();
        let returned = VarInfo {
            name: "t".to_string(),
            repr: ret.ret,
            mark: ret.ret_mark,
        };

        let performs: Vec<(BlockId, usize)> = targeted(&code, shape.effect).collect();
        for block in 0..code.blocks.len() {
            let TermKind::Return(value) = code.blocks[block].term.kind else {
                continue;
            };
            let tail = match tail_position_call(&code.blocks[block], &program.c_functions) {
                Some((at, Call::Direct(target, args))) if program.function(*target).yields => {
                    Some((at, *target, args.clone()))
                }
                _ => None,
            };
            let var = push_var(&mut code.vars, returned.clone());
            // 末尾の呼び出しを複製への呼び出しに替えるなら、元の呼び出しの文の出どころを保つ。`return`から
            // `return`の節の呼び出しを作るなら、`return`の出どころを受ける (docs/spec/lir.mdの「出どころ」)
            let (rhs, origin) = match tail {
                Some((at, target, mut args)) => {
                    let origin = code.blocks[block].stmts[at].at;
                    code.blocks[block].stmts.truncate(at);
                    args.extend(&captures);
                    args.extend(state.map(Atom::Var));
                    (Call::Direct(self.copy(target, shape), args), origin)
                }
                None => {
                    let mut args = captures[shape.return_clause().1.clone()].to_vec();
                    args.extend([value, state.map_or(Atom::Unit, Atom::Var)]);
                    (Call::Direct(shape.ret(), args), code.blocks[block].term.at)
                }
            };
            let block = &mut code.blocks[block];
            block.stmts.push(Stmt::new(
                origin,
                StmtKind::Let {
                    var,
                    rhs: Rhs::call(rhs),
                },
            ));
            block.term.kind = TermKind::Return(Atom::Var(var));
        }

        let mut copy = Rewrite {
            source: function,
            joins: piece::joins(&code.blocks),
            live_in: vec![Vec::new(); code.blocks.len()],
            code,
            captures,
            state,
            join_functions: FxHashMap::default(),
            pending: Vec::new(),
        };
        let mut next = performs.len();
        for block in (0..copy.joins.len()).rev() {
            let block = BlockId(block as u32);
            let mut live = copy.live_out(block);
            let mut end = copy.code.block(block).stmts.len();
            while next > 0 && performs[next - 1].0 == block {
                next -= 1;
                let stmt = performs[next].1;
                let source = copy.code.block(block);
                for later in source.stmts[stmt + 1..end].iter().rev() {
                    step_back(later, &mut live);
                }
                let StmtKind::Let { var: result, .. } = source.stmts[stmt].kind else {
                    unreachable!("a targeted statement is a `let`");
                };
                live.remove(&result);
                if let Some(state) = state {
                    live.remove(&state);
                }
                self.perform(
                    &mut copy,
                    shape,
                    next,
                    (block, stmt),
                    live.into_iter().collect(),
                );
                live = copy.live_out(block);
                for later in copy.code.block(block).stmts[stmt..].iter().rev() {
                    step_back(later, &mut live);
                }
                end = stmt;
            }
            for earlier in copy.code.block(block).stmts[..end].iter().rev() {
                step_back(earlier, &mut live);
            }
            copy.live_in[block.0 as usize] = live.into_iter().collect();
        }
        while let Some(join) = copy.pending.pop() {
            let mut params = copy.code.block(join).params.clone();
            params.extend(copy.join_live(join));
            params.extend(state);
            let mut body = self.region(&mut copy, (join, 0), params);
            body.name = format!("{}$hj{}", copy.code.name, join.0);
            let function = copy.join_functions[&join];
            self.place(function, body);
        }
        blocks::prune(&mut copy.code);
        self.place(index, copy.code);
        let family = std::mem::take(&mut self.family);
        self.table.families.push(family);
    }

    /// `copy` の `block` の `stmt` 番目の H 宛ての `perform` を書き換える。`number` はその通し番号で、`live` は
    /// `perform` の後で生きている変数 (結果と状態を除き、番号の昇順) である。
    fn perform(
        &mut self,
        copy: &mut Rewrite,
        shape: &Shape,
        number: usize,
        (block, stmt): (BlockId, usize),
        live: Vec<VarId>,
    ) {
        let program = self.program;
        let StmtKind::Let {
            var: result,
            rhs:
                Rhs::Call {
                    call: Call::Perform { op, args, .. },
                    mask: _,
                },
        } = &copy.code.block(block).stmts[stmt].kind
        else {
            unreachable!("a targeted statement is a perform");
        };
        let result = *result;
        let op = *op as usize;
        let (clause, ref captured) = shape.clauses[op];
        let mut clause_args = copy.captures[captured.clone()].to_vec();
        clause_args.extend(args.iter().copied());
        let state_atom = copy.state.map_or(Atom::Unit, Atom::Var);
        let operation = &program.effects[shape.effect as usize].operations[op];
        if !operation.resumable {
            // `never` の操作: 節の関数を末尾で呼び、`perform` より後ろは捨てる。中断で巻き戻したフレームの値は、
            // ここで手放す
            clause_args.push(state_atom);
            let released = dead(&copy.code, &copy.captures, &live, &clause_args);
            let call = Call::Direct(clause, clause_args);
            end(
                &mut copy.code,
                (block, stmt),
                released,
                None,
                call,
                program.function(clause),
            );
            return;
        }
        let continuation = self.reserve_member(copy.source);
        let mut params = live.clone();
        params.push(result);
        params.extend(copy.state);
        let mut body = self.region(copy, (block, stmt + 1), params);
        body.name = format!("{}$h{number}", copy.code.name);
        let continued = match shape.uses[op] {
            ClauseUse::Continued { performs } => Some(performs),
            ClauseUse::Inlined => None,
            ClauseUse::Called(..) => unreachable!("only the passing form calls `<g>{{r}}`"),
        };
        body.internal = continued.is_some();
        // `k` として渡す継続の関数は値として生まれるので、捕獲 (生きている変数) より後ろの再開の値と状態を一様に
        // 受ける (docs/spec/core-ir.md の「handler の複製」)。節の写しの複製が直接呼ぶだけになれば、optimize の最後に
        // `direct::type_direct_only` が `split` を外す
        if body.internal {
            body.split = Some(live.len() as u32);
        }
        let callee = Callee::of(&body);
        self.place(continuation, body);
        let live: Vec<Atom> = live.into_iter().map(Atom::Var).collect();
        if let Some(performs) = continued {
            // 続きの閉包を`k`にして節の写しを末尾で呼ぶ。閉包の印は節の`k`の印で、`once`の操作なら`lin`になる
            let source = program.function(clause);
            let k = source.vars[source.params()[source.params().len() - 2].0 as usize].mark;
            debug_assert!(
                live.iter().all(|&atom| match atom {
                    Atom::Var(var) => k.at_least(copy.code.mark(var)),
                    _ => true,
                }),
                "a `multi` continuation captures only `unr` values"
            );
            let shared = self.shared(clause, shape.stateful, performs);
            let (target, closure) = if let Some(target) = shared {
                // 捕獲のない閉包は関数の値で書く (docs/spec/core-ir.md)
                let closure = (!live.is_empty()).then(|| {
                    let var = push_var(
                        &mut copy.code.vars,
                        VarInfo {
                            name: "k".to_string(),
                            repr: Repr::TObj,
                            mark: k,
                        },
                    );
                    (var, Rhs::MakeClosure(continuation, live.clone()))
                });
                let value = closure
                    .as_ref()
                    .map_or(Atom::Fn(continuation), |&(var, _)| Atom::Var(var));
                clause_args.push(value);
                (target, closure)
            } else {
                // 継続の閉包は作らず、その捕獲を写しの複製へそのまま渡す
                let target =
                    self.continued(clause, shape.stateful, continuation, &callee, live.len());
                clause_args.extend(live.iter().copied());
                (target, None)
            };
            clause_args.push(state_atom);
            let mut passed = live;
            passed.extend(clause_args.iter().copied());
            let released = dead(&copy.code, &copy.captures, &[], &passed);
            // 写しの戻り値は節の関数の戻り値のままである
            let call = Call::Direct(target, clause_args);
            end(
                &mut copy.code,
                (block, stmt),
                released,
                closure,
                call,
                program.function(clause),
            );
            return;
        }
        // 節の捕獲は、展開した本体と、継続の関数に渡す生きている変数の両方に現れうる。同じ値を2か所で使ってよいのは、
        // 操作の節の捕獲が `Unr` に限られるためである (E3001、docs/spec/linearity.md)
        debug_assert!(
            copy.captures[captured.clone()]
                .iter()
                .all(|&atom| match atom {
                    Atom::Var(var) => copy.code.mark(var) == Mark::Unr,
                    _ => true,
                }),
            "an operation clause captures only `unr` values"
        );
        let stateful = shape.stateful;
        let clause = program.function(clause);
        let base = copy.code.blocks.len();
        piece::inline_clause(
            &mut copy.code,
            (block, stmt),
            clause,
            &clause_args,
            state_atom,
            &program.c_functions,
            |value, state| {
                let mut args = live.clone();
                args.push(value);
                if stateful {
                    args.push(state);
                }
                Rhs::call(Call::Direct(continuation, args))
            },
        );
        // 足したブロックは合流のブロックにしない。この `perform` の地点からだけ届くので1つの続きにしか入らず、節が
        // 状態を使った後なので、状態を渡す合流のブロックの関数の形にも合わないためである。H 宛ての `perform` を
        // 含まないので、生存はここで決めてよい
        copy.joins.resize(copy.code.blocks.len(), false);
        copy.live_in.resize(copy.code.blocks.len(), Vec::new());
        for added in (base..copy.code.blocks.len()).rev() {
            let added = BlockId(added as u32);
            let mut live = copy.live_out(added);
            for stmt in copy.code.block(added).stmts.iter().rev() {
                step_back(stmt, &mut live);
            }
            copy.live_in[added.0 as usize] = live.into_iter().collect();
        }
    }

    /// `copy` の `block` の `start` 番目の文からの続きを関数にする (`piece::region`)。合流のブロック J への `jump` は、
    /// J の関数を、`jump` の実引数、J のエントリで生きている変数、状態の順で末尾で呼ぶ形にする。
    fn region(&mut self, copy: &mut Rewrite, at: (BlockId, usize), params: Vec<VarId>) -> CoreFn {
        let Rewrite {
            source,
            code,
            joins,
            state,
            join_functions,
            pending,
            ..
        } = copy;
        let live_in = &copy.live_in;
        piece::region(code, at, params, joins, |join, args| {
            let function = *join_functions.entry(join).or_insert_with(|| {
                pending.push(join);
                self.reserve_member(*source)
            });
            let mut args = args.to_vec();
            args.extend(join_live(code, live_in, join, *state).map(Atom::Var));
            args.extend(state.map(Atom::Var));
            Call::Direct(function, args)
        })
    }
}

/// 書き換えている複製 `f{H}` と、そのブロックの表。
struct Rewrite {
    /// もとの経路の関数 f。
    source: FnIdx,
    code: CoreFn,
    /// 節の捕獲の引数 (`Shape::captures`)。
    captures: Vec<Atom>,
    state: Option<VarId>,
    /// ブロックごとの、合流のブロックか (`piece::joins`)。
    joins: Vec<bool>,
    /// ブロックごとのエントリの生存集合。後ろのブロックから、書き換えた後のコードで求める。
    live_in: Vec<Vec<VarId>>,
    /// 番号を取った合流のブロックの関数 `f{H}$hjJ`。
    join_functions: FxHashMap<BlockId, FnIdx>,
    /// 番号を取ったが、中身をまだ作っていない合流のブロック。
    pending: Vec<BlockId>,
}

impl Rewrite {
    /// ブロックの終端の前で生きている変数。
    fn live_out(&self, block: BlockId) -> BTreeSet<VarId> {
        live_before_term(&self.code, self.code.block(block), &self.live_in)
    }

    fn join_live(&self, join: BlockId) -> impl Iterator<Item = VarId> + '_ {
        join_live(&self.code, &self.live_in, join, self.state)
    }
}

/// `perform` の地点で複製を終える。ブロックの `perform` から後ろを捨て、`released` を `drop` し、`closure` を作って
/// から `call` を末尾で呼ぶ。呼ぶ相手は節の関数かその写しで、結果 (`returned` の形) はそのまま複製の結果になる。
fn end(
    code: &mut CoreFn,
    (block, stmt): (BlockId, usize),
    released: Vec<VarId>,
    closure: Option<(VarId, Rhs)>,
    call: Call,
    returned: &CoreFn,
) {
    let unit = VarInfo {
        name: "u".to_string(),
        repr: Repr::Unit,
        mark: Mark::Unr,
    };
    // `perform`に代わる文と`return`は、その出どころを持つ(docs/spec/lir.mdの「出どころ」)
    let at = code.block(block).stmts[stmt].at;
    let mut stmts = Vec::new();
    for var in released {
        stmts.push(StmtKind::Let {
            var: push_var(&mut code.vars, unit.clone()),
            rhs: Rhs::Drop(Atom::Var(var)),
        });
    }
    stmts.extend(closure.map(|(var, rhs)| StmtKind::Let { var, rhs }));
    let var = push_var(
        &mut code.vars,
        VarInfo {
            name: "t".to_string(),
            repr: returned.ret,
            mark: returned.ret_mark,
        },
    );
    stmts.push(StmtKind::Let {
        var,
        rhs: Rhs::call(call),
    });
    let host = &mut code.blocks[block.0 as usize];
    host.stmts.truncate(stmt);
    host.stmts
        .extend(stmts.into_iter().map(|kind| Stmt::new(at, kind)));
    host.term = Term::new(at, TermKind::Return(Atom::Var(var)));
}

/// 複製を `perform` の地点で終えるときに手放す、`unr` でない値。節と `return` の節の捕獲と、`perform` の後で
/// 生きていた変数 (`live`) のうち、末尾の呼び出しに渡さないものである。中断と同じく、もとの意味でも handle の
/// フレームの値はそこで捨てる (docs/spec/core-ir.md の「`never` の中断」)。`unr` の値は Perceus が手放すが、`unr` で
/// ない値には `decref` を出せないので、ここで `drop` にする (docs/spec/lir.md の「Kind の印の検査」の V1)。
fn dead(code: &CoreFn, captures: &[Atom], live: &[VarId], passed: &[Atom]) -> Vec<VarId> {
    let mut released: Vec<VarId> = Vec::new();
    let candidates = captures
        .iter()
        .filter_map(|atom| match atom {
            Atom::Var(var) => Some(*var),
            _ => None,
        })
        .chain(live.iter().copied());
    for var in candidates {
        if code.mark(var) != Mark::Unr
            && !passed.contains(&Atom::Var(var))
            && !released.contains(&var)
        {
            released.push(var);
        }
    }
    released
}
