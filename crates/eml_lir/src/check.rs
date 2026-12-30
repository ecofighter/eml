//! Core IR の verifier と LIR の verifier が共有する部品 (docs/spec/lir.md の「verifier」)。ブロックの列の形
//! (R1〜R4) と支配木、定義と範囲 (R5、R6)、R7とR8の検査、印の検査 (V2と、作る所と分解する所の検査)、基本操作と`clause`の
//! 検査を、2つの IR が共有する型の上で書く。IR ごとに違うもの (ブロックの終端、関数の型) は、呼ぶ側が形を写して
//! 渡す。命令の列をたどる部分と所有の検査は、IR ごとの verifier が持つ。

use std::mem::discriminant;

use eml_extern::{CFunction, Extern, ExternRef, FunctionRow};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::syntax::{REPRS, layout_text, mask_text, operation_text, prim_text, repr_text};
use crate::{
    Atom, BlockId, Case, CasePattern, Ctor, EffectInfo, Fields, FnIdx, Layout, LayoutCtor,
    LayoutId, Mark, MaskItem, MaskRef, Masks, OpRet, Prim, Repr, StructId, StructShape, Structs,
    VarId, VarInfo, VerifyError,
};

/// 束縛するものが変数に与えるRepr。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Gives {
    /// 文字列の定数は`obj`を与える。
    Const,
    /// 関数の`closure`は`tobj`を与える。
    Closure(FnIdx),
    /// `drop`は`unit`を与える。
    Drop,
    /// 基本操作は行の結果を、`evidence`は`ev`を与える。値のReprは、それぞれの検査が境界の段で比べる。
    Context(Repr),
    /// 与えるReprが表、オペランド、段で変わり、それぞれの検査が比べる。文脈のReprは与えない。
    Own,
}

/// 一様な位置の始まりは、関数の引数の数を超えない (docs/spec/lir.md の「関数の ABI」)。
pub fn split(split: Option<u32>, params: usize) -> Result<(), String> {
    match split {
        Some(at) if at as usize > params => Err(format!(
            "uniform from {at} is past the end of the {params} parameters"
        )),
        _ => Ok(()),
    }
}

/// `clause`の印の関数は、捕獲の後にevidenceと操作の引数を受け、操作の結果を返す。evidenceは`cev`である。
/// 境界の段では、捕獲が`tobj`、残りの引数と`ret`が操作の表のRepr (`never`の操作の`ret`は`obj`) と互換であることも
/// 確かめる (docs/spec/lir.md の「box の挿入」と「verifier」)。印も同じ段で、evidence が `unr`、残りの引数と戻り値が
/// 操作の表の印と互換であることを確かめる。捕獲の印は、`closure` を作る所で比べる
/// (docs/spec/lir.md の「Kind の印の検査」)。
pub fn clause_function<'v>(
    effects: &[EffectInfo],
    name: &str,
    clause: Option<(u32, u32)>,
    params: impl ExactSizeIterator<Item = (VarId, &'v VarInfo)>,
    ret: Repr,
    ret_mark: Mark,
    boundaries: bool,
) -> Result<(), String> {
    let Some((effect, op)) = clause else {
        return Ok(());
    };
    let clause = operation_text(effects, effect, op);
    let Some(info) = effects.get(effect as usize) else {
        return Err(format!(
            "`{name}` is a clause of effect {effect}, which is not in the effect table"
        ));
    };
    let Some(operation) = info.operations.get(op as usize) else {
        return Err(format!(
            "`{name}` is a clause of operation {op} of `{}`, which has {} operations",
            info.name,
            info.operations.len()
        ));
    };
    let count = params.len();
    let Some(captures) = count.checked_sub(1 + operation.params.len()) else {
        return Err(format!(
            "`{name}` is a clause of `{clause}`, so it takes the evidence and {} arguments after its captures, but it has {count} parameters",
            operation.params.len(),
        ));
    };
    let params: Vec<(VarId, &VarInfo)> = params.collect();
    // evidenceの引数はEPから後は役を持つので、どの段でも確かめる。`cev`である (docs/spec/lir.mdの「エントリの関数の印」)
    let evidence = params[captures].1.repr;
    if evidence != Repr::Cev {
        return Err(format!(
            "`{name}` is a clause of `{clause}`, but its parameter {captures} is {}",
            evidence.name()
        ));
    }
    if !boundaries {
        return Ok(());
    }
    let expected = std::iter::repeat_n(Repr::TObj, captures)
        .chain([evidence])
        .chain(operation.params.iter().copied());
    for (index, ((_, param), expected)) in params.iter().zip(expected).enumerate() {
        if !param.repr.compatible(expected) {
            return Err(format!(
                "`{name}` is a clause of `{clause}`, but its parameter {index} is {}",
                param.repr.name()
            ));
        }
    }
    let expected_ret = match operation.ret {
        OpRet::Repr(repr) => repr,
        // `never` の節のエントリはダミーの物体を返す
        OpRet::Never => Repr::Obj,
    };
    if !ret.compatible(expected_ret) {
        return Err(format!(
            "`{name}` is a clause of `{clause}`, but it returns {}",
            ret.name()
        ));
    }
    let expected = std::iter::once(Mark::Unr).chain(operation.param_marks.iter().copied());
    for (index, (&(var, param), expected)) in params[captures..].iter().zip(expected).enumerate() {
        if !Mark::passes_to(expected, param.mark) {
            // evidence の引数 (index 0) の受け手の印は `unr` なので、送り手の `unr` はいつも渡せてここに来ない
            return Err(format!(
                "parameter {} of `{name}`, a clause of `{clause}`, is `{}.{}` ({}), but the operation takes {}",
                captures + index,
                param.name,
                var.0,
                param.mark.name(),
                expected.name()
            ));
        }
    }
    if !Mark::passes_to(ret_mark, operation.ret_mark) {
        return Err(format!(
            "`{name}`, a clause of `{clause}`, returns {}, but the operation returns {}",
            ret_mark.name(),
            operation.ret_mark.name()
        ));
    }
    Ok(())
}

/// 配置のフィールド、構造体の葉、操作の引数と結果、Cの関数の行、関数の結果はどれも文脈のReprを持たず、ランタイムが入る
/// 関数は文脈のReprを受けない。文脈のReprの値は基本操作だけが作って使い、値の中に置かれず、操作やexternのABI
/// を越えないためである (docs/spec/lir.mdの「verifier」)。`functions`は、関数ごとの名前、引数のRepr、結果のRepr、ランタ
/// イムがその関数に入るか (プログラムのエントリと`RuntimeEntry::ALL`の関数) を与える。静的なexternの行は、`eml_extern`
/// のテストがこの規則に結び付ける。
pub fn no_context_reprs<'f>(
    layouts: &[Layout],
    structs: &Structs,
    effects: &[EffectInfo],
    c_functions: &[CFunction],
    functions: impl Iterator<Item = (&'f str, Vec<Repr>, Vec<Repr>, bool)>,
) -> Result<(), VerifyError> {
    let refuse = |function: &str, message: String| VerifyError {
        function: function.to_string(),
        message,
    };
    for layout in layouts {
        let fields = layout.constructors.iter().flat_map(|ctor| &ctor.fields);
        if let Some(repr) = fields.copied().find(|repr| repr.is_context()) {
            return Err(refuse(
                &layout.name,
                format!(
                    "the layout `{}` has a field of {}",
                    layout.name,
                    repr.name()
                ),
            ));
        }
    }
    for (id, shape) in structs.shapes().iter().enumerate() {
        let leaves = structs.leaves(StructId(id as u32));
        if let Some(&(repr, _)) = leaves.iter().find(|(repr, _)| repr.is_context()) {
            // `read`は構造体の形の配置を`#N`でも受けるので、表の外の番号もその綴りで書く
            // (docs/spec/lir.mdの「読み戻し」)
            let name = &layout_text(layouts, shape.layout);
            return Err(refuse(
                name,
                format!("the struct shape of `{name}` has a leaf of {}", repr.name()),
            ));
        }
    }
    let takes_or_returns = |params: &[Repr], ret: OpRet| -> Option<(&'static str, Repr)> {
        if let Some(&repr) = params.iter().find(|repr| repr.is_context()) {
            return Some(("takes", repr));
        }
        match ret {
            OpRet::Repr(repr) if repr.is_context() => Some(("returns", repr)),
            _ => None,
        }
    };
    for (effect, info) in effects.iter().enumerate() {
        for (op, operation) in info.operations.iter().enumerate() {
            if let Some((verb, repr)) = takes_or_returns(&operation.params, operation.ret) {
                return Err(refuse(
                    &info.name,
                    format!(
                        "the operation `{}` {verb} {}",
                        operation_text(effects, effect as u32, op as u32),
                        repr.name()
                    ),
                ));
            }
        }
    }
    for function in c_functions {
        let rows = [
            Some(function.row()),
            function.submit_row(),
            function.take_row(),
        ];
        for row in rows.into_iter().flatten() {
            if let Some((verb, repr)) = takes_or_returns(row.params, row.ret) {
                return Err(refuse(
                    row.name,
                    format!("the extern `{}` {verb} {}", row.name, repr.name()),
                ));
            }
        }
    }
    for (name, params, rets, entered) in functions {
        if let Some(&repr) = rets.iter().find(|repr| repr.is_context()) {
            return Err(refuse(
                name,
                format!("the function returns {}", repr.name()),
            ));
        }
        if entered
            && let Some((index, repr)) = params
                .iter()
                .enumerate()
                .find(|(_, repr)| repr.is_context())
        {
            return Err(refuse(
                name,
                format!(
                    "`{name}` is entered by the run time, but its parameter {index} is {}",
                    repr.name()
                ),
            ));
        }
    }
    Ok(())
}

