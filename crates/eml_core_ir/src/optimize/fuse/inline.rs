//! 小さな再帰しない関数のインライン化 (docs/spec/core-ir.md の「インライン化」)。展開する関数かどうかは、
//! 呼び出し先の書き換えた後のコードだけで決め、展開するかどうかは、それに呼び出しの場所の形を足して決める。
//! プログラム全体の大きさの予算は使わない。全体の予算を使うと、
//! 同じ名前の関数のコードがプログラムの残りに依って変わるためである。

use crate::tail::tail_position_call;
use crate::{Block, Call, CoreFn, Rhs, StmtKind, Term, TermKind};
use eml_extern::CFunction;
use eml_lir::origins::Scope;
use eml_lir::{At, Atom, BlockId, FnIdx, Mark, Repr, ScopeId, Structs, VarId, VarInfo};

use crate::optimize::blocks::Renamer;

/// 大きさ (`size`) を数えるとき、1つの文か終端をいくつの要素と数えるか。4にしたのは、文と終端を合わせて10から40個持つ
/// 関数の99%で、その1つあたりの要素が3.5個以下だからである。ふつうの関数の大きさは文の数で決まり、幅の広い文を持つ
/// 関数の大きさだけが要素の数で決まる (docs/implementation/benchmarks.mdの「`INLINE_LIMIT`と`GROWTH_FACTOR`」)。
const STEP_SIZE: usize = 4;

/// 展開する関数の大きさの上限。文と終端なら40個分である。40にした理由はdocs/implementation/benchmarks.mdの
/// 「`INLINE_LIMIT`と`GROWTH_FACTOR`」にある。
pub(super) const INLINE_LIMIT: usize = 40 * STEP_SIZE;

/// 展開してよい本体のスコープの表の、最も深い展開の鎖の長さの予算。鎖がこの値より浅い本体だけを展開する。展開する
/// たびに本体の文と終端が届くスコープを呼ぶ側の表に継ぐので、呼び出しの鎖`f{i} x = f{i-1} x`を全部展開すると、
/// `f{i}`がi段の鎖を持ち、表の大きさの和が鎖の長さの2乗になるためである。予算があれば、1回の展開で継ぐスコープは
/// 本体の文と終端の数のこの値倍までになる。深さは本体の表だけで決まるので、名前が同じ関数のコードは変わらない
/// (docs/spec/core-ir.mdの「融合が止まること」)。
const MAX_INLINE_DEPTH: usize = 32;

/// `function`の本体のスコープの鎖が`MAX_INLINE_DEPTH`より浅いか。融合の展開と、handlerへの特殊化の節の展開が
/// 使う。
pub(in crate::optimize) fn shallow(function: &CoreFn) -> bool {
    eml_lir::origins::depth(&function.scopes) < MAX_INLINE_DEPTH
}

/// 書き換えた後の`function`を、ほかの関数に展開してよいか。大きさが上限以下で、スコープの鎖が予算より浅く
/// (`shallow`)、handle、`resume`、`clause`を持たない関数である。再帰しないことは呼ぶ側が確かめる。handleを
/// 持つ関数を展開しないのは、EPが節の関数がちょうど1つのhandleに属することを前提にするためである
/// (`crates/eml_core_ir/src/evidence/handlers.rs`の`entries`)。
pub(super) fn inlinable(function: &CoreFn) -> bool {
    size(function) <= INLINE_LIMIT
        && shallow(function)
        && !function
            .blocks
            .iter()
            .flat_map(|block| &block.stmts)
            .any(|stmt| {
                matches!(
                    &stmt.kind,
                    StmtKind::Let {
                        var: _,
                        rhs: Rhs::Call {
                            call: Call::Handle { .. } | Call::Resume { .. } | Call::Clause { .. },
                            mask: _,
                        },
                    }
                )
            })
}

