//! `yields` の関数を yield の地点で分ける (docs/spec/core-ir.md の
//! 「yield の地点」「継続の関数」)。元の関数は速い道をそのまま続け、地点ごとに yield の確認と遅い道を足す。遅い道は
//! 地点の後の続きを継続の関数 `f$kN` のクロージャにして κ に足す。`f$kN` の本体は地点の直後からの区間の写しで、
//! 次の地点では `f$kq` を呼び、合流のブロック J への `jump` では合流のブロックの関数 `f$jJ` を呼んで止まる。

use std::collections::BTreeSet;
use std::mem;
use std::ops::Range;

use rustc_hash::{FxHashMap, FxHashSet};

use crate::liveness::{join_live, live_before_term, live_in, step_back};
use crate::tail::tail_position_call;
use crate::{Block, Call, CoreFn, Program, Rhs, Stmt, StmtKind, Term, TermKind};
use eml_lir::{At, Atom, BlockId, FnIdx, Mark, MaskRef, Prim, Repr, VarId, VarInfo, operation};

use super::{Helpers, captured_mark, direct, dummy, reserve, yield_switch};

/// 変換の後の関数で、yield の地点の扱いを変える所。handle と `mask` の変換が作る。位置はブロックと文の添字である。
#[derive(Default)]
pub(crate) struct Annotations {
    /// handle の本体の `apply`。yield したかは `prompt$` が見る。
    pub(crate) not_yield_points: FxHashSet<(BlockId, usize)>,
    /// 直後に `evv_set(w0)` が続く `mask` の呼び出しと、その `mask` の項目。遅い道は κ を `mask$` で包み、続きは
    /// `evv_set(w0)` の後から始まる (docs/spec/core-ir.md の「`mask` の包み」)。
    pub(crate) masked: FxHashMap<(BlockId, usize), MaskRef>,
    /// `mask` の呼び出し。呼ぶ相手が `yields` でなくても地点にする。
    pub(crate) forced: FxHashSet<(BlockId, usize)>,
}

/// yield の地点 `let x = <呼び出し>`。
struct Point {
    block: BlockId,
    /// 呼び出しの文の添字。
    call: usize,
    /// 続きの最初の文の添字。`mask` の地点では `evv_set(w0)` の後である。
    resume: usize,
    /// 呼び出しの結果 x。
    result: VarId,
    /// 続きの始めで生きている変数から x を除いたもの。番号の順に並ぶ。
    live: Vec<VarId>,
    mask: Option<MaskRef>,
}

pub(crate) fn split(
    program: &mut Program,
    function: FnIdx,
    annotations: &Annotations,
    helpers: &mut Helpers,
) {
    // yield の地点のない関数は多いので、地点を見つけてから写す
    let original = program.function(function);
    let live_in = live_in(original);
    let points = yield_points(program, original, &live_in, annotations);
    if points.is_empty() {
        return;
    }
    let source = original.clone();
    let continuations = (0..points.len())
        .map(|n| {
            let name = format!("{}$k{n}", source.name);
            reserve(program, &name, source.scopes.clone())
        })
        .collect();
    // 地点はブロックの順に並ぶので、ブロックごとの範囲は二分探索で決まる
    let by_block = (0..source.blocks.len() as u32)
        .map(|block| {
            points.partition_point(|point| point.block.0 < block)
                ..points.partition_point(|point| point.block.0 <= block)
        })
        .collect();
    let mut splitter = Splitter {
        source: &source,
        live_in,
        points,
        by_block,
        continuations,
        joins: FxHashMap::default(),
        pending: Vec::new(),
    };

    let segments: Vec<Segment> = (0..source.blocks.len())
        .map(|block| {
            let block = BlockId(block as u32);
            Segment {
                block,
                start: 0,
                points: splitter.points_of(block),
            }
        })
        .collect();
    let whole = splitter.build(
        program,
        helpers,
        &segments,
        source.params().to_vec(),
        Mode::Whole,
    );
    let rewritten = &mut program.functions[function.0 as usize];
    (rewritten.vars, rewritten.blocks) = whole.whole();

    for index in 0..splitter.points.len() {
        let point = &splitter.points[index];
        let mut params = point.live.clone();
        params.push(point.result);
        let segments = splitter.interval(point.block, point.resume);
        let body = splitter.build(program, helpers, &segments, params, Mode::Interval);
        let idx = splitter.continuations[index];
        program.functions[idx.0 as usize] = splitter.continuation(idx, program, body, true);
    }
    while let Some(join) = splitter.pending.pop() {
        let mut params = splitter.join_live(join);
        params.extend_from_slice(&source.block(join).params);
        let segments = splitter.interval(join, 0);
        let body = splitter.build(program, helpers, &segments, params, Mode::Interval);
        let idx = splitter.joins[&join];
        program.functions[idx.0 as usize] = splitter.continuation(idx, program, body, false);
    }
}