/// 支配木の前順と後順の番号と、育て終えた木。`a` が `b` を支配するのは、`b` が `a` の部分木にあるときである。
pub struct Dominators {
    pre: Vec<u32>,
    post: Vec<u32>,
    tree: GrowingTree,
}

impl Dominators {
    /// 木の `idom[b]` は `b` の直接の支配者で、つねに `b` より番号が小さい。木は深くなりうるので、再帰せずにたどる。
    fn new(tree: GrowingTree) -> Self {
        let count = tree.idom.len();
        let mut children = vec![Vec::new(); count];
        for (block, parent) in tree.idom.iter().enumerate().skip(1) {
            // `shape`はR4を確かめてから木を渡す。どのブロックにも番号の小さいブロックから辺が入るので、番号の順の
            // 帰納でどのブロックもエントリから届き、支配者を持つ
            let parent = parent.expect("every block is reachable");
            children[parent as usize].push(block as u32);
        }
        let mut pre = vec![0; count];
        let mut post = vec![0; count];
        let mut clock = 1;
        let mut stack = vec![(0u32, 0usize)];
        while let Some((node, next)) = stack.last_mut() {
            if let Some(&child) = children[*node as usize].get(*next) {
                *next += 1;
                pre[child as usize] = clock;
                clock += 1;
                stack.push((child, 0));
            } else {
                post[*node as usize] = clock;
                clock += 1;
                stack.pop();
            }
        }
        Dominators { pre, post, tree }
    }

    pub fn dominates(&self, a: u32, b: u32) -> bool {
        let (a, b) = (a as usize, b as usize);
        self.pre[a] <= self.pre[b] && self.post[b] <= self.post[a]
    }

    /// `a` と `b` の共通の支配者のうち、最も近いもの。
    pub fn common(&self, a: u32, b: u32) -> u32 {
        self.tree.intersect(a, b)
    }

    /// `block` の直接の支配者。エントリの支配者はエントリ自身である。
    pub fn parent(&self, block: u32) -> u32 {
        self.tree.parent(block)
    }
}

/// `shape` が見るブロックの形。引数の数と、終端の行き先である。
pub struct BlockShape {
    pub params: usize,
    pub term: TermShape,
}

/// 終端の行き先。`Switch` の行き先は、case の順に続けて `default` を並べる。
pub enum TermShape {
    /// 行き先のない終端 (`return` と `tail`)。
    Exit,
    Jump {
        target: BlockId,
        args: usize,
    },
    Switch {
        targets: Vec<BlockId>,
    },
}

/// 辺の規則 (R1〜R4) を確かめ、支配木を作る。支配者は Cooper-Harvey-Kennedy の方法で求める。辺がすべて番号の
/// 大きいブロックへ向かうので、番号の順が逆後順になり、反復せず1回で決まる。
pub fn shape(blocks: &[BlockShape]) -> Result<Dominators, String> {
    let count = blocks.len();
    let mut tree = GrowingTree::new(count);
    let mut jumps_in = vec![0u32; count];
    let mut switches_in = vec![0u32; count];
    for (from, block) in blocks.iter().enumerate() {
        let from = from as u32;
        // 入る辺はすべて番号の小さいブロックから来るので、ここで `from` の支配者は決まっている
        tree.attach(from);
        let targets = match &block.term {
            TermShape::Exit => &[][..],
            TermShape::Jump { target, args: _ } => std::slice::from_ref(target),
            TermShape::Switch { targets } => &targets[..],
        };
        for &target in targets {
            let to = target.0;
            if to as usize >= count {
                return Err(format!(
                    "an edge from b{from} goes to b{to}, which does not exist"
                ));
            }
            if target == BlockId::ENTRY {
                return Err(format!("an edge from b{from} goes to the entry block"));
            }
            if to <= from {
                return Err(format!("an edge from b{from} goes back to b{to}"));
            }
            match block.term {
                TermShape::Jump { target: _, args } => {
                    jumps_in[to as usize] += 1;
                    let params = blocks[to as usize].params;
                    if args != params {
                        return Err(format!(
                            "a jump to b{to} passes {args} values, but b{to} takes {params}"
                        ));
                    }
                }
                TermShape::Switch { targets: _ } => switches_in[to as usize] += 1,
                // `Exit`の行き先は空の列なので、この辺の繰り返しに入らない
                TermShape::Exit => unreachable!("a return and a tail call have no successors"),
            }
            tree.add_edge(from, to);
        }
    }
    for (index, block) in blocks.iter().enumerate().skip(1) {
        let (jumps, switches) = (jumps_in[index], switches_in[index]);
        if switches > 0 {
            if jumps > 0 {
                return Err(format!(
                    "b{index} is the target of both a switch and a jump"
                ));
            }
            if switches > 1 {
                return Err(format!("b{index} is the target of {switches} switch edges"));
            }
            if block.params > 0 {
                return Err(format!(
                    "b{index} is the target of a switch but takes parameters"
                ));
            }
        } else if jumps == 0 {
            return Err(format!("b{index} has no edge into it"));
        }
    }
    // R4 を満たせば、どのブロックにも番号の小さいブロックから辺が入るので、エントリから届き、支配者が決まっている
    Ok(Dominators::new(tree))
}

/// ブロックを番号の順に加えながら育てる支配木。`jump` は Myers の skew-binary の飛び先で、深さだけで決まる。
/// 共通の支配者を探す歩みは、これを使うと深さの対数で済む。1段ずつ登ると、深さの違う辺が多く1つのブロックに
/// 合流したとき (`a || b || ...` の真の行き先など)、深さの和だけ、つまり2乗の時間がかかる。
struct GrowingTree {
    idom: Vec<Option<u32>>,
    depth: Vec<u32>,
    jump: Vec<u32>,
}

impl GrowingTree {
    fn new(count: usize) -> Self {
        let mut idom = vec![None; count];
        idom[0] = Some(0);
        GrowingTree {
            idom,
            depth: vec![0; count],
            jump: vec![0; count],
        }
    }

    /// 支配者が決まった `block` を木に加える。入る辺のないブロックは加えない。そのブロックは R4 の検査で誤りになる。
    fn attach(&mut self, block: u32) {
        if block == 0 {
            return;
        }
        let Some(parent) = self.idom[block as usize] else {
            return;
        };
        let (b, p) = (block as usize, parent as usize);
        let j = self.jump[p] as usize;
        let jj = self.jump[j] as usize;
        self.depth[b] = self.depth[p] + 1;
        self.jump[b] = if self.depth[p] - self.depth[j] == self.depth[j] - self.depth[jj] {
            jj as u32
        } else {
            parent
        };
    }

    /// 辺 `from -> to` を `to` の支配者に織り込む。入る辺のないブロックからの辺は支配に数えない。
    fn add_edge(&mut self, from: u32, to: u32) {
        if self.idom[from as usize].is_none() {
            return;
        }
        self.idom[to as usize] = Some(match self.idom[to as usize] {
            None => from,
            Some(other) => self.intersect(other, from),
        });
    }

    fn parent(&self, block: u32) -> u32 {
        // `intersect`は、支配者を持つブロック(`add_edge`が確かめた`from`と、`to`の今の支配者)とその祖先だけを登る
        self.idom[block as usize].expect("a block in the tree has its dominator")
    }

    /// 2つのブロックの共通の支配者のうち、最も近いもの。深い方を同じ深さまで上げてから、2つを一緒に上げる。
    /// 同じ深さのブロックの飛び先は同じ深さにあるので、飛び先が違う間は飛んでも共通の支配者を越えない。
    fn intersect(&self, a: u32, b: u32) -> u32 {
        let depth = |block: u32| self.depth[block as usize];
        let jump = |block: u32| self.jump[block as usize];
        let lift = |mut block: u32, to: u32| {
            while depth(block) > to {
                block = if depth(jump(block)) >= to {
                    jump(block)
                } else {
                    self.parent(block)
                };
            }
            block
        };
        let to = depth(a).min(depth(b));
        let (mut a, mut b) = (lift(a, to), lift(b, to));
        while a != b {
            if jump(a) != jump(b) {
                (a, b) = (jump(a), jump(b));
            } else {
                (a, b) = (self.parent(a), self.parent(b));
            }
        }
        a
    }
}

