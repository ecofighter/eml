//! reuse (docs/spec/lir.md の「reuse」、docs/spec/object-model.md の「reuse」)。Perceus が手放す箱を token にし、同じ
//! 物理的な語の数の `con` がその箱を使う。
//!
//! 関数ごとに、ブロックを番号の順に1回たどる。道ごとに、構築子が分かっている変数と、使えるtokenを`TOKEN_LIMIT`個まで
//! 持つ。tokenは`switch`の行き先へだけ流れ、合流するブロックはtokenなしで始まる。合流するブロックで分かっている
//! 構築子は、入るすべての道で分かっているもの(共通部分)である。たどり終えてから、どの道でも使わなかった元を元の文に
//! 戻し、一部の道でだけ使うtokenを、使わない行き先のエントリで手放す。
//!
//! Perceus は、保持した持ち主を、借りたフィールドが要る所 (末尾呼び出しなど) で解く。そのため、手放す箱と同じ語の数の
//! `con` が `release` より前に来ることがある。元の文は、ブロックの中を前へたどり、越えられない最初の文で止まる。
//! 越えられないのは、元の値か、元の値を分解して束縛した変数 (名前を書いて残すフィールドそのものを除く。残すフィールド
//! をさらに分解した変数は含む) を使う文と、yield しうる呼び出しである。止まった文より後ろの、まだ token を受けていない
//! 同じ語の数の `con` のうち、いちばん前のものの直前へ上げて組にする (docs/spec/lir.md の「組の選び方」)。

use crate::liveset::{CtorNumbers, LiveSets, SetId};
use crate::{
    Atom, BlockId, Call, CasePattern, Ctor, LirFn, Mark, Program, Repr, Reuse, Rhs, Shape, Stmt,
    StmtKind, Term, TermKind, VarId, VarInfo, operation,
};
use rustc_hash::FxHashMap;
use std::collections::BTreeSet;

/// `function` の中の呼び出し `call` が yield しうるか。token はこの呼び出しをまたいで生きない。継続を2回再開すると、
/// 同じ箱を2つの `con` が使ってしまうためである。どの呼び出しを数えるかは、EP の yield の地点に合わせる
/// (docs/spec/core-ir.md の「yield の地点」)。`never` の操作の `clause` は戻らないので数えない。
pub fn may_yield(program: &Program, function: &LirFn, call: &Call) -> bool {
    function.yields
        && match call {
            Call::Direct(callee, _) => program.function(*callee).yields,
            Call::Apply { yields, .. } => *yields,
            Call::Clause { effect, op, .. } => operation(&program.effects, *effect, *op).resumable,
            // 子の`evv`は空で、子の`Panic`の中断はyieldでないので、親の継続は捕まらない
            Call::Par { .. } => false,
        }
}

/// 1つの道が持つtokenの数の上限。上限があるので、`con`が調べるtokenも、行き先のエントリで手放すtokenもこの数までに
/// なる。verifierとエンジンはこの上限を前提にしない(docs/spec/lir.mdの「組の選び方」)。
pub const TOKEN_LIMIT: usize = 16;

/// Perceusの後に、プログラム全体に1回だけかける。関数のコードはその関数のLIRだけで決まる
/// (docs/spec/lir.mdの「追記」)。
pub fn reuse(program: &mut Program) {
    let shapes: Vec<Vec<Shape>> = program
        .layouts
        .iter()
        .map(|layout| {
            layout
                .constructors
                .iter()
                .map(|ctor| ctor.shape())
                .collect()
        })
        .collect();
    for index in 0..program.functions.len() {
        let plan = Planner::new(program, &program.functions[index], &shapes).run();
        plan.apply(&mut program.functions[index]);
    }
}

/// 文の位置。ブロックの番号と、ブロックの中の文の番号である。
type Place = (usize, usize);

/// 仮の token。`at` の `release` か `decref` が、構築子 `ctor` (フィールドは `fields` 個) の値 `value` の箱を手放す。
struct Token {
    at: Place,
    value: VarId,
    ctor: Ctor,
    fields: usize,
    words: u32,
    /// `decref` の元を token の `release` に書き換えるときに付ける、構造体の `unbox` の箱の印。
    unboxed: bool,
    /// 元の文を上げる先。同じブロックの、この token を受ける `con` の文の番号である。
    moved_to: Option<usize>,
}

