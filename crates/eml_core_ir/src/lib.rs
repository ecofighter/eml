//! Core IR (docs/spec/core-ir.md)。型付き HIR から変換する、前向きの辺だけを持つ基本ブロックの列で表す IR で、
//! エフェクトを明示する。RC、box、末尾呼び出しは持たない。これらは EP の後に変換した LIR (`eml_lir`) の上で入れる
//! (docs/spec/core-ir.md の「実行系の方針」)。

use eml_extern::{CFunction, CHandleType, ExternRef, FunctionRow};
use eml_lir::{
    At, Atom, BlockId, Case, Ctor, EffectInfo, Fields, FnIdx, Layout, LayoutCtor, LayoutId, Mark,
    MaskRef, Masks, Prim, Repr, Scope, Source, Structs, VarId, VarInfo,
};

mod bound;
mod builder;
mod evidence;
mod liveness;
mod lowering;
mod name_hash;
mod optimize;
mod pipeline;
mod scc;
mod tail;
pub mod text;
mod translate;
mod verify;

pub use evidence::evidence;
pub use lowering::to_lir;
pub use optimize::optimize;
pub use pipeline::{Input, Pass, core_until, lower, lower_until};
pub use translate::boxed_repr;
pub use verify::{verify_evidence, verify_placed, verify_translated};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub functions: Vec<CoreFn>,
    /// 実行のエントリ。`main`を`()`で呼ぶ関数で、始めの関数があればその結果を引数に1つ受け、なければ引数を取らない
    /// (docs/spec/core-ir.mdの「変換の規則」)。
    pub entry: FnIdx,
    /// 始めの関数。あれば、エンジンはエントリより先にこれを引数なしで呼び、その結果をエントリに渡す
    /// (docs/spec/core-ir.mdの「変換の規則」)。
    pub root: Option<FnIdx>,
    /// 文字列リテラルの定数表。`ConstString`と`CasePattern::String`が添字で引く。コード生成は項目ごとに
    /// 凍結した領域の物体を1つ作り、`ConstString`はその物体の参照を1つ作る (docs/spec/native.mdの「値と定数」)。
    pub strings: Vec<String>,
    /// データの配置の表。`con`、`switch`、`unpack`(LIRでは`release`も)が`LayoutId`で引く。表の順は作業のための
    /// もので、テキストには現れない(docs/spec/core-ir.mdの「translate の配置」)。
    pub layouts: Vec<Layout>,
    /// 構造体の形の表 (`eml_lir::Structs`)。`Repr::Struct` の番号が引き、LIR へそのまま写す。
    pub structs: Structs,
    /// `mask`の表。`Rhs::Call`と`Prim::EvvMask`の番号が引き、LIRへそのまま写す。
    pub masks: Masks,
    /// エフェクトの表。添字は `Call::Handle`、`Call::Perform`、`Call::Clause`、基本操作の即値のエフェクトの番号で、
    /// HIR の `EffectId` の添字と同じである。
    pub effects: Vec<EffectInfo>,
    /// 表示用のパスの表。`Loc.file`と`Span.file`が添字で引く。
    pub files: Vec<String>,
    /// 出どころのソースの表。`Scope.source`が添字で引く(docs/spec/lir.mdの「出どころ」)。
    pub sources: Vec<Source>,
    /// 利用者の C の関数の表。`ExternRef` が引き、`to_lir` が LIR へ写す。
    pub c_functions: Vec<CFunction>,
    /// 利用者の C のハンドルの型の表。
    pub c_handles: Vec<CHandleType>,
}

impl Program {
    pub fn function(&self, idx: FnIdx) -> &CoreFn {
        &self.functions[idx.0 as usize]
    }