/// 検査が関数の値と直接の呼び出しの相手について引くもの。verifier を始めるときに、関数ごとに1回だけ求める。
pub struct FnSummary<'a> {
    pub name: &'a str,
    pub clause: Option<(u32, u32)>,
    /// 引数の数。
    pub params: usize,
    /// 着地が入ったときの形。LIRのverifierが本体から1回だけ求め、着地の検査が引く。Core IRのverifierは着地を
    /// 確かめないので`None`にする。
    pub landed: Option<Landed>,
}

/// 着地がyieldか中断を飛ばしたまま関数に入ったときの、その関数の形 (docs/spec/lir.mdの「着地の印」)。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Landed {
    /// どの道も、飛んでいるyieldが通ってはならない文 (巻き戻しの地点、`prim yield_to`、番地を読む行) を通らずに、
    /// `prim yield_finish`を走らせる。
    Finishes,
    /// `prim yield_finish`を走らせずに戻る道があり、どの道もそれらの文を通らない。その道は
    /// yieldを飛ばしたまま戻るので、関数は`yields`の印を持たなければならない。
    Returns,
    /// `prim yield_finish`の前に、それらの文のどれかを通る。
    Crosses,
    /// `prim yield_finish`を走らせずに、`return`のほかで終わる道がある。
    Open,
}

/// `switch`のcaseの規則。Core IRはcaseごとに1つのパターン、`default`のないタグの`switch`の網羅、リテラルの
/// `switch`の`default`を求める。LIRはどの段でも複数のパターンのcaseを許し、合うcaseのない値を内部の誤りとする
/// (docs/spec/lir.mdの「verifier」)。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cases {
    Core,
    Lir,
}

/// verifier を始めるときに1回だけ求める、プログラム全体の表。
#[derive(Clone, Copy)]
pub struct Tables<'a> {
    pub layouts: &'a [Layout],
    /// `layouts` と同じ順の、配置の Repr。
    pub layout_reprs: &'a [Repr],
    pub structs: &'a Structs,
    pub effects: &'a [EffectInfo],
    pub masks: &'a Masks,
    pub strings: &'a [String],
    pub c_functions: &'a [CFunction],
    /// プログラムの関数と同じ順の、関数の要約。
    pub functions: &'a [FnSummary<'a>],
}

/// `mask`の項目は、空でなく、エフェクトの表の番号の真に昇順に並び、どれも1つ以上のhandlerを飛ばす。表は、使いの数に
/// よらず、使われない項目も含めて1回だけ確かめる(docs/spec/lir.mdの「verifier」)。
pub fn masks(effects: &[EffectInfo], masks: &Masks) -> Result<(), VerifyError> {
    for (index, items) in masks.iter().enumerate() {
        let unknown = |item: &&MaskItem| item.effect as usize >= effects.len();
        let message = if let Some(item) = items.iter().find(unknown) {
            format!(
                "names effect {}, which is not in the effect table",
                item.effect
            )
        } else if items.is_empty() {
            "masks no effect".to_string()
        } else if !items.is_sorted_by(|a, b| a.effect < b.effect) {
            "is not in ascending effect order".to_string()
        } else if items.iter().any(|item| item.skip == 0) {
            "has an item that skips no handler".to_string()
        } else {
            continue;
        };
        let text = mask_text(effects, items);
        return Err(VerifyError {
            function: format!("mask #{index}"),
            message: format!("the mask `[{text}]` {message}"),
        });
    }
    Ok(())
}

/// プログラム全体の表を作り、`f`に渡す。配置のReprはコンストラクタをすべてたどって決まるので、
/// 命令ごとでなく表ごとに1回だけ求める。
#[expect(clippy::too_many_arguments, reason = "the tables of one program")]
pub fn with_tables<'p, R>(
    layouts: &'p [Layout],
    structs: &'p Structs,
    effects: &'p [EffectInfo],
    masks: &'p Masks,
    strings: &'p [String],
    c_functions: &'p [CFunction],
    functions: impl Iterator<Item = FnSummary<'p>>,
    f: impl FnOnce(Tables<'_>) -> R,
) -> R {
    let layout_reprs: Vec<Repr> = layouts.iter().map(Layout::repr).collect();
    let functions: Vec<FnSummary> = functions.collect();
    f(Tables {
        layouts,
        layout_reprs: &layout_reprs,
        structs,
        effects,
        masks,
        strings,
        c_functions,
        functions: &functions,
    })
}

/// 定義と使用の位置。`index` はブロックの中の文の番号で、ブロックの引数と case のフィールドは -1、終端は文の数である。
#[derive(Clone, Copy)]
pub struct Site {
    pub block: u32,
    pub index: i64,
}

impl Site {
    /// ブロックのエントリ。ブロックの引数と case のフィールドを定義する位置である。
    pub fn entry(block: u32) -> Site {
        Site { block, index: -1 }
    }
}

/// 1つの関数を検査する間の、所有にもIRの命令の型にも関わらない状態。IRごとのverifierが、命令の列をたどりながら
/// 使い、`never`と`closures`を埋める。
pub struct Context<'a> {
    pub tables: Tables<'a>,
    /// 検査する関数の変数の表。
    pub vars: &'a [VarInfo],
    /// 境界 (呼び出しの引数と結果、`closure` の引数、`tobj` のフィールド) を比べるか。
    /// box の挿入の後の段だけで比べる。extern、基本操作、`clause` の印も、この段だけで比べる。
    pub boundaries: bool,
    /// 変数の番号ごとの、`never` の操作の `perform` か `clause` の束縛か、戻らない extern の束縛かどうか。束縛の使いには
    /// 制御が届かないので、印を比べない。Reprは境界の段でだけ比べる。
    never: Vec<bool>,
    /// `closure`で束縛した変数の関数と、捕獲した値の数。EPの前の`handle`の節が受ける引数の数を数えるのに使う。
    closures: FxHashMap<VarId, (FnIdx, usize)>,
    dominators: Dominators,
    /// 変数ごとの定義の位置 (R5)。
    defs: Vec<Option<Site>>,
    /// 今検査している位置。IR ごとの verifier が、命令の列をたどりながら進める。
    pub at: Site,
}

impl<'a> Context<'a> {
    pub fn new(
        tables: Tables<'a>,
        vars: &'a [VarInfo],
        boundaries: bool,
        dominators: Dominators,
    ) -> Self {
        Context {
            tables,
            vars,
            boundaries,
            never: vec![false; vars.len()],
            closures: FxHashMap::default(),
            dominators,
            defs: vec![None; vars.len()],
            at: Site::entry(0),
        }
    }

    /// 変数を多くとも1回定義する (R5)。
    pub fn define(&mut self, var: VarId, site: Site) -> Result<(), String> {
        let slot = &mut self.defs[var.0 as usize];
        if slot.is_some() {
            return Err(format!("`{}` is defined twice", self.name(var)));
        }
        *slot = Some(site);
        // 実行中のevidenceの持ち主は1つである (docs/spec/lir.mdの「Kind の印」)
        let info = &self.vars[var.0 as usize];
        if info.repr == Repr::Ev && info.mark != Mark::Lin {
            return Err(format!(
                "`{}` is ev, but its mark is {}, not lin",
                self.name(var),
                info.mark.name()
            ));
        }
        Ok(())
    }

    /// 束縛する変数のReprを、束縛するものが与えるReprと比べる。文脈のReprの変数は、関数かブロックの引数か、そのReprを
    /// 返す行の基本操作だけが束縛する (docs/spec/lir.mdの「verifier」)。`const`、`closure`、`drop`の束縛は正確な位置で
    /// ある (docs/spec/lir.mdの「値の表現」)。
    pub fn binding(&self, var: VarId, gives: Gives) -> Result<(), String> {
        let repr = self.repr(var);
        if repr.is_context() && gives != Gives::Context(repr) {
            return Err(format!(
                "`{}` is {}, but it is not bound by a primitive that returns {}",
                self.name(var),
                repr.name(),
                repr.name()
            ));
        }
        let exact = |given: Repr, what: &dyn Fn() -> Result<String, String>| {
            if repr == given {
                return Ok(());
            }
            Err(format!(
                "`{}` ({}) is bound to {}, which gives {}",
                self.name(var),
                self.repr_text(repr),
                what()?,
                given.name()
            ))
        };
        match gives {
            Gives::Const => exact(Repr::Obj, &|| Ok("a const".to_string())),
            Gives::Closure(target) => exact(Repr::TObj, &|| {
                Ok(format!("a closure of `{}`", self.function(target)?.name))
            }),
            Gives::Drop => exact(Repr::Unit, &|| Ok("a drop".to_string())),
            Gives::Context(_) | Gives::Own => Ok(()),
        }
    }

    /// `apply`は引数を1つ以上渡す。引数を待つ関数の値を、引数なしで呼ぶ規約はない (docs/spec/lir.mdの「関数の ABI」)。
    /// `what`は誤りの文で呼び出しを指す句である。
    pub fn apply_arguments(
        &self,
        args: &[Atom],
        what: impl FnOnce() -> String,
    ) -> Result<(), String> {
        if args.is_empty() {
            return Err(format!("{} passes no arguments", what()));
        }
        Ok(())
    }