/// `con` が受け取る token の番号と、その箱の使い方。
struct Pairing {
    token: usize,
    in_place: bool,
    skip: Vec<bool>,
}

/// 道が使えるtokenの番号。昇順が定義の順である。`TOKEN_LIMIT`個までなので、写すのも調べるのも定数の手間で済む。
#[derive(Clone, Copy)]
struct Tokens {
    ids: [u32; TOKEN_LIMIT],
    len: u8,
}

impl Tokens {
    const EMPTY: Tokens = Tokens {
        ids: [0; TOKEN_LIMIT],
        len: 0,
    };

    fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.ids[..self.len as usize].iter().map(|&id| id as usize)
    }

    fn contains(&self, id: usize) -> bool {
        self.iter().any(|held| held == id)
    }

    /// 新しいtokenを足す。新しい番号はどの番号よりも大きいので、末尾に足せば昇順のままである。満ちていれば、最も前に
    /// 定義したtokenを道から除く。除いたtokenは、yieldしうる呼び出しの前と同じく、この道ではもう使えない
    /// (docs/spec/lir.mdの「組の選び方」)。
    fn push(&mut self, id: usize) {
        let id = u32::try_from(id).expect("a function has fewer than 2^32 tokens");
        debug_assert!(self.iter().all(|held| held < id as usize));
        if self.len as usize == TOKEN_LIMIT {
            self.ids.copy_within(1.., 0);
            self.len -= 1;
        }
        self.ids[self.len as usize] = id;
        self.len += 1;
    }

    fn remove(&mut self, id: usize) {
        let len = self.len as usize;
        if let Some(at) = self.ids[..len].iter().position(|&held| held as usize == id) {
            self.ids.copy_within(at + 1..len, at);
            self.len -= 1;
        }
    }

    /// `keep`を満たすtokenだけを、順を変えずに残す。
    fn filter(&self, mut keep: impl FnMut(usize) -> bool) -> Tokens {
        let mut kept = Tokens::EMPTY;
        for id in self.iter().filter(|&id| keep(id)) {
            kept.ids[kept.len as usize] = id as u32;
            kept.len += 1;
        }
        kept
    }
}

/// 道ごとの状態。`known`は関数ごとのアリーナ`Planner::sets`に持つ。`switch`の行き先へ道を渡しても集合は写さず、
/// 合流の共通部分は2つの道の違う所だけをたどる。写しを持つと、値を続けて分解してから分岐を続ける本体で、値の数と
/// 分岐の数の積の時間がかかる。
///
/// `known`は、この道で構築子が分かっている変数から、その構築子の番号(`Planner::know`)への写像である。変数は1回だけ
/// 定義され、データは変わらないので、事実は消えない。
#[derive(Clone, Copy)]
struct Path {
    known: SetId,
    tokens: Tokens,
}

impl Path {
    const EMPTY: Path = Path {
        known: SetId::EMPTY,
        tokens: Tokens::EMPTY,
    };
}

/// 元の文を上げる先を、文を前へたどらずに求めるための表。文の位置は関数全体の通し番号(1から)にする。フィールドの
/// 出どころは森になるので、変数に行きがけの順の番号を付けると、ある値を分解して束縛した変数は番号の区間になる。
/// 番号の区間の最大値を求める木(セグメント木)に、その変数を最後に使った文の位置を持つ。
struct Uses {
    /// 変数の行きがけの順の番号と、その下の変数の数(自分を含む)。
    enter: Vec<u32>,
    size: Vec<u32>,
    /// 区間の最大値を求める木。葉は`leaves..`にある。
    tree: Vec<usize>,
    leaves: usize,
    /// ブロックごとの、最初の文の前の位置。
    base: Vec<usize>,
    /// この位置までの文を記録した。
    recorded: usize,
    /// yieldしうる呼び出しの最後の位置。
    last_yield: usize,
}

