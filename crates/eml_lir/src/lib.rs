//! LIR (docs/spec/lir.md)。EPの後のCore IRから写す、エフェクトの命令を持たない層で、box、RC、末尾呼び出しを
//! 明示する。ネイティブのコード生成器の入力になる。

use std::fmt;
use std::num::NonZeroU32;
use std::sync::Arc;

use eml_extern::RuntimeEntry;
use eml_extern::{CFunction, CHandleType, ExternRef, FunctionRow};
pub use eml_extern::{FloatBits, Mark, OpRet, Repr, StructId};
use rustc_hash::FxHashMap;

/// LIRのテキストの継ぎ目の版。継ぎ目の要約値が名指す。サンプルのテキストに見えない変更、つまりLIRの構文の意味、読み手が
/// 受け付けるテキスト、継ぎ目の手順を変えるときに手で上げる(docs/spec/lir.mdの「テキストの形」、docs/spec/seam.mdの「要約値」)。
pub const LIR_VERSION: u32 = 2;

mod borrow;
mod boxing;
mod canon;
pub mod check;
mod contract;
mod dispatch;
mod flatten;
mod limits;
pub mod liveness;
pub mod liveset;
pub mod origins;
mod perceus;
mod pipeline;
mod prim;
pub mod reuse;
mod splits;
pub mod syntax;
pub mod text;
mod trusted;
pub mod unwind;
mod variants;
mod verify;

pub use borrow::borrow;
pub use boxing::boxing;
pub use canon::canonical;
pub use contract::contract;
pub use dispatch::dispatch;
pub use flatten::flatten;
pub use limits::{LimitError, Refusal, limits};
pub use origins::{At, Scope, ScopeId, Source, SourceId, SourceKind, Span};
pub use perceus::perceus;
pub use pipeline::{Pass, passes_until};
pub use prim::{Prim, PrimRow, Step};
pub use reuse::reuse;
pub use trusted::Trusted;
pub use verify::{verify, verify_borrowed, verify_flattened, verify_lowered, verify_scopes};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub functions: Vec<LirFn>,
    /// 実行のエントリ。`main`を`()`で呼ぶ関数で、始めの関数があればその結果を引数に1つ受け、なければ引数を取らない
    /// (docs/spec/core-ir.mdの「変換の規則」)。
    pub entry: FnIdx,
    /// 始めの関数。あれば、エンジンはエントリより先にこれを引数なしで呼び、その結果をエントリに渡す
    /// (docs/spec/core-ir.mdの「変換の規則」、docs/spec/lir.mdの「エンジンの約束」)。
    pub root: Option<FnIdx>,
    /// 文字列リテラルの定数表。`ConstString`と`CasePattern::String`が添字で引く。コード生成は項目ごとに
    /// 凍結した領域の物体を1つ作り、`ConstString`はその物体の参照を1つ作る (docs/spec/native.mdの「値と定数」)。
    pub strings: Vec<String>,
    /// データの配置の表。`con`、`switch`、`unpack`、`release`が`LayoutId`で引く。表の順は作業のためのもので、
    /// `eml_core_ir::lower`の出力では正規形の順である(docs/spec/lir.mdの「正規形」)。
    pub layouts: Vec<Layout>,
    /// 構造体の形の表。`Repr::Struct` の番号が引く。
    pub structs: Structs,
    /// `mask`の表。`Atom::Mask`の番号が引く。
    pub masks: Masks,
    /// エフェクトの表。添字は`Call::Clause`と`mask`の表の項目のエフェクトの番号で、HIRの`EffectId`の添字と同じである。
    pub effects: Vec<EffectInfo>,
    /// 表示用のパスの表。`Loc.file` と `Span.file` が添字で引く。
    pub files: Vec<String>,
    /// 出どころのソースの表。`Scope.source` が添字で引く。同じソースは1つだけ入れる (docs/spec/lir.mdの「出どころ」)。
    pub sources: Vec<Source>,
    /// 利用者の C の関数の表。`ExternRef` が引く。LIR のパスは変えずに写す。
    pub c_functions: Vec<CFunction>,
    /// 利用者の C のハンドルの型の表。
    pub c_handles: Vec<CHandleType>,
}

impl Program {
    pub fn function(&self, idx: FnIdx) -> &LirFn {
        &self.functions[idx.0 as usize]
    }