    /// クロージャは実行中のevidence、節、リストを捕獲しない。文脈のReprで捕獲できるのは、退いたevidenceと
    /// `mask`だけである (docs/spec/lir.mdの「verifier」)。
    pub fn context_captures(&self, target: FnIdx, args: &[Atom]) -> Result<(), String> {
        let captured = args.iter().find_map(|&arg| match arg {
            Atom::Var(var)
                if self.repr(var).is_context()
                    && !matches!(self.repr(var), Repr::Rev | Repr::Mask) =>
            {
                Some(var)
            }
            _ => None,
        });
        match captured {
            Some(var) => Err(format!(
                "a closure of `{}` captures `{}` ({}), but only a retired evidence or a mask can be captured",
                self.function(target)?.name,
                self.name(var),
                self.repr(var).name()
            )),
            None => Ok(()),
        }
    }

    /// `mask`の値は表にある`mask`を指す。項目は`masks`が確かめた。
    pub fn known_mask(&self, mask: MaskRef) -> Result<(), String> {
        match self.tables.masks.get(mask) {
            Some(_) => Ok(()),
            None => Err(format!("unknown mask #{}", mask.0)),
        }
    }

    /// 定義の位置が今の位置を支配する (R6)。
    pub fn visible(&self, var: VarId) -> Result<(), String> {
        let dominated = self.defs[var.0 as usize].is_some_and(|site| {
            if site.block == self.at.block {
                site.index < self.at.index
            } else {
                self.dominators.dominates(site.block, self.at.block)
            }
        });
        if !dominated {
            return Err(format!("`{}` is used outside its scope", self.name(var)));
        }
        Ok(())
    }

    /// 関数の値は表にある関数を指し、`clause`の印の関数を指さない。エントリの関数は操作のABIで呼ばれ、`apply`の一様な
    /// 規約に合わないので、evidenceのエントリだけがそれを名指す (docs/spec/lir.mdの「エントリの関数の印」)。
    pub fn function_value(&self, target: FnIdx) -> Result<(), String> {
        if target.0 as usize >= self.tables.functions.len() {
            return Err(format!(
                "a function value refers to the unknown function #{}",
                target.0
            ));
        }
        self.not_a_clause_value(target)
    }

    fn not_a_clause_value(&self, target: FnIdx) -> Result<(), String> {
        match self.clause_of(target) {
            Some(clause) => Err(format!(
                "`{}` is a clause of `{clause}`, but it is used as a function value",
                self.tables.functions[target.0 as usize].name
            )),
            None => Ok(()),
        }
    }

    /// 呼び出しと `closure` の相手は表にある関数である。
    pub fn function(&self, target: FnIdx) -> Result<&'a FnSummary<'a>, String> {
        self.tables
            .functions
            .get(target.0 as usize)
            .ok_or_else(|| format!("a call refers to the unknown function #{}", target.0))
    }

    /// `closure`は1つ以上で、関数の引数の数より少ない値を捕まえる。捕まえる値がなければ`&f`と書く。`clause`の印の
    /// 関数の`closure`は、関数の値と同じく断る (docs/spec/lir.mdの「エントリの関数の印」)。
    pub fn closure_arity(&self, index: FnIdx, captured: usize) -> Result<(), String> {
        let target = self.function(index)?;
        self.not_a_clause_value(index)?;
        if captured == 0 {
            return Err(format!(
                "a closure of `{0}` has no arguments; use `&{0}`",
                target.name
            ));
        }
        if captured >= target.params {
            return Err(format!(
                "a closure of `{}` has {captured} arguments, but it must have fewer than {}",
                target.name, target.params
            ));
        }
        Ok(())
    }

    /// `evidence E(state, outer) [entries]`の、境界によらない検査。エントリはエフェクトの操作ごとに1つで、操作の順に
    /// 並ぶ。エントリiは`clause E.i`の印を持つ関数で、「引数の数 - 1 - 操作の引数の数」個を
    /// ちょうど捕まえる。節の呼び出しはエントリを確かめずに読み、操作のシグネチャで呼ぶので、エントリはevidenceを作る所で
    /// 決める。`rev`と`mask`のほかの文脈のReprを捕まえるエントリはない。束縛、状態、外側のリスト、捕獲のReprと印は、
    /// 呼ぶ側が境界の段で比べる (docs/spec/lir.mdの「verifier」)。
    pub fn check_evidence(
        &self,
        effect: u32,
        entries: &[(FnIdx, Vec<Atom>)],
    ) -> Result<(), String> {
        let effects = self.tables.effects;
        let Some(info) = effects.get(effect as usize) else {
            return Err(format!(
                "an evidence names effect {effect}, which is not in the effect table"
            ));
        };
        let subject = format!("an evidence of `{}`", info.name);
        if entries.len() != info.operations.len() {
            return Err(format!(
                "{subject} has {} entries, but the effect has {} operations",
                entries.len(),
                info.operations.len()
            ));
        }
        for (op, (target, captures)) in entries.iter().enumerate() {
            let function = self.function(*target)?;
            let entry = format!("entry {op} of {subject}");
            match function.clause {
                Some(mark) if mark == (effect, op as u32) => {}
                Some((marked_effect, marked_op)) => {
                    return Err(format!(
                        "{entry} is `{}`, a clause of `{}`",
                        function.name,
                        operation_text(effects, marked_effect, marked_op)
                    ));
                }
                None => {
                    return Err(format!(
                        "{entry} is `{}`, which is not a clause",
                        function.name
                    ));
                }
            }
            if let Some(required) = self.clause_captures(function)
                && captures.len() != required
            {
                return Err(format!(
                    "{entry} gives `{}` {} captures, but the clause captures {required}",
                    function.name,
                    captures.len()
                ));
            }
            self.context_captures(*target, captures)?;
        }
        Ok(())
    }

    /// `clause`の印の関数が捕獲する値の数。印の操作が表にないか、引数が足りない関数は`None`である。
    fn clause_captures(&self, function: &FnSummary<'_>) -> Option<usize> {
        let (effect, op) = function.clause?;
        let operation = self
            .tables
            .effects
            .get(effect as usize)?
            .operations
            .get(op as usize)?;
        function.params.checked_sub(1 + operation.params.len())
    }

    /// 直接の呼び出しは、`clause` の印のない関数に、引数の数をそろえて渡す。
    pub fn direct_call(&self, target: FnIdx, passed: usize) -> Result<(), String> {
        if let Some(clause) = self.clause_of(target) {
            return Err(format!(
                "`{}` is a clause of `{clause}`, but it is called directly",
                self.tables.functions[target.0 as usize].name
            ));
        }
        let target = self.function(target)?;
        if passed != target.params {
            return Err(format!(
                "a direct call to `{}` passes {passed} arguments, but it takes {}",
                target.name, target.params
            ));
        }
        Ok(())
    }

    pub fn const_string(&self, index: u32) -> Result<(), String> {
        if index as usize >= self.tables.strings.len() {
            return Err(format!(
                "a constant refers to string {index}, which does not exist"
            ));
        }
        Ok(())
    }

    /// `jump` の実引数は、行き先の引数と Repr が互換で (R7)、印も互換である (V2)。Core IR の段では、印を比べるのは
    /// `jump` と `return` だけである (docs/spec/lir.md の「Kind の印の検査」)。
    pub fn check_passed(&self, target: BlockId, arg: Atom, param: VarId) -> Result<(), String> {
        let expected = self.repr(param);
        if self.passes(arg, expected) {
            let mark = self.mark(param);
            if self.mark_passes(arg, mark) {
                return Ok(());
            }
            return Err(format!(
                "a jump to b{} passes {} to `{}` ({})",
                target.0,
                self.marked_atom_text(arg),
                self.name(param),
                mark.name()
            ));
        }
        Err(match arg {
            Atom::Var(var) => format!(
                "a jump to b{} passes `{}` ({}) to `{}` ({})",
                target.0,
                self.name(var),
                self.repr_text(self.repr(var)),
                self.name(param),
                self.repr_text(expected)
            ),
            _ => format!(
                "a jump to b{} passes {} to `{}` ({})",
                target.0,
                self.atom_text(arg),
                self.name(param),
                self.repr_text(expected)
            ),
        })
    }

    /// `return` の値は、関数の結果と Repr が互換で、印も互換である。
    pub fn check_returned(&self, atom: Atom, repr: Repr, mark: Mark) -> Result<(), String> {
        if !self.passes(atom, repr) {
            return Err(format!(
                "{} is returned from a function that returns {}",
                self.typed_atom_text(atom),
                self.repr_text(repr)
            ));
        }
        if !self.mark_passes(atom, mark) {
            return Err(format!(
                "{} is returned from a function that returns {}",
                self.marked_atom_text(atom),
                mark.name()
            ));
        }
        Ok(())
    }

