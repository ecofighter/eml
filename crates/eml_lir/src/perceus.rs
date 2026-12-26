//! Perceus の `dup` / `decref` / `release` の挿入 (docs/spec/lir.md の「Perceus」)。値を消費する使いを所有権の移動
//! として扱い、後でも使う変数を複製し、使わなくなった変数をできるだけ早く捨てる。対象は RC の対象 (`Repr::is_rc`) の
//! 変数だけである。
//!
//! `switch`と`unpack`のフィールドは値から借りて始まり、持ち主を所有している間は借りたままである。持ち主がまだ要る
//! 間に消費するなら、使いごとに`dup`を1つ置く。所有を取るのは、持ち主の所有が終わる所だけである。持ち主の最後の
//! 参照を消費した後も生きているか、持ち主を貸さずにその最後の参照を消費する命令が貸すとき、保持されている持ち主に
//! 属して、消費されるか、呼び出しの後で生きているかその呼び出しに貸されるか、持ち主が生きていない`jump`の行き先で
//! 生きているとき、保持されている持ち主に属する変数のどれかが`switch`の2つ以上の行き先で生きるときである。
//! 持ち主がその命令で要るならフィールドを`dup`し、要らないなら持ち主を`release`で解いて
//! フィールドを受け取る(docs/spec/lir.mdの「所有を取る時点」)。こうすると、分解した後に使わない持ち主のフィールドは
//! `dup`されず、`Lin`の物体の参照は1つのまま保たれる。合流点で借りている変数は持ち主が合流点で生きている変数に
//! 限られるので、合流点の状態はブロックだけで決まる。
//!
//! 貸されたブロックの引数とそれから分解したフィールドは、呼んだ側から借りたまま使う。所有にせず、消費する使いごとに
//! `dup`を1つ置く (docs/spec/lir.mdの「Perceus」)。
//!
//! ブロックを番号の順に1回たどる。各ブロックでは、生存解析が記録した各文の後の生存集合を読み、前から所有の集合を
//! 持って命令を足す。

use rustc_hash::{FxHashMap, FxHashSet};

use crate::liveness::{Vars, counted, live_after_stmts, live_after_term};
use crate::liveset::{LiveSets, MapId, SetId};
use crate::{
    At, Atom, BlockId, Call, CasePattern, Ctor, Layout, Lends, LirFn, Mark, Prim, Program, Repr,
    Rhs, ScopeId, Stmt, StmtKind, Term, TermKind, VarId, VarInfo,
};

/// 変換と contract の後に、プログラム全体に1回だけかける。入力は RC の命令を持たない。
pub fn perceus(program: &mut Program) {
    let callees = program.lends();
    for function in &mut program.functions {
        let lends = Lends::new(&program.c_functions, &callees, function);
        insert_rc(function, &program.layouts, lends);
    }
}

