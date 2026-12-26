//! 融合の段。handlerへの特殊化の後のプログラムの関数の関係 (直接の呼び出しと値としての参照) を凍らせ (`Graph`)、
//! 呼ばれる関数と値として参照される関数から先に、関数を1つずつ1回だけ書き換える。規則は、小さな再帰しない関数の
//! インライン化、定数で分ける`switch`の畳み込み、1本の`jump`だけが入るブロックのつなぎ、既知のコンストラクタ、
//! 既知の閉包への`apply`の書き換え、既知の閉包をフィールドに持つ`con`を受ける関数の複製、使われない純粋な`let`の
//! 削除である (docs/spec/core-ir.mdの「融合」)。
//!
//! 展開する本体は、呼び出し先の書き換えた後のコードから写す。呼び出し先のコードはそのときにはもう決まっていて、名前で
//! 決まる。展開した本体の中の呼び出しは、呼び出し先を書き換えたときに展開するかどうかを決めてあるので、呼ぶ側では
//! 展開し直さない。書き換えで生まれた呼び出し (既知の閉包への`apply`と、複製へ向けた呼び出し) だけを、呼ぶ側で
//! 新しく展開する。どの関数のコードも、その関数と呼び出し先のコードだけで決まり、プログラムのほかの関数によらない
//! (docs/spec/lir.mdの「追記」)。
//!
//! 最初の走査で展開する本体はどれも`INLINE_LIMIT`以下で、展開し直さないので、最初の走査の後の関数の大きさは、
//! 自分の直接の呼び出しの数に比例する分しか増えない。書き換えで生まれた呼び出しの展開はそうならない。展開した本体が
//! 既知の閉包への`apply`をk個持ち込めば、回ごとにk倍に育つ。そこで、この展開には関数ごとの大きさの予算
//! (`GROWTH_FACTOR`) を置く (docs/spec/core-ir.mdの「融合が止まること」)。

mod copies;
mod inline;
mod known_con;

use crate::bound::{INLINE_LIMIT, size};
use crate::scc::components;
use crate::tail::pure;
use crate::{CoreFn, FnRef, Program, Rhs, StmtKind};
use eml_extern::CFunction;
use eml_lir::{Atom, FnIdx, Layout, Structs, VarId};
use rustc_hash::{FxHashMap, FxHashSet};

use super::blocks;
use super::known::Callee;
use super::reach::reachable;
use super::specialize::Key;

/// 書き換えで生まれた呼び出し (既知の閉包への`apply`を書き換えた呼び出しと、複製に向けた呼び出し) を展開する回数の
/// 上限。展開した本体がまた既知の閉包への`apply`を持ち込むと、自分を引数に受けて呼ぶ閉包のような形で展開が終わら
/// ないためである。展開した本体が解けて同じ形の`apply`に戻る形は関数が育たず、`GROWTH_FACTOR`の予算では止まらない
/// ので、回数の上限も置く。回数は関数のコードだけで決まるので、名前が同じ関数のコードは変わらない
/// (docs/spec/lir.mdの「追記」)。
const MAX_INLINE_ROUNDS: usize = 8;

/// 書き換えで生まれた呼び出しを展開した後の関数の大きさの上限を、書き換え始めの大きさの何倍にするか。書き換え始めが
/// `INLINE_LIMIT`より小さい関数は、`INLINE_LIMIT`の大きさとして数える。回数の上限だけでは、展開した本体が既知の
/// 閉包への`apply`をk個持ち込む関数がkの`MAX_INLINE_ROUNDS`乗の大きさまで育つためである。予算は関数自身の
/// コードだけで決まるので、名前が同じ関数のコードは変わらない (docs/spec/lir.mdの「追記」)。決まった大きさでなく
/// 倍率にしたのは、大きな関数が持つ`Iter`の段の連なりのどれもを融合するためで、下限を置いたのは、数文のラムダにも
/// 展開した本体をいくつか入れるためである。8倍にした理由はdocs/implementation/benchmarks.mdの「`INLINE_LIMIT`と`GROWTH_FACTOR`」にある。
const GROWTH_FACTOR: usize = 8;

