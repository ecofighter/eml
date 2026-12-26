//! Perceus の `dup` / `decref` / `release` の挿入 (docs/spec/lir.md の「Perceus」)。値を消費する使いを所有権の移動
//! として扱い、後でも使う変数を複製し、使わなくなった変数をできるだけ早く捨てる。対象は RC の対象 (`Repr::is_rc`) の
//! 変数だけである。
//!
//! `switch`と`unpack`のフィールドは値から借りて始まり、持ち主を所有している間は借りたままである。持ち主がまだ要る
//! 間に消費するなら、使いごとに`dup`を1つ置く。所有が動くのは、持ち主の所有が終わる所だけである。そこで所有になるのは、
//! その後も要る変数のうち上にそういう変数のないものだけで、残りはその変数から借りたままになる。所有は、保持されている
//! 持ち主を`release`で解いて受け取るか、持ち主の最後の参照を命令が消費する前に`dup`して取る(docs/spec/lir.mdの
//! 「所有を取る時点」)。そのため、分解した後に使わない持ち主のフィールドは`dup`されず、値とその部分を違う道で使っても、
//! `Lin`の物体の参照は1つのまま保たれる。所有の変数は、生きている変数のうち上に生きている変数のないものと、保持して
//! いる持ち主なので、合流点の状態はブロックだけで決まる。
//!
//! 貸されたブロックの引数とそれから分解したフィールドは、呼んだ側から借りたまま使う。所有にせず、消費する使いごとに
//! `dup`を1つ置く (docs/spec/lir.mdの「Perceus」)。
//!
//! ブロックを番号の順に1回たどる。各ブロックでは、生存解析が記録した各文の後の生存集合を読み、前から所有の集合を
//! 持って命令を足す。

use rustc_hash::{FxHashMap, FxHashSet};

use crate::liveness::{Counted, Vars, counted, live_after_stmts, live_after_term};
use crate::liveset::{LiveSets, SetId};
use crate::splits::{Origin, Splits};
use crate::{
    At, Atom, BlockId, Call, Ctor, Layout, Lends, LirFn, Mark, Prim, Program, Repr, Rhs, ScopeId,
    Stmt, StmtKind, Term, TermKind, VarId, VarInfo,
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
        counted: &counted,
        marks: function.vars.iter().map(|var| var.mark).collect(),
        unboxed,
        splits: Splits::new(function),
        drops: Vec::new(),
        at: At::unplaced(ScopeId::ROOT),
    };
    // 行き先のエントリの状態。`switch`の行き先には、その`switch`の辺1本だけが入る(R3)。行き先は`switch`の
    // ブロックを前からたどり終えた状態を引き継ぐ。合流するブロックの所有の変数と借りた変数は、入るどの`jump`の後の
    // ものとも等しい。保持している持ち主がなければ、所有の変数は、生きている変数のうち上に生きている変数のないものに
    // ちょうどなるためである(docs/spec/lir.mdの「経路ごとの状態」)。そこで、最初の`jump`の後のものをIDで引き継ぎ、引数を
    // 足す。生存集合から求め直すと、多くの値が多くの合流にわたって生きるとき、時間が2乗になる(docs/spec/lir.mdの
    // 「Perceus の時間」)。どちらも、行き先に着くまでここに置く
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
        // エントリのブロックは、呼んだ側から借りた変数を除いて、生きている変数と引数を1つずつ所有して始まり、借りた
        // 変数を持たない。生存集合は所有しうる変数だけを持つので、そのまま所有になる。合流するブロックも、引き継いだ
        // 所有に、借りていない引数を足す
        let mut state = entries.remove(&id).unwrap_or(State::START);
        for &param in &block.params {
            if counted.contains(param) {
                fields.own(&mut state, param);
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
        entries.extend(fields.switch_entries(state, &block.term, &live_in));
    }
    function.vars.append(&mut fields.drops);
}

/// 経路ごとの状態(docs/spec/lir.mdの「経路ごとの状態」)。分解の森のどの道の上でも、所有の変数は高々1つで、生きている
/// 変数はどれも、所有の変数か、その下で借りた変数である。
/// どれも`Fields::sets`の持続する集合のIDなので、`switch`の行き先へは4つのIDを写すだけである。
#[derive(Clone, Copy)]
struct State {
    owned: Places,
    /// 生きている借りた変数
    lent: Places,
    /// 保持している持ち主。所有していて生きておらず、下に借りた変数を持つ。呼び出しと`switch`の前で解く持ち主を、所有の
    /// 全体を歩かずに選ぶために持つ
    held: Places,
    /// 状態の位置で生きている変数。ブロックの終端では終端の前の生存集合である。行き先のエントリで手放す変数を、この
    /// 集合とエントリの生存集合の差として、死ぬ変数の数に比例する手間で求める
    live: SetId,
}