fn insert_rc(function: &mut LirFn, layouts: &[Layout], lends: Lends) {
    // 生存は所有しうる変数(`counted`)の上で求める。エントリで手放す変数を生存集合の差で求めるので、ほかの変数が
    // 集合にあると、差がそれらの変数の数だけ手間を取り、何も出さずに時間が2乗になる(docs/spec/lir.mdの「Perceus の
    // 時間」)。振り分けのパスも同じ`counted`で数えるので、その見積もりはここで手放す数と同じ変数の上にある
    let counted = counted(function);
    let vars = Vars::Counted(&counted);
    let mut sets = LiveSets::default();
    let (live_in, mut live_after) = live_after_stmts(function, vars, &mut sets);
    let unboxed = function.struct_boxes();
    let mut fields = Fields {
        sets,
        layouts,
        lends,
        rc: function.vars.iter().map(|var| var.repr.is_rc()).collect(),
        marks: function.vars.iter().map(|var| var.mark).collect(),
        unboxed,
        parent: vec![None; function.vars.len()],
        owner: vec![None; function.vars.len()],
        drops: Vec::new(),
        at: At::unplaced(ScopeId::ROOT),
    };
    // 行き先のエントリの状態。`switch`の行き先には、その`switch`の辺1本だけが入る(R3)。行き先は`switch`の
    // ブロックを前からたどり終えた状態を引き継ぐ。合流するブロックの所有と写像は、入るどの`jump`の後のものとも
    // 等しい。oから借りた変数はoを持つ間は借りたままなので、合流点で借りている変数は、持ち主が合流点で生きている
    // 変数に限られるためである(docs/spec/lir.mdの「所有を取る時点」)。そこで、最初の`jump`の後の所有と写像をIDで
    // 引き継ぎ、引数を足す。生存集合から求め直すと、多くの値が多くの合流にわたって生きるとき、時間が2乗になる
    // (docs/spec/lir.mdの「Perceus の時間」)。どちらも、行き先に着くまでここに置く。
    // どの`jump`でも同じになるのは、変数の持ち主が定義の所で1回だけ決まり、後で変わらないためでもある。決めるのは
    // `block.borrowed`と`Fields::bind`で、呼んだ側が支える値のフィールドは`Owner::Entry`を受け継ぐ。`jump`の後で生きている変数の定義は、その`jump`を
    // 支配する(R5、R6、R2)。そのため、どの変数の持ち主も`jump`より前に決まっている
    let mut entries: FxHashMap<BlockId, State> = FxHashMap::default();
    for index in 0..function.blocks.len() {
        let id = BlockId(index as u32);
        let after_term = live_after_term(
            function,
            &function.blocks[index].term,
            &live_in,
            &mut fields.sets,
        );
        let block = &mut function.blocks[index];
        for &param in &block.borrowed {
            fields.owner[param.0 as usize] = Some(Owner::Entry);
        }
        // エントリのブロックは、呼んだ側から借りた変数を除いて、生きている変数と引数を1つずつ所有して始まり、借りた
        // 変数を持たない。合流するブロックも、引き継いだ所有に、借りていない引数を足す
        let mut state = entries.remove(&id).unwrap_or_else(|| {
            let owned = fields.owned(fields.sets.iter(live_in[index]).collect::<Vec<_>>());
            State::start(owned)
        });
        for &param in &block.params {
            if fields.rc(param) && !fields.lent_by_caller(param) {
                state.owned = fields.sets.insert(state.owned, param);
                state.live = fields.sets.insert(state.live, param);
            }
        }
        let mut live = live_in[index];
        let mut stmts = Vec::with_capacity(block.stmts.len());
        fields.at = block.stmts.first().map_or(block.term.at, |stmt| stmt.at);
        fields.enter(&mut state, live, &mut stmts);
        let after = std::mem::take(&mut live_after[index]);
        for (stmt, after) in std::mem::take(&mut block.stmts).into_iter().zip(after) {
            debug_assert!(
                !matches!(
                    &stmt.kind,
                    StmtKind::Dup(_)
                        | StmtKind::Decref(_)
                        | StmtKind::Release { .. }
                        | StmtKind::DropToken(_)
                ),
                "Perceus runs once on code without RC instructions"
            );
            live = after;
            fields.stmt(&mut state, stmt, live, &mut stmts);
        }
        state.live = live;
        fields.term(&mut state, &block.term, after_term, &live_in, &mut stmts);
        block.stmts = stmts;
        if let TermKind::Jump { target, args: _ } = block.term.kind {
            let entry = entries
                .entry(target)
                .or_insert_with(|| State::join(state.owned, state.lent, after_term));
            debug_assert_eq!(
                entry.owned, state.owned,
                "every jump to a join leaves the same owned set"
            );
            debug_assert_eq!(
                entry.lent, state.lent,
                "every jump to a join leaves the same borrowed variables"
            );
        }
        entries.extend(fields.switch_entries(&state, &block.term, &live_in));
    }
    // `counted`と`Fields::bind`の持ち主は、呼んだ側から借りた変数を別々に決める。2つがずれると生存集合が所有しうる
    // 変数を落とすので、debugのビルドで同じ集合であることを確かめる
    if cfg!(debug_assertions) {
        for (index, info) in function.vars.iter().enumerate() {
            let var = VarId(index as u32);
            debug_assert_eq!(
                counted.contains(var),
                fields.rc(var) && !fields.lent_by_caller(var),
                "`counted` and Perceus agree on whether {} is lent by the caller",
                info.name,
            );
        }
    }
    function.vars.append(&mut fields.drops);
}

/// 経路ごとの状態(docs/spec/lir.mdの「経路ごとの状態」)。借用は「持ち主を持ち、所有に入っていない」ことから決まる。
/// どれも`Fields::sets`の持続する集合か写像のIDなので、`switch`の行き先へは4つのIDを写すだけである。
#[derive(Clone, Copy)]
struct State {
    owned: SetId,
    /// 持ち主ごとの、それに属する生きている変数。空になった持ち主は除く。属する変数を生存集合から探すと、命令ごとの
    /// 手間が生存集合の大きさに比例し、全体で2乗になるので、持ち主から引けるようにする
    /// (docs/spec/lir.md の「Perceus の時間」)。
    lent: MapId,
    /// 保持している持ち主。所有していて生きておらず、`lent`に属する変数を持つ。呼び出しと`switch`の前で解く持ち主を
    /// `lent`の全体を歩かずに選ぶために持つ
    held: SetId,
    /// 状態の位置で生きている変数。ブロックの終端では終端の前の生存集合である。行き先のエントリで手放す変数を、この
    /// 集合とエントリの生存集合の差として、死ぬ変数の数に比例する手間で求める
    live: SetId,
}

impl State {
    /// 関数のエントリの状態。所有だけで始まり、借りた変数も保持もない。所有がその位置の生存集合である。
    fn start(owned: SetId) -> State {
        State {
            owned,
            lent: MapId::EMPTY,
            held: SetId::EMPTY,
            live: owned,
        }
    }

    /// 合流するブロックの状態。最初に入る`jump`の後の所有と写像を受け継ぐ。`live`は行き先のエントリの生存集合から
    /// 引数を除いたもので、借りた変数も含む。保持はない。`jump`の前で保持している持ち主をすべて解くためである。
    fn join(owned: SetId, lent: MapId, live: SetId) -> State {
        State {
            owned,
            lent,
            held: SetId::EMPTY,
            live,
        }
    }
}

/// フィールドの変数の出どころ。分解した値 (親)、コンストラクタ、位置 (スロット) である。
#[derive(Clone, Copy)]
struct Parent {
    value: VarId,
    ctor: Ctor,
    slot: usize,
}

/// 借りた変数の参照を持つもの。`Entry`は呼んだ側で、貸されたブロックの引数と、それから束縛したフィールドがこれを持つ。
/// 参照はこのフレームより下のフレームが持つので、そういう変数は所有にならず、どの持ち主にも属さない
/// (docs/spec/lir.mdの「経路ごとの状態」)。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Owner {
    Var(VarId),
    Entry,
}