/// ブロックと文の順に、yield の地点を集める (docs/spec/core-ir.md の
/// 「yield の地点」)。末尾の位置の呼び出しは地点にしない。呼ばれた側の yield は、そのまま呼び出し元へ返るためである。
fn yield_points(
    program: &Program,
    function: &CoreFn,
    live_in: &[Vec<VarId>],
    annotations: &Annotations,
) -> Vec<Point> {
    let mut points = Vec::new();
    for (index, block) in function.blocks.iter().enumerate() {
        let id = BlockId(index as u32);
        let tail = tail_position_call(block, &program.c_functions).map(|(at, _)| at);
        let first = points.len();
        for (at, stmt) in block.stmts.iter().enumerate() {
            // `IO` の extern と `never` の操作の節の呼び出しは、中断しても継続を作らずに巻き戻すので、地点にしない
            // (docs/spec/core-ir.md の「IO の extern」「`perform` と節の3つの形」)
            let StmtKind::Let {
                var,
                rhs: Rhs::Call { call, mask: _ },
            } = &stmt.kind
            else {
                continue;
            };
            let yields = match call {
                Call::Direct(target, _) => program.function(*target).yields,
                Call::Apply {
                    callee: _,
                    args: _,
                    yields,
                    prompt: _,
                } => *yields,
                Call::Clause { effect, op, .. } => {
                    operation(&program.effects, *effect, *op).resumable
                }
                // 子の`evv`は空で子の外の操作を起こさず、`Panic`の中断はyieldでなく、親では継続も作らないので、`par`も地点にしない
                // (docs/spec/core-ir.md の「Core IR の命令」)
                Call::Par { .. } => false,
                Call::Handle { .. } | Call::Perform { .. } | Call::Resume { .. } => false,
            };
            if tail == Some(at) || annotations.not_yield_points.contains(&(id, at)) {
                continue;
            }
            if !yields && !annotations.forced.contains(&(id, at)) {
                continue;
            }
            let mask = annotations.masked.get(&(id, at)).copied();
            debug_assert!(
                mask.is_none()
                    || matches!(
                        block.stmts.get(at + 1).map(|stmt| &stmt.kind),
                        Some(StmtKind::Let {
                            var: _,
                            rhs: Rhs::Prim(Prim::EvvSet, _),
                        })
                    ),
                "a masked call is followed by `evv_set(w0)`"
            );
            points.push(Point {
                block: id,
                call: at,
                resume: at + 1 + usize::from(mask.is_some()),
                result: *var,
                live: Vec::new(),
                mask,
            });
        }
        fill_live(function, block, live_in, &mut points[first..]);
    }
    points
}

/// 1つのブロックの地点ごとに、続きの始めで生きている変数を決める。ブロックを後ろから1回だけたどる。地点ごとに
/// ブロックの末尾からたどると、yield する呼び出しが並ぶブロックでは文の数の2乗の手間になるためである。
fn fill_live(function: &CoreFn, block: &Block, live_in: &[Vec<VarId>], points: &mut [Point]) {
    let mut live = live_before_term(function, block, live_in);
    let mut end = block.stmts.len();
    for point in points.iter_mut().rev() {
        for stmt in block.stmts[point.resume..end].iter().rev() {
            step_back(stmt, &mut live);
        }
        end = point.resume;
        point.live = live
            .iter()
            .copied()
            .filter(|&var| var != point.result)
            .collect();
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// 元の関数。地点の後も速い道をそのまま続け、`jump` を残す。
    Whole,
    /// 継続の関数と合流のブロックの関数。最初の地点で `f$kq` を呼んで止まり、`jump bJ` は `f$jJ` を呼ぶ。
    Interval,
}

/// 写す元のブロックの、`start` 番目の文からの部分。`points` は、そこで扱う地点の添字である。
struct Segment {
    block: BlockId,
    start: usize,
    points: Range<usize>,
}

struct Splitter<'a> {
    source: &'a CoreFn,
    live_in: Vec<Vec<VarId>>,
    points: Vec<Point>,
    /// ブロックごとの地点の添字の範囲。
    by_block: Vec<Range<usize>>,
    /// 地点ごとの `f$kN`。
    continuations: Vec<FnIdx>,
    /// 区間から届いた合流のブロックの `f$jJ`。
    joins: FxHashMap<BlockId, FnIdx>,
    /// 番号を取ったが、中身をまだ作っていない `f$jJ` の合流のブロック。
    pending: Vec<BlockId>,
}