/// 関数の大きさ。文の数の`STEP_SIZE`倍と、要素の数の大きい方である。ブロックの終端も1つの文と数える。文を
/// 持たないブロックが多い関数 (定数を返す枝の多い`match`) も、展開すれば終端の数だけコードが増えるためである。要素も
/// 数えるのは、n個のフィールドの`con`や`unpack`を1つの文とだけ数えると、それを持つ関数をn個の所で展開したコードが
/// nの2乗で育つためである。丸めないので、展開した関数の大きさは、元の大きさと本体の大きさの和を超えない
/// (docs/spec/core-ir.mdの「インライン化」)。
pub(super) fn size(function: &CoreFn) -> usize {
    let mut steps = 0;
    let mut elements = 0;
    for block in &function.blocks {
        steps += block.stmts.len() + 1;
        for stmt in &block.stmts {
            stmt.kind.for_each_atom(|_| elements += 1);
            elements += match &stmt.kind {
                StmtKind::Let {
                    var: _,
                    rhs: Rhs::Call { call: _, mask },
                } => mask.len(),
                StmtKind::Let { var: _, rhs: _ } => 0,
                StmtKind::Unpack {
                    value: _,
                    ctor: _,
                    fields,
                } => fields.vars().len(),
            };
        }
        block.term.kind.for_each_atom(|_| elements += 1);
        if let TermKind::Switch {
            scrutinee: _,
            layout: _,
            cases,
            default: _,
        } = &block.term.kind
        {
            elements += cases.iter().map(|case| case.fields.len()).sum::<usize>();
        }
    }
    (STEP_SIZE * steps).max(elements)
}

/// 展開する呼び出し。`index` はブロックの中の文の位置で、`tail` は本体の `return` をそのまま残すかである。
struct Site {
    index: usize,
    callee: FnIdx,
    tail: bool,
}

/// `function` の直接の呼び出しのうち、展開できるものを展開する。`functions` の呼び出し先は書き換えた後の
/// コードで、`chosen` は呼び出しの結果の変数と呼び出し先から、その呼び出しを展開してよいかを答える。`limit` は
/// 展開した後の関数の大きさの上限で、呼び出しをブロックの順、文の順に見て、呼び出し先の大きさが残りに収まる
/// 呼び出しだけを展開する。どれを展開するかは関数と呼び出し先のコードだけで決まる。何か展開したかを返す。
///
/// 展開する場所は、書き換える前の関数の文から先に決める。展開した本体の中の呼び出しは、呼び出し先を書き換えた
/// ときに決めてあるので、ここでは見ない。そのため、ブロックの新しい番号も先に決まり、新しいブロックの列を1回で
/// 組み立てられる。手間は、元の関数と展開した本体の大きさの和に比例する。
///
/// 呼び出しのあるブロックは、呼び出しの前の文に本体のエントリのブロックを続けたものになる。本体のほかのブロックは、その
/// 直後に元の順のまま入れる。本体の変数は新しい変数にし、引数は実引数で置き換える。呼び出しの後の文と終端は、呼び出しの
/// 結果の変数を引数にした新しいブロックに移し、本体の `return r` をそのブロックへの `jump` にする。末尾の位置の
/// 呼び出しで `stays_tail` が成り立てば、本体の `return` をそのまま残し、後ろの純粋な `let` (使われない) と
/// `return` は捨てる。元のブロックは元の順に並ぶので、辺はどれも番号の大きいブロックへ向かう
/// (docs/spec/lir.md の「構造の規則」の R2)。extern の呼び出しは位置 (`at`) を持ったまま写すので、実行時エラーの
/// 位置は変わらない。
pub(super) fn inline_calls(
    function: &mut CoreFn,
    functions: &[CoreFn],
    structs: &Structs,
    c_functions: &[CFunction],
    chosen: &dyn Fn(VarId, FnIdx) -> bool,
    limit: usize,
) -> bool {
    let mut room = limit.saturating_sub(size(function));
    let sites: Vec<Vec<Site>> = (0..function.blocks.len())
        .map(|block| {
            sites(
                function,
                BlockId(block as u32),
                functions,
                structs,
                c_functions,
                chosen,
                &mut room,
            )
        })
        .collect();
    if sites.iter().all(Vec::is_empty) {
        return false;
    }
    let mut starts = Vec::with_capacity(sites.len());
    let mut next = 0u32;
    for block in &sites {
        starts.push(next);
        next += 1;
        for site in block {
            next += functions[site.callee.0 as usize].blocks.len() as u32 - 1;
            next += u32::from(!site.tail);
        }
    }
    let original = |target: BlockId| BlockId(starts[target.0 as usize]);
    let old = std::mem::take(&mut function.blocks);
    let mut out: Vec<Block> = Vec::with_capacity(next as usize);
    for (block, sites) in old.into_iter().zip(&sites) {
        let Block {
            params,
            stmts,
            mut term,
        } = block;
        let mut stmts = stmts.into_iter();
        let mut consumed = 0;
        let mut current = Some(Block {
            params,
            stmts: Vec::new(),
            term: Term::new(At::unplaced(ScopeId::ROOT), TermKind::Return(Atom::Unit)),
        });
        for site in sites {
            let mut host = current
                .take()
                .expect("a tail site is the last site of its block");
            host.stmts
                .extend(stmts.by_ref().take(site.index - consumed));
            consumed = site.index + 1;
            let call = stmts.next().expect("a site is a statement of its block");
            let StmtKind::Let {
                var: result,
                rhs:
                    Rhs::Call {
                        call: Call::Direct(_, args),
                        mask: _,
                    },
            } = call.kind
            else {
                unreachable!("a site is a direct call");
            };
            let callee = &functions[site.callee.0 as usize];
            let first = out.len() as u32;
            let rest = BlockId(first + callee.blocks.len() as u32);
            let mut copied = copy_body(
                (&mut function.vars, &mut function.scopes),
                call.at,
                callee,
                &args,
                first,
                (!site.tail).then_some(rest),
            );
            let entry = copied.remove(0);
            host.stmts.extend(entry.stmts);
            host.term = entry.term;
            out.push(host);
            out.extend(copied);
            if !site.tail {
                current = Some(Block {
                    params: vec![result],
                    stmts: Vec::new(),
                    term: Term::new(At::unplaced(ScopeId::ROOT), TermKind::Return(Atom::Unit)),
                });
            }
        }
        if let Some(mut last) = current {
            last.stmts.extend(stmts);
            term.kind
                .for_each_successor_mut(|target| *target = original(*target));
            last.term = term;
            out.push(last);
        }
    }
    debug_assert_eq!(out.len(), next as usize);
    function.blocks = out;
    true
}