    pub fn row(&self, ext: ExternRef) -> FunctionRow<'_> {
        ext.row(&self.c_functions)
    }

    /// 表にない番号なら `None` である。誤りを含む IR を表示でき、verifier がその番号を誤りとして報告できるようにする。
    pub fn layout(&self, id: LayoutId) -> Option<&Layout> {
        self.layouts.get(id.0 as usize)
    }

    /// 関数 (`FnIdx`) ごとの、引数の位置ごとの貸された印 (`LirFn::lends`)。直接の呼び出しで`Lends`が引く表である。
    pub fn lends(&self) -> Vec<Vec<bool>> {
        self.functions.iter().map(LirFn::lends).collect()
    }

    /// プログラムが`par`を持つか。verifierが末尾の`par`と`let (..)`の`par`を断るので、検証したプログラムでは`par`は
    /// `let`の文にだけある (docs/spec/lir.mdの「verifier」)。
    pub fn forks(&self) -> bool {
        self.functions.iter().any(|function| {
            function.blocks.iter().any(|block| {
                block.stmts.iter().any(|stmt| {
                    matches!(
                        stmt.kind,
                        StmtKind::Let {
                            rhs: Rhs::Call(Call::Par { .. }),
                            ..
                        }
                    )
                })
            })
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LirFn {
    pub name: String,
    /// 内部の関数。値として生まれる関数である (`eml_core_ir::CoreFn::internal`)。ABI は決めず、box の挿入は読まない。
    /// ABI は引数と `ret` の型どおりの Repr と一様な位置 (`split`) で決まる。テキストの形では `internal fn` と書く。
    pub internal: bool,
    /// 一様な位置の始まり。`Some(n)` なら、`n` 番目以降の引数と結果が一様である。捕獲はその前に来る。`None` は型どおりの
    /// 関数で、一様な位置を持たない。`split` は関数を作るときに付け、名前で決まる (docs/spec/lir.md の「関数の ABI」)。
    /// テキストの形では `fn` の直前に `uniform from N` と書く。
    pub split: Option<u32>,
    /// 本体が yield しうる (docs/spec/core-ir.md の「`yields` の印」)。
    /// テキストの形では `internal` の後に `yields fn` と書く。
    pub yields: bool,
    /// in-placeのエントリの関数が受け持つ (エフェクト, 操作)。捕獲の後にevidenceと操作の引数を受け、操作の結果を
    /// 返す。`evidence`のエントリとしてだけ参照される。テキストの形では`yields`の後に`clause E.op fn`と書く
    /// (docs/spec/lir.mdの「エントリの関数の印」)。
    pub clause: Option<(u32, u32)>,
    pub vars: Vec<VarInfo>,
    /// 直接の呼び出しの結果の Repr と印の並び。長さは1以上である。開くパス (flatten) の前はいつも1つで、開いた後は
    /// 構造体を返す関数がその葉を並べる (docs/spec/lir.md の「開く」)。
    /// テキストの形では、2つ以上の値を `-> (float, float)` と書く。
    pub rets: Vec<(Repr, Mark)>,
    /// `blocks[0]` がエントリで、その引数が関数の引数である。辺はすべて番号の大きいブロックへ向かう。
    pub blocks: Vec<Block>,
    /// 出どころのスコープの表。空でなく、`scopes[0]` が関数そのものの根である (docs/spec/lir.mdの「出どころ」)。
    pub scopes: Vec<Scope>,
}

impl LirFn {
    pub fn params(&self) -> &[VarId] {
        &self.blocks[BlockId::ENTRY.0 as usize].params
    }

    /// 引数の位置ごとに、貸された引数かどうか。
    pub fn lends(&self) -> Vec<bool> {
        let entry = &self.blocks[BlockId::ENTRY.0 as usize];
        entry
            .params
            .iter()
            .map(|param| entry.borrowed.contains(param))
            .collect()
    }

    /// 文と終端の出どころ。ブロックの順、文の順に、ブロックの終端を最後に並べる。
    pub fn ats(&self) -> impl Iterator<Item = At> + '_ {
        self.blocks.iter().flat_map(|block| {
            block
                .stmts
                .iter()
                .map(|stmt| stmt.at)
                .chain(std::iter::once(block.term.at))
        })
    }

    pub fn block(&self, id: BlockId) -> &Block {
        &self.blocks[id.0 as usize]
    }

    /// 貸された引数を持てない、固定の関数か。値として生まれる関数 (`split`)、節のエントリ、`$uniform`と`$owned`の変種、
    /// EPの補助の関数、ランタイムが名前で呼ぶ関数は、`apply`、節、ランタイムから入られ、
    /// どれも所有した語を渡すためである (docs/spec/lir.mdの「verifier」)。
    pub fn pinned(&self) -> bool {
        self.split.is_some()
            || self.clause.is_some()
            || self.name.ends_with("$uniform")
            || self.name.ends_with("$owned")
            || ep_helper(&self.name)
            || RuntimeEntry::ALL
                .iter()
                .any(|entry| entry.name() == self.name)
    }

    pub fn repr(&self, var: VarId) -> Repr {
        self.vars[var.0 as usize].repr
    }

    pub fn mark(&self, var: VarId) -> Mark {
        self.vars[var.0 as usize].mark
    }

    /// 構造体の `unbox` が読む箱を、`VarId` の番号で引く表。Perceus はその箱を手放す所で `drop` か印の付いた
    /// `release` を選び、reuse と verifier は `release` の印を合わせる
    /// (docs/spec/lir.md の「ダミーの値」)。変数は1回だけ
    /// 定義されるので (R5)、関数に1つの表にする。表にない番号の変数は、verifier が別に誤りとして報告する。
    pub(crate) fn struct_boxes(&self) -> Vec<bool> {
        let mut boxes = vec![false; self.vars.len()];
        for stmt in self.blocks.iter().flat_map(|block| &block.stmts) {
            if let StmtKind::UnboxStruct { value, .. } = stmt.kind
                && let Some(slot) = boxes.get_mut(value.0 as usize)
            {
                *slot = true;
            }
        }
        boxes
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub params: Vec<VarId>,
    /// `params`の部分列で、貸された引数である。貸すのは関数のエントリだけ (呼び出した側が参照を持ち続ける) なので、
    /// 持ち主の欄はない。エントリのブロックの`borrowed`が関数の署名になる
    /// (docs/spec/lir.mdの「ブロックの列」)。
    pub borrowed: Vec<VarId>,
    pub stmts: Vec<Stmt>,
    pub term: Term,
}

/// 直接の呼び出しと`jump`のどの引数を、消費せずに貸すか。呼ばれる関数か行き先のブロックの`borrowed`の位置である。
/// externと基本操作の行 (`c_functions`) と合わせて、`for_each_consumed`と`for_each_lent`が読む使いと消費を
/// 分けるのに要るものになる。表をスライスで持つのは、パスが求めている途中の印からも作れるようにするためである
/// (docs/spec/lir.mdの「ブロックの列」)。
#[derive(Debug, Clone)]
pub struct Lends<'a> {
    pub c_functions: &'a [CFunction],
    /// `FnIdx`ごとの、引数の位置ごとの印 (`Program::lends`)。
    pub callees: &'a [Vec<bool>],
    /// 今の関数のブロックごとの、引数の位置ごとの印。
    pub blocks: Vec<Vec<bool>>,
}

impl<'a> Lends<'a> {
    pub fn new(c_functions: &'a [CFunction], callees: &'a [Vec<bool>], function: &LirFn) -> Self {
        let blocks = function
            .blocks
            .iter()
            .map(|block| {
                block
                    .params
                    .iter()
                    .map(|param| block.borrowed.contains(param))
                    .collect()
            })
            .collect();
        Lends {
            c_functions,
            callees,
            blocks,
        }
    }

    fn call(&self, callee: FnIdx) -> &[bool] {
        self.callees
            .get(callee.0 as usize)
            .map_or(&[], Vec::as_slice)
    }

    fn jump(&self, target: BlockId) -> &[bool] {
        self.blocks
            .get(target.0 as usize)
            .map_or(&[], Vec::as_slice)
    }
}

/// 印が`lent`に等しい引数を`f`に渡す。印の並びより後ろの位置は消費とする。verifierが別に報告する引数の数の誤りで、
/// 引数が見えなくならないようにするためである。
fn each_marked(args: &[Atom], marks: &[bool], lent: bool, mut f: impl FnMut(Atom)) {
    for (index, &atom) in args.iter().enumerate() {
        if marks.get(index).copied().unwrap_or(false) == lent {
            f(atom);
        }
    }
}

/// 文。命令と、その出どころ (docs/spec/lir.mdの「出どころ」)。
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
    /// 複数の値を返す呼び出しの結果を、値の順に束縛する。開くパスが構造体の結果を葉に開いて作り、開いた後の段だけに
    /// 現れる。テキストの形は `let (a.1: float, b.2: float) = call f(x.0)` である。値が1つの呼び出しは `Let` で書く。
    LetMany {
        vars: Vec<VarId>,
        call: Call,
    },
    /// コンストラクタが1つの型の値を分解する。行き先が「ブロックの残り」である1つの case の `switch` と同じ意味で、
    /// フィールドは `Case` のフィールドと同じ規則で束縛する。`ctor` の配置は、コンストラクタが1つで Repr が `obj`
    /// である (docs/spec/lir.md の「構造の規則」の R8)。
    Unpack {
        value: VarId,
        ctor: Ctor,
        fields: Fields,
    },
    /// 構造体の箱 `value` のフィールドを読み、`fields` に束縛する。`None` は読まないフィールドである。フィールドは
    /// `unpack` のフィールドと同じく値から借りる。開くパスが構造体の `unbox` から作り、開いた後の段だけに現れる。
    /// テキストの形は `let (x.4: float, _) = unbox w.3 Vec3` である
    /// (docs/spec/lir.md の「開く」)。
    UnboxStruct {
        value: VarId,
        ctor: Ctor,
        fields: Vec<Option<VarId>>,
    },
    Dup(VarId),
    Decref(VarId),
    /// `release x L #t(p1, .., pn)`。Perceus だけが入れる RC の命令である。分解した値 `x` の参照を1つ手放し、名前を
    /// 書いた位置の変数が、そのフィールドの参照を1つずつ受け取る。`None` は残さない位置である
    /// (docs/spec/lir.md)。
    /// `token` を持つ形 (`let r: token = release ..`) は reuse のパスが作る。x が一意なら箱を token `r` にし、そうでなければ
    /// 空の token を定義する。残す位置がなくてもよいのはこの形だけである (docs/spec/object-model.md の「reuse」)。
    Release {
        value: VarId,
        ctor: Ctor,
        fields: Vec<Option<VarId>>,
        token: Option<VarId>,
        /// 構造体の`unbox`で葉を借りた箱を手放す印。コード生成はダミーを受けても何もしない別の形にする。ふつうの
        /// `release`の速い道に確かめの分岐を足さないためである。テキストの形では`release unboxed`と書く
        /// (docs/spec/lir.mdの「ダミーの値」)。
        unboxed: bool,
    },
    /// `drop_token r`。使わなかった token を手放す。
    DropToken(VarId),
}

impl StmtKind {
    /// 文が定義する変数。
    pub fn defs(&self) -> impl Iterator<Item = VarId> + '_ {
        let (vars, fields): (&[VarId], &[Option<VarId>]) = match self {
            StmtKind::Let { var, rhs: _ } => (std::slice::from_ref(var), &[]),
            StmtKind::LetMany { vars, call: _ } => (vars, &[]),
            StmtKind::Unpack {
                value: _,
                ctor: _,
                fields,
            } => (fields.vars(), &[]),
            StmtKind::UnboxStruct {
                value: _,
                ctor: _,
                fields,
            } => (&[], fields),
            StmtKind::Release {
                token: Some(token), ..
            } => (std::slice::from_ref(token), &[]),
            StmtKind::Dup(_)
            | StmtKind::Decref(_)
            | StmtKind::Release { .. }
            | StmtKind::DropToken(_) => (&[], &[]),
        };
        vars.iter().copied().chain(fields.iter().flatten().copied())
    }

    /// 文が値として使う変数と定数。`Dup`、`Decref`、`Release` は Perceus の命令なので、値の使用に数えない。token は
    /// 値でないので、`DropToken` も数えない。
    pub fn for_each_atom(&self, mut f: impl FnMut(Atom)) {
        match self {
            StmtKind::Let { var: _, rhs } => rhs.for_each_atom(f),
            StmtKind::LetMany { vars: _, call } => call.for_each_atom(f),
            StmtKind::Unpack { value, .. } | StmtKind::UnboxStruct { value, .. } => {
                f(Atom::Var(*value))
            }
            StmtKind::Dup(_)
            | StmtKind::Decref(_)
            | StmtKind::Release { .. }
            | StmtKind::DropToken(_) => {}
        }
    }

    /// 文が値として名指す関数と、それぞれが捕獲する値の数 (`Rhs::for_each_fn`)。複数の値の呼び出しでは、引数の
    /// 関数の値である。
    pub fn for_each_fn(&self, mut f: impl FnMut(FnIdx, usize)) {
        match self {
            StmtKind::Let { var: _, rhs } => rhs.for_each_fn(f),
            _ => self.for_each_atom(|atom| {
                if let Atom::Fn(target) = atom {
                    f(target, 0);
                }
            }),
        }
    }

    /// `for_each_fn`と同じ関数を書き換える。
    pub fn for_each_fn_mut(&mut self, mut f: impl FnMut(&mut FnIdx, usize)) {
        match self {
            StmtKind::Let { var: _, rhs } => rhs.for_each_fn_mut(f),
            _ => self.for_each_atom_mut(|atom| {
                if let Atom::Fn(target) = atom {
                    f(target, 0);
                }
            }),
        }
    }

    /// `let` の右辺と複数の値の呼び出しの値。`unpack` の値は変数なので、定数に書き換える所ではない。
    pub fn for_each_atom_mut(&mut self, f: impl FnMut(&mut Atom)) {
        match self {
            StmtKind::Let { var: _, rhs } => rhs.for_each_atom_mut(f),
            StmtKind::LetMany { vars: _, call } => call.for_each_atom_mut(f),
            StmtKind::Unpack { .. }
            | StmtKind::UnboxStruct { .. }
            | StmtKind::Dup(_)
            | StmtKind::Decref(_)
            | StmtKind::Release { .. }
            | StmtKind::DropToken(_) => {}
        }
    }

    /// 値の使いのうち、基本操作、extern、直接の呼び出しの借用の引数 (`Rhs::for_each_lent`)。
    pub(crate) fn for_each_lent(&self, lends: &Lends, f: impl FnMut(Atom)) {
        match self {
            StmtKind::Let { var: _, rhs } => rhs.for_each_lent(lends, f),
            StmtKind::LetMany { vars: _, call } => call.for_each_lent(lends, f),
            _ => {}
        }
    }

    /// 値の使いのうち、参照を1つ受け取る「消費」。`unpack` と `unbox` の値は読むだけなので数えない
    /// (docs/spec/lir.md)。
    pub fn for_each_consumed(&self, lends: &Lends, f: impl FnMut(Atom)) {
        match self {
            StmtKind::Let { var: _, rhs } => rhs.for_each_consumed(lends, f),
            StmtKind::LetMany { vars: _, call } => call.for_each_consumed(lends, f),
            StmtKind::Unpack { .. }
            | StmtKind::UnboxStruct { .. }
            | StmtKind::Dup(_)
            | StmtKind::Decref(_)
            | StmtKind::Release { .. }
            | StmtKind::DropToken(_) => {}
        }
    }
}