    pub fn row(&self, ext: ExternRef) -> FunctionRow<'_> {
        ext.row(&self.c_functions)
    }

    /// `size` 個の要素のタプルの配置。translate がタプルに使う配置と同じ形 (フィールドはどれも `tobj`) で、配置の表に
    /// なければ足す。
    pub(crate) fn tuple_layout(&mut self, size: usize) -> LayoutId {
        let name = format!("({})", ",".repeat(size - 1));
        if let Some(index) = self.layouts.iter().position(|layout| layout.name == name) {
            return LayoutId(index as u32);
        }
        self.layouts.push(Layout {
            name: name.clone(),
            constructors: vec![LayoutCtor {
                name,
                fields: vec![Repr::TObj; size],
            }],
        });
        LayoutId(self.layouts.len() as u32 - 1)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreFn {
    pub name: String,
    /// 内部の関数。値として生まれる関数である。translate のラムダ、handle の本体、節と `return` の節、包む関数
    /// (`$op$`、`$con$`、`$externN`、`$cont$`、`$cont$state`) と、optimize と EP が値として作る関数 (値として生まれた関数の
    /// 複製、`k` として渡す継続の関数、`f$kN`) が当たる。ABI は決めない。ABI は型と一様な位置 (`split`) で決まる
    /// (docs/spec/lir.md の「関数の ABI」)。optimize の複製の名前などが
    /// この印を読む。テキストの形では `internal fn` と書く (docs/spec/core-ir.md)。
    pub internal: bool,
    /// 一様な位置の始まり (`eml_lir::LirFn::split`)。テキストの形では `fn` の直前に `uniform from N` と書く。
    pub split: Option<u32>,
    /// 本体が yield しうる (docs/spec/core-ir.md の「`yields` の印」)。
    /// テキストの形では `internal` の後に `yields fn` と書く。
    pub yields: bool,
    /// in-placeのエントリの関数が受け持つ (エフェクト, 操作)。捕獲の後にevidenceと操作の引数を受け、操作の結果を
    /// 返す。`evidence`のエントリとしてだけ参照される。テキストの形では`yields`の後に`clause E.op fn`と書く
    /// (docs/spec/lir.mdの「エントリの関数の印」)。
    pub clause: Option<(u32, u32)>,
    pub vars: Vec<VarInfo>,
    /// 直接の呼び出しの結果の Repr。
    pub ret: Repr,
    pub ret_mark: Mark,
    /// `blocks[0]` がエントリで、その引数が関数の引数である。辺はすべて番号の大きいブロックへ向かう。
    pub blocks: Vec<Block>,
    /// 出どころのスコープの表。空でなく、`scopes[0]`が関数そのものの根である(docs/spec/lir.mdの「出どころ」)。
    pub scopes: Vec<Scope>,
}

impl CoreFn {
    /// 複製の `split`。`opened` は、鍵が開いた元の引数の位置と、その位置に入る新しい引数の数の組である。複製は元の
    /// 一様な位置のうち、開いた位置より後ろのものだけを一様に保つ。開いた位置とその前は型どおりにし、捕獲より前には
    /// 下げない (docs/spec/core-ir.md の「`con` の値の形についての特殊化」)。
    pub(crate) fn copy_split(&self, opened: &[(usize, usize)]) -> Option<u32> {
        let split = self.split? as usize;
        let first = opened
            .iter()
            .map(|&(position, _)| position + 1)
            .fold(split, usize::max);
        let added: usize = opened.iter().map(|&(_, count)| count).sum();
        Some((first + added - opened.len()) as u32)
    }

    /// 本体が参照する関数を訪れる。直接の呼び出しの相手は`FnRef::Direct`、`closure`の関数と関数の値`&f`と
    /// evidenceのエントリは`FnRef::Value`で渡す。関数の表を書き換えるパス (到達の除去、融合の順、`yields`と`split`の
    /// 見直し) が、どれも同じ形を見るようにする。
    pub(crate) fn for_each_fn_ref(&self, mut f: impl FnMut(FnIdx, FnRef)) {
        fn atom(atom: Atom, f: &mut impl FnMut(FnIdx, FnRef)) {
            if let Atom::Fn(target) = atom {
                f(target, FnRef::Value);
            }
        }
        for block in &self.blocks {
            for stmt in &block.stmts {
                let StmtKind::Let { var: _, rhs } = &stmt.kind else {
                    continue;
                };
                match rhs {
                    Rhs::Call {
                        call: Call::Direct(target, _),
                        mask: _,
                    } => f(*target, FnRef::Direct),
                    Rhs::MakeClosure(target, _) => f(*target, FnRef::Value),
                    Rhs::Evidence { entries, .. } => entries
                        .iter()
                        .for_each(|&(target, _)| f(target, FnRef::Value)),
                    _ => {}
                }
                rhs.for_each_atom(|a| atom(a, &mut f));
            }
            block.term.kind.for_each_atom(|a| atom(a, &mut f));
        }
    }

    /// `for_each_fn_ref` と同じ参照を、種類を区別せずに書き換える。
    pub(crate) fn for_each_fn_ref_mut(&mut self, mut f: impl FnMut(&mut FnIdx)) {
        fn atom(atom: &mut Atom, f: &mut impl FnMut(&mut FnIdx)) {
            if let Atom::Fn(target) = atom {
                f(target);
            }
        }
        for block in &mut self.blocks {
            for stmt in &mut block.stmts {
                let StmtKind::Let { var: _, rhs } = &mut stmt.kind else {
                    continue;
                };
                if let Rhs::MakeClosure(target, _)
                | Rhs::Call {
                    call: Call::Direct(target, _),
                    mask: _,
                } = rhs
                {
                    f(target);
                }
                if let Rhs::Evidence { entries, .. } = rhs {
                    entries.iter_mut().for_each(|(target, _)| f(target));
                }
                rhs.for_each_atom_mut(|a| atom(a, &mut f));
            }
            block.term.kind.for_each_atom_mut(|a| atom(a, &mut f));
        }
    }

    /// 文と終端の出どころを、ブロックの順に返す。
    pub fn ats(&self) -> impl Iterator<Item = At> + '_ {
        self.blocks.iter().flat_map(|block| {
            block
                .stmts
                .iter()
                .map(|stmt| stmt.at)
                .chain(std::iter::once(block.term.at))
        })
    }

    /// 文も終端も届かないスコープを表から除く。別の関数から切り出した関数は、元の表を受けてからこれで詰める
    /// (docs/spec/lir.mdの「出どころ」)。
    pub(crate) fn compact_scopes(&mut self) {
        eml_lir::origins::compact(
            &mut self.scopes,
            self.blocks.iter_mut().flat_map(|block| {
                block
                    .stmts
                    .iter_mut()
                    .map(|stmt| &mut stmt.at)
                    .chain(std::iter::once(&mut block.term.at))
            }),
        );
    }

    /// 本体に現れない変数を表から除き、残りの番号を順を保って詰める。手間は、本体と表の大きさの和に比例する。
    pub(crate) fn compact_vars(&mut self) {
        let mut used = vec![false; self.vars.len()];
        for block in &mut self.blocks {
            block.for_each_var_mut(|var| used[var.0 as usize] = true);
        }
        if used.iter().all(|&used| used) {
            return;
        }
        let mut next = 0;
        let numbers: Vec<VarId> = used
            .iter()
            .map(|&used| {
                let number = VarId(next);
                next += u32::from(used);
                number
            })
            .collect();
        for block in &mut self.blocks {
            block.for_each_var_mut(|var| *var = numbers[var.0 as usize]);
        }
        let mut used = used.into_iter();
        self.vars.retain(|_| used.next() == Some(true));
    }

    pub fn params(&self) -> &[VarId] {
        &self.blocks[BlockId::ENTRY.0 as usize].params
    }

    pub fn block(&self, id: BlockId) -> &Block {
        &self.blocks[id.0 as usize]
    }

    pub fn repr(&self, var: VarId) -> Repr {
        self.vars[var.0 as usize].repr
    }

    pub fn mark(&self, var: VarId) -> Mark {
        self.vars[var.0 as usize].mark
    }
}