impl State {
    /// 関数のエントリの、引数を足す前の状態。
    const START: State = State {
        owned: Places::EMPTY,
        lent: Places::EMPTY,
        held: Places::EMPTY,
        live: SetId::EMPTY,
    };

    /// 合流するブロックの状態。最初に入る`jump`の後の所有と借りた変数を受け継ぐ。`live`は行き先のエントリの生存集合から
    /// 引数を除いたものである。保持はない。`jump`の前で保持している持ち主をすべて解くためである。
    fn join(owned: Places, lent: Places, live: SetId) -> State {
        State {
            owned,
            lent,
            held: Places::EMPTY,
            live,
        }
    }
}

/// 分解の森の番号(`Splits::place`)で持つ変数の集合。ある変数の下の変数は番号の区間になるので、持ち主と、持ち主に属する
/// 変数を、木の深さの手間で引ける。`VarId`で持つ生存集合と混ぜないよう、別の型にする。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Places(SetId);

impl Places {
    const EMPTY: Places = Places(SetId::EMPTY);
}

/// 関数全体の表。変数は関数の中で1回だけ定義される (R5) ので、束縛の位置で1回書けばよい。
struct Fields<'a> {
    /// 生存集合と状態の集合のアリーナ
    sets: LiveSets,
    layouts: &'a [Layout],
    lends: Lends<'a>,
    rc: Vec<bool>,
    /// 所有しうる変数。RCの対象でここにない変数は、呼んだ側から借りている
    counted: &'a Counted,
    marks: Vec<Mark>,
    /// 構造体の`unbox`が読む箱。箱は構造体の変数の印を持ち、`lin`か`poly`なら`decref`できない (V1) ので、
    /// 手放す所で`drop`にする。名前を書いて解く`release`には印を付ける。コード生成がダミーを受けても何もしない形に
    /// するためである (docs/spec/lir.mdの「ダミーの値」)。
    unboxed: Vec<bool>,
    splits: Splits,
    /// `unr`でない変数を手放す`drop` (`Fields::drop`)が束縛する`unit`の変数。関数の変数の表の後ろに足す。
    drops: Vec<VarInfo>,
    /// RC の命令を入れている文か終端の出どころ。入れる命令が受け継ぐ。ブロックのエントリでは、ブロックの最初の文か
    /// 終端のものである (docs/spec/lir.mdの「出どころ」)。
    at: At,
}

/// 文か終端が使う変数。`used`は使う変数のすべて、`consumed`と`lent`は消費する使いと貸す使いのRCの対象である。
struct Uses {
    used: Vec<VarId>,
    consumed: Vec<VarId>,
    lent: Vec<VarId>,
}