/// 終端。命令と、その出どころ (docs/spec/lir.mdの「出どころ」)。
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
    /// 複数の値を返す。開くパスが構造体を返す `return` から作り、開いた後の段だけに現れる。テキストの形は
    /// `return (a.1, b.2)` である。
    ReturnMany(Vec<Atom>),
    /// 縮約が作る、末尾の呼び出しの要求。
    TailCall(Call),
    /// 並列な代入。実引数をすべて読んでから、行き先の引数に書く。
    Jump {
        target: BlockId,
        args: Vec<Atom>,
    },
    /// 合う case がなければ `default` に進む。行き先は引数を持たない。`layout` は、タグの case を持つ `switch` だけが
    /// 持つ (docs/spec/lir.md)。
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
            TermKind::Return(_) | TermKind::ReturnMany(_) | TermKind::TailCall(_) => {
                (None, &[][..], None)
            }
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
            TermKind::Return(_) | TermKind::ReturnMany(_) | TermKind::TailCall(_) => {}
        }
    }

    pub fn for_each_atom(&self, mut f: impl FnMut(Atom)) {
        match self {
            TermKind::Return(atom) => f(*atom),
            TermKind::TailCall(call) => call.for_each_atom(f),
            TermKind::ReturnMany(args) | TermKind::Jump { target: _, args } => {
                args.iter().for_each(|&atom| f(atom))
            }
            TermKind::Switch {
                scrutinee,
                layout: _,
                cases: _,
                default: _,
            } => f(*scrutinee),
        }
    }

    /// 値の使いのうち、参照を1つ受け取る「消費」。`switch` の scrutinee は読むだけなので数えない
    /// (docs/spec/lir.md)。`tail call`と`jump`の、貸された位置の引数は、消費でなく貸す使いである。
    pub fn for_each_consumed(&self, lends: &Lends, f: impl FnMut(Atom)) {
        match self {
            TermKind::TailCall(call) => call.for_each_consumed(lends, f),
            TermKind::Jump { target, args } => each_marked(args, lends.jump(*target), false, f),
            TermKind::Switch { .. } => {}
            TermKind::Return(_) | TermKind::ReturnMany(_) => self.for_each_atom(f),
        }
    }

    /// 値の使いのうち、`tail call`と`jump`の、貸された位置の引数。
    pub(crate) fn for_each_lent(&self, lends: &Lends, f: impl FnMut(Atom)) {
        match self {
            TermKind::TailCall(call) => call.for_each_lent(lends, f),
            TermKind::Jump { target, args } => each_marked(args, lends.jump(*target), true, f),
            TermKind::Switch { .. } | TermKind::Return(_) | TermKind::ReturnMany(_) => {}
        }
    }

    pub fn for_each_atom_mut(&mut self, mut f: impl FnMut(&mut Atom)) {
        match self {
            TermKind::Return(atom) => f(atom),
            TermKind::TailCall(call) => call.for_each_atom_mut(f),
            TermKind::ReturnMany(args) | TermKind::Jump { target: _, args } => {
                args.iter_mut().for_each(f)
            }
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
    Call(Call),
    /// 関数と先頭の引数の並びからクロージャを作る。ラムダの捕獲と部分適用は、どちらもこの形になる。
    MakeClosure(FnIdx, Vec<Atom>),
    /// extern の関数をその場で実行する。eml のコードを呼び返さず、継続のフレームも積まない。呼び出しが起こした
    /// 実行時エラーには、文の出どころの位置を付ける (docs/spec/lir.mdの「実行時エラー」)。
    Extern {
        ext: ExternRef,
        args: Vec<Atom>,
    },
    /// 文字列リテラルの参照を1つ作る。リテラルは不死の物体だが、`dup` と `decref` の釣り合いは保つ
    /// (docs/spec/lir.md の「値の表現」)。
    ConstString(u32),
    /// 引数を持つコンストラクタの値を作る。`args` の所有権は値に移る。引数のないコンストラクタの値は `Atom::Tag` で
    /// ある (docs/spec/lir.md)。`reuse` を持つ `con` は、token が空でなければその箱に作る。token は値でないので、
    /// `for_each_atom` は見せない。
    Con {
        ctor: Ctor,
        args: Vec<Atom>,
        reuse: Option<Reuse>,
    },
    /// 値の所有権を受け取って捨てる。値は `()` である。
    Drop(Atom),
    /// 箱を要する値 (`Repr::needs_box`) か、`Int` か `Float` の定数を箱に入れる。オペランドを消費し、所有した箱を作る。
    /// 箱の種類はオペランドの Repr で決まる (docs/spec/lir.md の「値の表現」)。スカラーの箱は `tobj` で、構造体の箱は
    /// 配置の `con` と同じ形のヒープの物体なので `obj` である
    /// (docs/spec/lir.md の「値の表現」)。
    Box(Atom),
    /// 箱から、箱を要する値を取り出す。`switch` の scrutinee と同じく値を読むだけで、所有権を受け取らない。取り出す値の
    /// 種類は束縛する変数の Repr で決まる。スカラーは `tobj` から、構造体は `obj` か `tobj` から取り出す。
    Unbox(Atom),
    /// evidence passing の基本操作。借用の印 (`PrimRow::borrowed`) が立つ引数は読むだけで、ほかの引数は extern と同じく
    /// 消費する。結果は所有した値である (docs/spec/lir.md の「基本操作」)。
    Prim(Prim, Vec<Atom>),
    /// エフェクト`effect`のevidenceを、状態、外側のリスト、操作ごとのエントリとともに1つの命令で作る。エントリは操作の
    /// 順に並び、節の関数とそのクロージャの捕獲を持つ。状態、外側のリスト、捕獲を消費する。呼び出しでも巻き戻しの地点
    /// でもない (docs/spec/lir.mdの「evidence」)。
    Evidence {
        effect: u32,
        state: Atom,
        outer: Atom,
        entries: Vec<(FnIdx, Vec<Atom>)>,
    },
}

impl Rhs {
    /// 右辺が使う値。消費する使いと読む使いの区別は`for_each_consumed`が決める。`evidence`は状態、外側のリスト、
    /// エントリの捕獲の順に渡す。
    pub fn for_each_atom(&self, mut f: impl FnMut(Atom)) {
        match self {
            Rhs::Call(call) => call.for_each_atom(f),
            Rhs::MakeClosure(_, args)
            | Rhs::Extern { ext: _, args }
            | Rhs::Con {
                ctor: _,
                args,
                reuse: _,
            }
            | Rhs::Prim(_, args) => args.iter().for_each(|&atom| f(atom)),
            Rhs::Drop(atom) | Rhs::Box(atom) | Rhs::Unbox(atom) => f(*atom),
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

    /// 右辺が値として名指す関数と、それぞれが捕獲する値の数。`closure`の関数は引数の数、関数の値`&f`は0、
    /// `evidence`のエントリは捕獲の数である。直接の呼び出しの相手は入らない。`evidence`のエントリは`Atom::Fn`でも
    /// `MakeClosure`でもないので、参照する関数を集める所はこれか`Stmt::for_each_fn`を使う。
    pub fn for_each_fn(&self, mut f: impl FnMut(FnIdx, usize)) {
        match self {
            Rhs::MakeClosure(target, args) => f(*target, args.len()),
            Rhs::Evidence { entries, .. } => entries
                .iter()
                .for_each(|(target, captures)| f(*target, captures.len())),
            _ => {}
        }
        self.for_each_atom(|atom| {
            if let Atom::Fn(target) = atom {
                f(target, 0);
            }
        });
    }

    /// 値の使いのうち、参照を1つ受け取る「消費」。`unbox` の値と、基本操作と extern の借用の引数は読むだけなので
    /// 数えない (docs/spec/lir.mdの「ブロックの列」「基本操作」「extern の借用」)。呼ばれる関数の貸された位置の、
    /// 直接の呼び出しの引数も数えない。これと`for_each_lent`が、Perceusとverifierが使う、読む使いと消費の唯一の
    /// 定義である。
    pub fn for_each_consumed(&self, lends: &Lends, f: impl FnMut(Atom)) {
        match self {
            Rhs::Unbox(_) => {}
            Rhs::Call(call) => call.for_each_consumed(lends, f),
            Rhs::Prim(prim, args) => each_marked(args, prim.row().borrowed, false, f),
            Rhs::Extern { ext, args } => {
                each_marked(args, ext.row(lends.c_functions).borrowed, false, f)
            }
            _ => self.for_each_atom(f),
        }
    }

    /// 値の使いのうち、基本操作とexternの借用の引数。読むだけなので`for_each_consumed`には入らない。
    /// 呼ばれる関数の貸された位置の、直接の呼び出しの引数も入る。貸す変数は、同じ命令の消費を当てた後も有効で
    /// なければならない (docs/spec/lir.mdの「extern の借用」)。
    pub(crate) fn for_each_lent(&self, lends: &Lends, f: impl FnMut(Atom)) {
        match self {
            Rhs::Call(call) => call.for_each_lent(lends, f),
            Rhs::Prim(prim, args) => each_marked(args, prim.row().borrowed, true, f),
            Rhs::Extern { ext, args } => {
                each_marked(args, ext.row(lends.c_functions).borrowed, true, f)
            }
            _ => {}
        }
    }

    pub fn for_each_atom_mut(&mut self, mut f: impl FnMut(&mut Atom)) {
        match self {
            Rhs::Call(call) => call.for_each_atom_mut(f),
            Rhs::MakeClosure(_, args)
            | Rhs::Extern { ext: _, args }
            | Rhs::Con {
                ctor: _,
                args,
                reuse: _,
            }
            | Rhs::Prim(_, args) => args.iter_mut().for_each(f),
            Rhs::Drop(atom) | Rhs::Box(atom) | Rhs::Unbox(atom) => f(atom),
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

    /// `for_each_fn`と同じ関数を、同じ捕獲の数と一緒に渡して書き換える。
    pub fn for_each_fn_mut(&mut self, mut f: impl FnMut(&mut FnIdx, usize)) {
        match self {
            Rhs::MakeClosure(target, args) => f(target, args.len()),
            Rhs::Evidence { entries, .. } => entries
                .iter_mut()
                .for_each(|(target, captures)| f(target, captures.len())),
            _ => {}
        }
        self.for_each_atom_mut(|atom| {
            if let Atom::Fn(target) = atom {
                f(target, 0);
            }
        });
    }
}

/// `con`が受け取るtokenと、その箱の使い方。どちらにするかも、どの引数を書かないかもLIRに書き、コード生成が
/// 同じ判断に従うようにする (docs/spec/object-model.mdの「reuse」)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reuse {
    pub token: VarId,
    /// ヘッダを書かずに使う (`reuse_in_place`)。偽ならヘッダを書き直す (`con_at`)。
    pub in_place: bool,
    /// 引数ごとの、書かない印。長さは `con` の引数の数である。箱は中身を消さないので、元の値から同じ物理的な位置に
    /// 取り出した変数は、書かなくてもその位置に残っている。
    pub skip: Vec<bool>,
}

/// 呼び出し。クロージャと引数の所有権は呼び出しに移る。LIR の呼び出しは `mask` を持たない
/// (docs/spec/core-ir.md の「`mask` の包み」)。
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
    /// `effect`の操作`op`をする。`evv`から`effect`の最初のevidenceを探し、その操作のエントリを読み、evidenceと`args`で
    /// 呼ぶ。`args`は操作の引数で、引数と結果のReprは操作の表の`params`と`ret`から取る。`mask`は持たない
    /// (docs/spec/lir.mdの「節の呼び出し」)。
    Clause {
        effect: u32,
        op: u32,
        args: Vec<Atom>,
    },
    /// `par` の fork と join。`left` と `right` の関数値に `()` を適用する子を作り、両方の値を `pair` の構築子で組にして
    /// 返す。結果は `obj` で、末尾の呼び出しにはならない (docs/spec/lir.md の「LIR の命令」)。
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
            | Call::Clause {
                effect: _,
                op: _,
                args,
            } => args.iter().for_each(|&atom| f(atom)),
            Call::Par {
                left,
                right,
                pair: _,
            } => {
                f(*left);
                f(*right);
            }
            Call::Apply {
                callee,
                args,
                yields: _,
                prompt: _,
            } => {
                f(*callee);
                args.iter().for_each(|&atom| f(atom));
            }
        }
    }

    /// 値の使いのうち消費。呼ばれる関数の貸された位置の、直接の呼び出しの引数を除くすべての値である。`apply`と`par`は
    /// 呼ぶ値と引数を、`clause`は引数を消費する。
    pub fn for_each_consumed(&self, lends: &Lends, f: impl FnMut(Atom)) {
        match self {
            Call::Direct(callee, args) => each_marked(args, lends.call(*callee), false, f),
            _ => self.for_each_atom(f),
        }
    }

    /// 値の使いのうち貸す使い。呼ばれる関数の貸された位置の、直接の呼び出しの引数である。
    pub(crate) fn for_each_lent(&self, lends: &Lends, f: impl FnMut(Atom)) {
        if let Call::Direct(callee, args) = self {
            each_marked(args, lends.call(*callee), true, f);
        }
    }

    pub fn for_each_atom_mut(&mut self, mut f: impl FnMut(&mut Atom)) {
        match self {
            Call::Direct(_, args)
            | Call::Clause {
                effect: _,
                op: _,
                args,
            } => args.iter_mut().for_each(f),
            Call::Par {
                left,
                right,
                pair: _,
            } => {
                f(left);
                f(right);
            }
            Call::Apply {
                callee,
                args,
                yields: _,
                prompt: _,
            } => {
                f(callee);
                args.iter_mut().for_each(f);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LayoutId(pub u32);

/// `mask` と `evv_mask` の項目。`effect` の evidence のうち、先に同じ `effect` が `keep` 個ある所から `skip` 個を
/// 飛ばす (docs/spec/core-ir.md の「`mask` の包み」)。`skip` は 1 以上で、並びは `effect` の真に昇順である。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MaskItem {
    pub effect: u32,
    pub keep: u32,
    pub skip: u32,
}

/// `mask`の表の番号。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MaskRef(pub u32);

/// `mask`の表。同じ項目の並びは1つの番号になるので、番号を比べれば`mask`を比べたことになる。表をプログラムに1つだけ
/// 置くので、文を別の関数へ写すときも番号をそのまま使える。番号は1つの`Program`の中だけで意味を持ち、テキストは関数ごとに
/// 振り直した番号を書く(docs/spec/lir.mdの「正規形」)。
#[derive(Clone, Default)]
pub struct Masks {
    items: Vec<Arc<[MaskItem]>>,
    ids: FxHashMap<Arc<[MaskItem]>, MaskRef>,
}

impl Masks {
    pub fn intern(&mut self, items: Vec<MaskItem>) -> MaskRef {
        if let Some(&id) = self.ids.get(&items[..]) {
            return id;
        }
        let id = MaskRef(self.items.len() as u32);
        let items: Arc<[MaskItem]> = items.into();
        self.items.push(Arc::clone(&items));
        self.ids.insert(items, id);
        id
    }

    /// 表にない番号なら`None`である。誤りを含むIRを表示でき、verifierがその番号を誤りとして報告できるようにする。
    pub fn get(&self, id: MaskRef) -> Option<&[MaskItem]> {
        self.items.get(id.0 as usize).map(|items| &items[..])
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// 番号の順の項目の並び。
    pub fn iter(&self) -> impl Iterator<Item = &[MaskItem]> {
        self.items.iter().map(|items| &items[..])
    }
}

impl std::ops::Index<MaskRef> for Masks {
    type Output = [MaskItem];

    fn index(&self, id: MaskRef) -> &[MaskItem] {
        &self.items[id.0 as usize]
    }
}

/// 番号は中身から決まるので、等しさは番号の順の項目で比べる。
impl PartialEq for Masks {
    fn eq(&self, other: &Masks) -> bool {
        self.items == other.items
    }
}

impl Eq for Masks {}

/// 中身から番号を引く表は項目の並びから決まるので、項目の並びだけを書く。
impl fmt::Debug for Masks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(&self.items).finish()
    }
}

/// `con`、`unpack`、`release` が指すコンストラクタ。タグは配置の中の添字で、宣言の順である。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Ctor {
    pub layout: LayoutId,
    pub tag: u32,
}

/// `unpack`が束縛するフィールド。すべてのフィールドを順に束縛するか、1つの場所だけを束縛する。場所の形では、ほかの
/// フィールドに変数がない(docs/spec/lir.mdの「ブロックの列」)。中身を隠すのは、場所に依る所が`vars`の添字を場所と
/// 取り違えないように、`vars`か`bound`を選ばせるためである。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Fields(FieldsKind);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum FieldsKind {
    Every(Vec<VarId>),
    At { slot: u32, var: VarId },
}

impl Fields {
    pub fn every(vars: Vec<VarId>) -> Fields {
        Fields(FieldsKind::Every(vars))
    }

    /// 場所を確かめない。範囲の外の場所は`check_unpack`が拒む(docs/spec/lir.mdの「構造の規則」)。
    pub fn at(slot: u32, var: VarId) -> Fields {
        Fields(FieldsKind::At { slot, var })
    }

    /// 束縛する変数。場所に依らない所(定義、置き換え、生存、番号の付け直し)が使う。
    pub fn vars(&self) -> &[VarId] {
        match &self.0 {
            FieldsKind::Every(vars) => vars,
            FieldsKind::At { var, .. } => std::slice::from_ref(var),
        }
    }

    pub fn vars_mut(&mut self) -> &mut [VarId] {
        match &mut self.0 {
            FieldsKind::Every(vars) => vars,
            FieldsKind::At { var, .. } => std::slice::from_mut(var),
        }
    }

    /// 場所の形の場所。すべてを束縛する形では`None`である。
    pub fn slot(&self) -> Option<u32> {
        match self.0 {
            FieldsKind::Every(_) => None,
            FieldsKind::At { slot, .. } => Some(slot),
        }
    }

    /// 束縛するフィールドごとの、場所と変数の組。
    pub fn bound(&self) -> impl Iterator<Item = (usize, VarId)> + '_ {
        let start = self.slot().map_or(0, |slot| slot as usize);
        self.vars()
            .iter()
            .enumerate()
            .map(move |(i, &var)| (start + i, var))
    }

    /// `bound`と同じ組で、変数を書き換えられる。
    pub fn bound_mut(&mut self) -> impl Iterator<Item = (usize, &mut VarId)> + '_ {
        let start = self.slot().map_or(0, |slot| slot as usize);
        self.vars_mut()
            .iter_mut()
            .enumerate()
            .map(move |(i, var)| (start + i, var))
    }
}