    /// `switch`の頭の検査。行き先があり、scrutineeとcaseと`default`の形が合い、フィールドを束縛するcaseは
    /// フィールドを持てる値を分け、配置が合う(R8)。網羅と`default`はCore IRだけが求める(`Cases`)。
    pub fn check_switch(
        &self,
        scrutinee: Atom,
        layout: Option<LayoutId>,
        cases: &[Case],
        default: Option<BlockId>,
        rules: Cases,
    ) -> Result<(), String> {
        if cases.is_empty() && default.is_none() {
            return Err("a switch has no targets".to_string());
        }
        self.switch_scrutinee(scrutinee)?;
        self.switch_cases(cases, rules)?;
        if rules == Cases::Core {
            self.literal_default(cases, default)?;
        }
        if cases.iter().any(|case| !case.fields.is_empty()) {
            self.fields_allowed(scrutinee)?;
        }
        self.switch_layout(scrutinee, layout, cases, default, rules)
    }

    fn repr(&self, var: VarId) -> Repr {
        self.vars[var.0 as usize].repr
    }

    /// 誤りの文に書く Repr。構造体は形の中身を書く。
    pub fn repr_text(&self, repr: Repr) -> String {
        repr_text(self.tables.layouts, self.tables.structs, repr)
    }

    /// 互換の位置の Repr の比べ。印だけが違う構造体の形も互換である (`Structs::compatible`)。
    pub fn compatible(&self, a: Repr, b: Repr) -> bool {
        self.tables.structs.compatible(a, b)
    }

    /// 正確な位置に収まる値 (`Atom::fits`)。構造体の変数は、印だけが違う形の位置にも収まる (`Structs::same`)。
    fn fits_exactly(&self, atom: Atom, expected: Repr) -> bool {
        match atom {
            Atom::Var(var) => self.tables.structs.same(self.repr(var), expected),
            _ => atom.fits(self.vars, expected),
        }
    }

    pub fn mark(&self, var: VarId) -> Mark {
        self.vars[var.0 as usize].mark
    }

    pub fn note_never(&mut self, var: VarId, never: bool) {
        self.never[var.0 as usize] = never;
    }

    /// `passed` は、`closure` が捕獲した値の数である。
    pub fn note_closure(&mut self, var: VarId, target: FnIdx, passed: usize) {
        self.closures.insert(var, (target, passed));
    }

    /// `closure` で束縛した変数の関数と、捕獲した値の数。
    pub fn closure(&self, var: VarId) -> Option<(FnIdx, usize)> {
        self.closures.get(&var).copied()
    }

    /// 関数が `clause` の印を持てば、その操作の `E.op`。表にない関数は `None` で、IR ごとの verifier が断る。
    pub fn clause_of(&self, target: FnIdx) -> Option<String> {
        let (effect, op) = self.tables.functions.get(target.0 as usize)?.clause?;
        Some(operation_text(self.tables.effects, effect, op))
    }

    /// 互換の位置に収まる値。規則はboxの挿入と同じ`Atom::fits_compatible`である。boxの挿入より前の段では、`never`の操作の
    /// `perform`と`clause`の束縛と、戻らないexternの束縛は、文脈のReprでないどの位置にも収まる。その使いの変換はboxの挿入が
    /// 入れる (docs/spec/lir.mdの「`never` の操作」)。関数の値として使う関数が一様であることは、ここでなくverifierの値の
    /// 参照の規則が確かめる (docs/spec/lir.mdの「verifier」)。
    pub fn passes(&self, atom: Atom, expected: Repr) -> bool {
        match atom {
            Atom::Var(var)
                if !self.boundaries && self.never[var.0 as usize] && !expected.is_context() =>
            {
                true
            }
            _ => atom.fits_compatible(self.vars, self.tables.structs, expected),
        }
    }

    /// 印が `expected` の受け手に渡せる値 (V2)。定数はどの印とも合う。`None` を `lin` の引数に渡すことがあるためである。
    /// `never`の操作の`perform`と`clause`の束縛と、戻らないexternの束縛は、どの受け手にも渡せる
    /// (docs/spec/lir.mdの「Kind の印の検査」)。
    pub fn mark_passes(&self, atom: Atom, expected: Mark) -> bool {
        match atom {
            Atom::Var(var) => {
                self.never[var.0 as usize] || Mark::passes_to(self.mark(var), expected)
            }
            Atom::Int(_)
            | Atom::Float(_)
            | Atom::Unit
            | Atom::Tag(_)
            | Atom::Fn(_)
            | Atom::Mask(_) => true,
        }
    }

    /// `con` と `closure` が束縛する変数の印は、引数の印の結び以上である (作る所の検査)。V1 は `dup` と `decref` の
    /// 対象の印しか見ないので、`FileIn` を持つ値に誤って `unr` を付けると、その値の `dup` を見逃す。定数は `unr` として
    /// 結び、`never` の束縛は `mark_passes` と同じく数えない
    /// (docs/spec/lir.md の「Kind の印の検査」)。
    pub fn check_built(
        &self,
        var: VarId,
        args: &[Atom],
        what: impl FnOnce() -> String,
        parts: &str,
    ) -> Result<(), String> {
        let joined = args.iter().fold(Mark::Unr, |joined, &arg| match arg {
            Atom::Var(arg) if !self.never[arg.0 as usize] => joined.join(self.mark(arg)),
            _ => joined,
        });
        let mark = self.mark(var);
        if mark.at_least(joined) {
            return Ok(());
        }
        Err(format!(
            "`{}` ({}) is bound to {}, whose {parts} join to {}",
            self.name(var),
            mark.name(),
            what(),
            joined.name()
        ))
    }

    /// 配置の番号を表で引く。`what` は誤りの文の主語 (`a con`) である。
    pub fn layout(&self, id: LayoutId, what: &str) -> Result<(&'a Layout, Repr), String> {
        let layout = self
            .tables
            .layouts
            .get(id.0 as usize)
            .ok_or_else(|| format!("{what} refers to the unknown layout #{}", id.0))?;
        Ok((layout, self.tables.layout_reprs[id.0 as usize]))
    }

    /// `con`、`unpack`、`release` のコンストラクタを配置の表で引く (R8)。
    pub fn ctor(
        &self,
        ctor: Ctor,
        what: &str,
    ) -> Result<(&'a Layout, Repr, &'a LayoutCtor), String> {
        let (layout, repr) = self.layout(ctor.layout, what)?;
        match layout.constructors.get(ctor.tag as usize) {
            Some(constructor) => Ok((layout, repr, constructor)),
            None => Err(format!(
                "{what} names #{}, but `{}` has {} constructors",
                ctor.tag,
                layout.name,
                layout.constructors.len()
            )),
        }
    }

    /// `par`の組の構築子は、`tobj`のフィールドをちょうど2つ持つ。実行系は子の一様な結果を2つ並べて組を作るためである
    /// (docs/spec/lir.mdの「verifier」)。
    pub fn check_par_pair(&self, pair: Ctor) -> Result<(), String> {
        let (layout, _, constructor) = self.ctor(pair, "the pair of a par")?;
        if constructor.fields != [Repr::TObj, Repr::TObj] {
            return Err(format!(
                "the pair of a par is `{}` #{}, which does not have two tobj fields",
                layout.name, pair.tag
            ));
        }
        Ok(())
    }

    /// `unpack`の値は、配置のReprが`obj`でコンストラクタが1つの値か、構造体である。配置のフィールドはR8で、
    /// 構造体のフィールドは形と比べる(docs/spec/lir.mdの「構造の規則」のR7とR8)。場所の形は、場所が
    /// コンストラクタと構造体の形のフィールドの数より小さい。コード生成はその場所の語を読むので、継ぎ目から来た
    /// テキストにも当てるために、どのビルドでも確かめる(docs/spec/lir.mdの「エンジンの約束」)。
    pub fn check_unpack(&self, value: VarId, ctor: Ctor, fields: &Fields) -> Result<(), String> {
        let repr = self.repr(value);
        let shape = match repr {
            Repr::Obj => None,
            Repr::Struct(id) => Some(self.tables.structs.shape(id)),
            _ => {
                return Err(format!(
                    "`{}` ({}) is unpacked, but only obj can be",
                    self.name(value),
                    repr.name()
                ));
            }
        };
        let (layout, layout_repr, constructor) = self.ctor(ctor, "an unpack")?;
        match shape {
            Some(shape) if shape.layout != ctor.layout => {
                return Err(format!(
                    "`{}` ({}) is unpacked as `{}`, but its struct has the layout `{}`",
                    self.name(value),
                    self.repr_text(repr),
                    layout.name,
                    layout_text(self.tables.layouts, shape.layout)
                ));
            }
            None if layout_repr != Repr::Obj => {
                return Err(format!(
                    "`{}` (obj) is unpacked as `{}`, which is {}",
                    self.name(value),
                    layout.name,
                    layout_repr.name()
                ));
            }
            _ => {}
        }
        if layout.constructors.len() != 1 {
            return Err(format!(
                "an unpack of `{}` names `{}`, which has {} constructors",
                self.name(value),
                layout.name,
                layout.constructors.len()
            ));
        }
        let subject = || {
            format!(
                "an unpack of `{}` as `{}` #{}",
                self.name(value),
                layout.name,
                ctor.tag
            )
        };
        match fields.slot() {
            None => {
                field_count(subject(), fields.vars().len(), constructor)?;
                if let Some(shape) = shape {
                    struct_field_count(subject(), fields.vars().len(), shape)?;
                }
            }
            Some(slot) => {
                let bound = |count: usize, what: &str| {
                    if (slot as usize) < count {
                        return Ok(());
                    }
                    Err(format!(
                        "{} binds slot {slot}, but the {what} has {count} fields",
                        subject()
                    ))
                };
                bound(constructor.fields.len(), "constructor")?;
                if let Some(shape) = shape {
                    bound(shape.fields.len(), "struct")?;
                }
            }
        }
        match shape {
            Some(shape) => self.struct_fields(value, layout, ctor.tag, shape, fields.bound()),
            None => self.field_reprs(layout, ctor.tag, constructor, fields.bound()),
        }
    }