/// `fuse` に入った時点の関数の関係。
struct Graph {
    /// 直接の呼び出しの関係で、2つ以上の関数の SCC に入るか、自分を呼ぶ関数。展開しない。
    recursive: Vec<bool>,
    /// 直接の呼び出しと値としての参照 (`closure` の関数と関数の値 `&f`) を辺にした SCC の番号。番号の小さい SCC
    /// ほど先に書き換える。
    scc: Vec<usize>,
    /// 書き換える順。どの関数も、値の参照も含めて届く SCC の外の関数より後に来る。同じ SCC の中は、直接の呼び出しの
    /// 呼ばれる関数が先に来る。
    order: Vec<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    Pending,
    Active,
    Done,
}

/// 書き換えの状態。関数の表は、作った複製を後ろに足しながら持つ。書き換えている関数は表から外して空の関数を置く。
pub(super) struct Fuser<'a> {
    functions: &'a mut Vec<CoreFn>,
    layouts: &'a [Layout],
    structs: &'a Structs,
    c_functions: &'a [CFunction],
    callees: Vec<Callee>,
    graph: Graph,
    /// `fuse` に入った時点の関数の数。これより後ろは融合の段が作った複製である。
    base: usize,
    status: Vec<Status>,
    /// 元の関数は直接の呼び出しの関係で再帰するか。複製は、参照の関係で輪に入るか (`refer`)。
    recursive: Vec<bool>,
    /// 複製の輪の union-find。輪に入った複製は、同じ輪の複製と同じ代表を持つ。
    groups: Vec<usize>,
    /// 代表ごとの、輪の複製の数。
    sizes: Vec<usize>,
    /// 書き換えた後のコードを展開してよいか。書き換え終えたときに決める。
    inlinable: Vec<bool>,
    /// 引数ごとの、`con` の形について特殊化してよい位置 (`copies::con_params`)。書き換え終えたときに決める。
    con_params: Vec<copies::ConParams>,
    /// 鍵の入れ子の深さ。元の関数は 0 である。
    depths: Vec<usize>,
    copies: FxHashMap<Key, FnIdx>,
    /// 書き換えている関数。外側から順に並ぶ。複製の鎖の長さまで深くなるので、引くのは次の4つの表で行う。
    stack: Vec<usize>,
    /// 書き換えている関数の、`stack`の位置。
    positions: Vec<usize>,
    /// 代表ごとの、組の書き換えている複製の数。
    active: Vec<usize>,
    /// 代表ごとの、組の書き換えている複製のうち一番外側のものの`stack`の位置。`active`が0でないときだけ意味を持つ。
    /// 外す複製はいつも`stack`の一番上なので、組に書き換えている複製が残る間は変わらない。
    outermost: Vec<usize>,
    /// 書き換えている複製を持つ組の代表。`outermost`の順に並ぶ。`refer`が組をまとめるのはいつも`stack`の一つの位置から
    /// 上のすべての複製なので、どの組の書き換えている複製も、`stack`の複製だけを見れば続いた並びになる。
    runs: Vec<usize>,
    /// いま書き換えている元の関数の SCC。
    current: usize,
}

/// 書き換えるのは、`reachable(program, also)`が届くとする関数だけである。handlerへの特殊化は、外側のhandlerが写した
/// 複製を参照されないまま残す。`also`から届かないそうした複製 (状態を渡す形の複製) には、手間をかけない
/// (docs/spec/core-ir.mdの「融合」)。
pub(crate) fn fuse(program: &mut Program, also: impl IntoIterator<Item = FnIdx>) {
    let live = reachable(program, also);
    let graph = graph(&program.functions);
    // 呼ぶ相手の引数の数、Repr、印、包む命令は、融合で変わらない
    let callees: Vec<Callee> = program.functions.iter().map(Callee::of).collect();
    let count = program.functions.len();
    let order = graph.order.clone();
    let recursive = graph.recursive.clone();
    let mut cx = Fuser {
        functions: &mut program.functions,
        layouts: &program.layouts,
        structs: &program.structs,
        c_functions: &program.c_functions,
        callees,
        graph,
        base: count,
        status: vec![Status::Pending; count],
        recursive,
        groups: (0..count).collect(),
        sizes: vec![1; count],
        inlinable: vec![false; count],
        con_params: vec![copies::ConParams::default(); count],
        depths: vec![0; count],
        copies: FxHashMap::default(),
        stack: Vec::new(),
        positions: vec![0; count],
        active: vec![0; count],
        outermost: vec![0; count],
        runs: Vec::new(),
        current: 0,
    };
    for index in order.into_iter().filter(|&index| live[index]) {
        cx.current = cx.graph.scc[index];
        cx.fuse_from(index);
    }
}

