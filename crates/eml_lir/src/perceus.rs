//! Perceus の `dup` / `decref` / `release` の挿入 (docs/spec/lir.md の「Perceus」)。値を消費する使いを所有権の移動
//! として扱い、後でも使う変数を複製し、使わなくなった変数をできるだけ早く捨てる。対象は RC の対象 (`Repr::is_rc`) の
//! 変数だけである。
//!
//! `switch`と`unpack`のフィールドは値から借りて始まり、読むだけなら借りたまま使う。所有を取るのは、消費するとき、
//! 合流するブロックのエントリで生きているとき、持ち主の最後の参照を消費した後も生きているか、持ち主を貸さずに
//! その最後の参照を消費する命令が貸すとき、保持されている持ち主に属して呼び出しの後で生きているか、その呼び出しが
//! 貸すときだけである。持ち主がその命令で要るならフィールドを`dup`し、要らないなら持ち主を`release`で解いて
//! フィールドを受け取る (docs/spec/lir.mdの「Perceus」)。こうすると、分解した後に使わない持ち主のフィールドは
//! `dup`されず、`Lin`の物体の参照は1つのまま保たれる。
//!
//! 貸されたブロックの引数とそれから分解したフィールドは、呼んだ側から借りたまま使う。所有にせず、消費する使いごとに
//! `dup`を1つ置く (docs/spec/lir.mdの「Perceus」)。
//!
//! ブロックを番号の順に1回たどる。各ブロックでは、後ろからたどって各文で死ぬ変数を求め、前から所有の集合を持って
//! 命令を足す。

use rustc_hash::{FxHashMap, FxHashSet};