    /// `switch`のcaseと`unpack`が束縛する変数の印は、分解した値の印を超えない (分解する所の検査)。`unr`の値は何度も
    /// 使え、貸せるので、Perceusはそこから取り出して消費する変数を`dup`する。Core IRの段だけで確かめる
    /// (docs/spec/lir.mdの「Kind の印の検査」)。
    pub fn field_marks(
        &self,
        value: VarId,
        fields: impl Iterator<Item = VarId>,
    ) -> Result<(), String> {
        let limit = self.mark(value);
        for field in fields {
            if !limit.at_least(self.mark(field)) {
                return Err(format!(
                    "`{}` ({}) is taken out of `{}` ({})",
                    self.name(field),
                    self.mark(field).name(),
                    self.name(value),
                    limit.name()
                ));
            }
        }
        Ok(())
    }

    /// 構造体の`unpack`のフィールドは、形のフィールドと印を除いて同じReprの変数で、葉ごとの印は値の葉の印以上である。
    /// 開くパスはフィールドの変数を値の葉に置き換え、葉の印を使うので、変数の葉の印が小さいと、`unr`だけに許す命令が
    /// `unr`でない葉に当たる。健全さは、開いた後の葉の検査が保証する。ここで確かめるのは、誤りを作ったパスの直後で
    /// 見つけるためである(docs/spec/lir.mdの「Kind の印の検査」)。
    fn struct_fields(
        &self,
        value: VarId,
        layout: &Layout,
        tag: u32,
        shape: &StructShape,
        fields: impl Iterator<Item = (usize, VarId)>,
    ) -> Result<(), String> {
        for (slot, field) in fields {
            let (declared, mark) = shape.fields[slot];
            let repr = self.repr(field);
            if !self.tables.structs.same(repr, declared) {
                return Err(format!(
                    "field {slot} of `{}` #{tag} is `{}` ({}), but the struct has {}",
                    layout.name,
                    self.name(field),
                    self.repr_text(repr),
                    self.repr_text(declared)
                ));
            }
            let given = self.leaf_marks(repr, self.mark(field));
            let needed = self.leaf_marks(declared, mark.meet(self.mark(value)));
            if let Some((given, needed)) = given
                .zip(needed)
                .find(|(given, needed)| !given.at_least(*needed))
            {
                return Err(format!(
                    "field {slot} of `{}` #{tag} is `{}` ({}), but the struct has {}",
                    layout.name,
                    self.name(field),
                    given.name(),
                    needed.name()
                ));
            }
        }
        Ok(())
    }

    /// Reprが`repr`で印が`mark`の変数の、葉ごとの印。構造体でなければ葉は変数そのものである。
    fn leaf_marks(&self, repr: Repr, mark: Mark) -> impl Iterator<Item = Mark> {
        let (whole, leaves) = match repr {
            Repr::Struct(id) => (None, self.tables.structs.leaves(id)),
            _ => (Some(mark), &[][..]),
        };
        whole
            .into_iter()
            .chain(leaves.iter().map(move |&(_, leaf)| leaf.meet(mark)))
    }

    /// 構造体の値を分けるのは `unpack` だけで、`switch` の scrutinee にならない
    /// (docs/spec/lir.md の「構造の規則」)。
    pub fn switch_scrutinee(&self, scrutinee: Atom) -> Result<(), String> {
        match scrutinee {
            Atom::Var(var) if matches!(self.repr(var), Repr::Struct(_)) => Err(format!(
                "`{}` ({}) is switched on, but a struct is split by an unpack",
                self.name(var),
                self.repr_text(self.repr(var))
            )),
            _ => Ok(()),
        }
    }

    /// case と `unpack` のフィールドは、宣言した Repr が `tobj` でなければ、その Repr の変数である。`tobj` の
    /// フィールドは、範囲の段と所有の段で、`tobj` と互換な変数である (R8)。
    pub fn field_reprs(
        &self,
        layout: &Layout,
        tag: u32,
        constructor: &LayoutCtor,
        fields: impl Iterator<Item = (usize, VarId)>,
    ) -> Result<(), String> {
        for (slot, field) in fields {
            let declared = constructor.fields[slot];
            let repr = self.repr(field);
            let fits = if declared == Repr::TObj {
                !self.boundaries || repr.compatible(declared)
            } else {
                repr == declared
            };
            if !fits {
                return Err(format!(
                    "field {slot} of `{}` #{tag} is `{}` ({}), but the layout has {}",
                    layout.name,
                    self.name(field),
                    self.repr_text(repr),
                    declared.name()
                ));
            }
        }
        Ok(())
    }

    /// `switch`の配置とscrutinee (R8)。タグのcaseを持つ`switch`だけが配置を持ち、そのscrutineeは、Reprが
    /// 配置のReprと同じ変数である。どのタグも配置のコンストラクタを指し、パターンが1つのcaseはコンストラクタの
    /// フィールドをすべて束縛する。Core IRでは、`default`がなければ、どのコンストラクタにもcaseがある。リテラルの
    /// `switch`のscrutineeは、そのリテラルの型のReprに収まる。
    pub fn switch_layout(
        &self,
        scrutinee: Atom,
        layout: Option<LayoutId>,
        cases: &[Case],
        default: Option<BlockId>,
        rules: Cases,
    ) -> Result<(), String> {
        // 呼ぶ側の`check_switch`は先に`switch_cases`で、パターンのないcaseを断る
        let first = cases.first().map(|case| case.patterns[0]);
        let (layout, layout_repr) = match (layout, first) {
            (Some(id), Some(CasePattern::Tag(_))) => self.layout(id, "a switch")?,
            (Some(id), _) => {
                return Err(format!(
                    "a switch without tag cases has the layout `{}`",
                    self.layout(id, "a switch")?.0.name
                ));
            }
            (None, Some(CasePattern::Tag(_))) => {
                return Err("a switch with tag cases has no layout".to_string());
            }
            (None, Some(CasePattern::Int(_))) => {
                return self.literal_scrutinee(scrutinee, Repr::Int, "Int");
            }
            (None, Some(CasePattern::String(_))) => {
                return self.literal_scrutinee(scrutinee, Repr::Obj, "String");
            }
            // case のない `switch` は `default` へ進むだけで、値を比べない
            (None, None) => return Ok(()),
        };
        let Atom::Var(var) = scrutinee else {
            return Err(format!(
                "a switch on `{}` has the constant {} as its scrutinee",
                layout.name,
                self.atom_text(scrutinee)
            ));
        };
        let repr = self.repr(var);
        if repr != layout_repr {
            return Err(format!(
                "`{}` ({}) is switched on as `{}`, which is {}",
                self.name(var),
                self.repr_text(repr),
                layout.name,
                layout_repr.name()
            ));
        }
        for case in cases {
            for &pattern in &case.patterns {
                // 呼ぶ側の`check_switch`は先に`switch_cases`で種類の混ざったcaseを断る。最初のcaseがタグなので、
                // どのパターンもタグである
                let CasePattern::Tag(tag) = pattern else {
                    unreachable!("`switch_cases` gives one switch one kind of cases")
                };
                if layout.constructors.get(tag as usize).is_none() {
                    return Err(format!(
                        "a case names #{tag}, but `{}` has {} constructors",
                        layout.name,
                        layout.constructors.len()
                    ));
                }
            }
            // 複数のパターンのcaseはフィールドを束縛しない(`switch_cases`)
            let [CasePattern::Tag(tag)] = case.patterns[..] else {
                continue;
            };
            let constructor = &layout.constructors[tag as usize];
            field_count(
                format!("a case of `{}` #{tag}", layout.name),
                case.fields.len(),
                constructor,
            )?;
            self.field_reprs(
                layout,
                tag,
                constructor,
                case.fields.iter().copied().enumerate(),
            )?;
            if let (Cases::Core, Atom::Var(value)) = (rules, scrutinee) {
                self.field_marks(value, case.fields.iter().copied())?;
            }
        }
        // 網羅はCore IRで`default`のないときだけ見る。通るIRではそのときcaseがコンストラクタの数だけあるので、
        // 表の大きさはcaseの数を超えない。LIRでは、合うcaseのない値は内部の誤りで止まる
        // (docs/spec/lir.mdの「実行の意味」)
        if rules == Cases::Core && default.is_none() {
            let mut covered = vec![false; layout.constructors.len()];
            for case in cases {
                for &pattern in &case.patterns {
                    if let CasePattern::Tag(tag) = pattern {
                        covered[tag as usize] = true;
                    }
                }
            }
            if let Some(missing) = covered.iter().position(|&covered| !covered) {
                return Err(format!(
                    "a switch on `{}` has no default and no case for #{missing}",
                    layout.name
                ));
            }
        }
        Ok(())
    }