/// 書き換えている関数1つの状態。複製は、それを求めた文の書き換えの途中で作り、その場で書き換える。複製の書き換えが
/// また複製を求めると、入れ子は複製の鎖の長さだけ深くなるので、Rustのスタックでなくフレームの列で持つ
/// (docs/implementation/architecture.mdの「再帰してよいデータ」)。
struct Frame {
    index: usize,
    function: CoreFn,
    /// 書き換えで生まれた呼び出しを展開した後の大きさの上限 (`GROWTH_FACTOR`)。
    limit: usize,
    /// 書き換えで生まれた呼び出しを展開した回数 (`MAX_INLINE_ROUNDS`)。
    rounds: usize,
    phase: Phase,
    /// いまの回で、既知の閉包への`apply`を書き換えて生まれた呼び出しの結果の変数。複製に向けた呼び出しの結果と
    /// 合わせて、回の終わりに展開の候補にする。
    pending: Vec<VarId>,
}

/// フレームの書き換えの、次に進める所。
enum Phase {
    /// 規則の回を始める。
    Round,
    /// 回の中で、呼び出しを複製に向けている。`changed`は、回の中でそこまでの規則が当たったかである。
    Redirect {
        changed: bool,
        redirect: Box<copies::Redirect>,
    },
}

/// 書き換えている間だけ関数の表に置く空の関数。書き換えている関数は再帰しないので、自分を展開しようとはしない。
/// スコープの表は空にせず、書き換える関数の表を写す (docs/spec/lir.mdの「出どころ」)。
fn placeholder(scopes: Vec<eml_lir::Scope>) -> CoreFn {
    CoreFn {
        name: String::new(),
        internal: false,
        split: None,
        yields: false,
        clause: None,
        vars: Vec::new(),
        ret: eml_lir::Repr::Unit,
        ret_mark: eml_lir::Mark::Unr,
        blocks: Vec::new(),
        scopes,
    }
}