use crate::liveness::{Vars, counted, insert_var, live_after_term, live_in, step_back};
use crate::liveset::{LiveSets, SetId};
use crate::{
    At, Atom, Block, BlockId, CasePattern, Ctor, Layout, Lends, LirFn, Mark, Program, Repr, Rhs,
    ScopeId, Stmt, StmtKind, Term, TermKind, VarId, VarInfo,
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
    // 振り分けのパスは、ここで手放しうる変数を`counted`で数える(docs/spec/lir.mdの「`switch`の振り分け」)。2つが
    // ずれると見積もりが黙って外れるので、debugのビルドで同じ集合であることを確かめる
    let counted = cfg!(debug_assertions).then(|| counted(function));
    let mut sets = LiveSets::default();
    let live_in = live_in(function, Vars::All, &mut sets);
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
    // ブロックを前からたどり終えた状態を引き継ぐ。合流するブロックの所有は、入るどの`jump`の後の所有とも等しい
    // (`Fields::term`)。そこで、最初の`jump`の後の所有を引き継ぎ、引数を足す。生存集合から絞り直すと、多くの値が
    // 多くの合流にわたって生きるとき、時間が2乗になる(docs/spec/lir.mdの「Perceus の時間」)。どちらも、行き先に
    // 着くまでここに置く。
    // 引き継いだ所有が絞り直した集合と等しいのは、呼んだ側から借りたかの判定が`jump`と行き先で同じ答えになるから
    // である。変数の持ち主は、定義の所で1回だけ決まり、後で変わらない。決めるのは`block.borrowed`と`Fields::bind`で、
    // 呼んだ側が支える値のフィールドは`Owner::Entry`を受け継ぐ。`jump`の後で生きている変数の定義は、その`jump`を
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
            State {
                owned,
                lent: FxHashMap::default(),
            }
        });
        for &param in &block.params {
            if fields.rc(param) && !fields.lent_by_caller(param) {
                state.owned = fields.sets.insert(state.owned, param);
            }
        }
        let deaths = deaths(&mut fields.sets, block, after_term, live_in[index]);
        let mut live = live_in[index];
        let mut stmts = Vec::with_capacity(block.stmts.len());
        fields.at = block.stmts.first().map_or(block.term.at, |stmt| stmt.at);
        fields.enter(&mut state, live, &mut stmts);
        for (stmt, (died, born)) in std::mem::take(&mut block.stmts).into_iter().zip(deaths) {
            for var in died {
                live = fields.sets.remove(live, var);
            }
            for var in born {
                live = fields.sets.insert(live, var);
            }
            fields.stmt(&mut state, stmt, live, &mut stmts);
        }
        fields.term(&mut state, &block.term, after_term, &mut stmts);
        block.stmts = stmts;
        if let TermKind::Jump { target, args: _ } = block.term.kind {
            let entry = entries.entry(target).or_insert_with(|| State {
                owned: state.owned,
                lent: FxHashMap::default(),
            });
            debug_assert_eq!(
                entry.owned, state.owned,
                "every jump to a join leaves the same owned set"
            );
        }
        entries.extend(fields.switch_entries(&state, &block.term, &live_in));
    }
    if let Some(counted) = counted {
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

/// 経路ごとの状態。借用は「持ち主を持ち、所有に入っていない」こと、保持は「所有で、生きていない」ことから決まる。
/// 集合はどれも`Fields::sets`の持続する集合なので、状態を写す時間は持ち主の数に比例する。
#[derive(Clone)]
struct State {
    owned: SetId,
    /// 持ち主ごとの、それに属する生きている変数。空になった持ち主は除く。属する変数を生存集合から探すと、命令ごとの
    /// 手間が生存集合の大きさに比例し、全体で2乗になるので、持ち主から引けるようにする
    /// (docs/spec/lir.md の「Perceus の時間」)。
    lent: FxHashMap<VarId, SetId>,
}

/// 各文で死ぬ変数 (使って、その後で生きていない変数) と、定義して後で使う変数。前からたどるときに、これで生存集合を
/// 1文ずつ進める。
fn deaths(
    sets: &mut LiveSets,
    block: &Block,
    after_term: SetId,
    live_in: SetId,
) -> Vec<(Vec<VarId>, Vec<VarId>)> {
    let mut live = after_term;
    block
        .term
        .kind
        .for_each_atom(|atom| insert_var(&mut live, atom, Vars::All, sets));
    let mut deaths = Vec::with_capacity(block.stmts.len());
    for stmt in block.stmts.iter().rev() {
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
        let born = stmt
            .kind
            .defs()
            .filter(|&var| sets.contains(live, var))
            .collect();
        let mut died = vars(|f| stmt.kind.for_each_atom(f));
        died.retain(|&var| !sets.contains(live, var));
        died.sort_unstable();
        died.dedup();
        deaths.push((died, born));
        step_back(stmt, &mut live, Vars::All, sets);
    }
    debug_assert_eq!(live, live_in, "the block's live-in set");
    deaths.reverse();
    deaths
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
    /// 箱を手放す `drop` が束縛する `unit` の変数。関数の変数の表の後ろに足す。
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
                let vars = state.lent.entry(owner).or_insert(SetId::EMPTY);
                *vars = self.sets.insert(*vars, field);
            }
        }
    }

    /// 借りた変数が死んだか所有になったので、持ち主に属する変数から除く。
    fn unlend(&mut self, state: &mut State, var: VarId) {
        if let Some(owner) = self.owner(var)
            && let Some(vars) = state.lent.get_mut(&owner)
        {
            *vars = self.sets.remove(*vars, var);
            if vars.is_empty() {
                state.lent.remove(&owner);
            }
        }
    }

    /// ブロックのエントリで、所有していて死んでいる変数 (使わない引数、ほかの行き先だけが使う変数、フィールドを使わない
    /// scrutinee) を番号の順に捨てる。生きている変数が属している変数は、保持して後で手放す。
    /// 所有していて死んでいる変数は`owned − live`で求めるので、時間は生存集合の大きさによらない。
    fn enter(&mut self, state: &mut State, live: SetId, out: &mut Vec<Stmt>) {
        let sets = &mut self.sets;
        state.lent.retain(|_, vars| {
            let dead = sets.difference(*vars, live);
            *vars = sets.difference(*vars, dead);
            !vars.is_empty()
        });
        let dead: Vec<VarId> = {
            let dead = self.sets.difference(state.owned, live);
            self.sets
                .iter(dead)
                .filter(|var| !state.lent.contains_key(var))
                .collect()
        };
        for var in dead {
            state.owned = self.sets.remove(state.owned, var);
            self.discard(var, out);
        }
    }

    /// 所有していて、属する生きている変数のない `var` を手放す。構造体の `unbox` の箱で `unr` でないものは `drop` に
    /// する。葉を借りていた箱だが、ここでは生きている葉がないので、箱ごと手放してよい
    /// (docs/spec/lir.md の「Perceus」)。
    fn discard(&mut self, var: VarId, out: &mut Vec<Stmt>) {
        if !self.unboxed[var.0 as usize] || self.marks[var.0 as usize] == Mark::Unr {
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
        // 呼んだ側から借りた変数は所有にしない。消費する使いごとに`dup`を1つ文の直前に置き、所有の数を持つのを
        // その文の中だけにする (docs/spec/lir.mdの「Perceus」)
        let (by_caller, consumed): (Vec<VarId>, Vec<VarId>) = self
            .consumed(|f| stmt.kind.for_each_consumed(&self.lends, f))
            .into_iter()
            .partition(|&var| self.lent_by_caller(var));
        // 借りる変数を同じ文が消費もするなら、文の後も生きているとみなす。借用は文の間じゅう続くので、消費に渡す参照とは
        // 別に1つ要り、文の後の `decref` がその参照を手放す (docs/spec/lir.md の「extern の借用」)
        let lent = self.consumed(|f| stmt.kind.for_each_lent(&self.lends, f));
        let need = Need { live, used: &used };
        let is_live = |sets: &LiveSets, var: VarId| sets.contains(live, var);
        // 消費する変数のほかに、所有を取るのは次の変数である。持ち主の最後の参照をこの文が消費した後も生きている、
        // その持ち主に属する変数と、持ち主を貸さないこの文が貸す、その持ち主に属する変数。呼び出しの後で生きているか、
        // 呼び出しが貸す、保持されている持ち主に属する変数。2つ目は、呼ばれる側が貸された変数を読む前に、消費した
        // 持ち主を解放しうるためで、文の後の`decref`が貸した分を手放す。3つ目は持ち主を呼び出しの前に解き、貸すだけの
        // 変数は呼び出しの後の`decref`で手放す。保持されている持ち主が呼び出しをまたぐと、死んだ兄弟のフィールドも
        // 残り、末尾でない再帰で段ごとに溜まるためである (docs/spec/lir.mdの「所有を取る時点」)
        let mut take = consumed.clone();
        for var in &consumed {
            if self.sets.contains(state.owned, *var)
                && !is_live(&self.sets, *var)
                && let Some(&vars) = state.lent.get(var)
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
            #[expect(
                clippy::disallowed_methods,
                reason = "`take`は`Perceus::take`が整列と重複の除去をしてから使う"
            )]
            take.extend(
                state
                    .lent
                    .iter()
                    .filter(|(owner, _)| !need.contains(&self.sets, **owner))
                    .flat_map(|(_, &vars)| self.sets.iter(vars))
                    .filter(|var| is_live(&self.sets, *var) || lent.contains(var)),
            );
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
        out.push(stmt);
        candidates.sort_unstable();
        candidates.dedup();
        for var in candidates {
            if self.sets.contains(state.owned, var)
                && !is_live(&self.sets, var)
                && !state.lent.contains_key(&var)
            {
                state.owned = self.sets.remove(state.owned, var);
                self.discard(var, out);
            }
        }
    }

    /// `return`、`tail`、`jump` の前に置く命令。実引数と、`jump` の行き先のエントリで生きている借りた変数の所有を取り、
    /// 消費の数の `dup` を置き、保持している変数を手放す。合流するブロックは所有だけで始まるので、どの辺でも所有は
    /// 行き先のエントリの生存集合と一致する。`switch` は scrutinee を読むだけなので、何も置かない。
    fn term(&mut self, state: &mut State, term: &Term, after: SetId, out: &mut Vec<Stmt>) {
        self.at = term.at;
        if matches!(&term.kind, TermKind::Switch { .. }) {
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
        let (by_caller, consumed): (Vec<VarId>, Vec<VarId>) = self
            .consumed(|f| term.kind.for_each_consumed(&self.lends, f))
            .into_iter()
            .partition(|&var| self.lent_by_caller(var));
        let mut take = consumed.clone();
        if matches!(&term.kind, TermKind::Jump { .. }) {
            #[expect(
                clippy::disallowed_methods,
                reason = "`take`は`Perceus::take`が整列と重複の除去をしてから使う"
            )]
            take.extend(
                state
                    .lent
                    .values()
                    .flat_map(|&vars| self.sets.iter(vars))
                    .filter(|&var| self.sets.contains(after, var)),
            );
        }
        self.take(
            state,
            take,
            &Need {
                live: after,
                used: &used,
            },
            out,
        );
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
        // 保持している変数は`owned − after`で求めるので、時間は生存集合の大きさによらない
        let kept = self.sets.difference(state.owned, after);
        let kept: Vec<VarId> = self.sets.iter(kept).collect();
        for var in kept {
            state.owned = self.sets.remove(state.owned, var);
            self.discard(var, out);
        }
        debug_assert!(
            self.sets.iter(state.owned).eq(self
                .sets
                .iter(after)
                .filter(|&var| self.rc(var) && !self.lent_by_caller(var))),
            "the owned set at the end of a block"
        );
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
            let mut entry = state.clone();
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
        entries.extend(default.map(|default| (default, state.clone())));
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
        let needed_set = state.lent.remove(&owner).unwrap_or(SetId::EMPTY);
        let needed: Vec<VarId> = self.sets.iter(needed_set).collect();
        debug_assert!(needed.iter().all(|&var| need.contains(&self.sets, var)));
        let owned = state.owned;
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
        // 道の途中に必要な変数か所有している変数があれば、`release` でその変数から受け取れない。道に代表でない変数が
        // あれば、名前を書けない。どちらも、`owner` がまだ所有されている間に `dup` する
        let mut dupped = Vec::new();
        let mut carried: FxHashSet<VarId> = FxHashSet::default();
        for &var in &needed {
            let mut at = var;
            let mut dup = false;
            while at != owner {
                if !is_rep(at)
                    || (at != var
                        && (self.sets.contains(needed_set, at) || self.sets.contains(owned, at)))
                {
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
