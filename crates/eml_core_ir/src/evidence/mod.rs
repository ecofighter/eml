//! EP (evidence passing) のパス (docs/spec/core-ir.mdの「evidence passing」)。
//! 型は読まず、関数の`yields`と`clause`の印、`apply`の印、操作の表、Core IRの形と生存解析だけを読む。補助の
//! 関数は`helpers.rs`、handle、`perform`、`mask`の変換は`handlers.rs`、yieldの地点での分け方は
//! `split.rs`にある。

mod handlers;
mod helpers;
mod split;
#[cfg(test)]
mod tests;

use crate::{Call, CoreFn, Program, Rhs, TermKind};
use eml_lir::{
    Atom, BlockId, Case, CasePattern, EP_COMPOSE, EP_ID, EP_MASK, EP_PROMPT, EP_PROMPT_STATE,
    EP_RESUME, EP_RESUME_STATE, EP_REWIND_STATE, FloatBits, FnIdx, Mark, Prim, Repr, SourceId,
    VarId, VarInfo,
};

use split::split;

/// 節ごとにin-placeのエントリを作り、handle、`perform`、`mask`を基本操作と呼び出しに替えてから、`yields`の
/// 関数のうち`clause`の印のないものを、yieldの地点で継続の関数に分ける
/// (docs/spec/core-ir.mdの「evidence passing」)。
pub fn evidence(program: &mut Program) {
    // 作った関数を書き換えないように、作る前の関数の数で対象を限る。EP が作る関数は、作るときに最終の形にする
    let count = program.functions.len();
    let mut helpers = Helpers::default();
    let entries = handlers::entries(program, count, &mut helpers);
    for index in 0..count {
        let function = FnIdx(index as u32);
        let annotations = handlers::lower(program, function, &entries, &mut helpers);
        let lowered = program.function(function);
        if lowered.yields && lowered.clause.is_none() {
            split(program, function, &annotations, &mut helpers);
        }
    }
}

/// EPが作る補助の関数。使うときに作り、プログラムの末尾に足す
/// (docs/spec/core-ir.md の「EP が作る補助の関数」)。
#[derive(Default)]
pub(crate) struct Helpers {
    id: Option<FnIdx>,
    compose: Option<FnIdx>,
    /// 状態つきのhandlerの、`Trio`の順に並ぶ3つ。互いを参照するので、まとめて作る。
    trio: Option<[FnIdx; 3]>,
    /// 状態のないhandlerの`prompt$`と`resume$`。互いを参照するので、まとめて作る。
    pair: Option<[FnIdx; 2]>,
    mask: Option<FnIdx>,
}

/// 互いを参照する`prompt$state`、`resume$state`、`rewind$state`のどれか。
#[derive(Clone, Copy)]
pub(crate) enum Trio {
    Prompt,
    Resume,
    Rewind,
}

impl Trio {
    fn name(self) -> &'static str {
        match self {
            Trio::Prompt => EP_PROMPT_STATE,
            Trio::Resume => EP_RESUME_STATE,
            Trio::Rewind => EP_REWIND_STATE,
        }
    }
}

impl Helpers {
    pub(crate) fn id(&mut self, program: &mut Program) -> FnIdx {
        *self.id.get_or_insert_with(|| {
            let (function, root) = reserve_helper(program, EP_ID);
            fill(program, function, helpers::id(root));
            function
        })
    }

    pub(crate) fn compose(&mut self, program: &mut Program) -> FnIdx {
        *self.compose.get_or_insert_with(|| {
            let (compose, root) = reserve_helper(program, EP_COMPOSE);
            fill(program, compose, helpers::compose(compose, root));
            compose
        })
    }

    /// handleの結果を受ける関数。`k`は節から見えるとおりの関数の値なので、状態つきかどうかで分ける
    /// (docs/spec/core-ir.mdの「EP が作る補助の関数」)。
    pub(crate) fn prompt(&mut self, program: &mut Program, stateful: bool) -> FnIdx {
        if stateful {
            self.trio(program, Trio::Prompt)
        } else {
            self.pair(program)[0]
        }
    }

    pub(crate) fn pair(&mut self, program: &mut Program) -> [FnIdx; 2] {
        *self.pair.get_or_insert_with(|| {
            let (prompt, prompt_root) = reserve_helper(program, EP_PROMPT);
            let (resume, resume_root) = reserve_helper(program, EP_RESUME);
            fill(program, prompt, helpers::prompt(resume, None, prompt_root));
            fill(program, resume, helpers::resume(prompt, false, resume_root));
            [prompt, resume]
        })
    }

    /// 3つの番号を取ってから中身を作り、`first`の関数を返す。
    pub(crate) fn trio(&mut self, program: &mut Program, first: Trio) -> FnIdx {
        if let Some(trio) = self.trio {
            return trio[first as usize];
        }
        // 番号を取る順は関数とソースの表の並びになって出力に届く。最初の関数から、参照を深さ優先でたどった順である
        let order = match first {
            Trio::Prompt => [Trio::Prompt, Trio::Resume, Trio::Rewind],
            Trio::Resume => [Trio::Resume, Trio::Prompt, Trio::Rewind],
            Trio::Rewind => [Trio::Rewind, Trio::Resume, Trio::Prompt],
        };
        let mut reserved = [(FnIdx(0), SourceId(0)); 3];
        for member in order {
            reserved[member as usize] = reserve_helper(program, member.name());
        }
        let [
            (prompt, prompt_root),
            (resume, resume_root),
            (rewind, rewind_root),
        ] = reserved;
        fill(
            program,
            prompt,
            helpers::prompt(resume, Some(rewind), prompt_root),
        );
        fill(program, resume, helpers::resume(prompt, true, resume_root));
        fill(program, rewind, helpers::rewind(resume, rewind_root));
        let trio = [prompt, resume, rewind];
        self.trio = Some(trio);
        trio[first as usize]
    }