impl<'a> Splitter<'a> {
    fn points_of(&self, block: BlockId) -> Range<usize> {
        self.by_block[block.0 as usize].clone()
    }

    /// `block` の `start` 番目の文から、辺をたどって写す部分。最初の地点で止まり、`jump` の先 (合流のブロック) へは
    /// 進まない。`switch` の行き先は入る辺が1本なので、ほかの区間と写し合わない。辺はすべて番号の大きいブロックへ
    /// 向かうので、元の番号の順に並べれば前向きの辺だけが残る。
    fn interval(&self, block: BlockId, start: usize) -> Vec<Segment> {
        let first = self.segment(block, start);
        let mut seen = BTreeSet::new();
        let mut stack = Vec::new();
        let follow = |segment: &Segment, stack: &mut Vec<BlockId>| {
            if segment.points.is_empty()
                && let TermKind::Switch { .. } = &self.source.block(segment.block).term.kind
            {
                stack.extend(self.source.block(segment.block).term.kind.successors());
            }
        };
        follow(&first, &mut stack);
        let mut segments = vec![first];
        while let Some(target) = stack.pop() {
            if seen.insert(target) {
                follow(&self.segment(target, 0), &mut stack);
            }
        }
        segments.extend(seen.into_iter().map(|target| self.segment(target, 0)));
        segments
    }

    /// 区間の中の部分は、`start` 以降の最初の地点だけを扱う。
    fn segment(&self, block: BlockId, start: usize) -> Segment {
        let range = self.points_of(block);
        let first =
            range.start + self.points[range.clone()].partition_point(|point| point.call < start);
        Segment {
            block,
            start,
            points: first..(first + 1).min(range.end),
        }
    }

    /// 合流のブロック J のエントリで生きている変数から、J の引数を除いたもの。番号の順に並ぶ。
    fn join_live(&self, join: BlockId) -> Vec<VarId> {
        join_live(self.source, &self.live_in, join, None).collect()
    }

    fn join(&mut self, program: &mut Program, block: BlockId) -> FnIdx {
        if let Some(&join) = self.joins.get(&block) {
            return join;
        }
        let name = format!("{}$j{}", self.source.name, block.0);
        let join = reserve(program, &name, self.source.scopes.clone());
        self.joins.insert(block, join);
        self.pending.push(block);
        join
    }

    /// 継続の関数 `f$kN` は κ に合成する値として生まれるので内部の関数にし、直接呼ばれるだけの合流のブロックの関数
    /// `f$jJ` は内部の関数にしない (`internal`)。`f$kN` は捕獲 (生きている変数) より後ろの再開の値と結果を一様にする。
    /// `f$jJ` は継続のコードからだけ末尾で呼ばれるので、結果だけを一様にし、そこで末尾呼び出しを保つ
    /// (docs/spec/lir.mdの「関数のABI」、docs/spec/core-ir.mdの「継続の関数」)。どちらも元の関数のスコープの表を
    /// 受け、本体が届くスコープだけに詰める(docs/spec/lir.mdの「出どころ」)。
    fn continuation(&self, idx: FnIdx, program: &Program, body: Out, internal: bool) -> CoreFn {
        let (vars, blocks) = body.compact();
        let mut function = CoreFn {
            name: program.function(idx).name.clone(),
            internal,
            split: None,
            yields: true,
            clause: None,
            vars,
            ret: self.source.ret,
            ret_mark: self.source.ret_mark,
            blocks,
            scopes: self.source.scopes.clone(),
        };
        function.compact_scopes();
        let captured = function.params().len() - usize::from(internal);
        function.split = Some(captured as u32);
        function
    }