impl Uses {
    fn new(function: &LirFn, origins: &[Option<(VarId, Ctor, usize)>]) -> Uses {
        let vars = function.vars.len();
        let mut children: Vec<Vec<usize>> = vec![Vec::new(); vars];
        for (var, origin) in origins.iter().enumerate() {
            if let Some((parent, _, _)) = *origin {
                children[parent.0 as usize].push(var);
            }
        }
        let mut enter = vec![0; vars];
        let mut size = vec![1; vars];
        let mut order = Vec::with_capacity(vars);
        let mut stack: Vec<usize> = (0..vars).filter(|&var| origins[var].is_none()).collect();
        while let Some(var) = stack.pop() {
            enter[var] = order.len() as u32;
            order.push(var);
            stack.extend(&children[var]);
        }
        for &var in order.iter().rev() {
            if let Some((parent, _, _)) = origins[var] {
                size[parent.0 as usize] += size[var];
            }
        }
        let leaves = vars.next_power_of_two();
        let mut at = 0;
        let base = function
            .blocks
            .iter()
            .map(|block| {
                let base = at;
                at += block.stmts.len();
                base
            })
            .collect();
        Uses {
            enter,
            size,
            tree: vec![0; 2 * leaves],
            leaves,
            base,
            recorded: 0,
            last_yield: 0,
        }
    }

    /// `var`を位置`at`で使う。位置は後の文ほど大きいので、道の節点はどれもこの位置になる。
    fn used(&mut self, var: VarId, at: usize) {
        let mut node = self.leaves + self.enter[var.0 as usize] as usize;
        while node > 0 {
            self.tree[node] = at;
            node /= 2;
        }
    }

    /// 番号が`from..to`の変数を最後に使った位置。使っていなければ0である。
    fn latest(&self, from: usize, to: usize) -> usize {
        let (mut from, mut to) = (from + self.leaves, to + self.leaves);
        let mut latest = 0;
        while from < to {
            if from % 2 == 1 {
                latest = latest.max(self.tree[from]);
                from += 1;
            }
            if to % 2 == 1 {
                to -= 1;
                latest = latest.max(self.tree[to]);
            }
            from /= 2;
            to /= 2;
        }
        latest
    }
}

struct Planner<'a> {
    program: &'a Program,
    function: &'a LirFn,
    shapes: &'a [Vec<Shape>],
    /// フィールドの出どころ (分解した値、構築子、位置)。変数は1回だけ定義されるので (R5)、関数に1つの表にする。
    origins: Vec<Option<(VarId, Ctor, usize)>>,
    /// 構造体の `unbox` が読む箱。その `decref` から作る token の `release` にも、Perceus の `release` と同じ印を
    /// 付ける。箱がダミーなら空の token を作るためである
    /// (docs/spec/lir.md の「ダミーの値」)。
    unboxed: Vec<bool>,
    sets: LiveSets,
    /// `Path::known`の数が指す構築子。
    ctors: CtorNumbers,
    tokens: Vec<Token>,
    /// token を受ける `con` の位置と、その受け方。
    pairings: FxHashMap<Place, Pairing>,
    /// ブロックごとの、エントリで使える token と、そのブロックで `con` が使った token。
    available: Vec<Tokens>,
    used: Vec<Vec<usize>>,
    /// 今のブロックで、まだtokenを受けていない`con`の文の番号を、語の数ごとに持つ。
    unpaired: FxHashMap<u32, BTreeSet<usize>>,
    /// 元の文を上げる先を求める表。上げる先の候補が初めて現れるときに作る。
    uses: Option<Uses>,
}

impl<'a> Planner<'a> {
    fn new(program: &'a Program, function: &'a LirFn, shapes: &'a [Vec<Shape>]) -> Self {
        let mut origins = vec![None; function.vars.len()];
        let mut bind = |value: VarId, ctor: Ctor, slot: usize, field: VarId| {
            origins[field.0 as usize] = Some((value, ctor, slot));
        };
        for block in &function.blocks {
            for stmt in &block.stmts {
                match &stmt.kind {
                    StmtKind::Unpack {
                        value,
                        ctor,
                        fields,
                    } => {
                        for (slot, field) in fields.bound() {
                            bind(*value, *ctor, slot, field);
                        }
                    }
                    StmtKind::UnboxStruct {
                        value,
                        ctor,
                        fields,
                    } => {
                        for (slot, field) in fields.iter().enumerate() {
                            if let Some(field) = *field {
                                bind(*value, *ctor, slot, field);
                            }
                        }
                    }
                    _ => {}
                }
            }
            for_each_case_ctor(&block.term, |value, ctor, fields, _| {
                for (slot, &field) in fields.iter().enumerate() {
                    bind(value, ctor, slot, field);
                }
            });
        }
        let blocks = function.blocks.len();
        Planner {
            program,
            function,
            shapes,
            origins,
            unboxed: function.struct_boxes(),
            sets: LiveSets::default(),
            ctors: CtorNumbers::default(),
            tokens: Vec::new(),
            pairings: FxHashMap::default(),
            available: vec![Tokens::EMPTY; blocks],
            used: vec![Vec::new(); blocks],
            unpaired: FxHashMap::default(),
            uses: None,
        }
    }