    pub(crate) fn mask(&mut self, program: &mut Program) -> FnIdx {
        *self.mask.get_or_insert_with(|| {
            let (mask, root) = reserve_helper(program, EP_MASK);
            fill(program, mask, helpers::mask(mask, root));
            mask
        })
    }
}

/// 補助の関数の番号を取る。番号を取るときに足した生成のソースを、中身の根にする。
fn reserve_helper(program: &mut Program, name: &str) -> (FnIdx, SourceId) {
    let scopes = eml_lir::origins::default_scopes(&mut program.sources, name);
    let root = scopes[0].source;
    (reserve(program, name, scopes), root)
}

/// 中身を作る前に番号を取る。中身を作る間に、この関数を参照する関数を作ることがあるためである。仮の中身は `yields` の
/// 印だけを最終の形と同じにする。yield の地点を集めるときに、呼ばれる関数の `yields` を読むためである。戻り値の Repr
/// と Kind の印は補助の関数と同じにしておくが、仮の中身から読む所はない。補助の関数のほかに、継続の関数 (`f$kN`) と
/// 合流のブロックの関数 (`f$jJ`) も、中身を作る前にここで番号を取る。どれも、中身を作るときに関数全体を置き換える。
/// 仮の中身も、スコープの表は空にしない (docs/spec/lir.mdの「出どころ」)。補助の関数は既定の表を、切り出す関数は
/// 元の関数の表を`scopes`に受ける。
fn reserve(program: &mut Program, name: &str, scopes: Vec<eml_lir::Scope>) -> FnIdx {
    program.functions.push(CoreFn {
        name: name.to_string(),
        internal: false,
        split: None,
        yields: true,
        clause: None,
        vars: Vec::new(),
        ret: Repr::TObj,
        ret_mark: Mark::Poly,
        blocks: Vec::new(),
        scopes,
    });
    FnIdx(program.functions.len() as u32 - 1)
}

fn fill(program: &mut Program, idx: FnIdx, function: CoreFn) {
    program.functions[idx.0 as usize] = function;
}

/// EPと、handlerへの特殊化が作る継続のクロージャの印。捕まえた値の印の結びで、定数は`unr`である。`FileIn`を捕まえた
/// 続きが`lin`になるので、決め打ちの`poly`より正確である (docs/spec/core-ir.mdの「EP が足す変数の印」と「handler の複製」)。
pub(crate) fn captured_mark(mark: impl Fn(VarId) -> Mark, captures: &[Atom]) -> Mark {
    captures
        .iter()
        .filter_map(|capture| match capture {
            Atom::Var(var) => Some(mark(*var)),
            _ => None,
        })
        .fold(Mark::Unr, Mark::join)
}

/// `yielding` の結果で分ける。0 (yield していない) なら速い道へ、ほかは遅い道へ進む。
fn yield_switch(yielding: VarId, fast: BlockId, slow: BlockId) -> TermKind {
    TermKind::Switch {
        scrutinee: Atom::Var(yielding),
        layout: None,
        cases: vec![Case {
            patterns: vec![CasePattern::Int(0)],
            fields: Vec::new(),
            target: fast,
        }],
        default: Some(slow),
    }
}

/// yield 中に返すダミーの値。呼び出し元は使わずに捨てる。`tobj` にも物体を使うのは、互換の位置を通って `obj` の
/// 変数に入ることがあるためである (docs/spec/lir.md の「ダミーの値」)。印が `poly` なのは、戻り値の印が `lin` の
/// 関数からも返すためである。構造体の `ret` には、構造体の変数にダミーの物体を束縛して返す。box の挿入がこの束縛を
/// `unbox` で受け直すので、開いた後は葉のダミーになる
/// (docs/spec/lir.md の「ダミーの値」)。
/// `bind` は物体を作る `let` を置き、その変数を返す。
fn dummy(ret: Repr, bind: impl FnOnce(VarInfo, Rhs) -> VarId) -> Atom {
    match ret {
        Repr::Obj | Repr::TObj | Repr::Struct(_) => Atom::Var(bind(
            VarInfo::new(
                "d",
                if ret == Repr::TObj { Repr::Obj } else { ret },
                Prim::Dummy.row().ret_mark,
            ),
            Rhs::Prim(Prim::Dummy, Vec::new()),
        )),
        Repr::Int => Atom::Int(0),
        Repr::Float => Atom::Float(FloatBits(0)),
        Repr::Enum => Atom::Tag(0),
        Repr::Unit => Atom::Unit,
        Repr::Token => unreachable!("only the LIR reuse pass makes tokens"),
        Repr::Ev | Repr::Cev | Repr::Rev | Repr::Evv | Repr::Mask => {
            unreachable!("no function returns a context Repr")
        }
    }
}

fn direct(target: FnIdx, args: Vec<Atom>) -> Rhs {
    Rhs::call(Call::Direct(target, args))
}