/// `block` の中で展開する呼び出し。
fn sites(
    function: &CoreFn,
    block: BlockId,
    functions: &[CoreFn],
    structs: &Structs,
    c_functions: &[CFunction],
    chosen: &dyn Fn(VarId, FnIdx) -> bool,
    room: &mut usize,
) -> Vec<Site> {
    let stmts = &function.block(block).stmts;
    (0..stmts.len())
        .filter_map(|index| {
            let StmtKind::Let {
                var,
                rhs:
                    Rhs::Call {
                        call: Call::Direct(target, args),
                        mask,
                    },
            } = &stmts[index].kind
            else {
                return None;
            };
            // `mask` は呼び出し先の本体のエフェクトに掛かるので、展開すると掛ける所がなくなる
            if !mask.is_empty() || !chosen(*var, *target) {
                return None;
            }
            let callee = &functions[target.0 as usize];
            let at = (block, index);
            let grown = size(callee);
            if grown > *room || !fits(function, at, callee, args, structs, c_functions) {
                return None;
            }
            *room -= grown;
            Some(Site {
                index,
                callee: *target,
                tail: stays_tail(function, at, callee, args, structs, c_functions),
            })
        })
        .collect()
}

/// 呼び出しの場所で、展開した本体が Repr と印の検査を通るか。
///
/// - yield しうる本体は yield しうる関数にだけ展開する。`yields` の付け直しは、印の立っていない関数を yield しない
///   ものとして扱うためである (`crate::optimize::yields::recompute_yields`)
/// - 引数を置き換えるので、変数の実引数は引数と同じ Repr と印を持たなければならない。印を下げて置き換えると、本体が
///   その引数を `lin` の受け手に渡す所で `unr` と `lin` が出会う (docs/spec/lir.md の「Kind の印の検査」の V2)。
///   定数は、引数の Repr の値になれればよい
/// - 本体の `return` の値は、呼び出しの結果の変数へ渡す `jump` の実引数になる。末尾の位置の呼び出しなら、呼ぶ側の
///   `return` の値にしてもよい。どちらかの受け手と互換でなければ展開しない
fn fits(
    function: &CoreFn,
    at: (BlockId, usize),
    callee: &CoreFn,
    args: &[Atom],
    structs: &Structs,
    c_functions: &[CFunction],
) -> bool {
    if callee.yields && !function.yields {
        return false;
    }
    let params_fit = callee.params().iter().zip(args).all(|(&param, &arg)| {
        let info = &callee.vars[param.0 as usize];
        match arg {
            Atom::Var(var) => function.repr(var) == info.repr && function.mark(var) == info.mark,
            constant => constant.fits(&callee.vars, info.repr),
        }
    });
    if !params_fit {
        return false;
    }
    let StmtKind::Let { var: result, .. } = function.block(at.0).stmts[at.1].kind else {
        unreachable!("a call binds its result");
    };
    returns_pass(
        function,
        callee,
        args,
        (function.repr(result), function.mark(result)),
        structs,
        c_functions,
    ) || stays_tail(function, at, callee, args, structs, c_functions)
}