    fn shape(&self, ctor: Ctor) -> &'a Shape {
        &self.shapes[ctor.layout.0 as usize][ctor.tag as usize]
    }

    /// この道で`var`の構築子が`ctor`だと分かる。
    fn know(&mut self, known: SetId, var: VarId, ctor: Ctor) -> SetId {
        let number = self.ctors.number(ctor);
        self.sets.put(known, var, number)
    }

    fn known(&self, known: SetId, var: VarId) -> Option<Ctor> {
        self.ctors.ctor(self.sets.count(known, var))
    }

    fn run(mut self) -> Plan {
        let function = self.function;
        // `switch` の行き先には、その `switch` の辺1本だけが入る (R3)。合流するブロックへは、入るすべての道で分かって
        // いる構築子だけを渡し、token は渡さない (docs/spec/lir.md の「reuse」)
        let mut entries: FxHashMap<usize, Path> = FxHashMap::default();
        for (index, block) in function.blocks.iter().enumerate() {
            let mut path = entries.remove(&index).unwrap_or(Path::EMPTY);
            self.available[index] = path.tokens;
            self.unpaired.clear();
            for (at, stmt) in block.stmts.iter().enumerate() {
                self.stmt(&mut path, (index, at), stmt);
            }
            match &block.term.kind {
                TermKind::Switch { cases, default, .. } => {
                    for case in cases {
                        entries.insert(case.target.0 as usize, path);
                    }
                    if let Some(default) = default {
                        entries.insert(default.0 as usize, path);
                    }
                    for_each_case_ctor(&block.term, |value, ctor, _, target| {
                        let entry = entries.get_mut(&(target.0 as usize));
                        let entry = entry.expect("inserted above");
                        entry.known = self.know(entry.known, value, ctor);
                    });
                }
                TermKind::Jump { target, args: _ } => {
                    let target = target.0 as usize;
                    match entries.get_mut(&target) {
                        Some(entry) => entry.known = self.sets.meet(entry.known, path.known),
                        None => {
                            entries.insert(
                                target,
                                Path {
                                    known: path.known,
                                    tokens: Tokens::EMPTY,
                                },
                            );
                        }
                    }
                }
                TermKind::Return(_) | TermKind::ReturnMany(_) | TermKind::TailCall(_) => {}
            }
        }
        self.finish()
    }

    fn stmt(&mut self, path: &mut Path, at: Place, stmt: &Stmt) {
        match &stmt.kind {
            // 構造体の `unbox` も `unpack` と同じく箱の構築子を知らせる
            // (docs/spec/lir.md の「reuse の元」)
            StmtKind::Unpack { value, ctor, .. } | StmtKind::UnboxStruct { value, ctor, .. } => {
                path.known = self.know(path.known, *value, *ctor);
            }
            StmtKind::Release {
                value,
                ctor,
                fields,
                token: None,
                unboxed: _,
            } => self.source(path, at, *value, *ctor, fields),
            // 構築子が分かっている箱の `decref` も元にする。レコードの更新では、フィールドがみな借りたまま読まれるので、
            // Perceus は `release` でなく `decref` を出す (docs/spec/lir.md の「reuse」)
            StmtKind::Decref(value) => {
                if let Some(ctor) = self.known(path.known, *value) {
                    self.source(path, at, *value, ctor, &[]);
                }
            }
            StmtKind::Let {
                var,
                rhs:
                    Rhs::Con {
                        ctor,
                        args,
                        reuse: None,
                    },
            } => self.pair(path, at, *var, *ctor, args),
            StmtKind::Let {
                var: _,
                rhs: Rhs::Call(call),
            }
            | StmtKind::LetMany { vars: _, call }
                if may_yield(self.program, self.function, call) =>
            {
                path.tokens = Tokens::EMPTY
            }
            _ => {}
        }
    }

    /// `kept` は `release` が名前を書いた位置で、`decref` では空である。
    fn source(
        &mut self,
        path: &mut Path,
        at: Place,
        value: VarId,
        ctor: Ctor,
        kept: &[Option<VarId>],
    ) {
        let shape = self.shape(ctor);
        let Some(words) = source_words(shape) else {
            return;
        };
        let id = self.tokens.len();
        self.tokens.push(Token {
            at,
            value,
            ctor,
            fields: shape.positions.len(),
            words,
            unboxed: self.unboxed[value.0 as usize],
            moved_to: None,
        });
        if !self.move_up(at, id, kept) {
            path.tokens.push(id);
        }
    }

    /// 元の文を同じブロックの中で上げて、`con`と組にする。上げる先は、越えられない文より後ろの、まだtokenを受けて
    /// いない同じ語の数の`con`のうち、いちばん前のものの直前である。越えられないのは、元の値か、元の値を分解して束縛した
    /// 変数(名前を書いて残すフィールドそのものを除く。残すフィールドをさらに分解した変数は含む)を使う文と、yieldしうる
    /// 呼び出しである。そうした`con`がなければ上げない。上げた元はすぐに組になるので、元の文に戻すことはない
    /// (docs/spec/lir.mdの「組の選び方」)。
    fn move_up(&mut self, (block, at): Place, id: usize, kept: &[Option<VarId>]) -> bool {
        let words = self.tokens[id].words;
        if self.unpaired.get(&words).is_none_or(BTreeSet::is_empty) {
            return false;
        }
        let from = self.after_blocker((block, at), self.tokens[id].value, kept);
        let waiting = self.unpaired.get_mut(&words).expect("checked above");
        let Some(&index) = waiting.range(from..).next() else {
            return false;
        };
        waiting.remove(&index);
        let stmts = &self.function.blocks[block].stmts;
        let StmtKind::Let {
            var,
            rhs: Rhs::Con { ctor, args, .. },
        } = &stmts[index].kind
        else {
            unreachable!("an unpaired position holds a con");
        };
        let (_, in_place, skip) = self.fit(&self.tokens[id], *var, *ctor, args);
        self.tokens[id].moved_to = Some(index);
        self.used[block].push(id);
        let pairing = Pairing {
            token: id,
            in_place,
            skip,
        };
        self.pairings.insert((block, index), pairing);
        true
    }

    /// `block`の文`at`の`value`の`release`を上げるときに越えられない、`at`より前の最後の文の次の番号。そうした文が
    /// ブロックになければ0である。
    ///
    /// 越えられないのは、yieldしうる呼び出しと、`release`の後で使えなくなる変数を使う文である。名前を書いて残す
    /// フィールドだけは、`release`の後に所有になるので使える。分解の入れ子の下の変数は、持ち主が`value`のままなので
    /// 使えない(docs/spec/lir.mdの「verifier」)。上げるたびに文を前へたどると、長いブロックで手放す箱の数と文の数の積の
    /// 時間がかかる。
    fn after_blocker(&mut self, (block, at): Place, value: VarId, kept: &[Option<VarId>]) -> usize {
        let function = self.function;
        let uses = self
            .uses
            .get_or_insert_with(|| Uses::new(function, &self.origins));
        let base = uses.base[block];
        for index in uses.recorded.saturating_sub(base)..at {
            let stmt = &function.blocks[block].stmts[index];
            let position = base + index + 1;
            if let StmtKind::Let {
                rhs: Rhs::Call(call),
                ..
            }
            | StmtKind::LetMany { call, .. } = &stmt.kind
                && may_yield(self.program, function, call)
            {
                uses.last_yield = position;
            }
            for_each_var(stmt, |var| uses.used(var, position));
        }
        uses.recorded = uses.recorded.max(base + at);
        // `value`の区間から、残すフィールドの番号を抜いて調べる
        let mut left: Vec<usize> = kept
            .iter()
            .enumerate()
            .filter_map(|(slot, field)| {
                let field = (*field)?;
                let (parent, _, from) = self.origins[field.0 as usize]?;
                (parent == value && from == slot).then(|| uses.enter[field.0 as usize] as usize)
            })
            .collect();
        left.sort_unstable();
        let start = uses.enter[value.0 as usize] as usize;
        let end = start + uses.size[value.0 as usize] as usize;
        let mut blocker = uses.last_yield;
        let mut from = start;
        for point in left.into_iter().chain([end]) {
            blocker = blocker.max(uses.latest(from, point));
            from = point + 1;
        }
        blocker.saturating_sub(base)
    }

    /// 同じ語の数の token のうち、書かないフィールドが最も多いもの、次にその場で作り直せるもの、次に最も後に定義した
    /// ものを選ぶ (docs/spec/lir.md の「reuse」)。
    fn pair(&mut self, path: &mut Path, at: Place, var: VarId, ctor: Ctor, args: &[Atom]) {
        let shape = self.shape(ctor);
        let Some(words) = source_words(shape) else {
            return;
        };
        // 負ける候補の書かない印は作らず、数だけを比べる
        let best = path
            .tokens
            .iter()
            .filter(|&id| self.tokens[id].words == words)
            .max_by_key(|&id| {
                let token = &self.tokens[id];
                let skips = (0..args.len())
                    .filter(|&index| self.skips_at(token, shape, args, index))
                    .count();
                (skips, self.in_place(token, var, ctor), id)
            });
        if let Some(token) = best {
            let (_, in_place, skip) = self.fit(&self.tokens[token], var, ctor, args);
            path.tokens.remove(token);
            self.used[at.0].push(token);
            let pairing = Pairing {
                token,
                in_place,
                skip,
            };
            self.pairings.insert(at, pairing);
        } else {
            self.unpaired.entry(words).or_default().insert(at.1);
        }
    }

    /// token を `var = con ctor(args)` に使うときの、書かない引数の数、その場で作り直せるか、書かない印。
    fn fit(
        &self,
        token: &Token,
        var: VarId,
        ctor: Ctor,
        args: &[Atom],
    ) -> (usize, bool, Vec<bool>) {
        let shape = self.shape(ctor);
        let skip: Vec<bool> = (0..args.len())
            .map(|index| self.skips_at(token, shape, args, index))
            .collect();
        let skips = skip.iter().filter(|&&skip| skip).count();
        (skips, self.in_place(token, var, ctor), skip)
    }

    fn in_place(&self, token: &Token, var: VarId, ctor: Ctor) -> bool {
        token.ctor == ctor
            && (self.function.mark(token.value) == Mark::Unr
                || self.function.mark(var) == Mark::Lin)
    }

    /// 引数`index`を書かないか。書かないのは、tokenの元の値を分解して束縛した変数で、語の種類と物理的な位置が元と
    /// 同じものである。箱は中身を消さないので、その位置には同じ語が残っている。
    fn skips_at(&self, token: &Token, shape: &Shape, args: &[Atom], index: usize) -> bool {
        let from = self.shape(token.ctor);
        match args[index] {
            Atom::Var(var) => self.origins[var.0 as usize].is_some_and(|(value, ctor, slot)| {
                value == token.value
                    && ctor == token.ctor
                    && scanned(from, slot) == scanned(shape, index)
                    && from.positions[slot] == shape.positions[index]
            }),
            Atom::Int(_) | Atom::Float(_) | Atom::Unit | Atom::Tag(_) | Atom::Fn(_) => false,
        }
    }

    /// 使ったtokenを残し、一部の道で使わないtokenを、その道で使わないと決まる行き先のエントリで手放す。行き先から
    /// `switch`の辺だけでたどれるブロックのどこでも使わなければ、そこで決まる。tokenは合流するブロックへ流れず、
    /// yieldしうる呼び出しと`jump`、`return`、`tail`の前と、上限で道から除く所で消えるので、使わない道はどれも、
    /// そのような行き先のエントリを通る。行き先ごとの手間は`TOKEN_LIMIT`の2乗までである。
    fn finish(self) -> Plan {
        let blocks = self.function.blocks.len();
        let mut kept = vec![false; self.tokens.len()];
        #[expect(
            clippy::iter_over_hash_type,
            clippy::disallowed_methods,
            reason = "`kept`の旗を立てるだけで、回る順は結果に届かない"
        )]
        for pairing in self.pairings.values() {
            kept[pairing.token] = true;
        }
        // needed[b]は、bのエントリで使えるtokenのうち、bから`switch`の辺だけでたどれるブロックのどこかで使うもので
        // ある。行き先の番号は大きいので、後ろからたどれば、行き先の分は求め終わっている。`stamp`はtokenごとに、その
        // tokenを使うと分かったブロックのうち、最後に調べたものを持つ
        let mut needed = vec![Tokens::EMPTY; blocks];
        let mut stamp = vec![usize::MAX; self.tokens.len()];
        for (index, block) in self.function.blocks.iter().enumerate().rev() {
            for &id in &self.used[index] {
                stamp[id] = index;
            }
            if let TermKind::Switch { .. } = block.term.kind {
                for target in block.term.kind.successors() {
                    for id in needed[target.0 as usize].iter() {
                        stamp[id] = index;
                    }
                }
            }
            needed[index] = self.available[index].filter(|id| stamp[id] == index);
        }
        // 行き先tで手放すのは、tより下で使わないtokenのうち、`switch`のブロックで定義したか、そのブロックより下の
        // どこかで使うものである。そうでないtokenは、もっと上の行き先のエントリで手放してある
        let mut drops: Vec<Vec<usize>> = vec![Vec::new(); blocks];
        for (index, block) in self.function.blocks.iter().enumerate() {
            if let TermKind::Switch { .. } = block.term.kind {
                let needed_here = needed[index];
                let dropped_above = self.available[index].filter(|id| !needed_here.contains(id));
                for target in block.term.kind.successors() {
                    let target = target.0 as usize;
                    let needed_there = needed[target];
                    drops[target] = self.available[target]
                        .iter()
                        .filter(|&id| {
                            kept[id] && !needed_there.contains(id) && !dropped_above.contains(id)
                        })
                        .collect();
                }
            }
        }
        Plan {
            tokens: self.tokens,
            kept,
            pairings: self.pairings,
            drops,
        }
    }
}