    pub fn literal_scrutinee(&self, scrutinee: Atom, repr: Repr, kind: &str) -> Result<(), String> {
        if scrutinee.fits(self.vars, repr) {
            return Ok(());
        }
        Err(format!(
            "{} is switched on {kind} literals",
            self.typed_atom_text(scrutinee)
        ))
    }

    /// 1つの`switch`のパターンの種類がそろい、同じパターンが2回なく、リテラルのcaseと複数のパターンのcaseは
    /// フィールドを持たず、文字列のパターンは定数の表にあること。どのcaseもパターンを持ち、Core IRのcaseは
    /// パターンを1つだけ持つ。
    pub fn switch_cases(&self, cases: &[Case], rules: Cases) -> Result<(), String> {
        let kinds: FxHashSet<_> = cases
            .iter()
            .flat_map(|case| &case.patterns)
            .map(discriminant)
            .collect();
        if kinds.len() > 1 {
            return Err("a switch mixes kinds of cases".to_string());
        }
        let mut seen = FxHashSet::default();
        for case in cases {
            match (case.patterns.len(), rules) {
                (0, _) => return Err("a case has no pattern".to_string()),
                (1, _) => {}
                (count, Cases::Core) => {
                    return Err(format!("a case of Core IR has {count} patterns"));
                }
                (_, Cases::Lir) if !case.fields.is_empty() => {
                    return Err("a case with several patterns binds fields".to_string());
                }
                (_, Cases::Lir) => {}
            }
            let literal = !matches!(case.patterns[0], CasePattern::Tag(_));
            if literal && !case.fields.is_empty() {
                return Err("a literal case binds fields".to_string());
            }
            for &pattern in &case.patterns {
                if let CasePattern::String(index) = pattern
                    && index as usize >= self.tables.strings.len()
                {
                    return Err(format!(
                        "a case refers to string constant {index}, which does not exist"
                    ));
                }
                if !seen.insert(pattern) {
                    return Err(format!(
                        "a switch has two cases for {}",
                        self.pattern_text(pattern)
                    ));
                }
            }
        }
        Ok(())
    }

    /// リテラルは無限にあるので、Core IRでは`default`がないと合わない値が行き場を失う。
    pub fn literal_default(&self, cases: &[Case], default: Option<BlockId>) -> Result<(), String> {
        let literal = cases
            .iter()
            .flat_map(|case| &case.patterns)
            .any(|pattern| !matches!(pattern, CasePattern::Tag(_)));
        if literal && default.is_none() {
            return Err("a switch on literals has no default".to_string());
        }
        Ok(())
    }

    /// フィールドを持つ値は RC の対象の変数に入る。定数はフィールドを持たない (docs/spec/lir.md の「verifier」)。
    pub fn fields_allowed(&self, scrutinee: Atom) -> Result<(), String> {
        match scrutinee {
            Atom::Var(var) if !self.repr(var).is_rc() => Err(format!(
                "`{}` ({}) is not reference counted, but a switch binds its fields",
                self.name(var),
                self.repr(var).name()
            )),
            Atom::Var(_) => Ok(()),
            Atom::Int(_)
            | Atom::Float(_)
            | Atom::Unit
            | Atom::Tag(_)
            | Atom::Fn(_)
            | Atom::Mask(_) => Err("a switch on a constant binds fields".to_string()),
        }
    }

    /// extern の引数の数は表の行と同じである。範囲の段と所有の段では、引数と結果の Repr と印を、直接の呼び出しと
    /// 同じく互換の位置として行と比べる (R7)。型変数の位置の `tobj` の引数と結果は、box の挿入より前は具体化した型の
    /// Repr のままである (docs/spec/lir.md の「extern の行」)。
    pub fn check_extern(&self, var: VarId, ext: ExternRef, args: &[Atom]) -> Result<(), String> {
        let row = ext.row(self.tables.c_functions);
        // `par` の行は std の宣言を型検査に結ぶだけで、呼び出しは `par` の命令になる (docs/spec/lir.md の「verifier」)
        if ext.std() == Some(Extern::Par) {
            return Err(format!("`{}` is not an extern instruction", row.name));
        }
        if args.len() != row.params.len() {
            return Err(format!(
                "`{}` takes {} arguments but is given {}",
                row.name,
                row.params.len(),
                args.len()
            ));
        }
        if !self.boundaries {
            return self.check_extern_exact(var, &row, args);
        }
        for (index, (&arg, &expected)) in args.iter().zip(row.params).enumerate() {
            if !self.passes(arg, expected) {
                return Err(format!(
                    "argument {index} of `{}` is {}, but the extern takes {}",
                    row.name,
                    self.typed_atom_text(arg),
                    expected.name()
                ));
            }
        }
        for (index, (&arg, &expected)) in args.iter().zip(row.param_marks).enumerate() {
            if !self.mark_passes(arg, expected) {
                return Err(format!(
                    "argument {index} of `{}` is {}, but the extern takes {}",
                    row.name,
                    self.marked_atom_text(arg),
                    expected.name()
                ));
            }
        }
        // 戻らない extern の束縛は位置でなく、translate が具体化した型の Repr と印を持つ
        // (docs/spec/lir.md の「戻らない extern」)
        let OpRet::Repr(ret) = row.ret else {
            return Ok(());
        };
        let repr = self.repr(var);
        if !self.compatible(repr, ret) {
            return Err(format!(
                "`{}` ({}) is bound to `{}`, which returns {}",
                self.name(var),
                self.repr_text(repr),
                row.name,
                ret.name()
            ));
        }
        self.bound_mark(var, row.ret_mark, || format!("`{}`", row.name))
    }

    /// エントリの段では、行の Repr が `tobj` でない位置の引数と結果の Repr は行と同じである。`tobj` の位置は、型変数の
    /// 位置として具体化した型の Repr のまま渡され、box の挿入が合わせる。行に構造体は現れず、構造体の型の位置は箱の
    /// `obj` なので、`obj` の位置にも構造体がそのまま渡され、box の挿入が合わせる
    /// (docs/spec/lir.md の「extern の行」)。
    fn check_extern_exact(
        &self,
        var: VarId,
        row: &FunctionRow,
        args: &[Atom],
    ) -> Result<(), String> {
        let boxed_struct =
            |repr: Repr, expected: Repr| expected == Repr::Obj && matches!(repr, Repr::Struct(_));
        for (index, (&arg, &expected)) in args.iter().zip(row.params).enumerate() {
            let struct_arg =
                matches!(arg, Atom::Var(var) if boxed_struct(self.repr(var), expected));
            if expected != Repr::TObj && !struct_arg && !arg.fits(self.vars, expected) {
                return Err(format!(
                    "argument {index} of `{}` is {}, but the extern takes {}",
                    row.name,
                    self.typed_atom_text(arg),
                    expected.name()
                ));
            }
        }
        if let OpRet::Repr(ret) = row.ret
            && ret != Repr::TObj
            && self.repr(var) != ret
            && !boxed_struct(self.repr(var), ret)
        {
            return Err(format!(
                "`{}` ({}) is bound to `{}`, which returns {}",
                self.name(var),
                self.repr_text(self.repr(var)),
                row.name,
                ret.name()
            ));
        }
        Ok(())
    }

    /// 呼び出しの結果の印 `result` は、束縛する変数の印に渡せる (V2)。`callee` は誤りの文で呼ばれる側を指す句である。
    pub fn bound_mark(
        &self,
        var: VarId,
        result: Mark,
        callee: impl FnOnce() -> String,
    ) -> Result<(), String> {
        let mark = self.mark(var);
        if Mark::passes_to(result, mark) {
            return Ok(());
        }
        Err(format!(
            "`{}` ({}) is bound to {}, which returns {}",
            self.name(var),
            mark.name(),
            callee(),
            result.name()
        ))
    }