impl Fuser<'_> {
    /// `index`から書き換える。書き換えの途中で新しい複製を作ったら、その複製のフレームを積んで先に書き換え、
    /// 書き換え終えたら、作った文から続ける。写す順が`refer`と`settled`の判断を決めるので、複製を作ったその場で
    /// 書き換える順を保つ。
    fn fuse_from(&mut self, index: usize) {
        let mut frames = vec![self.enter(index)];
        while let Some(mut frame) = frames.pop() {
            if let Some(copy) = self.advance(&mut frame) {
                frames.push(frame);
                frames.push(self.enter(copy));
                continue;
            }
            self.leave(frame);
            if let Some(Frame {
                function,
                phase: Phase::Redirect { redirect, .. },
                ..
            }) = frames.last_mut()
            {
                redirect.resume(function, self);
            }
        }
    }

    /// 関数1つの書き換えを始める。元の関数は、まず直接の呼び出しを1回の走査で展開する。複製の本体は呼び出し先の
    /// 書き換えた後のコードなので、その中の呼び出しは呼び出し先で決めてあり、展開し直さない。そのあと`advance`が、
    /// 片付け、既知のコンストラクタ、既知の閉包、複製の規則を、どれも当たらなくなるまで繰り返す。
    fn enter(&mut self, index: usize) -> Frame {
        let scopes = self.functions[index].scopes.clone();
        let mut function = std::mem::replace(&mut self.functions[index], placeholder(scopes));
        self.status[index] = Status::Active;
        self.positions[index] = self.stack.len();
        if index >= self.base {
            let root = self.root(index);
            if self.active[root] == 0 {
                self.outermost[root] = self.stack.len();
                self.runs.push(root);
            }
            self.active[root] += 1;
        }
        self.stack.push(index);
        if index < self.base {
            let chosen = |_: VarId, target: FnIdx| {
                let target = target.0 as usize;
                self.status[target] == Status::Done && self.inlinable[target]
            };
            // 最初の走査は、自分の直接の呼び出しの数に比例してしか育たないので、予算を置かない
            inline::inline_calls(
                &mut function,
                self.functions,
                self.structs,
                self.c_functions,
                &chosen,
                usize::MAX,
            );
        } else {
            self.refer_all(&function);
        }
        let limit = GROWTH_FACTOR * size(&function).max(INLINE_LIMIT);
        Frame {
            index,
            function,
            limit,
            rounds: 0,
            phase: Phase::Round,
            pending: Vec::new(),
        }
    }

    /// 規則を、どれも当たらなくなるまで繰り返す。ほとんどの規則は、`switch` や `unpack` を通る経路か `apply` か文を
    /// 減らすか、呼び出しを1回だけ複製へ向ける。引数の余る既知の閉包への `apply` の書き換えは `apply` を残すが、残る
    /// `apply` は呼び出しの結果に向き、それが既知の閉包になるのは呼び出しを展開したときだけである。展開は
    /// `MAX_INLINE_ROUNDS` 回までなので、繰り返しは止まる。展開して育つ大きさは、書き換え始めの大きさから決まる
    /// 予算 (`GROWTH_FACTOR`) までにとどめる (docs/spec/core-ir.md の「融合が止まること」)。
    ///
    /// 新しい複製を作ったら、その番号を返して止まる。複製を書き換え終えたら、`copies::Redirect::resume`の後に
    /// また呼ぶ。書き換え終えたら`None`を返す。
    fn advance(&mut self, frame: &mut Frame) -> Option<usize> {
        loop {
            match &mut frame.phase {
                Phase::Round => {
                    let function = &mut frame.function;
                    let mut changed = blocks::fold_constant_switches(function);
                    blocks::prune(function);
                    // つなげたブロックの引数を定数で置き換えると、つなげなかったブロックの `switch` も定数で分けることがある
                    if blocks::merge_jumps(function) {
                        changed = true;
                        blocks::fold_constant_switches(function);
                        blocks::prune(function);
                    }
                    changed |= known_con::resolve_known(function, self.structs);
                    // 解いた `switch` のほかの行き先は、開いて消した `con` をまだ使っているので、jump threading の前に落とす
                    blocks::prune(function);
                    changed |= known_con::thread_jumps(function, self.structs);
                    blocks::prune(function);
                    let (rewritten, produced) =
                        known_con::call_known_closures(function, self.structs, &self.callees);
                    changed |= rewritten;
                    frame.pending = produced;
                    frame.phase = Phase::Redirect {
                        changed,
                        redirect: Box::new(copies::Redirect::new(function)),
                    };
                }
                Phase::Redirect { changed, redirect } => {
                    let redirected = match redirect.step(&mut frame.function, self) {
                        copies::Step::Copy(copy) => return Some(copy),
                        copies::Step::Done(redirected) => redirected,
                    };
                    let mut changed = *changed;
                    changed |= !redirected.is_empty();
                    let mut produced = std::mem::take(&mut frame.pending);
                    produced.extend(redirected);
                    changed |= self.inline_produced(frame, produced);
                    changed |= drop_dead_pure_lets(&mut frame.function, self.c_functions);
                    if !changed {
                        return None;
                    }
                    frame.phase = Phase::Round;
                }
            }
        }
    }

    /// 書き換えで生まれた呼び出しを、回数と大きさの予算の中で展開する。展開したかを返す。
    fn inline_produced(&mut self, frame: &mut Frame, produced: Vec<VarId>) -> bool {
        if produced.is_empty() || frame.rounds >= MAX_INLINE_ROUNDS {
            return false;
        }
        let produced: FxHashSet<VarId> = produced.into_iter().collect();
        let chosen = |var: VarId, target: FnIdx| {
            produced.contains(&var) && self.inlinable_from_here(target.0 as usize)
        };
        if !inline::inline_calls(
            &mut frame.function,
            self.functions,
            self.structs,
            self.c_functions,
            &chosen,
            frame.limit,
        ) {
            return false;
        }
        frame.rounds += 1;
        // 展開した本体が参照する複製も、この関数から参照する
        self.refer_all(&frame.function);
        true
    }

    /// 書き換え終えた関数を表に戻し、展開と複製の判断を決める。
    fn leave(&mut self, frame: Frame) {
        let Frame {
            index,
            mut function,
            ..
        } = frame;
        self.stack.pop();
        if index >= self.base {
            let root = self.root(index);
            self.active[root] -= 1;
            if self.active[root] == 0 {
                let run = self.runs.pop();
                debug_assert_eq!(run, Some(root), "the top copy belongs to the top run");
            }
        }
        self.status[index] = Status::Done;
        // 複製は、自分を直接呼ぶときだけ再帰する。値として自分を参照するだけの複製 (`Iter` の次の状態に自分の閉包を
        // 入れる `map` の写し) は、書き換え終えればコードが決まり、展開しても展開した本体は展開し直さない
        let recursive = if index < self.base {
            self.recursive[index]
        } else {
            references(&function, false).contains(&index)
        };
        // 展開の手間は本体の表の大きさにも比例するので、消した文だけが使っていた変数とスコープを除く。残すと、数文に
        // 縮んだ関数を展開するたびに、書き換える前の大きさの分の手間がかかる (docs/spec/core-ir.mdの「融合」)
        function.compact_vars();
        function.compact_scopes();
        self.inlinable[index] = !recursive && inline::inlinable(&function);
        self.con_params[index] = copies::con_params(&function, FnIdx(index as u32), &self.callees);
        self.functions[index] = function;
    }

    /// いま書き換えている関数から複製`target`への参照を記録する。参照で輪ができたら、輪の複製を1つの組にまとめる。
    /// 輪ができるのは、`target`を書き換えているか、`target`の組に書き換えている複製があるときである。書き換えている
    /// 複製は、書き換えの途中で作った複製から参照の連なりで届くので、そこからいまの関数までの書き換えている複製が
    /// どれも輪に入る。値として自分を参照するだけの複製も、1つの複製の組になる。
    ///
    /// 参照は書き換えている関数だけが作り、書き換え終えた関数のコードは変わらないので、輪は、輪を閉じる参照を作った
    /// ときに必ず見つかる。書き換えている複製を含む組は、輪のどの複製を先に作ったかで、まだ書き換えていない所が
    /// 変わる。そこで、その組の複製は読まない (`settled`)。書き換えている複製を含まなくなった組は、もう変わらない。
    /// そのため、どの複製のコードも名前で決まる (docs/spec/lir.mdの「追記」)。
    fn refer(&mut self, target: usize) {
        if target < self.base {
            return;
        }
        let root = self.root(target);
        let from = if self.status[target] == Status::Active {
            Some(self.positions[target])
        } else if self.recursive[target] {
            self.active_member(root)
        } else {
            None
        };
        let Some(from) = from else {
            return;
        };
        // `from`から上の書き換えている複製は、`target`の組の並びと、`runs`でその上にある組の並びである。上の組を1つずつ
        // 外してまとめるので、どの組も外すのは1回だけである。まとめた組の複製はどれも再帰するので、印を付けるのは、
        // まだまとめていない1つだけの組の複製と`from`の複製だけでよい
        self.recursive[self.stack[from]] = true;
        let mut merged = root;
        while let Some(&top) = self.runs.last()
            && top != root
        {
            self.runs.pop();
            self.recursive[self.stack[self.outermost[top]]] = true;
            merged = self.union(merged, top);
        }
        debug_assert_eq!(
            self.runs.last(),
            Some(&root),
            "the target's group has a run"
        );
        if let Some(last) = self.runs.last_mut() {
            *last = merged;
        }
    }

    /// 書き換えている複製を持つ2つの組をまとめ、新しい代表を返す。代表は大きい方の組のものにし、`root`の道を短く保つ。
    /// どちらの代表を選んでも組の分け方は同じなので、コードは変わらない。
    fn union(&mut self, a: usize, b: usize) -> usize {
        let (root, member) = if self.sizes[b] > self.sizes[a] {
            (b, a)
        } else {
            (a, b)
        };
        self.groups[member] = root;
        self.sizes[root] += self.sizes[member];
        self.outermost[root] = self.outermost[root].min(self.outermost[member]);
        self.active[root] += self.active[member];
        root
    }

    fn root(&self, mut function: usize) -> usize {
        while self.groups[function] != function {
            function = self.groups[function];
        }
        function
    }

    /// 代表が `root` の組の、書き換えている複製のうち一番外側のもののスタックの位置。
    fn active_member(&self, root: usize) -> Option<usize> {
        (self.active[root] > 0).then(|| self.outermost[root])
    }

    /// `function` のコードが参照する複製を、どれも参照する (`refer`)。
    fn refer_all(&mut self, function: &CoreFn) {
        for target in references(function, true) {
            self.refer(target);
        }
    }

    /// 書き換えで生まれた呼び出しや鍵の閉包の関数として、コードを読んでよい関数か (`settled`) で、展開してよいもの。
    /// 2つ以上の複製の輪に入る複製は、展開しない。決定性のためには要らない。書き換えている複製を含まなくなった組は、
    /// もう育たないので、そのコードは名前で決まる。展開すると、展開した本体が輪の次の複製の閉包を持ち込み、引く側の
    /// 複製が輪の複製の数だけできる。標準ライブラリの `Iter` の段はどれも自分だけを参照するので、安全側にそこまでに
    /// とどめた (docs/spec/core-ir.md の「融合が止まること」)。
    fn inlinable_from_here(&self, target: usize) -> bool {
        self.settled(target)
            && self.inlinable[target]
            && (target < self.base || self.sizes[self.root(target)] == 1)
    }

    /// 書き換え終えていて、そのコードが名前で決まる関数か。元の関数は、いま書き換えている関数と違う SCC に入るときだけ
    /// である。同じ SCC の中の書き換えの順はプログラムによって変わるので、同じ SCC の関数を読むと、コードが順によって
    /// 変わる。ただし直接の呼び出しの呼ばれる関数は先に書き換えるので、最初の展開 (`enter`) はそれを読んでよい。
    /// 複製は、組に書き換えている複製がないときだけである (`refer`)。
    fn settled(&self, target: usize) -> bool {
        self.status[target] == Status::Done
            && if target < self.base {
                self.graph.scc[target] != self.current
            } else {
                !self.recursive[target] || self.active_member(self.root(target)).is_none()
            }
    }
}