    /// 部分を並べた順に関数の本体を作る。写した文は元の関数の変数の番号をそのまま使い、新しい変数はその後ろの番号に
    /// する。ブロックの番号は、部分ごとの数 (地点ごとに確認の後の遅い道と速い道の2つが増える) から先に決める。
    fn build(
        &mut self,
        program: &mut Program,
        helpers: &mut Helpers,
        segments: &[Segment],
        params: Vec<VarId>,
        mode: Mode,
    ) -> Out<'a> {
        let mut starts = FxHashMap::default();
        let mut next = 0;
        for segment in segments {
            starts.insert(segment.block, BlockId(next));
            next += 1 + 2 * segment.points.len() as u32;
        }
        let mut out = Out {
            mode,
            starts,
            source: &self.source.vars,
            added: Vec::new(),
            blocks: Vec::with_capacity(next as usize),
        };
        let mut params = Some(params);
        for segment in segments {
            let params = params
                .take()
                .unwrap_or_else(|| self.source.block(segment.block).params.clone());
            self.emit(program, helpers, &mut out, segment, params);
        }
        debug_assert_eq!(out.blocks.len(), next as usize);
        out
    }

    fn emit(
        &mut self,
        program: &mut Program,
        helpers: &mut Helpers,
        out: &mut Out<'a>,
        segment: &Segment,
        mut params: Vec<VarId>,
    ) {
        let source = self.source;
        let block = source.block(segment.block);
        let ret = source.ret;
        let ret_mark = source.ret_mark;
        let mut stmts = Vec::new();
        let mut next = segment.start;
        for index in segment.points.clone() {
            let point = &self.points[index];
            let continuation = self.continuations[index];
            // yieldの確認、遅い道、続きの呼び出しは、地点の呼び出しの出どころを持つ (docs/spec/core-ir.mdの「yield の地点」)
            let at = block.stmts[point.call].at;
            stmts.extend_from_slice(&block.stmts[next..=point.call]);
            let yielding = out.prim(&mut stmts, at, "y", Prim::Yielding, Vec::new());
            let here = out.blocks.len() as u32;
            out.blocks.push(Block {
                params: mem::take(&mut params),
                stmts: mem::take(&mut stmts),
                term: Term::new(
                    at,
                    yield_switch(yielding, BlockId(here + 2), BlockId(here + 1)),
                ),
            });
            let slow = slow_path(program, helpers, out, point, at, continuation, ret);
            out.blocks.push(slow);
            next = point.call + 1;
            if out.mode == Mode::Interval {
                // 続きは `f$kq` が写すので、ここでは呼ぶだけにする。縮約が末尾呼び出しにするのでフレームは積まない
                stmts.extend_from_slice(&block.stmts[next..point.resume]);
                let mut args: Vec<Atom> = point.live.iter().copied().map(Atom::Var).collect();
                args.push(Atom::Var(point.result));
                let r = out.bind(
                    &mut stmts,
                    at,
                    "r",
                    ret,
                    ret_mark,
                    direct(continuation, args),
                );
                out.blocks.push(Block {
                    params: Vec::new(),
                    stmts,
                    term: Term::new(at, TermKind::Return(Atom::Var(r))),
                });
                return;
            }
        }
        stmts.extend_from_slice(&block.stmts[next..]);
        let term = match &block.term.kind {
            TermKind::Jump { target, args } if out.mode == Mode::Interval => {
                let join = self.join(program, *target);
                let mut call_args: Vec<Atom> =
                    self.join_live(*target).into_iter().map(Atom::Var).collect();
                call_args.extend_from_slice(args);
                // `jump`に代わる呼び出しと`return`は、`jump`の出どころを持つ
                let at = block.term.at;
                let r = out.bind(&mut stmts, at, "r", ret, ret_mark, direct(join, call_args));
                Term::new(at, TermKind::Return(Atom::Var(r)))
            }
            _ => {
                let mut term = block.term.clone();
                term.kind
                    .for_each_successor_mut(|target| *target = out.starts[target]);
                term
            }
        };
        out.blocks.push(Block {
            params,
            stmts,
            term,
        });
    }
}

/// 作っている関数の本体。
struct Out<'a> {
    mode: Mode,
    /// 写す元のブロックごとの、最初の部分の新しい番号。
    starts: FxHashMap<BlockId, BlockId>,
    /// 元の関数の変数の表。関数ごとに写さず、番号の前の部分として読む。
    source: &'a [VarInfo],
    /// 新しく足した変数。番号は `source` の後ろに続く。
    added: Vec<VarInfo>,
    blocks: Vec<Block>,
}