/// 関数全体の表。変数は関数の中で1回だけ定義される (R5) ので、束縛の位置で1回書けばよい。
struct Fields<'a> {
    /// 生存集合と状態の集合のアリーナ
    sets: LiveSets,
    layouts: &'a [Layout],
    lends: Lends<'a>,
    rc: Vec<bool>,
    marks: Vec<Mark>,
    /// 構造体の`unbox`が読む箱。箱は構造体の変数の印を持ち、`lin`か`poly`なら`decref`できない (V1) ので、
    /// 手放す所で`drop`にする。名前を書いて解く`release`には印を付ける。コード生成がダミーを受けても何もしない形に
    /// するためである (docs/spec/lir.mdの「ダミーの値」)。
    unboxed: Vec<bool>,
    parent: Vec<Option<Parent>>,
    /// 束縛の時点の持ち主。verifier と同じく、親が所有されていれば親、そうでなければ親の持ち主である
    /// (docs/spec/lir.md の「verifier」)。後で親が所有になっても変えない。
    owner: Vec<Option<Owner>>,
    /// `unr`でない変数を手放す`drop` (`Fields::drop`)が束縛する`unit`の変数。関数の変数の表の後ろに足す。
    drops: Vec<VarInfo>,
    /// RC の命令を入れている文か終端の出どころ。入れる命令が受け継ぐ。ブロックのエントリでは、ブロックの最初の文か
    /// 終端のものである (docs/spec/lir.mdの「出どころ」)。
    at: At,
}

/// ある命令で必要な変数。命令の後で生きている変数と、命令が使う (消費するか読む) 変数である。
struct Need<'n> {
    live: SetId,
    used: &'n [VarId],
}

impl Need<'_> {
    fn contains(&self, sets: &LiveSets, var: VarId) -> bool {
        sets.contains(self.live, var) || self.used.contains(&var)
    }
}