/// 使われない純粋な `let` を消す。展開した本体が返す値を呼ぶ側が捨てる所で、値を作るだけの
/// 文が残るためである。純粋の規則は EP と同じ `crate::tail::pure` で、消しても評価の順と実行時エラーは変わらない。
/// 定義は使う位置を支配し、辺は番号の大きいブロックへ向かうので、ブロックを後ろから、文を後ろから見れば、`let` を
/// 見る時点でその変数の使いはすべて見終わっている。消すたびに使いの数を減らせば、1回で、消した `let` だけが使って
/// いた束縛も消える (LIR の縮約の `remove_dead_lets` と同じ形)。
fn drop_dead_pure_lets(function: &mut CoreFn, c_functions: &[CFunction]) -> bool {
    let mut uses = vec![0usize; function.vars.len()];
    for block in &function.blocks {
        let mut count = |atom: Atom| {
            if let Atom::Var(var) = atom {
                uses[var.0 as usize] += 1;
            }
        };
        block
            .stmts
            .iter()
            .for_each(|stmt| stmt.kind.for_each_atom(&mut count));
        block.term.kind.for_each_atom(&mut count);
    }
    let mut dropped = false;
    for block in function.blocks.iter_mut().rev() {
        let mut keep = vec![true; block.stmts.len()];
        for (position, stmt) in block.stmts.iter().enumerate().rev() {
            if let StmtKind::Let { var, rhs } = &stmt.kind
                && uses[var.0 as usize] == 0
                && (pure(rhs, c_functions) || drops_constant(rhs))
            {
                keep[position] = false;
                rhs.for_each_atom(|atom| {
                    if let Atom::Var(used) = atom {
                        uses[used.0 as usize] -= 1;
                    }
                });
            }
        }
        if keep.contains(&false) {
            dropped = true;
            let mut keep = keep.into_iter();
            block.stmts.retain(|_| keep.next() == Some(true));
        }
    }
    dropped
}