/// data の型1つか、タプルの要素の数1つの配置 (docs/spec/lir.md の「データの配置」)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    /// テキストの形で引く名前。関数と同じく、エントリ以外のモジュールの型は修飾する (`core.Prelude.Bool`)。タプルは `(,)`。
    pub name: String,
    /// タグの順のコンストラクタ。
    pub constructors: Vec<LayoutCtor>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutCtor {
    pub name: String,
    /// 宣言したフィールドの型の Repr。型変数は `tobj` で、具体化した型は見ない。
    pub fields: Vec<Repr>,
}

impl Layout {
    /// 値の Repr。型の Repr と同じ規則で、コンストラクタのフィールドの数だけから決まる。
    pub fn repr(&self) -> Repr {
        data_repr(self.constructors.iter().map(|ctor| ctor.fields.len()))
    }
}

/// コンストラクタのフィールドの物理的な形 (docs/spec/object-model.mdの「ペイロード」)。走査する語 (`obj`と`tobj`)
/// を宣言の順に並べ、その後に残りを宣言の順に並べる。コード生成とreuseのパスが同じ規則を使うように、規則はここに
/// 1つだけ置く。走査する語が多いときにペイロードの先頭に置く数の語は`eml_heap`の形なので、ここでは数えない
/// (docs/spec/object-model.mdの「語の位置」)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shape {
    /// 宣言の位置ごとの、ペイロードの中の位置。
    pub positions: Vec<u32>,
    pub scanned: u32,
    pub raw: u32,
}