/// 構築子の箱がreuseの元になれるなら、組を作るときに比べる語の数を返す。フィールドのない構築子は箱でなく即値で、
/// 走査する語が`Shape::REUSE_SCANNED_LIMIT`個以上の形は組に入れない (docs/spec/lir.mdの「reuse」)。
pub(crate) fn source_words(shape: &Shape) -> Option<u32> {
    if shape.positions.is_empty() {
        return None;
    }
    shape.reuse_words()
}

/// 文が使う変数。`dup`、`decref`、`release` の対象と、`release` が名前を書いたフィールドも数える。
fn for_each_var(stmt: &Stmt, mut f: impl FnMut(VarId)) {
    match &stmt.kind {
        StmtKind::Dup(var) | StmtKind::Decref(var) => f(*var),
        StmtKind::Release { value, fields, .. } => {
            f(*value);
            fields.iter().flatten().for_each(|&field| f(field));
        }
        StmtKind::Let { .. }
        | StmtKind::LetMany { .. }
        | StmtKind::Unpack { .. }
        | StmtKind::UnboxStruct { .. } => stmt.kind.for_each_atom(|atom| {
            if let Atom::Var(var) = atom {
                f(var);
            }
        }),
        StmtKind::DropToken(_) => {}
    }
}

/// 宣言の位置 `index` のフィールドが走査する語か。物理的な形では走査する語が先に並ぶので、位置が走査する語の数より
/// 小さければ走査する語である。
fn scanned(shape: &Shape, index: usize) -> bool {
    shape.positions[index] < shape.scanned
}