/// 関数への参照の種類 (`CoreFn::for_each_fn_ref`)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FnRef {
    /// 直接の呼び出しの相手。
    Direct,
    /// 値として使う関数。`closure` の関数と関数の値 `&f` である。
    Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub params: Vec<VarId>,
    pub stmts: Vec<Stmt>,
    pub term: Term,
}

impl Block {
    /// ブロックの中の変数の出現(引数、束縛、使用、caseのフィールド、着地の印)をすべて訪れる。変数の表を詰めるのに
    /// 使う(`CoreFn::compact_vars`、docs/spec/core-ir.mdの「継続の関数」)。
    pub(crate) fn for_each_var_mut(&mut self, mut f: impl FnMut(&mut VarId)) {
        self.params.iter_mut().for_each(&mut f);
        for stmt in &mut self.stmts {
            match &mut stmt.kind {
                StmtKind::Let { var, rhs } => {
                    f(var);
                    rhs.for_each_atom_mut(|atom| {
                        if let Atom::Var(var) = atom {
                            f(var);
                        }
                    });
                    // 着地の印の変数は呼び出しが使う値ではなく `for_each_atom_mut` に出ないので、ここで写す
                    if let Rhs::Call {
                        call:
                            Call::Apply {
                                prompt: Some(marker),
                                ..
                            },
                        mask: _,
                    } = rhs
                    {
                        f(marker);
                    }
                }
                StmtKind::Unpack {
                    value,
                    ctor: _,
                    fields,
                } => {
                    f(value);
                    fields.vars_mut().iter_mut().for_each(&mut f);
                }
            }
        }
        self.term.kind.for_each_atom_mut(|atom| {
            if let Atom::Var(var) = atom {
                f(var);
            }
        });
        if let TermKind::Switch { cases, .. } = &mut self.term.kind {
            for case in cases {
                case.fields.iter_mut().for_each(&mut f);
            }
        }
    }
}