impl Fields<'_> {
    fn rc(&self, var: VarId) -> bool {
        self.rc[var.0 as usize]
    }

    fn has(&self, set: Places, var: VarId) -> bool {
        self.sets.contains(set.0, VarId(self.splits.place(var)))
    }

    fn with(&mut self, set: Places, var: VarId) -> Places {
        Places(self.sets.insert(set.0, VarId(self.splits.place(var))))
    }

    fn without(&mut self, set: Places, var: VarId) -> Places {
        Places(self.sets.remove(set.0, VarId(self.splits.place(var))))
    }

    fn vars_of(&self, set: Places) -> Vec<VarId> {
        self.sets
            .iter(set.0)
            .map(|place| self.splits.var(place.0))
            .collect()
    }

    /// `var`の所有を取る。`var`の下の借りた変数の持ち主は、これで`var`になる。
    fn own(&mut self, state: &mut State, var: VarId) {
        state.owned = self.with(state.owned, var);
        state.lent = self.without(state.lent, var);
    }

    /// 借りた変数の持ち主。分解の道の上の、ただ1つの所有の変数である。`var`より番号が大きくない所有の変数のうち最も近い
    /// ものは、持ち主があればそれになる。持ち主の下にほかの所有の変数はないためである。
    fn owner(&self, state: &State, var: VarId) -> Option<VarId> {
        let place = self.splits.place(var);
        let near = self.sets.last_to(state.owned.0, VarId(place))?;
        let near = self.splits.var(near.0);
        (place < self.splits.end(near)).then_some(near)
    }

    /// `owner`に属する変数のうち、番号が`from`以上の最初のもの。
    fn next_lent(&self, state: &State, owner: VarId, from: u32) -> Option<VarId> {
        self.sets
            .first_from(state.lent.0, VarId(from))
            .filter(|place| place.0 < self.splits.end(owner))
            .map(|place| self.splits.var(place.0))
    }

    /// `owner`に属して`wanted`を満たす変数のうち、上に`wanted`を満たす変数がないもの。`owner`の所有が終わると、これらが
    /// 所有になり、残りはその下で借りたままになる(docs/spec/lir.mdの「所有を取る時点」)。変数の番号の順に返す。
    fn tops(&self, state: &State, owner: VarId, wanted: impl Fn(VarId) -> bool) -> Vec<VarId> {
        let mut tops = Vec::new();
        let mut from = self.splits.place(owner) + 1;
        while let Some(var) = self.next_lent(state, owner, from) {
            from = if wanted(var) {
                tops.push(var);
                self.splits.end(var)
            } else {
                self.splits.place(var) + 1
            };
        }
        tops.sort_unstable();
        tops
    }

    /// 呼んだ側から借りた変数か。その参照はこのフレームより下のフレームが持つので、所有にならず、どの持ち主にも属さない
    /// (docs/spec/lir.mdの「経路ごとの状態」)。
    fn lent_by_caller(&self, var: VarId) -> bool {
        self.rc(var) && !self.counted.contains(var)
    }

    fn origin(&self, var: VarId) -> Origin {
        self.splits
            .origin(var)
            .expect("a borrowed variable is a field")
    }

    /// 束縛したフィールドのうち、生きているものを、借りた変数として加える。
    fn lend(&mut self, state: &mut State, fields: impl Iterator<Item = VarId>, live: SetId) {
        for field in fields {
            if self.sets.contains(live, field) {
                state.lent = self.with(state.lent, field);
                debug_assert!(
                    self.owner(state, field).is_some(),
                    "a borrowed variable has an owner"
                );
            }
        }
    }

    /// 死んだ変数`var`を借りた変数から除く。手放すかを確かめる候補を`candidates`に足す。
    fn die(&mut self, state: &mut State, var: VarId, candidates: &mut Vec<VarId>) {
        candidates.push(var);
        if self.has(state.lent, var) {
            candidates.extend(self.owner(state, var));
            state.lent = self.without(state.lent, var);
        }
    }

    /// 所有していて`live`にない`var`を、属する生きている変数がなければ状態から除き、あれば保持する。除いたら真を返し、
    /// 呼ぶ側が`var`を手放す命令を置く。
    fn settle(&mut self, state: &mut State, var: VarId, live: SetId) -> bool {
        if !self.has(state.owned, var) || self.sets.contains(live, var) {
            return false;
        }
        let free = self
            .next_lent(state, var, self.splits.place(var) + 1)
            .is_none();
        if free {
            state.owned = self.without(state.owned, var);
            state.held = self.without(state.held, var);
        } else {
            state.held = self.with(state.held, var);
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
            self.die(state, var, &mut candidates);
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
        let uses = Uses {
            used: vars(|f| stmt.kind.for_each_atom(f)),
            consumed: self.consumed(|f| stmt.kind.for_each_consumed(&self.lends, f)),
            lent: self.consumed(|f| stmt.kind.for_each_lent(&self.lends, f)),
        };
        let call = matches!(
            stmt.kind,
            StmtKind::Let {
                rhs: Rhs::Call(_),
                ..
            } | StmtKind::LetMany { .. }
        );
        let mut candidates = self.before(state, &uses, live, call, out);
        match &stmt.kind {
            StmtKind::Let { .. } | StmtKind::LetMany { .. } => {
                for var in stmt.kind.defs() {
                    if self.rc(var) {
                        self.own(state, var);
                    }
                }
            }
            // 構造体の`unbox`の葉は、`unpack`のフィールドと同じく箱から借りる(docs/spec/lir.mdの「Perceus」)
            StmtKind::Unpack { .. } | StmtKind::UnboxStruct { .. } => {
                self.lend(state, stmt.kind.defs(), live);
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
            } => uses.lent,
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

    /// 命令の前に、所有を取る命令と消費の数の`dup`を置き、状態を命令が使った後のものにする。`live`は命令の後で生きている
    /// 変数である。返すのは、命令の後で手放すかを確かめる候補、つまり命令で死んだ変数とその持ち主である。
    ///
    /// 命令は、最後の参照を消費する所有の変数の所有を終える。`resolves_held`の命令(呼び出し、`return`、`tail`、`jump`)の
    /// 前では、保持している持ち主もすべて解く。保持したまま呼び出しをまたぐと、死んだ兄弟のフィールドも残り、末尾でない
    /// 再帰で段ごとに溜まるためである。歩くのは所有が終わる持ち主だけで、手間は置く命令で払われる
    /// (docs/spec/lir.mdの「所有を取る時点」、「Perceus の時間」)。
    fn before(
        &mut self,
        state: &mut State,
        uses: &Uses,
        live: SetId,
        resolves_held: bool,
        out: &mut Vec<Stmt>,
    ) -> Vec<VarId> {
        let Uses {
            used,
            consumed,
            lent,
        } = uses;
        // 持ち主が保持されているのに消費する変数は、持ち主を解いて受け取る
        let held = if resolves_held {
            self.vars_of(state.held)
        } else {
            consumed
                .iter()
                .filter(|&&var| self.has(state.lent, var))
                .filter_map(|&var| self.owner(state, var))
                .filter(|&owner| self.has(state.held, owner))
                .collect()
        };
        self.resolve_all(state, held, out);
        // 命令が最後の参照を消費する所有の変数は、ここで所有を終える。属する変数のうち、命令の後で生きているものと、
        // 命令が貸すものの所有を、`dup`で取る。貸すものも取るのは、呼ばれる側が貸された変数を読む前に、消費した持ち主を
        // 解放しうるためである。命令が持ち主も貸すなら、持ち主は命令の間は有効なので、貸すだけの変数は借りたままでよい
        let mut taken = Vec::new();
        for &owner in consumed {
            if self.has(state.owned, owner) && !self.sets.contains(live, owner) {
                let owner_lent = lent.contains(&owner);
                taken.extend(self.tops(state, owner, |var| {
                    self.sets.contains(live, var) || (!owner_lent && lent.contains(&var))
                }));
            }
        }
        taken.sort_unstable();
        taken.dedup();
        // 呼んだ側から借りた変数と、持ち主がこの命令で要る借りた変数は、所有にしない。消費する使いごとに`dup`を1つ
        // 直前に置き、所有の数を持つのをその命令の中だけにする
        let (owned, borrowed): (Vec<VarId>, Vec<VarId>) = consumed
            .iter()
            .copied()
            .partition(|&var| self.has(state.owned, var) || taken.binary_search(&var).is_ok());
        debug_assert!(
            borrowed.iter().all(|&var| self.lent_by_caller(var)
                || self.owner(state, var).is_some_and(|owner| {
                    self.sets.contains(live, owner) || used.contains(&owner)
                })),
            "a consumed variable is owned, or its owner is needed"
        );
        // 借りる変数を同じ命令が消費もするなら、命令の後も参照が要る。借用は命令の間じゅう続くので、消費に渡す参照とは
        // 別に1つ要り、命令の後の`decref`がその参照を手放す(docs/spec/lir.mdの「extern の借用」)
        let kept = |sets: &LiveSets, var: VarId| sets.contains(live, var) || lent.contains(&var);
        out.extend(
            taken
                .iter()
                .copied()
                .chain(dups(owned.clone(), &|var| kept(&self.sets, var)))
                .chain(borrowed)
                .map(|var| Stmt::new(self.at, StmtKind::Dup(var))),
        );
        for &var in &owned {
            if !kept(&self.sets, var) {
                state.owned = self.without(state.owned, var);
            }
        }
        for var in taken {
            self.own(state, var);
        }
        // 死んだ借りた変数を除く。持ち主は、属する変数が残らなければ手放せる
        let mut candidates = Vec::new();
        for &var in used {
            if !self.sets.contains(live, var) {
                self.die(state, var, &mut candidates);
            }
        }
        candidates
    }

    /// `return`、`tail`、`jump`の前に置く命令。保持している持ち主をすべて解くので、手放す変数は残らない。持ち主が行き先で
    /// 生きている借りた変数は、借りたまま合流をまたぐので、どの辺でも所有の変数と借りた変数は行き先のエントリの生存集合だけで決まる。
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
            self.before_switch(state, term, live_in, out);
            return;
        }
        // 末尾呼び出しと`jump`は、呼んだ側から借りた変数だけを貸す。末尾呼び出しの後には呼び出し元のフレームがなく、
        // 合流するブロックは入った辺を区別できないためである (docs/spec/lir.mdの「verifier」)。そういう変数は所有にならず、
        // どの持ち主にも属さないので、置く命令を変えない。そこで`lent`は空で渡し、`jump`の引数どうしを比べる手間を省く
        debug_assert!(
            self.consumed(|f| term.kind.for_each_lent(&self.lends, f))
                .iter()
                .all(|&var| self.lent_by_caller(var)),
            "a tail call or a jump lends only variables borrowed from the caller"
        );
        let uses = Uses {
            used: vars(|f| term.kind.for_each_atom(f)),
            consumed: self.consumed(|f| term.kind.for_each_consumed(&self.lends, f)),
            lent: Vec::new(),
        };
        self.before(state, &uses, after, true, out);
        // 終端で使う変数は、呼んだ側から借りた変数のほかはどれも消費される。保持している持ち主に属する変数も、
        // 消費されるか行き先で生きているので、`before`が持ち主を解いている。そのため終端の前で手放す変数は残らない
        // (docs/spec/lir.mdの「持ち主を手放す時点」)
        debug_assert!(
            state.held == Places::EMPTY,
            "every held owner is resolved before a return, a tail call or a jump"
        );
        debug_assert!(
            uses.used
                .iter()
                .all(|&var| self.sets.contains(after, var) || !self.has(state.owned, var)),
            "a variable that dies at a terminator is not owned after it"
        );
        debug_assert!(
            matches!(&term.kind, TermKind::Jump { .. }) || state.owned == Places::EMPTY,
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
        live_in: &[SetId],
        out: &mut Vec<Stmt>,
    ) {
        let TermKind::Switch { scrutinee, .. } = &term.kind else {
            return;
        };
        let targets: Vec<BlockId> = term.kind.successors().collect();
        if targets.len() < 2 || state.held == Places::EMPTY {
            return;
        }
        let mut deaths: FxHashMap<VarId, usize> = FxHashMap::default();
        for &target in &targets {
            let gone = self.sets.difference(state.live, live_in[target.0 as usize]);
            for var in self.sets.iter(gone) {
                if self.has(state.lent, var)
                    && let Some(owner) = self.owner(state, var)
                    && self.has(state.held, owner)
                {
                    *deaths.entry(var).or_default() += 1;
                }
            }
        }
        // scrutineeが属する持ち主は前で解かず、行き先ごとに解く。`switch`はその持ち主の中身で分かれるので、腕ごとに
        // 要るフィールドが違い、前で解くと、どの腕も自分が使わないフィールドを手放すことになる。除く持ち主は
        // `switch`ごとに1つなので、解く所は行き先の数で抑えられる(docs/spec/lir.mdの「所有を取る時点」の5.)
        let exempt = match *scrutinee {
            Atom::Var(value) => self.owner(state, value),
            _ => None,
        };
        let mut wide = Vec::new();
        for owner in self.vars_of(state.held) {
            if Some(owner) == exempt {
                continue;
            }
            let mut from = self.splits.place(owner) + 1;
            while let Some(var) = self.next_lent(state, owner, from) {
                if targets.len() - deaths.get(&var).copied().unwrap_or(0) >= 2 {
                    wide.push(owner);
                    break;
                }
                from = self.splits.place(var) + 1;
            }
        }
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
        self.resolve_all(state, wide, out);
        out.extend(check);
        self.check_held(state);
    }

    /// 保持している持ち主は、所有していて生きておらず、属する変数を持つ。呼び出しの前の歩きと`switch`の前で解く
    /// 判断はこの集合だけを見るので、debugのビルドで終端ごとに確かめる。文ごとには確かめない。保持の集合の大きさが
    /// 文ごとにかかり、線形の時間のテストが2乗になるためである。
    fn check_held(&self, state: &State) {
        if cfg!(debug_assertions) {
            for owner in self.vars_of(state.held) {
                debug_assert!(self.has(state.owned, owner), "a held owner is owned");
                debug_assert!(
                    !self.sets.contains(state.live, owner),
                    "a held owner is dead"
                );
                debug_assert!(
                    self.next_lent(state, owner, self.splits.place(owner) + 1)
                        .is_some(),
                    "a held owner has borrowed variables"
                );
            }
        }
    }

    /// `switch` の行き先ごとのエントリの状態。case のフィールドは借りた変数として加わる。
    fn switch_entries(
        &mut self,
        state: State,
        term: &Term,
        live_in: &[SetId],
    ) -> Vec<(BlockId, State)> {
        let TermKind::Switch { cases, default, .. } = &term.kind else {
            return Vec::new();
        };
        let mut entries = Vec::with_capacity(cases.len() + 1);
        for case in cases {
            let mut entry = state;
            let live = live_in[case.target.0 as usize];
            self.lend(&mut entry, case.fields.iter().copied(), live);
            entries.push((case.target, entry));
        }
        entries.extend(default.map(|default| (default, state)));
        entries
    }

    /// 保持している`owners`を1回ずつ解く。所有にする変数の番号の順に解く。
    fn resolve_all(&mut self, state: &mut State, owners: Vec<VarId>, out: &mut Vec<Stmt>) {
        let mut owners: Vec<(Vec<VarId>, VarId)> = owners
            .into_iter()
            .map(|owner| (self.tops(state, owner, |_| true), owner))
            .collect();
        owners.sort_unstable();
        owners.dedup();
        for (tops, owner) in owners {
            self.resolve(state, owner, &tops, out);
        }
    }

    /// 保持している`owner`を解き、`tops`を所有にする。`tops`は、`owner`に属する変数のうち、上にそういう変数がないものの
    /// すべてである(docs/spec/lir.mdの「持ち主を解く」)。
    fn resolve(&mut self, state: &mut State, owner: VarId, tops: &[VarId], out: &mut Vec<Stmt>) {
        // `tops`から親をたどり、`owner`までの道にある変数を親ごとに集める。たどり済みの変数で止めるので、時間は道の変数の
        // 数に比例する。道の途中の変数は死んでいて、ここで手放すので、どの変数も関数の中の1つの道で1回だけたどる
        let mut children: FxHashMap<VarId, Vec<VarId>> = FxHashMap::default();
        let mut on_path: FxHashSet<VarId> = FxHashSet::default();
        for &var in tops {
            let mut at = var;
            while at != owner && on_path.insert(at) {
                let parent = self.origin(at).value;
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
            let ctor = self.origin(kids[0]).ctor;
            ctors.insert(parent, ctor);
            for &kid in kids.iter() {
                let origin = self.origin(kid);
                if origin.ctor == ctor {
                    reps.entry((parent, origin.slot)).or_insert(kid);
                }
            }
        }
        // 道に代表でない変数があれば、`release`に名前を書けない。`owner`がまだ所有されている間に`dup`する
        let mut carried: FxHashSet<VarId> = FxHashSet::default();
        for &var in tops {
            let mut path = Vec::new();
            let mut at = var;
            while at != owner && !carried.contains(&at) {
                path.push(at);
                at = self.origin(at).value;
            }
            let named = path.iter().all(|&at| {
                let origin = self.origin(at);
                reps.get(&(origin.value, origin.slot)) == Some(&at)
            });
            if named {
                carried.extend(path);
            } else {
                out.push(Stmt::new(self.at, StmtKind::Dup(var)));
            }
        }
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
                    .filter(|var| tops.binary_search(var).is_err()),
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
        state.owned = self.without(state.owned, owner);
        state.held = self.without(state.held, owner);
        for &var in tops {
            self.own(state, var);
        }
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

/// 使うたびに所有権を1つ渡すので、2回目以降の使用と、命令の後も参照が要る(`kept`)変数の分を複製する。`uses`は使う順の
/// RCの対象の変数で、結果は変数の昇順に並ぶ。
fn dups(mut uses: Vec<VarId>, kept: &dyn Fn(VarId) -> bool) -> Vec<VarId> {
    uses.sort_unstable();
    let mut dups = Vec::new();
    for (index, &var) in uses.iter().enumerate() {
        let last = uses.get(index + 1) != Some(&var);
        if !last || kept(var) {
            dups.push(var);
        }
    }
    dups
}