/// タグの `switch` の、フィールドを持つ構築子の case ごとに、scrutinee、構築子、フィールド、行き先を渡す。
fn for_each_case_ctor(term: &Term, mut f: impl FnMut(VarId, Ctor, &[VarId], BlockId)) {
    if let TermKind::Switch {
        scrutinee: Atom::Var(value),
        layout: Some(layout),
        cases,
        default: _,
    } = &term.kind
    {
        // フィールドのない構築子は箱でなく即値で、元にも分解の元にもならない。数えても写す状態が大きくなるだけである
        for case in cases.iter().filter(|case| !case.fields.is_empty()) {
            if let [CasePattern::Tag(tag)] = case.patterns[..] {
                let ctor = Ctor {
                    layout: *layout,
                    tag,
                };
                f(*value, ctor, &case.fields, case.target);
            }
        }
    }
}

struct Plan {
    tokens: Vec<Token>,
    kept: Vec<bool>,
    pairings: FxHashMap<Place, Pairing>,
    /// ブロックごとの、エントリで手放す token。
    drops: Vec<Vec<usize>>,
}

impl Plan {
    fn apply(self, function: &mut LirFn) {
        let mut vars = vec![None; self.tokens.len()];
        for (id, token) in self.tokens.iter().enumerate() {
            if !self.kept[id] {
                continue;
            }
            function.vars.push(VarInfo {
                name: "r".to_string(),
                repr: Repr::Token,
                mark: Mark::Unr,
            });
            let var = VarId(function.vars.len() as u32 - 1);
            vars[id] = Some(var);
            let (block, at) = token.at;
            let stmt = &mut function.blocks[block].stmts[at].kind;
            match *stmt {
                StmtKind::Release { ref mut token, .. } => *token = Some(var),
                StmtKind::Decref(value) => {
                    *stmt = StmtKind::Release {
                        value,
                        ctor: token.ctor,
                        fields: vec![None; token.fields],
                        token: Some(var),
                        unboxed: token.unboxed,
                    }
                }
                ref other => {
                    unreachable!("a token comes from a release or a decref, not {other:?}")
                }
            }
        }
        #[expect(
            clippy::iter_over_hash_type,
            reason = "鍵(ブロック、位置)ごとに別の文の`reuse`を書くだけで、回る順は結果に届かない"
        )]
        for ((block, at), pairing) in self.pairings {
            let reuse = Reuse {
                token: vars[pairing.token].expect("a paired token is kept"),
                in_place: pairing.in_place,
                skip: pairing.skip,
            };
            match &mut function.blocks[block].stmts[at].kind {
                StmtKind::Let {
                    rhs: Rhs::Con { reuse: slot, .. },
                    ..
                } => *slot = Some(reuse),
                other => unreachable!("a token goes to a con, not {other:?}"),
            }
        }
        let mut moves: FxHashMap<usize, Vec<(usize, usize)>> = FxHashMap::default();
        for token in &self.tokens {
            if let Some(target) = token.moved_to {
                moves
                    .entry(token.at.0)
                    .or_default()
                    .push((target, token.at.1));
            }
        }
        #[expect(
            clippy::iter_over_hash_type,
            reason = "ブロックごとに別々に文を並べ替えるだけで、回る順は結果に届かない"
        )]
        for (block, moves) in moves {
            let targets: FxHashMap<usize, usize> = moves.iter().copied().collect();
            let mut old: Vec<Option<Stmt>> = std::mem::take(&mut function.blocks[block].stmts)
                .into_iter()
                .map(Some)
                .collect();
            let mut stmts = Vec::with_capacity(old.len());
            for index in 0..old.len() {
                if let Some(&source) = targets.get(&index) {
                    stmts.push(old[source].take().expect("a source moves once"));
                }
                if let Some(stmt) = old[index].take() {
                    stmts.push(stmt);
                }
            }
            function.blocks[block].stmts = stmts;
        }
        for (block, drops) in self.drops.into_iter().enumerate() {
            if drops.is_empty() {
                continue;
            }
            let block = &mut function.blocks[block];
            // ブロックのエントリに置くので、ブロックの最初の文か終端の出どころを受け継ぐ
            let at = block.stmts.first().map_or(block.term.at, |stmt| stmt.at);
            let stmts = &mut block.stmts;
            let rest = std::mem::take(stmts);
            stmts.extend(drops.into_iter().map(|id| {
                Stmt::new(
                    at,
                    StmtKind::DropToken(vars[id].expect("a dropped token is kept")),
                )
            }));
            stmts.extend(rest);
        }
    }
}