/// 文。命令と、その出どころ(docs/spec/lir.mdの「出どころ」)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stmt {
    pub at: At,
    pub kind: StmtKind,
}

impl Stmt {
    pub fn new(at: At, kind: StmtKind) -> Stmt {
        Stmt { at, kind }
    }

    /// 同じ出どころの別の命令。
    pub fn with(&self, kind: StmtKind) -> Stmt {
        Stmt { at: self.at, kind }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StmtKind {
    Let {
        var: VarId,
        rhs: Rhs,
    },
    /// コンストラクタが1つの型の値を分解する。行き先が「ブロックの残り」である1つの case の `switch` と同じ意味で、
    /// フィールドは `Case` のフィールドと同じ規則で束縛する。`ctor` の配置は、コンストラクタが1つで Repr が `obj`
    /// である (docs/spec/lir.md の「構造の規則」の R8)。
    Unpack {
        value: VarId,
        ctor: Ctor,
        fields: Fields,
    },
}

impl StmtKind {
    /// 文が定義する変数。
    pub fn defs(&self) -> &[VarId] {
        match self {
            StmtKind::Let { var, rhs: _ } => std::slice::from_ref(var),
            StmtKind::Unpack {
                value: _,
                ctor: _,
                fields,
            } => fields.vars(),
        }
    }

    /// 文が値として使う変数と定数。
    pub fn for_each_atom(&self, mut f: impl FnMut(Atom)) {
        match self {
            StmtKind::Let { var: _, rhs } => rhs.for_each_atom(f),
            StmtKind::Unpack {
                value,
                ctor: _,
                fields: _,
            } => f(Atom::Var(*value)),
        }
    }
}

/// 終端。命令と、その出どころ(docs/spec/lir.mdの「出どころ」)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Term {
    pub at: At,
    pub kind: TermKind,
}

impl Term {
    pub fn new(at: At, kind: TermKind) -> Term {
        Term { at, kind }
    }