impl Fields<'_> {
    fn rc(&self, var: VarId) -> bool {
        self.rc[var.0 as usize]
    }

    /// `vars`のうち、所有して始まる変数(RCの対象で、呼んだ側から借りていない変数)の集合。
    fn owned(&mut self, vars: Vec<VarId>) -> SetId {
        let mut owned = SetId::EMPTY;
        for var in vars {
            if self.rc(var) && !self.lent_by_caller(var) {
                owned = self.sets.insert(owned, var);
            }
        }
        owned
    }

    /// 変数の持ち主。呼んだ側から借りた変数は持ち主の変数を持たない。
    fn owner(&self, var: VarId) -> Option<VarId> {
        match self.owner[var.0 as usize] {
            Some(Owner::Var(owner)) => Some(owner),
            Some(Owner::Entry) | None => None,
        }
    }

    fn lent_by_caller(&self, var: VarId) -> bool {
        self.owner[var.0 as usize] == Some(Owner::Entry)
    }

    fn parent(&self, var: VarId) -> Parent {
        self.parent[var.0 as usize].expect("a borrowed variable is a field")
    }

    fn borrowed(&self, owned: SetId, var: VarId) -> bool {
        self.rc(var) && self.owner(var).is_some() && !self.sets.contains(owned, var)
    }

    /// 命令が消費する借りた変数`var`が、借りたままでいるか。持ち主oがその命令で必要なら、`dup`はoをまだ所有して
    /// いる間に置けるので、消費する使いごとに`dup`を1つ置き、状態は変えない(docs/spec/lir.mdの「所有を取る時点」の
    /// 1.)。命令がoの最後の参照を消費するときに`var`を所有にするかは、規則4.が決める。
    fn stays_borrowed(&self, state: &State, var: VarId, need: &Need) -> bool {
        self.borrowed(state.owned, var)
            && self
                .owner(var)
                .is_some_and(|owner| need.contains(&self.sets, owner))
    }

    /// `fields` はフィールドの位置と変数の組で、構造体の `unbox` は読まない位置を飛ばす。
    fn bind(
        &mut self,
        owned: SetId,
        value: VarId,
        ctor: Ctor,
        fields: impl Iterator<Item = (usize, VarId)>,
    ) {
        let owner = if self.sets.contains(owned, value) {
            Some(Owner::Var(value))
        } else {
            self.owner[value.0 as usize]
        };
        for (slot, field) in fields {
            self.parent[field.0 as usize] = Some(Parent { value, ctor, slot });
            self.owner[field.0 as usize] = owner;
        }
    }

    /// 束縛したフィールドのうち、生きている RC の対象を、借りた変数として持ち主に属させる。
    fn lend(&mut self, state: &mut State, fields: impl Iterator<Item = VarId>, live: SetId) {
        for field in fields {
            if self.rc(field)
                && self.sets.contains(live, field)
                && let Some(owner) = self.owner(field)
            {
                let vars = self.sets.get_set(state.lent, owner);
                let vars = self.sets.insert(vars, field);
                state.lent = self.sets.put_set(state.lent, owner, vars);
            }
        }
    }

    /// 借りた変数が死んだか所有になったので、持ち主に属する変数から除く。
    fn unlend(&mut self, state: &mut State, var: VarId) {
        if let Some(owner) = self.owner(var) {
            let vars = self.sets.get_set(state.lent, owner);
            if !vars.is_empty() {
                let vars = self.sets.remove(vars, var);
                state.lent = self.sets.put_set(state.lent, owner, vars);
            }
        }
    }

    /// 所有していて`live`にない`var`を、属する生きている変数がなければ状態から除き、あれば保持する。除いたら真を返し、
    /// 呼ぶ側が`var`を手放す命令を置く。
    fn settle(&mut self, state: &mut State, var: VarId, live: SetId) -> bool {
        if !self.sets.contains(state.owned, var) || self.sets.contains(live, var) {
            return false;
        }
        let free = self.sets.get_set(state.lent, var).is_empty();
        if free {
            state.owned = self.sets.remove(state.owned, var);
            state.held = self.sets.remove(state.held, var);
        } else {
            state.held = self.sets.insert(state.held, var);
        }
        free
    }

    /// ブロックのエントリで、所有していて死んでいる変数 (使わない引数、ほかの行き先だけが使う変数、フィールドを使わない
    /// scrutinee) を番号の順に捨てる。生きている変数が属している変数は、保持して後で手放す。
    /// 死ぬ変数は、状態の位置の生存集合とエントリの生存集合の差で求める。どちらの集合も所有しうる変数だけを持つので、
    /// 時間は辺で死ぬ変数の数に比例し、生存集合の大きさにも持ち主の数にもよらない(docs/spec/lir.mdの「Perceus の時間」)。
    fn enter(&mut self, state: &mut State, live: SetId, out: &mut Vec<Stmt>) {
        let dead = self.sets.difference(state.live, live);
        let dead: Vec<VarId> = self.sets.iter(dead).collect();
        let mut candidates = Vec::new();
        for var in dead {
            if self.sets.contains(state.owned, var) {
                candidates.push(var);
            } else if self.borrowed(state.owned, var) {
                self.unlend(state, var);
                candidates.extend(self.owner(var));
            }
        }
        candidates.sort_unstable();
        candidates.dedup();
        for var in candidates {
            if self.settle(state, var, live) {
                self.discard(var, out);
            }
        }
        state.live = live;
    }

    /// 所有していて、属する生きている変数のない `var` を手放す。構造体の `unbox` の箱で `unr` でないものは `drop` に
    /// する。葉を借りていた箱だが、ここでは生きている葉がないので、箱ごと手放してよい
    /// (docs/spec/lir.md の「Perceus」)。
    fn discard(&mut self, var: VarId, out: &mut Vec<Stmt>) {
        if self.unboxed[var.0 as usize] {
            self.drop(var, out);
        } else {
            out.push(Stmt::new(self.at, StmtKind::Decref(var)));
        }
    }

    /// `var`の参照を1つ手放す。`unr`なら`decref`で、そうでなければ`drop`で手放す。V1は`unr`でない変数の`decref`を
    /// 拒むためである。手放してよいことは呼ぶ側が知っている。
    fn drop(&mut self, var: VarId, out: &mut Vec<Stmt>) {
        if self.marks[var.0 as usize] == Mark::Unr {
            out.push(Stmt::new(self.at, StmtKind::Decref(var)));
            return;
        }
        let unit = VarId((self.rc.len() + self.drops.len()) as u32);
        self.drops.push(VarInfo {
            name: "u".to_string(),
            repr: Repr::Unit,
            mark: Mark::Unr,
        });
        out.push(Stmt::new(
            self.at,
            StmtKind::Let {
                var: unit,
                rhs: Rhs::Drop(Atom::Var(var)),
            },
        ));
    }

    /// 文の前に所有を取る命令と消費の数の `dup` を、文の後に死んだ所有の `decref` を置く。`live` は文の後で生きている
    /// 変数である。
    fn stmt(&mut self, state: &mut State, stmt: Stmt, live: SetId, out: &mut Vec<Stmt>) {
        self.at = stmt.at;
        let used = vars(|f| stmt.kind.for_each_atom(f));
        let need = Need { live, used: &used };
        // 呼んだ側から借りた変数と、持ち主がこの文の後も所有されている借りた変数は、所有にしない。消費する使いごとに
        // `dup`を1つ文の直前に置き、所有の数を持つのをその文の中だけにする(docs/spec/lir.mdの「Perceus」、
        // 「所有を取る時点」の1.)
        let all = self.consumed(|f| stmt.kind.for_each_consumed(&self.lends, f));
        let (by_caller, consumed): (Vec<VarId>, Vec<VarId>) = all
            .iter()
            .copied()
            .partition(|&var| self.lent_by_caller(var) || self.stays_borrowed(state, var, &need));
        // 借りる変数を同じ文が消費もするなら、文の後も生きているとみなす。借用は文の間じゅう続くので、消費に渡す参照とは
        // 別に1つ要り、文の後の `decref` がその参照を手放す (docs/spec/lir.md の「extern の借用」)
        let lent = self.consumed(|f| stmt.kind.for_each_lent(&self.lends, f));
        let is_live = |sets: &LiveSets, var: VarId| sets.contains(live, var);
        // 消費する変数のほかに、所有を取るのは次の変数である。持ち主の最後の参照をこの文が消費した後も生きている、
        // その持ち主に属する変数と、持ち主を貸さないこの文が貸す、その持ち主に属する変数。呼び出しの後で生きているか、
        // 呼び出しが貸す、保持されている持ち主に属する変数。2つ目は、呼ばれる側が貸された変数を読む前に、消費した
        // 持ち主を解放しうるためで、文の後の`decref`が貸した分を手放す。3つ目は持ち主を呼び出しの前に解き、貸すだけの
        // 変数は呼び出しの後で手放す。保持されている持ち主が呼び出しをまたぐと、死んだ兄弟のフィールドも
        // 残り、末尾でない再帰で段ごとに溜まるためである (docs/spec/lir.mdの「所有を取る時点」)
        let mut take = consumed.clone();
        for var in &consumed {
            if self.sets.contains(state.owned, *var)
                && !is_live(&self.sets, *var)
                && let vars = self.sets.get_set(state.lent, *var)
                && !vars.is_empty()
            {
                let last = !lent.contains(var);
                take.extend(
                    self.sets
                        .iter(vars)
                        .filter(|var| is_live(&self.sets, *var) || (last && lent.contains(var))),
                );
            }
        }
        if matches!(
            stmt.kind,
            StmtKind::Let {
                rhs: Rhs::Call(_),
                ..
            } | StmtKind::LetMany { .. }
        ) {
            // 必要でない持ち主は、どれも保持されている。命令の前で生きていないためである。そこで`lent`の全体でなく
            // 保持している持ち主を歩く。どれも呼び出しの前で解くので、歩く手間は出す命令で払われる
            for owner in self.sets.iter(state.held).collect::<Vec<_>>() {
                debug_assert!(
                    !need.contains(&self.sets, owner),
                    "a held owner is not needed"
                );
                let vars = self.sets.get_set(state.lent, owner);
                take.extend(
                    self.sets
                        .iter(vars)
                        .filter(|var| is_live(&self.sets, *var) || lent.contains(var)),
                );
            }
        }
        self.take(state, take, &need, out);
        out.extend(
            dups(consumed.clone(), &|var| is_live(&self.sets, var), &lent)
                .into_iter()
                .chain(by_caller)
                .map(|var| Stmt::new(self.at, StmtKind::Dup(var))),
        );
        debug_assert!(
            consumed
                .iter()
                .all(|&var| self.sets.contains(state.owned, var))
        );
        for &var in &consumed {
            if !is_live(&self.sets, var) && !lent.contains(&var) {
                state.owned = self.sets.remove(state.owned, var);
            }
        }
        // この文で死んだ変数のうち、借りていたものを持ち主から除く。その持ち主は、属する変数が残らなければ手放せる
        let died: Vec<VarId> = used
            .iter()
            .copied()
            .filter(|&var| !is_live(&self.sets, var))
            .collect();
        let mut candidates = died.clone();
        for &var in &died {
            if self.borrowed(state.owned, var) {
                self.unlend(state, var);
                candidates.extend(self.owner(var));
            }
        }
        match &stmt.kind {
            StmtKind::Let { .. } | StmtKind::LetMany { .. } => {
                for var in stmt.kind.defs() {
                    if self.rc(var) {
                        state.owned = self.sets.insert(state.owned, var);
                    }
                }
            }
            StmtKind::Unpack {
                value,
                ctor,
                fields,
            } => {
                self.bind(state.owned, *value, *ctor, fields.bound());
                self.lend(state, fields.vars().iter().copied(), live);
            }
            // 構造体の `unbox` の葉は、`unpack` のフィールドと同じく箱から借りる
            // (docs/spec/lir.md の「Perceus」)
            StmtKind::UnboxStruct {
                value,
                ctor,
                fields,
            } => {
                let named = || {
                    fields
                        .iter()
                        .enumerate()
                        .filter_map(|(slot, field)| field.map(|field| (slot, field)))
                };
                self.bind(state.owned, *value, *ctor, named());
                self.lend(state, named().map(|(_, field)| field), live);
            }
            _ => {}
        }
        // 定義して使わない変数も捨てる
        candidates.extend(stmt.kind.defs());
        // 直接の呼び出しが貸す引数の受け手はどれも`unr`なので、貸した値は印が`poly`でも`Unr`である。最後の使いがその
        // 呼び出しなら手放してよい。`prim`とexternの借用の引数は`lin`でありうるので、ここに入れない
        // (docs/spec/lir.mdの「Perceus」)
        let shared = match &stmt.kind {
            StmtKind::Let {
                var: _,
                rhs: Rhs::Call(Call::Direct(..)),
            }
            | StmtKind::LetMany {
                vars: _,
                call: Call::Direct(..),
            } => lent,
            _ => Vec::new(),
        };
        out.push(stmt);
        candidates.sort_unstable();
        candidates.dedup();
        for var in candidates {
            if !self.settle(state, var, live) {
                continue;
            }
            if shared.contains(&var) {
                self.drop(var, out);
            } else {
                self.discard(var, out);
            }
        }
    }

    /// `return`、`tail`、`jump`の前に置く命令。実引数と、`jump`の行き先のエントリで生きていて持ち主が行き先で
    /// 生きていない借りた変数の所有を取り、消費の数の`dup`を置く。保持している持ち主はここですべて解くので、
    /// 手放す変数は残らない。持ち主が行き先で生きている借りた変数は、借りたまま合流をまたぐので、どの辺でも所有と
    /// 写像は行き先のエントリの生存集合だけで決まる。
    /// `switch`はscrutineeを読むだけなので、2つ以上の行き先で要る保持された持ち主を解くほかは何も置かない。
    fn term(
        &mut self,
        state: &mut State,
        term: &Term,
        after: SetId,
        live_in: &[SetId],
        out: &mut Vec<Stmt>,
    ) {
        self.at = term.at;
        self.check_held(state);
        if matches!(&term.kind, TermKind::Switch { .. }) {
            self.before_switch(state, term, after, live_in, out);
            return;
        }
        let used = vars(|f| term.kind.for_each_atom(f));
        // 末尾呼び出しと`jump`は、呼んだ側から借りた変数だけを貸す。末尾呼び出しの後には呼び出し元のフレームがなく、
        // 合流するブロックは入った辺を区別できないためである (docs/spec/lir.mdの「verifier」)
        debug_assert!(
            self.consumed(|f| term.kind.for_each_lent(&self.lends, f))
                .iter()
                .all(|&var| self.lent_by_caller(var)),
            "a tail call or a jump lends only variables borrowed from the caller"
        );
        let need = Need {
            live: after,
            used: &used,
        };
        let all = self.consumed(|f| term.kind.for_each_consumed(&self.lends, f));
        let (by_caller, consumed): (Vec<VarId>, Vec<VarId>) = all
            .iter()
            .copied()
            .partition(|&var| self.lent_by_caller(var) || self.stays_borrowed(state, var, &need));
        let mut take = consumed.clone();
        if matches!(&term.kind, TermKind::Jump { .. }) {
            // 持ち主が行き先で生きている借りた変数は、借りたまま合流をまたぐ。所有を取るのは、保持している持ち主と、
            // この`jump`が最後の参照を消費する持ち主に属する、行き先で生きている変数だけである。そこで写像の全体でなく
            // その持ち主だけを歩く。どれも解くか、属する変数を`dup`するので、歩く手間は置く命令で払われる
            // (docs/spec/lir.mdの「Perceus の時間」)
            let mut owners: Vec<VarId> = self.sets.iter(state.held).collect();
            owners.extend(all.iter().copied().filter(|&var| {
                self.sets.contains(state.owned, var) && !self.sets.contains(after, var)
            }));
            for owner in owners {
                let vars = self.sets.get_set(state.lent, owner);
                take.extend(
                    self.sets
                        .iter(vars)
                        .filter(|&var| self.sets.contains(after, var)),
                );
            }
        }
        self.take(state, take, &need, out);
        out.extend(
            dups(consumed.clone(), &|var| self.sets.contains(after, var), &[])
                .into_iter()
                .chain(by_caller)
                .map(|var| Stmt::new(self.at, StmtKind::Dup(var))),
        );
        for &var in &consumed {
            if !self.sets.contains(after, var) {
                state.owned = self.sets.remove(state.owned, var);
            }
        }
        // 終端で死んだ借りた変数を持ち主から除き、合流点へ渡す写像には行き先で生きている変数だけを残す
        for &var in &used {
            if !self.sets.contains(after, var) && self.borrowed(state.owned, var) {
                self.unlend(state, var);
            }
        }
        // 終端で使う変数は、呼んだ側から借りた変数のほかはどれも消費される。保持している持ち主に属する変数も、
        // 消費されるか行き先で生きているので、上で持ち主を解いている。そのため終端の前で手放す変数は残らない
        // (docs/spec/lir.mdの「持ち主を手放す時点」)
        debug_assert!(
            state.held.is_empty(),
            "every held owner is resolved before a return, a tail call or a jump"
        );
        debug_assert!(
            used.iter()
                .all(|&var| self.sets.contains(after, var) || !self.sets.contains(state.owned, var)),
            "a variable that dies at a terminator is not owned after it"
        );
        debug_assert!(
            matches!(&term.kind, TermKind::Jump { .. }) || state.owned.is_empty(),
            "nothing is owned after a return or a tail call"
        );
    }

    /// 保持している持ち主のうち、属する変数のどれかが2つ以上の行き先で生きているものを、`switch`の前で1回解く
    /// (docs/spec/lir.mdの「所有を取る時点」の5.)。行き先ごとに解くと、n個の持ち主をm本の腕でn·m回解くためである。
    /// 変数が生きている行き先の数は、行き先ごとに死ぬ変数(終端の前の生存集合とエントリの生存集合の差)を数えて求める
    /// ので、持ち主と行き先の組をたどらない。
    fn before_switch(
        &mut self,
        state: &mut State,
        term: &Term,
        after: SetId,
        live_in: &[SetId],
        out: &mut Vec<Stmt>,
    ) {
        let TermKind::Switch { scrutinee, .. } = &term.kind else {
            return;
        };
        let targets: Vec<BlockId> = term.kind.successors().collect();
        if targets.len() < 2 || state.held.is_empty() {
            return;
        }
        let mut deaths: FxHashMap<VarId, usize> = FxHashMap::default();
        for &target in &targets {
            let gone = self.sets.difference(state.live, live_in[target.0 as usize]);
            for var in self.sets.iter(gone) {
                if self.borrowed(state.owned, var)
                    && let Some(owner) = self.owner(var)
                    && self.sets.contains(state.held, owner)
                {
                    *deaths.entry(var).or_default() += 1;
                }
            }
        }
        // scrutineeが属する持ち主は前で解かず、行き先ごとに解く。`switch`はその持ち主の中身で分かれるので、腕ごとに
        // 要るフィールドが違い、前で解くと、どの腕も自分が使わないフィールドを手放すことになる。除く持ち主は
        // `switch`ごとに1つなので、解く所は行き先の数で抑えられる(docs/spec/lir.mdの「所有を取る時点」の5.)
        let exempt = match *scrutinee {
            Atom::Var(value) => self.owner(value),
            _ => None,
        };
        let mut take = Vec::new();
        for owner in self.sets.iter(state.held) {
            if Some(owner) == exempt {
                continue;
            }
            let vars = self.sets.get_set(state.lent, owner);
            let wide = self
                .sets
                .iter(vars)
                .any(|var| targets.len() - deaths.get(&var).copied().unwrap_or(0) >= 2);
            if wide {
                take.extend(self.sets.iter(vars));
            }
        }
        let used = vars(|f| term.kind.for_each_atom(f));
        // yieldの確認はブロックの最後の文でなければならないので、持ち主はその前で解く。RCの命令はyieldを始めず、yield中の
        // ダミーの値にも使えるので、確認の前に動かしても意味は変わらない (docs/spec/lir.mdの「yieldの確認までの間」)
        let check = out.pop_if(|stmt| {
            matches!(
                &stmt.kind,
                StmtKind::Let {
                    var: _,
                    rhs: Rhs::Prim(Prim::Yielding, _)
                }
            )
        });
        self.take(
            state,
            take,
            &Need {
                live: after,
                used: &used,
            },
            out,
        );
        out.extend(check);
        self.check_held(state);
    }

    /// 保持している持ち主は、所有していて生きておらず、属する変数を持つ。呼び出しの前の歩きと`switch`の前で解く
    /// 判断はこの集合だけを見るので、debugのビルドで終端ごとに確かめる。文ごとには確かめない。保持の集合の大きさが
    /// 文ごとにかかり、線形の時間のテストが2乗になるためである。
    fn check_held(&self, state: &State) {
        if cfg!(debug_assertions) {
            for owner in self.sets.iter(state.held) {
                debug_assert!(
                    self.sets.contains(state.owned, owner),
                    "a held owner is owned"
                );
                debug_assert!(
                    !self.sets.contains(state.live, owner),
                    "a held owner is dead"
                );
                debug_assert!(
                    !self.sets.get_set(state.lent, owner).is_empty(),
                    "a held owner has borrowed variables"
                );
            }
        }
    }

    /// `switch` の行き先ごとのエントリの状態。case のフィールドは借りた変数として加わる。
    fn switch_entries(
        &mut self,
        state: &State,
        term: &Term,
        live_in: &[SetId],
    ) -> Vec<(BlockId, State)> {
        let TermKind::Switch {
            scrutinee,
            layout,
            cases,
            default,
        } = &term.kind
        else {
            return Vec::new();
        };
        let mut entries = Vec::with_capacity(cases.len() + 1);
        for case in cases {
            let mut entry = *state;
            if let [CasePattern::Tag(tag)] = case.patterns[..] {
                // タグの `switch` はいつも配置を持つ (docs/spec/lir.md の「データの配置」)。持たない IR を黙って
                // 飛ばすと `release` が抜けるので、止める
                let layout = layout.expect("a switch with tag cases has a layout");
                if let Atom::Var(value) = *scrutinee {
                    let ctor = Ctor { layout, tag };
                    self.bind(
                        state.owned,
                        value,
                        ctor,
                        case.fields.iter().copied().enumerate(),
                    );
                    let live = live_in[case.target.0 as usize];
                    self.lend(&mut entry, case.fields.iter().copied(), live);
                }
            }
            entries.push((case.target, entry));
        }
        entries.extend(default.map(|default| (default, *state)));
        entries
    }

    /// 借りた変数の所有を、番号の順に取る。持ち主がこの命令で要るなら `dup` し、要らないなら持ち主を解く。
    fn take(&mut self, state: &mut State, mut vars: Vec<VarId>, need: &Need, out: &mut Vec<Stmt>) {
        vars.retain(|&var| self.borrowed(state.owned, var));
        vars.sort_unstable();
        vars.dedup();
        for var in vars {
            // 先に解いた持ち主から受け取ったものは、もう所有している
            if self.sets.contains(state.owned, var) {
                continue;
            }
            let owner = self.owner(var).expect("a borrowed variable has an owner");
            debug_assert!(
                self.sets.contains(state.owned, owner),
                "the owner of a live field is owned"
            );
            if need.contains(&self.sets, owner) {
                out.push(Stmt::new(self.at, StmtKind::Dup(var)));
                state.owned = self.sets.insert(state.owned, var);
                self.unlend(state, var);
            } else {
                self.resolve(state, owner, need, out);
            }
        }
    }

    /// 保持している `owner` を解き、それに属する必要な変数をすべて所有にする
    /// (docs/spec/lir.md の「持ち主を解く」)。
    fn resolve(&mut self, state: &mut State, owner: VarId, need: &Need, out: &mut Vec<Stmt>) {
        // 命令の前で生きている、`owner` に属する変数は、どれもこの命令で必要である。命令の前の生存集合は、命令の後の
        // 生存集合と命令が使う変数の和に含まれるためである
        let needed_set = self.sets.get_set(state.lent, owner);
        state.lent = self.sets.put_set(state.lent, owner, SetId::EMPTY);
        state.held = self.sets.remove(state.held, owner);
        let needed: Vec<VarId> = self.sets.iter(needed_set).collect();
        debug_assert!(needed.iter().all(|&var| need.contains(&self.sets, var)));
        // 必要な変数から親をたどり、`owner` までの道にある変数を親ごとに集める。たどり済みの変数で止めるので、
        // 時間は道の変数の数に比例する
        let mut children: FxHashMap<VarId, Vec<VarId>> = FxHashMap::default();
        let mut on_path: FxHashSet<VarId> = FxHashSet::default();
        for &var in &needed {
            let mut at = var;
            while at != owner && on_path.insert(at) {
                let parent = self.parent(at).value;
                children.entry(parent).or_default().push(at);
                at = parent;
            }
        }
        // スロットごとの代表は、番号のいちばん小さい変数である。親の `release` のコンストラクタは、その親の子のうち
        // 番号のいちばん小さい変数のものにする。親をこれと別のコンストラクタで分解した変数 (到達しない行き先にしか
        // 現れない) は、1つの `release` に書けないので代表にしない
        let mut ctors: FxHashMap<VarId, Ctor> = FxHashMap::default();
        let mut reps: FxHashMap<(VarId, usize), VarId> = FxHashMap::default();
        #[expect(
            clippy::iter_over_hash_type,
            reason = "親ごとに子を整列し、`ctors`と`reps`には親(と親のスロット)ごとに1つだけ入れるので、回る順は結果に届かない"
        )]
        for (&parent, kids) in &mut children {
            kids.sort_unstable();
            let ctor = self.parent(kids[0]).ctor;
            ctors.insert(parent, ctor);
            for &kid in kids.iter() {
                let origin = self.parent(kid);
                if origin.ctor == ctor {
                    reps.entry((parent, origin.slot)).or_insert(kid);
                }
            }
        }
        let is_rep = |var: VarId| {
            let origin = self.parent(var);
            reps.get(&(origin.value, origin.slot)) == Some(&var)
        };
        // 道の途中に必要な変数があれば、`release`でその変数から受け取れない。道に代表でない変数があれば、名前を
        // 書けない。どちらも、`owner`がまだ所有されている間に`dup`する。道の途中の変数は`owner`から借りていて、
        // `owner`を所有している間は借りたままなので、所有していることはない(docs/spec/lir.mdの「持ち主を解く」)
        let mut dupped = Vec::new();
        let mut carried: FxHashSet<VarId> = FxHashSet::default();
        for &var in &needed {
            let mut at = var;
            let mut dup = false;
            while at != owner {
                if !is_rep(at) || (at != var && self.sets.contains(needed_set, at)) {
                    dup = true;
                    break;
                }
                at = self.parent(at).value;
            }
            if dup {
                dupped.push(var);
                continue;
            }
            let mut at = var;
            while at != owner && carried.insert(at) {
                at = self.parent(at).value;
            }
        }
        out.extend(
            dupped
                .into_iter()
                .map(|var| Stmt::new(self.at, StmtKind::Dup(var))),
        );
        // 親から子の順に `release` を置く。上の物体を先に一意にすると、子の `release` も一意の側を通り、参照を
        // 増やさずにフィールドを受け取れる。深い入れ子で Rust のスタックを使わないよう、作業リストでたどる
        let mut stack = vec![owner];
        while let Some(value) = stack.pop() {
            let ctor = ctors[&value];
            let arity = self.layouts[ctor.layout.0 as usize].constructors[ctor.tag as usize]
                .fields
                .len();
            let named: Vec<Option<VarId>> = (0..arity)
                .map(|slot| {
                    reps.get(&(value, slot))
                        .copied()
                        .filter(|rep| carried.contains(rep))
                })
                .collect();
            if named.iter().all(Option::is_none) {
                self.discard(value, out);
                continue;
            }
            stack.extend(
                named
                    .iter()
                    .rev()
                    .flatten()
                    .copied()
                    .filter(|&var| !self.sets.contains(needed_set, var)),
            );
            out.push(Stmt::new(
                self.at,
                StmtKind::Release {
                    value,
                    ctor,
                    fields: named,
                    token: None,
                    unboxed: self.unboxed[value.0 as usize],
                },
            ));
        }
        let owned = self.sets.remove(state.owned, owner);
        state.owned = self.sets.union(owned, needed_set);
    }

    fn consumed(&self, for_each: impl FnOnce(&mut dyn FnMut(Atom))) -> Vec<VarId> {
        let mut consumed = Vec::new();
        for_each(&mut |atom| {
            if let Atom::Var(var) = atom
                && self.rc(var)
            {
                consumed.push(var);
            }
        });
        consumed
    }
}

fn vars(for_each: impl FnOnce(&mut dyn FnMut(Atom))) -> Vec<VarId> {
    let mut vars = Vec::new();
    for_each(&mut |atom| {
        if let Atom::Var(var) = atom {
            vars.push(var);
        }
    });
    vars
}

/// 使うたびに所有権を1つ渡すので、2回目以降の使用と、後でも生きている変数の分を複製する。`uses` は使う順の RC の
/// 対象の変数で、結果は変数の昇順に並ぶ。`lent` はその文が借りる変数で、後でも生きているものと同じに数える。
fn dups(mut uses: Vec<VarId>, live_after: &dyn Fn(VarId) -> bool, lent: &[VarId]) -> Vec<VarId> {
    uses.sort_unstable();
    let mut dups = Vec::new();
    for (index, &var) in uses.iter().enumerate() {
        let last = uses.get(index + 1) != Some(&var);
        if !last || live_after(var) || lent.contains(&var) {
            dups.push(var);
        }
    }
    dups
}