/// 定数の `drop`。定数はヒープの参照を持たないので、捨てても何も起きない。translate が葉で捨てる `Unr` でない値は、
/// 既知のコンストラクタを解くと、フィールドのない定数 (`None` の `#0`) に置き換わる。
fn drops_constant(rhs: &Rhs) -> bool {
    matches!(rhs, Rhs::Drop(atom) if !matches!(atom, Atom::Var(_)))
}

/// 直接の呼び出しの関係で再帰する関数と、値の参照も辺にした SCC と、書き換える順。
fn graph(functions: &[CoreFn]) -> Graph {
    let direct: Vec<Vec<usize>> = functions
        .iter()
        .map(|function| references(function, false))
        .collect();
    let values: Vec<Vec<usize>> = functions
        .iter()
        .map(|function| references(function, true))
        .collect();
    let count = functions.len();
    let mut recursive = vec![false; count];
    let mut position = vec![0; count];
    let mut next = 0;
    for members in components(&direct) {
        if members.len() > 1 || direct[members[0]].contains(&members[0]) {
            for &member in &members {
                recursive[member] = true;
            }
        }
        for member in members {
            position[member] = next;
            next += 1;
        }
    }
    let mut scc = vec![0; count];
    for (index, members) in components(&values).into_iter().enumerate() {
        for member in members {
            scc[member] = index;
        }
    }
    let mut order: Vec<usize> = (0..count).collect();
    order.sort_unstable_by_key(|&function| (scc[function], position[function]));
    Graph {
        recursive,
        scc,
        order,
    }
}