    /// 同じ出どころの別の終端。
    pub fn with(&self, kind: TermKind) -> Term {
        Term { at: self.at, kind }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TermKind {
    Return(Atom),
    /// 並列な代入。実引数をすべて読んでから、行き先の引数に書く。
    Jump {
        target: BlockId,
        args: Vec<Atom>,
    },
    /// 合う case がなければ `default` に進む。行き先は引数を持たない。`layout` は、タグの case を持つ `switch` だけが
    /// 持つ (docs/spec/core-ir.md)。
    Switch {
        scrutinee: Atom,
        layout: Option<LayoutId>,
        cases: Vec<Case>,
        default: Option<BlockId>,
    },
}

impl TermKind {
    /// 行き先のブロック。`Switch` は case の順に、続けて `default` を返す。
    pub fn successors(&self) -> impl Iterator<Item = BlockId> + '_ {
        let (jump, cases, default) = match self {
            TermKind::Jump { target, args: _ } => (Some(*target), &[][..], None),
            TermKind::Switch {
                scrutinee: _,
                layout: _,
                cases,
                default,
            } => (None, &cases[..], *default),
            TermKind::Return(_) => (None, &[][..], None),
        };
        jump.into_iter()
            .chain(cases.iter().map(|case| case.target))
            .chain(default)
    }

    pub fn for_each_successor_mut(&mut self, mut f: impl FnMut(&mut BlockId)) {
        match self {
            TermKind::Jump { target, args: _ } => f(target),
            TermKind::Switch {
                scrutinee: _,
                layout: _,
                cases,
                default,
            } => {
                cases.iter_mut().for_each(|case| f(&mut case.target));
                if let Some(default) = default {
                    f(default);
                }
            }
            TermKind::Return(_) => {}
        }
    }

    pub fn for_each_atom(&self, mut f: impl FnMut(Atom)) {
        match self {
            TermKind::Return(atom) => f(*atom),
            TermKind::Jump { target: _, args } => args.iter().for_each(|&atom| f(atom)),
            TermKind::Switch {
                scrutinee,
                layout: _,
                cases: _,
                default: _,
            } => f(*scrutinee),
        }
    }

    pub fn for_each_atom_mut(&mut self, mut f: impl FnMut(&mut Atom)) {
        match self {
            TermKind::Return(atom) => f(atom),
            TermKind::Jump { target: _, args } => args.iter_mut().for_each(f),
            TermKind::Switch {
                scrutinee,
                layout: _,
                cases: _,
                default: _,
            } => f(scrutinee),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rhs {
    /// `mask`は呼び出しの間に飛ばす項目で、`Program.masks`の番号で持つ。空の`mask`は`None`である
    /// (docs/spec/core-ir.mdの「変換の規則」)。
    Call { call: Call, mask: Option<MaskRef> },
    /// 関数と先頭の引数の並びからクロージャを作る。ラムダの捕獲と部分適用は、どちらもこの形になる。
    MakeClosure(FnIdx, Vec<Atom>),
    /// externの関数をその場で実行する。emlのコードを呼び返さず、継続のフレームも積まない。呼び出しが起こした
    /// 実行時エラーには、文の出どころの位置を付ける(docs/spec/core-ir.md)。
    Extern { ext: ExternRef, args: Vec<Atom> },
    /// 文字列リテラルの参照を1つ作る。リテラルは不死の物体だが、LIR の `dup` と `decref` は釣り合いを保つ
    /// (docs/spec/lir.md の「値の表現」)。
    ConstString(u32),
    /// 引数を持つコンストラクタの値を作る。`args` の所有権は値に移る。引数のないコンストラクタの値は `Atom::Tag` で
    /// ある (docs/spec/core-ir.md)。
    Con { ctor: Ctor, args: Vec<Atom> },
    /// 値の所有権を受け取って捨てる。値は `()` である。
    Drop(Atom),
    /// evidence passing の基本操作。LIR と同じ操作で、結果は所有した値である。引数を消費するか借りるかは基本操作の表
    /// (`PrimRow::borrowed`) が決め、所有を扱う Perceus から後でだけ意味を持つ (docs/spec/lir.md の「基本操作」)。
    Prim(Prim, Vec<Atom>),
    /// エフェクトのevidenceを、状態、外側のリスト、操作の順のエントリ (節の関数と捕獲) とともに作る。EPだけが出し、
    /// LIRの同じ命令になる (docs/spec/lir.mdの「evidence」)。
    Evidence {
        effect: u32,
        state: Atom,
        outer: Atom,
        entries: Vec<(FnIdx, Vec<Atom>)>,
    },
}

impl Rhs {
    /// `mask` のない呼び出し。
    pub fn call(call: Call) -> Rhs {
        Rhs::Call { call, mask: None }
    }

    /// 右辺が使う値。関数、extern、`perform` の引数は、どれも所有権を受け取る。基本操作の引数を消費するか借りるかは
    /// 基本操作の表が決め、Perceus から後でだけ意味を持つ (docs/spec/lir.md の「基本操作」)。
    pub fn for_each_atom(&self, mut f: impl FnMut(Atom)) {
        match self {
            Rhs::Call { call, mask: _ } => call.for_each_atom(f),
            Rhs::MakeClosure(_, args)
            | Rhs::Extern { ext: _, args }
            | Rhs::Con { ctor: _, args }
            | Rhs::Prim(_, args) => args.iter().for_each(|&atom| f(atom)),
            Rhs::Drop(atom) => f(*atom),
            Rhs::ConstString(_) => {}
            Rhs::Evidence {
                effect: _,
                state,
                outer,
                entries,
            } => {
                f(*state);
                f(*outer);
                entries
                    .iter()
                    .flat_map(|(_, captures)| captures)
                    .for_each(|&atom| f(atom));
            }
        }
    }

    pub fn for_each_atom_mut(&mut self, mut f: impl FnMut(&mut Atom)) {
        match self {
            Rhs::Call { call, mask: _ } => call.for_each_atom_mut(f),
            Rhs::MakeClosure(_, args)
            | Rhs::Extern { ext: _, args }
            | Rhs::Con { ctor: _, args }
            | Rhs::Prim(_, args) => args.iter_mut().for_each(f),
            Rhs::Drop(atom) => f(atom),
            Rhs::ConstString(_) => {}
            Rhs::Evidence {
                effect: _,
                state,
                outer,
                entries,
            } => {
                f(state);
                f(outer);
                entries
                    .iter_mut()
                    .flat_map(|(_, captures)| captures)
                    .for_each(f);
            }
        }
    }
}

/// 呼び出し。クロージャと引数の所有権は呼び出しに移る。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Call {
    /// 呼ぶ相手が分かっていて、引数の個数が揃っている呼び出し。
    Direct(FnIdx, Vec<Atom>),
    /// 関数値の呼び出し。実行時に引数の個数を比べる (eval/apply)。`yields` は、この `apply` が受け持つ矢印の
    /// どれかが yield しうることである。translate は yield しうる矢印の後で `apply` を分けるので、それは最後の矢印
    /// である (docs/spec/core-ir.md の「`apply` の印と分け方」)。
    Apply {
        callee: Atom,
        args: Vec<Atom>,
        yields: bool,
        /// 着地の印。この呼び出しの中で始まったabortは、`prompt$`が使うevidence `v`を持つ呼び出しの
        /// フレームまでスタックを巻き戻す。`v`は呼び出しが消費も読みもしないので`for_each_atom`は
        /// 見せず、呼び出しの後も生きている`ev`の変数である (docs/spec/lir.mdの「着地の印」)。
        prompt: Option<VarId>,
    },
    /// handler を設け、本体の関数に `()` を適用する。translate だけが出し、EP が基本操作と `prompt$` の呼び出しに
    /// 置き換える (docs/spec/core-ir.md の「handle と `prompt$`」)。本体と節と `return` の節は、捕まえた変数を先頭の
    /// 引数に持つ関数の値である (docs/spec/core-ir.md)。節はエフェクトの操作の順に並ぶ。節は最後の引数で状態を、
    /// `ret` は本体の値と状態を受ける。状態のない handler では `init` が `()` である (docs/spec/core-ir.md)。
    Handle {
        effect: u32,
        init: Atom,
        body: Atom,
        clauses: Vec<Atom>,
        ret: Atom,
    },
    /// ユーザーのエフェクトの操作。translate だけが出し、EP が evidence を探す基本操作と節の呼び出しに置き換える
    /// (docs/spec/core-ir.md の「`perform` と節の3つの形」)。`resumable` は操作が `never` でないことで、変換の段の
    /// verifier がエフェクトの表と比べる。
    Perform {
        effect: u32,
        op: u32,
        resumable: bool,
        args: Vec<Atom>,
    },
    /// 継続を再開する。`state` は再開した handler の次の状態で、値は handle 式の値である。translate だけが出し、EP が
    /// `apply` に置き換える (docs/spec/core-ir.md の「再開と状態」)。
    Resume { k: Atom, arg: Atom, state: Atom },
    /// `effect`の操作`op`をする。`evv`から`effect`の最初のevidenceを探し、その操作のエントリを読み、evidenceと`args`で
    /// 呼ぶ。`args`は操作の引数で、引数と結果のReprは操作の表の`params`と`ret`から取る。`mask`は持たない
    /// (docs/spec/lir.mdの「節の呼び出し」)。
    Clause {
        effect: u32,
        op: u32,
        args: Vec<Atom>,
    },
    /// `par` の fork と join。`left` と `right` の関数値に `()` を適用する子を作り、両方の値を `pair` の構築子で組にして
    /// 返す。`mask` を持てる呼び出しで、末尾の位置の呼び出しにはならない (docs/spec/core-ir.md の「Core IR の命令」)。
    Par { left: Atom, right: Atom, pair: Ctor },
}

impl Call {
    /// 着地の印の変数。
    pub fn prompt(&self) -> Option<VarId> {
        match self {
            Call::Apply { prompt, .. } => *prompt,
            _ => None,
        }
    }

    /// 呼び出しが使う値。関数値の呼び出しでは、呼ばれる値が先に来る。
    pub fn for_each_atom(&self, mut f: impl FnMut(Atom)) {
        match self {
            Call::Direct(_, args)
            | Call::Perform {
                effect: _,
                op: _,
                resumable: _,
                args,
            }
            | Call::Clause {
                effect: _,
                op: _,
                args,
            } => args.iter().for_each(|&atom| f(atom)),
            Call::Apply {
                callee,
                args,
                yields: _,
                prompt: _,
            } => {
                f(*callee);
                args.iter().for_each(|&atom| f(atom));
            }
            Call::Handle {
                effect: _,
                init,
                body,
                clauses,
                ret,
            } => {
                f(*init);
                f(*body);
                clauses.iter().for_each(|&atom| f(atom));
                f(*ret);
            }
            Call::Resume { k, arg, state } => {
                f(*k);
                f(*arg);
                f(*state);
            }
            Call::Par {
                left,
                right,
                pair: _,
            } => {
                f(*left);
                f(*right);
            }
        }
    }

    pub fn for_each_atom_mut(&mut self, mut f: impl FnMut(&mut Atom)) {
        match self {
            Call::Direct(_, args)
            | Call::Perform {
                effect: _,
                op: _,
                resumable: _,
                args,
            }
            | Call::Clause {
                effect: _,
                op: _,
                args,
            } => args.iter_mut().for_each(&mut f),
            Call::Apply {
                callee,
                args,
                yields: _,
                prompt: _,
            } => {
                f(callee);
                args.iter_mut().for_each(&mut f);
            }
            Call::Handle {
                effect: _,
                init,
                body,
                clauses,
                ret,
            } => {
                f(init);
                f(body);
                clauses.iter_mut().for_each(&mut f);
                f(ret);
            }
            Call::Resume { k, arg, state } => {
                f(k);
                f(arg);
                f(state);
            }
            Call::Par {
                left,
                right,
                pair: _,
            } => {
                f(left);
                f(right);
            }
        }
    }
}