/// 末尾の位置の呼び出しで、本体の `return` をそのまま呼ぶ側の `return` にしてよいか。
fn stays_tail(
    function: &CoreFn,
    (block, index): (BlockId, usize),
    callee: &CoreFn,
    args: &[Atom],
    structs: &Structs,
    c_functions: &[CFunction],
) -> bool {
    tail_position_call(function.block(block), c_functions).is_some_and(|(at, _)| at == index)
        && returns_pass(
            function,
            callee,
            args,
            (function.ret, function.ret_mark),
            structs,
            c_functions,
        )
}

/// 本体のどの `return` の値も、Repr が `repr`、印が `mark` の受け手に渡せるか (R7 と V2)。戻らない呼び出しの束縛は、
/// verifier と同じくどの受け手にも渡せる (docs/spec/lir.md の「Kind の印の検査」)。構造体は verifier と同じく
/// `Structs::compatible` で比べる。
fn returns_pass(
    function: &CoreFn,
    callee: &CoreFn,
    args: &[Atom],
    (repr, mark): (Repr, Mark),
    structs: &Structs,
    c_functions: &[CFunction],
) -> bool {
    let params = callee.params();
    let never = never_bound(callee, c_functions);
    callee.blocks.iter().all(|block| {
        let TermKind::Return(returned) = block.term.kind else {
            return true;
        };
        match returned {
            Atom::Var(var) if never.contains(&var) => true,
            Atom::Var(var) => match params.iter().position(|&param| param == var) {
                Some(position) => match args[position] {
                    Atom::Var(arg) => {
                        structs.compatible(function.repr(arg), repr)
                            && Mark::passes_to(function.mark(arg), mark)
                    }
                    constant => constant.fits_compatible(&function.vars, structs, repr),
                },
                None => {
                    structs.compatible(callee.repr(var), repr)
                        && Mark::passes_to(callee.mark(var), mark)
                }
            },
            constant => constant.fits_compatible(&callee.vars, structs, repr),
        }
    })
}

/// 戻らない呼び出し (`never` の操作の `perform` と、戻らない extern) が束縛する変数。
fn never_bound(function: &CoreFn, c_functions: &[CFunction]) -> Vec<VarId> {
    function
        .blocks
        .iter()
        .flat_map(|block| &block.stmts)
        .filter_map(|stmt| match &stmt.kind {
            StmtKind::Let {
                var,
                rhs:
                    Rhs::Call {
                        call:
                            Call::Perform {
                                resumable: false, ..
                            },
                        mask: _,
                    },
            } => Some(*var),
            StmtKind::Let {
                var,
                rhs: Rhs::Extern { ext, .. },
            } if ext.row(c_functions).ret == eml_extern::OpRet::Never => Some(*var),
            _ => None,
        })
        .collect()
}

/// `callee` の本体を、`vars` に新しい変数を足して写す。写したブロックは `first` から順に番号を振る。エントリのブロックは
/// 呼ぶ側のブロックにつながり、引数を持たない。`rest` があれば本体の `return r` を `jump rest(r)` にし、なければ
/// `return` のまま残す。`callee`のスコープの表は、呼び出しの出どころ`at`の下に`scopes`へ継ぐ。`jump`にした`return`も、
/// 写したほかの終端と同じく自分の出どころを保つ (docs/spec/core-ir.mdの「インライン化」)。
fn copy_body(
    (vars, scopes): (&mut Vec<VarInfo>, &mut Vec<Scope>),
    at: At,
    callee: &CoreFn,
    args: &[Atom],
    first: u32,
    rest: Option<BlockId>,
) -> Vec<Block> {
    let mut copy = Renamer::new(vars, scopes, at, callee);
    for (&param, &arg) in callee.params().iter().zip(args) {
        copy.substitute(param, arg);
    }
    callee
        .blocks
        .iter()
        .enumerate()
        .map(|(position, block)| {
            let params = copy.params(position, block);
            let stmts = block.stmts.iter().map(|stmt| copy.stmt(stmt)).collect();
            let term = match (&block.term.kind, rest) {
                (&TermKind::Return(returned), Some(rest)) => Term::new(
                    copy.at(block.term.at),
                    TermKind::Jump {
                        target: rest,
                        args: vec![copy.atom(returned)],
                    },
                ),
                _ => copy.term(&block.term, |id| BlockId(first + id.0)),
            };
            Block {
                params,
                stmts,
                term,
            }
        })
        .collect()
}