impl Shape {
    /// reuseの組に入れる形の、走査する語の数の上限 (これ未満だけが入る)。`eml_heap`は走査する語が多い形に数の語を
    /// 付けて物理的な語の数を変えるので、そうした形は組に入れない。上限は`eml_lir`の方針で、reuseを`eml_heap`の上に
    /// 下ろすcrateが`eml_heap`の上限以下であることを確かめる (docs/spec/object-model.mdの「ペイロード」)。
    pub const REUSE_SCANNED_LIMIT: u32 = 255;

    /// reuseの組を作るときに比べる、ペイロードの物理的な語の数。
    pub fn reuse_words(&self) -> Option<u32> {
        (self.scanned < Self::REUSE_SCANNED_LIMIT).then_some(self.scanned + self.raw)
    }
}

impl LayoutCtor {
    pub fn shape(&self) -> Shape {
        let scanned = self.fields.iter().filter(|repr| repr.is_rc()).count() as u32;
        let (mut next_scanned, mut next_raw) = (0, scanned);
        let positions = self
            .fields
            .iter()
            .map(|repr| {
                let next = if repr.is_rc() {
                    &mut next_scanned
                } else {
                    &mut next_raw
                };
                let position = *next;
                *next += 1;
                position
            })
            .collect();
        Shape {
            positions,
            scanned,
            raw: self.fields.len() as u32 - scanned,
        }
    }
}

/// 構造体の形。配置と、フィールドごとの Repr と Kind の印を持つ。フィールドの Repr は具体化した型から決まり、入れ子の
/// 構造体のフィールドは `Repr::Struct` になる。配置の宣言した Repr とは別に持つ
/// (docs/spec/lir.md の「構造体の形」)。
/// テキストの形は `Vec3{float, float, float}`、`(,){int, obj lin}` である。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StructShape {
    pub layout: LayoutId,
    pub fields: Vec<(Repr, Mark)>,
}