impl Out<'_> {
    fn info(&self, var: VarId) -> &VarInfo {
        let index = var.0 as usize;
        self.source
            .get(index)
            .unwrap_or_else(|| &self.added[index - self.source.len()])
    }

    /// 元の関数の本体。変数の番号は元のままで、足した変数を表の末尾に置く。
    fn whole(self) -> (Vec<VarInfo>, Vec<Block>) {
        let mut vars = self.source.to_vec();
        vars.extend(self.added);
        (vars, self.blocks)
    }

    /// 継続の関数と合流のブロックの関数の本体。変数の表を本体が使う変数だけにし、番号の順を保って詰める。元の関数の
    /// 表を丸ごと写すと、地点の数だけ表が増え、写すコードを元の2倍ほどに収める見積もりが崩れるためである
    /// (docs/spec/core-ir.md の「継続の関数」)。
    fn compact(mut self) -> (Vec<VarInfo>, Vec<Block>) {
        let mut used = Vec::new();
        for block in &mut self.blocks {
            block.for_each_var_mut(|var| used.push(*var));
        }
        used.sort_unstable();
        used.dedup();
        for block in &mut self.blocks {
            block.for_each_var_mut(|var| {
                *var = VarId(used.binary_search(var).expect("a used variable") as u32);
            });
        }
        let vars = used.iter().map(|&var| self.info(var).clone()).collect();
        (vars, self.blocks)
    }

    fn bind(
        &mut self,
        stmts: &mut Vec<Stmt>,
        at: At,
        name: &str,
        repr: Repr,
        mark: Mark,
        rhs: Rhs,
    ) -> VarId {
        let var = VarId((self.source.len() + self.added.len()) as u32);
        self.added.push(VarInfo::new(name, repr, mark));
        stmts.push(Stmt::new(at, StmtKind::Let { var, rhs }));
        var
    }

    /// 結果のReprと印は基本操作の表の行のものである。
    fn prim(
        &mut self,
        stmts: &mut Vec<Stmt>,
        at: At,
        name: &str,
        prim: Prim,
        args: Vec<Atom>,
    ) -> VarId {
        let row = prim.row();
        self.bind(
            stmts,
            at,
            name,
            row.ret,
            row.ret_mark,
            Rhs::Prim(prim, args),
        )
    }

    /// 印は捕まえた値の印の結びである。
    fn closure(
        &mut self,
        stmts: &mut Vec<Stmt>,
        at: At,
        name: &str,
        target: FnIdx,
        captures: Vec<Atom>,
    ) -> VarId {
        let mark = captured_mark(|var| self.info(var).mark, &captures);
        self.bind(
            stmts,
            at,
            name,
            Repr::TObj,
            mark,
            Rhs::MakeClosure(target, captures),
        )
    }
}

/// 遅い道。取り出した κ に続きのクロージャを `compose$` で足して戻し、ダミーを返す。`mask` の地点では、先に κ を
/// `mask$` で包む。内側のフレームの再開のときに `mask$` が `evv` を整えるためである。地点の結果はここではダミーで、
/// `unr` でない RC の結果は先頭で drop する。V1 が `unr` でない変数への Perceus の `decref` を拒むためである
/// (docs/spec/core-ir.md の「EP の明示の `drop`」)。`unr` でない RC の葉を持つ構造体の結果も drop する
/// (docs/spec/lir.md の「構造体の形」)。
fn slow_path(
    program: &mut Program,
    helpers: &mut Helpers,
    out: &mut Out,
    point: &Point,
    at: At,
    continuation: FnIdx,
    ret: Repr,
) -> Block {
    let mut stmts = Vec::new();
    let result = out.info(point.result);
    if program.structs.rc_target(result.repr) && result.mark != Mark::Unr {
        out.bind(
            &mut stmts,
            at,
            "u",
            Repr::Unit,
            Mark::Unr,
            Rhs::Drop(Atom::Var(point.result)),
        );
    }
    let mut k = out.prim(&mut stmts, at, "k", Prim::YieldContTake, Vec::new());
    if let Some(mask) = point.mask {
        let helper = helpers.mask(program);
        let captures = vec![Atom::Mask(mask), Atom::Var(k)];
        k = out.closure(&mut stmts, at, "k", helper, captures);
    }
    // `closure` は引数を1つ以上とるので、捕まえる変数がなければ関数の値にする
    let rest = if point.live.is_empty() {
        Atom::Fn(continuation)
    } else {
        let captured = point.live.iter().copied().map(Atom::Var).collect();
        Atom::Var(out.closure(&mut stmts, at, "c", continuation, captured))
    };
    let compose = helpers.compose(program);
    let composed = out.closure(&mut stmts, at, "k", compose, vec![Atom::Var(k), rest]);
    out.prim(
        &mut stmts,
        at,
        "u",
        Prim::YieldContSet,
        vec![Atom::Var(composed)],
    );
    let value = dummy(ret, |info, rhs| {
        out.bind(&mut stmts, at, &info.name, info.repr, info.mark, rhs)
    });
    Block {
        params: Vec::new(),
        stmts,
        term: Term::new(at, TermKind::Return(value)),
    }
}