/// 関数のコードが参照する関数。`values` なら `closure` の関数と関数の値 `&f` も含める。
fn references(function: &CoreFn, values: bool) -> Vec<usize> {
    let mut targets = Vec::new();
    function.for_each_fn_ref(|target, kind| {
        if values || kind == FnRef::Direct {
            targets.push(target.0 as usize);
        }
    });
    targets.sort_unstable();
    targets.dedup();
    targets
}

#[cfg(test)]
mod tests {
    use super::fuse;
    use eml_lir::FnIdx;

    /// どこからも届かない関数は書き換えない。`also`に渡した関数は、届かなくても書き換える。
    #[test]
    fn a_function_nothing_reaches_is_left_alone() {
        let text = "\
entry main
fn main() -> int {
  let r.0: int = call one()
  return r.0
}
fn one() -> int {
  return 1
}
fn left() -> int {
  let r.0: int = call one()
  return r.0
}
";
        let rewritten = |also: &[FnIdx]| -> Vec<bool> {
            let source = crate::text::read(text).unwrap_or_else(|error| panic!("{error}"));
            let mut program = source.clone();
            fuse(&mut program, also.iter().copied());
            let pairs = source.functions.iter().zip(&program.functions);
            pairs.map(|(before, after)| before != after).collect()
        };
        assert_eq!(rewritten(&[]), [true, false, false]);
        assert_eq!(rewritten(&[FnIdx(2)]), [true, false, true]);
    }
}