/// 構造体の形の表。同じ中身の形には同じ番号を付ける。形は具体化した型から決まり、型は instance の名前に入って
/// いるので、名前が同じ関数はいつも同じ ABI になる。番号は1つの Program の中だけで意味を持つ
/// (docs/spec/lir.md の「構造体の形」)。
#[derive(Clone, Default)]
pub struct Structs {
    shapes: Vec<StructShape>,
    ids: FxHashMap<StructShape, StructId>,
    /// 形ごとの葉 (`leaves`)。入れ子の形は外の形より先に登録するので、登録するときに求めておける。開くパスと
    /// translate が変数ごとに引くので、引くたびに並びを作らないためである。
    leaves: Vec<Vec<(Repr, Mark)>>,
    /// 形ごとの深さ。`leaves`と同じく、入れ子の形が先に登録されているので登録するときに求まる。
    depths: Vec<usize>,
}

/// 構造体の形の入れ子の深さの上限。形を作る所はこれを守り、パスとverifierの形の深さについての再帰はこれで
/// 抑えられる(docs/spec/lir.mdの「構造体の形」)。
pub const MAX_STRUCT_DEPTH: usize = 16;

/// プログラムが自由に書ける並び(ブロックの引数、配置のコンストラクタのフィールド、`apply`の引数、`cfn`の引数)の
/// 長さの上限。関数の引数と結果は`MAX_PARAMS`と`MAX_RESULTS`が抑える。エンジンはこれらをブロックの引数と命令の結果にし、16ビットで番号を振る。下ろしが
/// 自分の引数を足すので、その半分にする(docs/spec/lir.mdの「verifier」)。
pub const MAX_LIST: usize = 32_768;

/// 1つのフィールドの上に並ぶ、分解した値の数の上限。verifierが1つの変数の読みでさかのぼる手間は、この数で抑えられる
/// (docs/spec/lir.mdの「verifier」)。
pub const MAX_ORIGIN_DEPTH: usize = 16_384;

/// 1つの配置のコンストラクタの数の上限。物体のヘッダの`tag`は16ビットで、この上限があるのでどのタグも収まる
/// (docs/spec/object-model.mdの「受け入れる制約」)。
pub const MAX_CONSTRUCTORS: usize = 65_536;

/// 関数と操作の引数の数の上限。x64の`tail`の呼び出し規約は引数を8,196語までしか置けず、下ろしは1つの署名に
/// 引数のほかの語を高々3つ足す(docs/spec/lir.mdの「verifier」)。
pub const MAX_PARAMS: usize = 8_000;

/// 関数の結果の数の上限。`tail`の戻り値を置く整数のレジスタは、x64が8つ、aarch64が6つで、その小さいほうである
/// (docs/spec/lir.mdの「verifier」)。
pub const MAX_RESULTS: usize = 6;

impl Structs {
    pub fn intern(&mut self, shape: StructShape) -> StructId {
        if let Some(&id) = self.ids.get(&shape) {
            return id;
        }
        let id = StructId(self.shapes.len() as u32);
        let mut leaves = Vec::new();
        let mut depth = 1;
        for &(repr, mark) in &shape.fields {
            match repr {
                Repr::Struct(inner) => {
                    depth = depth.max(1 + self.depth(inner));
                    leaves.extend(
                        self.leaves(inner)
                            .iter()
                            .map(|&(leaf, inner_mark)| (leaf, inner_mark.meet(mark))),
                    )
                }
                _ => leaves.push((repr, mark)),
            }
        }
        debug_assert!(depth <= MAX_STRUCT_DEPTH, "struct shape nests {depth} deep");
        self.leaves.push(leaves);
        self.depths.push(depth);
        self.shapes.push(shape.clone());
        self.ids.insert(shape, id);
        id
    }

    pub fn shape(&self, id: StructId) -> &StructShape {
        &self.shapes[id.0 as usize]
    }

    /// 番号の順の形。
    pub fn shapes(&self) -> &[StructShape] {
        &self.shapes
    }

    /// 形の葉を深さ優先にフィールドの順で並べる。`unit` の葉も位置を保つために含める。入れ子の構造体の葉の印は、
    /// 葉の印とフィールドの印の小さいほうにする。構造体の変数を開くときの葉の印の規則を、入れ子のフィールドにも
    /// 当てたものである (docs/spec/lir.md の「構造体の形」)。
    pub fn leaves(&self, id: StructId) -> &[(Repr, Mark)] {
        &self.leaves[id.0 as usize]
    }

    /// 形の入れ子の深さ。構造体のフィールドがなければ1で、あれば構造体のフィールドの深さの最大に1を足す
    /// (docs/spec/lir.mdの「構造体の形」)。
    pub fn depth(&self, id: StructId) -> usize {
        self.depths[id.0 as usize]
    }

    /// 開いた後の葉の語の数。`unit` の葉は語を持たないので数えない。
    pub fn words(&self, id: StructId) -> usize {
        self.leaves(id)
            .iter()
            .filter(|(repr, _)| *repr != Repr::Unit)
            .count()
    }

    /// 印が `unr` でない、RC の対象の葉を持つか。「RC の対象」で後始末を決めている所は、この述語が真の構造体も含める
    /// (docs/spec/lir.md の「構造体の形」)。
    pub(crate) fn has_non_unr_rc_leaf(&self, id: StructId) -> bool {
        self.leaves(id)
            .iter()
            .any(|&(repr, mark)| repr.is_rc() && mark != Mark::Unr)
    }

    /// 「RC の対象」で後始末を決める所が後始末する値の Repr。RC の対象の Repr と、`unr` でない RC の葉を持つ構造体
    /// である (docs/spec/lir.md の「構造体の形」)。
    pub fn rc_target(&self, repr: Repr) -> bool {
        match repr {
            Repr::Struct(id) => self.has_non_unr_rc_leaf(id),
            _ => repr.is_rc(),
        }
    }

    /// 印を除いて同じRepr。構造体どうしは骨組み(配置と、葉のRepr)が同じときに等しい。正確な位置でReprを比べる
    /// 所が使う。状態を渡す形の複製が値の印から作る形と、型から作る形とで、印だけが違うことがあるためである
    /// (docs/spec/lir.mdの「構造体の形」)。再帰は形の深さだけで、表の形の深さは`MAX_STRUCT_DEPTH`以下である。
    pub fn same(&self, a: Repr, b: Repr) -> bool {
        match (a, b) {
            (Repr::Struct(a), Repr::Struct(b)) => {
                let (a, b) = (self.shape(a), self.shape(b));
                a.layout == b.layout
                    && a.fields.len() == b.fields.len()
                    && a.fields
                        .iter()
                        .zip(&b.fields)
                        .all(|(&(a, _), &(b, _))| self.same(a, b))
            }
            _ => a == b,
        }
    }

    /// 互換の位置で命令なしで値を渡せる2つの Repr。構造体どうしは骨組みが同じときだけ互換で、印は葉ごとに印の
    /// 規則で比べる。ほかは `Repr::compatible` と同じである
    /// (docs/spec/lir.md の「構造体の形」)。
    pub fn compatible(&self, a: Repr, b: Repr) -> bool {
        match (a, b) {
            (Repr::Struct(_), Repr::Struct(_)) => self.same(a, b),
            _ => a.compatible(b),
        }
    }

    /// 形`from`の構造体の箱を、形`to`の構造体として読めるか。箱のフィールドは配置の宣言したReprを持ち、フィールドごとに、
    /// `from`のReprの値が`to`のReprの値に変換できれば、箱は形によらず同じ物体になる(docs/spec/lir.mdの「構造体の形」)。
    /// 箱を通すと送り手の葉と受け手の葉がじかに向き合わず、開いた後のV2は両者を比べられないので、葉ごとの印の受け渡しもここで
    /// 確かめる。印の組は、それぞれの側の葉の印の上限である。再帰は形の深さだけで、表の形の深さは`MAX_STRUCT_DEPTH`以下である。
    pub(crate) fn rereads(
        &self,
        (from, from_mark): (StructId, Mark),
        (to, to_mark): (StructId, Mark),
    ) -> bool {
        let (from, to) = (self.shape(from), self.shape(to));
        from.layout == to.layout
            && from.fields.len() == to.fields.len()
            && from.fields.iter().zip(&to.fields).all(|(&from, &to)| {
                let (sent, received) = (from.1.meet(from_mark), to.1.meet(to_mark));
                match (from.0, to.0) {
                    (Repr::Struct(from), Repr::Struct(to)) => {
                        self.rereads((from, sent), (to, received))
                    }
                    (from, to) => {
                        (self.compatible(from, to)
                            || boxing::Conversion::between(from, to).is_some())
                            && Mark::passes_to(sent, received)
                    }
                }
            })
    }
}