    /// 根の基本操作はtranslateが、ほかの基本操作はEPが作る。引数の数は表の行と同じである。根の番号は表を持たないので
    /// 確かめない。
    ///
    /// 範囲の段と所有の段では、引数と結果を直接の呼び出しと同じく互換の位置として比べる(docs/spec/lir.mdの「基本操作」)。
    pub fn check_prim(&self, var: VarId, prim: &Prim, args: &[Atom]) -> Result<(), String> {
        let row = prim.row();
        let name = || prim_text(prim);
        if args.len() != row.params.len() {
            return Err(format!(
                "`prim {}` takes {} arguments but is given {}",
                name(),
                row.params.len(),
                args.len()
            ));
        }
        if !self.boundaries {
            return Ok(());
        }
        for (index, (&arg, &expected)) in args.iter().zip(row.params).enumerate() {
            if !self.passes(arg, expected) {
                return Err(format!(
                    "argument {index} of `prim {}` is {}, but the primitive takes {}",
                    name(),
                    self.typed_atom_text(arg),
                    expected.name()
                ));
            }
        }
        let repr = self.repr(var);
        if !self.compatible(repr, row.ret) {
            return Err(format!(
                "`{}` ({}) is bound to `prim {}`, which returns {}",
                self.name(var),
                self.repr_text(repr),
                name(),
                row.ret.name()
            ));
        }
        // 表の印の列は EP が自分の変数に付ける印と同じなので、ここで EP 自身を確かめる
        // (docs/spec/lir.md の「基本操作」)
        for (index, (&arg, &expected)) in args.iter().zip(row.param_marks).enumerate() {
            if !self.mark_passes(arg, expected) {
                return Err(format!(
                    "argument {index} of `prim {}` is {}, but the primitive takes {}",
                    name(),
                    self.marked_atom_text(arg),
                    expected.name()
                ));
            }
        }
        self.bound_mark(var, row.ret_mark, || format!("`prim {}`", name()))
    }

    /// `con` のフィールドの数は、コンストラクタと同じである。束縛する変数の Repr は配置の Repr と同じで、宣言した
    /// Repr が `tobj` でないフィールドの値はその Repr に収まる。`tobj` のフィールドの値は、範囲の段と所有の段で、
    /// 互換の位置として収まる (R8)。構造体を束縛する `con` は、配置の宣言でなく形と比べる (`struct_con`)。
    pub fn check_con(&self, var: VarId, ctor: Ctor, args: &[Atom]) -> Result<(), String> {
        // フィールドのないコンストラクタの値は、`#N` の1つの書き方にそろえる (docs/spec/lir.md の「ブロックの列」)
        if args.is_empty() {
            return Err(
                "a constructor value without fields is written as a tag `#N`, not `con`"
                    .to_string(),
            );
        }
        let (layout, layout_repr, constructor) = self.ctor(ctor, "a con")?;
        field_count(
            format!("a con of `{}` #{}", layout.name, ctor.tag),
            args.len(),
            constructor,
        )?;
        let repr = self.repr(var);
        if let Repr::Struct(id) = repr {
            self.struct_con(var, id, layout, ctor, args)?;
            return self.check_built(
                var,
                args,
                || format!("a con of `{}` #{}", layout.name, ctor.tag),
                "arguments",
            );
        }
        if repr != layout_repr {
            return Err(format!(
                "`{}` ({}) is bound to a con of `{}`, which is {}",
                self.name(var),
                repr.name(),
                layout.name,
                layout_repr.name()
            ));
        }
        for (index, (&arg, &declared)) in args.iter().zip(&constructor.fields).enumerate() {
            let fits = if declared == Repr::TObj {
                !self.boundaries || self.passes(arg, declared)
            } else {
                arg.fits(self.vars, declared)
            };
            if !fits {
                return Err(format!(
                    "argument {index} of a con of `{}` #{} is {}, but the layout has {}",
                    layout.name,
                    ctor.tag,
                    self.typed_atom_text(arg),
                    declared.name()
                ));
            }
        }
        self.check_built(
            var,
            args,
            || format!("a con of `{}` #{}", layout.name, ctor.tag),
            "arguments",
        )
    }

    /// 構造体の `con` は形の配置を指し、引数は形のフィールドの Repr に正確な位置として収まる。配置の宣言した Repr
    /// とは比べない (docs/spec/lir.md の「構造の規則」)。
    fn struct_con(
        &self,
        var: VarId,
        id: StructId,
        layout: &Layout,
        ctor: Ctor,
        args: &[Atom],
    ) -> Result<(), String> {
        let shape = self.tables.structs.shape(id);
        if shape.layout != ctor.layout {
            return Err(format!(
                "`{}` ({}) is bound to a con of `{}`, but its struct has the layout `{}`",
                self.name(var),
                self.repr_text(Repr::Struct(id)),
                layout.name,
                layout_text(self.tables.layouts, shape.layout)
            ));
        }
        struct_field_count(
            format!("a con of `{}` #{}", layout.name, ctor.tag),
            args.len(),
            shape,
        )?;
        for (index, (&arg, &(declared, _))) in args.iter().zip(&shape.fields).enumerate() {
            if !self.fits_exactly(arg, declared) {
                return Err(format!(
                    "argument {index} of a con of `{}` #{} is {}, but the struct has {}",
                    layout.name,
                    ctor.tag,
                    self.typed_atom_text(arg),
                    self.repr_text(declared)
                ));
            }
        }
        Ok(())
    }

    pub fn effect(&self, effect: u32) -> Result<&'a EffectInfo, String> {
        self.tables
            .effects
            .get(effect as usize)
            .ok_or_else(|| format!("effect {effect} is not in the effect table"))
    }

    /// テキストの形と同じ `名前.N`。
    pub fn name(&self, var: VarId) -> String {
        format!("{}.{}", self.vars[var.0 as usize].name, var.0)
    }

    pub fn names(&self, vars: &[VarId]) -> String {
        let names: Vec<String> = vars.iter().map(|&var| self.name(var)).collect();
        format!("[{}]", names.join(", "))
    }

    pub fn atom_text(&self, atom: Atom) -> String {
        match atom {
            Atom::Var(var) => format!("`{}`", self.name(var)),
            Atom::Int(n) => n.to_string(),
            Atom::Float(x) => x.to_string(),
            Atom::Unit => "()".to_string(),
            Atom::Tag(tag) => format!("#{tag}"),
            Atom::Fn(target) => match self.tables.functions.get(target.0 as usize) {
                Some(function) => format!("&{}", function.name),
                None => format!("&#{}", target.0),
            },
            Atom::Mask(mask) => match self.tables.masks.get(mask) {
                Some(items) => format!("mask [{}]", mask_text(self.tables.effects, items)),
                None => format!("mask #{}", mask.0),
            },
        }
    }

    /// 変数には印を添える (`` `h.1` (lin) ``)。定数は `atom_text` と同じである。
    pub fn marked_atom_text(&self, atom: Atom) -> String {
        match atom {
            Atom::Var(var) => format!("`{}` ({})", self.name(var), self.mark(var).name()),
            _ => self.atom_text(atom),
        }
    }

    /// 変数には Repr を添える (`` `c.1` (int) ``)。定数は `atom_text` と同じである。
    pub fn typed_atom_text(&self, atom: Atom) -> String {
        match atom {
            Atom::Var(var) => format!("`{}` ({})", self.name(var), self.repr_text(self.repr(var))),
            _ => self.atom_text(atom),
        }
    }

    pub fn pattern_text(&self, pattern: CasePattern) -> String {
        match pattern {
            CasePattern::Tag(tag) => format!("#{tag}"),
            CasePattern::Int(n) => n.to_string(),
            CasePattern::String(index) => format!("{:?}", self.tables.strings[index as usize]),
        }
    }
}

/// 箱を要するスカラーの Repr の名前を、文言に並べる形 (`int and enum`) にする。名前を持つ Repr のうち箱を要するもの
/// なので、規則と同じ `Repr::needs_box` から作る。
pub fn boxed_scalars(conjunction: &str) -> String {
    repr_names(|repr| repr.needs_box(), conjunction)
}

/// 名前を持つReprのうち`keep`が取るものの名前を、文言に並べる形 (`int and enum`) にする。規則と同じ述語と`REPRS`から
/// 作るので、一覧は規則からずれない。
pub fn repr_names(keep: impl Fn(&Repr) -> bool, conjunction: &str) -> String {
    let names: Vec<&str> = REPRS
        .iter()
        .filter(|repr| keep(repr))
        .map(|repr| repr.name())
        .collect();
    // `keep`は呼ぶ側ごとに決まった述語で(`needs_box`、`is_rc`、すべて)、固定の`REPRS`のどれかを取る。
    // 入力のプログラムには依らない
    let (last, rest) = names.split_last().expect("some named repr is kept");
    if rest.is_empty() {
        last.to_string()
    } else {
        format!("{} {conjunction} {last}", rest.join(", "))
    }
}

/// 構造体のフィールドの数の食い違い。配置のコンストラクタの数は `field_count` が先に比べる。
fn struct_field_count(subject: String, given: usize, shape: &StructShape) -> Result<(), String> {
    if given == shape.fields.len() {
        return Ok(());
    }
    Err(format!(
        "{subject} has {given} fields, but the struct has {}",
        shape.fields.len()
    ))
}

/// フィールドの数の食い違いを、命令の言い方 (``a con of `L` #t`` など) を主語にして報告する (R8)。
pub fn field_count(subject: String, given: usize, constructor: &LayoutCtor) -> Result<(), String> {
    if given == constructor.fields.len() {
        return Ok(());
    }
    Err(format!(
        "{subject} has {given} fields, but the constructor has {}",
        constructor.fields.len()
    ))
}