/// 番号は中身から決まるので、等しさは番号の順の形で比べる。
impl PartialEq for Structs {
    fn eq(&self, other: &Structs) -> bool {
        self.shapes == other.shapes
    }
}

impl Eq for Structs {}

/// 番号から形を引く表は形の並びから決まるので、形の並びだけを書く。`FxHashMap` を書かないので、表示の順も決まる。
impl fmt::Debug for Structs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(&self.shapes).finish()
    }
}

/// data の値の Repr。フィールドのないコンストラクタだけなら `enum`、どれもフィールドを持てば `obj`、混ざれば `tobj`
/// である。コンストラクタのない型は `enum` になる。
pub fn data_repr(arities: impl IntoIterator<Item = usize>) -> Repr {
    let (mut count, mut with_fields) = (0, 0);
    for arity in arities {
        count += 1;
        with_fields += usize::from(arity > 0);
    }
    if with_fields == 0 {
        Repr::Enum
    } else if with_fields == count {
        Repr::Obj
    } else {
        Repr::TObj
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectInfo {
    pub name: String,
    /// 宣言した順の操作。`Call::Handle` の節と `Call::Perform` の操作の番号は、この順の添字である。
    pub operations: Vec<OperationInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationInfo {
    pub name: String,
    /// 操作の引数の Repr。型変数は `tobj` にする (docs/spec/lir.md の
    /// 「エフェクトの位置」)。verifier は長さで節の関数の引数の数を確かめる (docs/spec/lir.md)。
    pub params: Vec<Repr>,
    pub ret: OpRet,
    /// 引数と戻り値の印。宣言の型を、宣言に対して相対的な型も読める読み方で読んだ値である。`Rigid` に値が依存する
    /// 位置は `poly` になる。`never` の操作の戻り値は戻らないので `poly` に決める
    /// (docs/spec/core-ir.md の「表の印の列」)。
    pub param_marks: Vec<Mark>,
    pub ret_mark: Mark,
    /// `never` の操作は再開しないので、継続を作らずに捨てる (docs/spec/effects.md)。
    pub resumable: bool,
}

/// エフェクトの表の操作。番号が表にあることを verifier が確かめた後のパスが使う。関数の並びを書き換えながら引けるように、
/// `Program` でなく表だけを借りる。
pub fn operation(effects: &[EffectInfo], effect: u32, op: u32) -> &OperationInfo {
    &effects[effect as usize].operations[op as usize]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FnIdx(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VarId(pub u32);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VarInfo {
    pub name: String,
    pub repr: Repr,
    pub mark: Mark,
}

impl VarInfo {
    pub fn new(name: &str, repr: Repr, mark: Mark) -> VarInfo {
        VarInfo {
            name: name.to_string(),
            repr,
            mark,
        }
    }

    /// 数える変数か。RCの対象で、呼んだ側から借りた変数 (`lent`) でない変数である。参照を持ちうるのはこの変数だけなので、
    /// フレームを残さない末尾呼び出しと、貸されたブロックの引数への`jump`は、この変数を貸せない。借用のパス、Perceus、
    /// verifierは、貸せるかどうかをこれで決める (docs/spec/lir.mdの「借用の推論」)。
    pub(crate) fn counted(&self, lent: bool) -> bool {
        self.repr.is_rc() && !lent
    }
}

/// 関数の変数の表に変数を足し、その番号を返す。
pub fn push_var(vars: &mut Vec<VarInfo>, info: VarInfo) -> VarId {
    vars.push(info);
    VarId(vars.len() as u32 - 1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlockId(pub u32);

impl BlockId {
    pub const ENTRY: BlockId = BlockId(0);
}

/// `switch`のcase。引数を持つコンストラクタのcaseは、すべてのフィールドを順に束縛する。`patterns`は空でない。
/// Core IRのcaseはパターンを1つだけ持つ。2つ以上のパターンを持つcaseは`dispatch`のパスが作り、フィールドを束縛しない
/// (docs/spec/lir.mdの「`switch`の振り分け」)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Case {
    pub patterns: Vec<CasePattern>,
    pub fields: Vec<VarId>,
    pub target: BlockId,
}

/// case が比べる値。`String` は文字列定数の表 (`Program::strings`) の番号である。リテラルを1つの `switch` に並べ、
/// 比べる命令の連なりで深くしないため (docs/spec/core-ir.md)。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CasePattern {
    Tag(u32),
    Int(i64),
    String(u32),
}

/// ソースの位置。`file`は`Program.files`の添字で、`line`と`column`は1から数える (`column`は文字の位置)。
/// `line`が0にならないので、`Option<Loc>`は`Loc`と同じ大きさになり、どの文も持つ`At`が16バイトに収まる。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Loc {
    pub file: u32,
    pub line: NonZeroU32,
    pub column: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Atom {
    Var(VarId),
    Int(i64),
    Float(FloatBits),
    Unit,
    Tag(u32),
    /// 捕まえた変数のない関数の値。クロージャを確保しない。RC の対象ではない (docs/spec/core-ir.md)。
    Fn(FnIdx),
    /// `Program.masks`の`mask`。`mask`の語の唯一の出どころである (docs/spec/lir.mdの「値の表現」)。
    Mask(MaskRef),
}

impl Atom {
    /// 変数は Repr が同じとき、定数はその Repr の値になれるときに、`vars` の関数の中で `expected` の位置に収まる (R7)。
    pub fn fits(self, vars: &[VarInfo], expected: Repr) -> bool {
        match self {
            Atom::Var(var) => vars[var.0 as usize].repr == expected,
            Atom::Int(_) => expected == Repr::Int,
            Atom::Float(_) => expected == Repr::Float,
            Atom::Unit => expected == Repr::Unit,
            // 引数のないコンストラクタは、`enum` のタグにも、`tobj` の即値にもなる
            Atom::Tag(_) => matches!(expected, Repr::Enum | Repr::TObj),
            Atom::Fn(_) => expected == Repr::TObj,
            Atom::Mask(_) => expected == Repr::Mask,
        }
    }

    /// 互換の位置 (`jump`、`return`、呼び出しのオペランド、`closure` の引数、`tobj` のフィールド) に、命令なしで
    /// 収まる値。変数は Repr が互換なときに収まる。定数は `fits` に加えて、`()` が `tobj` にも収まる。`Int` と `Float`
    /// の定数は `tobj` に収まらないので、box の挿入が `box` する (docs/spec/lir.md の「値の表現」)。box の挿入と verifier が
    /// 同じ規則で位置を比べるように、ここで1回だけ定義する。構造体の変数は `Structs::compatible` で比べる。
    pub fn fits_compatible(self, vars: &[VarInfo], structs: &Structs, expected: Repr) -> bool {
        match self {
            Atom::Var(var) => structs.compatible(vars[var.0 as usize].repr, expected),
            Atom::Unit => expected.compatible(Repr::Unit),
            Atom::Int(_) | Atom::Float(_) | Atom::Tag(_) | Atom::Fn(_) | Atom::Mask(_) => {
                self.fits(vars, expected)
            }
        }
    }
}

/// `Bool` のタグ (docs/spec/core-ir.md)。
pub const FALSE: u32 = 0;
pub const TRUE: u32 = 1;

/// `Ordering` のタグ。`compare` の extern が配置の表を見ずに作る
/// (docs/spec/declarations.md の「Prelude のクラス」)。
pub const LT: u32 = 0;
pub const EQ: u32 = 1;
pub const GT: u32 = 2;

/// タプルの値のタグ。タプルは、コンストラクタが1つの `data` と同じオブジェクトで表す (docs/spec/core-ir.md)。
pub const TUPLE: u32 = 0;

/// `IOErrorKind` のタグ。`eml_heap::externs` と同じ値で、Prelude の宣言の順である (`eml_core_ir` の `tests/externs.rs` が
/// 確かめる)。
pub const IO_NOT_FOUND: u32 = 0;
pub const IO_PERMISSION_DENIED: u32 = 1;
pub const IO_NOT_AVAILABLE: u32 = 2;
pub const IO_NOT_UTF8: u32 = 3;
pub const IO_OTHER: u32 = 4;
pub const IO_CANCELLED: u32 = 5;
pub const IO_RESOURCE_LIMIT: u32 = 9;

/// EPが作る補助の関数の名前 (docs/spec/core-ir.mdの「EPが作る補助の関数」)。EPが関数を作るときも、実行系が
/// エントリの行の種類を決めるときもこれを使う。
pub const EP_ID: &str = "id$";
pub const EP_COMPOSE: &str = "compose$";
pub const EP_PROMPT: &str = "prompt$";
pub const EP_RESUME: &str = "resume$";
/// 状態つきのhandlerの形。
pub const EP_PROMPT_STATE: &str = "prompt$state";
pub const EP_RESUME_STATE: &str = "resume$state";
pub const EP_REWIND_STATE: &str = "rewind$state";
pub const EP_MASK: &str = "mask$";

/// `name`がEPの補助の関数か。そのエントリの`evv`は利用者のプログラムのどの地点の`evv`でもないので、実行系は
/// タスクの上限をそこでは起こさない (docs/spec/native.mdの「タスクの上限」)。名前は`$`を含み利用者が書けないので、
/// 名前だけで決まる。
pub fn ep_helper(name: &str) -> bool {
    [
        EP_ID,
        EP_COMPOSE,
        EP_PROMPT,
        EP_RESUME,
        EP_PROMPT_STATE,
        EP_RESUME_STATE,
        EP_REWIND_STATE,
        EP_MASK,
    ]
    .contains(&name)
}

/// `name`が、着地の印を持つ`apply`の結果を受ける関数か (docs/spec/lir.mdの「着地の印」)。
pub fn ep_prompt(name: &str) -> bool {
    [EP_PROMPT, EP_PROMPT_STATE].contains(&name)
}

/// translateが作るエントリの関数の名前の頭 (docs/spec/core-ir.mdの「変換の規則」)。
pub const ENTRY_PREFIX: &str = "entry$";

/// REPLの入力の関数`input$N`の名前の頭 (docs/spec/core-ir.mdの「REPL の入力」)。`eml_core_ir`の
/// `session::the_entry_function_has_the_name_the_lir_reads`が、HIRが作る名前と照らし合わせる。
const INPUT_PREFIX: &str = "input$";

/// `name`がプログラムのエントリの関数か。translateはその名前を`entry$<名前>`か`entry$input$N`にする。`<名前>`は`$`を
/// 含まず、`N`は数字だけである。EPとLIRのパスが関数の名前から作る名前 (`entry$main$k0`など) は、`$`と続きを足すので
/// 当たらない。最適化の複製 (`{…}`や`@…`を足す名前) は、呼び出しや関数の値が名指す関数からだけ作る。translateは
/// エントリの関数を`Program.entry`からだけ指し、名指すものはないので、その複製はできない。できたとしても、それを
/// 名指す呼び出しをverifierが断る (docs/spec/core-ir.mdの「複製」)。
/// 実行系はエントリの関数に根の項としてだけ入り、verifierはどの呼び出しも関数の値もそれを名指さないことを確かめる。
/// だからネイティブのコードはその入口で失敗を起こさない (docs/spec/lir.mdの「verifier」)。名前は`$`を含み利用者が
/// 書けないので、名前だけで決まる。
pub fn entry_function(name: &str) -> bool {
    let Some(target) = name.strip_prefix(ENTRY_PREFIX) else {
        return false;
    };
    match target.strip_prefix(INPUT_PREFIX) {
        Some(number) => !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()),
        None => !target.is_empty() && !target.contains('$'),
    }
}

/// `std.Async` の `Wake` のタグ。ランタイムが待たせたタスクを再開するときに、配置の表を見ずに作る
/// (docs/spec/stdlib.md の「`std.Async`」。`eml_core_ir` の `tests/externs.rs` が宣言の順と照らし合わせる)。
pub const WAKE_WOKE: u32 = 0;
pub const WAKE_CANCELLED: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyError {
    pub function: String,
    pub message: String,
}

impl fmt::Display for VerifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} in `{}`", self.message, self.function)
    }
}

impl std::error::Error for VerifyError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadError {
    /// 1 から数える行の番号。
    pub line: usize,
    pub message: String,
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ReadError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(layout: u32, fields: &[(Repr, Mark)]) -> StructShape {
        StructShape {
            layout: LayoutId(layout),
            fields: fields.to_vec(),
        }
    }

    #[test]
    fn structs_intern_by_content() {
        let mut structs = Structs::default();
        let vec3 = || shape(0, &[(Repr::Float, Mark::Unr); 3]);
        let a = structs.intern(vec3());
        let b = structs.intern(vec3());
        assert_eq!(a, b);
        assert_eq!(*structs.shape(a), vec3());
        // 印だけが違う形も、中身が違うので別の番号になる
        let lin = structs.intern(shape(1, &[(Repr::Int, Mark::Unr), (Repr::Obj, Mark::Lin)]));
        let poly = structs.intern(shape(1, &[(Repr::Int, Mark::Unr), (Repr::Obj, Mark::Poly)]));
        assert_ne!(lin, poly);
        assert_ne!(a, lin);
        assert_eq!(structs.intern(vec3()), a);
    }

    #[test]
    fn compatibility_ignores_marks() {
        let mut structs = Structs::default();
        let lin = Repr::Struct(
            structs.intern(shape(0, &[(Repr::Int, Mark::Unr), (Repr::Obj, Mark::Lin)])),
        );
        let poly = Repr::Struct(
            structs.intern(shape(0, &[(Repr::Int, Mark::Unr), (Repr::Obj, Mark::Poly)])),
        );
        assert!(structs.compatible(lin, poly) && structs.compatible(poly, lin));
        // `Repr::compatible` は形を見ないので、番号の違う構造体を互換と言わない
        assert!(!lin.compatible(poly) && lin.compatible(lin));
        let int = Repr::Struct(
            structs.intern(shape(0, &[(Repr::Int, Mark::Unr), (Repr::Obj, Mark::Unr)])),
        );
        let float = Repr::Struct(structs.intern(shape(
            0,
            &[(Repr::Float, Mark::Unr), (Repr::Obj, Mark::Unr)],
        )));
        assert!(!structs.compatible(int, float));
        // 配置の違う形と、入れ子の形の骨組みも比べる
        let other = Repr::Struct(
            structs.intern(shape(1, &[(Repr::Int, Mark::Unr), (Repr::Obj, Mark::Unr)])),
        );
        assert!(!structs.compatible(int, other));
        let outer = |structs: &mut Structs, inner: Repr| {
            Repr::Struct(structs.intern(shape(2, &[(inner, Mark::Poly), (Repr::Unit, Mark::Unr)])))
        };
        let (a, b, c) = (
            outer(&mut structs, lin),
            outer(&mut structs, poly),
            outer(&mut structs, float),
        );
        assert!(structs.compatible(a, b) && !structs.compatible(a, c));
        // 構造体は `obj` とも `tobj` とも命令なしで行き来しない。構造体でない Repr は `Repr::compatible` のままである
        for word in [Repr::Obj, Repr::TObj, Repr::Unit] {
            assert!(!structs.compatible(int, word) && !structs.compatible(word, int));
        }
        assert!(
            structs.compatible(Repr::Obj, Repr::TObj) && !structs.compatible(Repr::Int, Repr::TObj)
        );
    }

    #[test]
    fn nested_leaves_are_depth_first() {
        let mut structs = Structs::default();
        let inner = structs.intern(shape(
            0,
            &[
                (Repr::Float, Mark::Unr),
                (Repr::Unit, Mark::Unr),
                (Repr::Obj, Mark::Lin),
            ],
        ));
        let outer = structs.intern(shape(
            1,
            &[
                (Repr::Int, Mark::Unr),
                (Repr::Struct(inner), Mark::Poly),
                (Repr::Enum, Mark::Unr),
            ],
        ));
        // 入れ子の葉の印は、葉の印とフィールドの印の小さいほうである
        assert_eq!(
            structs.leaves(outer),
            [
                (Repr::Int, Mark::Unr),
                (Repr::Float, Mark::Unr),
                (Repr::Unit, Mark::Unr),
                (Repr::Obj, Mark::Poly),
                (Repr::Enum, Mark::Unr),
            ]
        );
        assert_eq!(structs.words(inner), 2);
        assert_eq!(structs.words(outer), 4);
        assert!(structs.has_non_unr_rc_leaf(inner) && structs.has_non_unr_rc_leaf(outer));
        let unr = structs.intern(shape(2, &[(Repr::Obj, Mark::Unr), (Repr::Int, Mark::Unr)]));
        assert!(!structs.has_non_unr_rc_leaf(unr));
        // RC の対象でない葉の印は見ない
        let lin_scalar =
            structs.intern(shape(2, &[(Repr::Int, Mark::Lin), (Repr::Unit, Mark::Unr)]));
        assert!(!structs.has_non_unr_rc_leaf(lin_scalar));
    }
}
