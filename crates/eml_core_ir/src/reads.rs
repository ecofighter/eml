//! `optimize`の後のプログラムが読むevidenceの検査 (docs/spec/core-ir.mdの「読むevidenceの検査」)。
//!
//! 変換のパスと判断を分け合うと、その判断の誤りに気づけない。ここでは`optimize`の下の関数を使わない。

use eml_extern::RuntimeEntry;
use eml_lir::{At, Atom, FnIdx, Loc, MaskItem, MaskRef, Scope, SourceId, SourceKind, VerifyError};
use rustc_hash::FxHashMap;

use crate::{Call, CoreFn, Program, Rhs, StmtKind};

/// 複製も展開も出どころを保つので、`optimize`の前後の同じ呼び出しを結ぶ。
type Origin = (SourceId, Loc);

/// translateが書いた、関数か関数の値の呼び出し。
#[derive(Clone, Copy, PartialEq, Eq)]
struct Site {
    /// `apply`の`yields`の印。直接の呼び出しなら`None`。
    apply: Option<bool>,
    mask: Option<MaskRef>,
    /// 呼び出しを書いた関数の`yields`の印。同じソースのinstanceを、rowのビットで分ける。
    within: bool,
}

/// 出どころごとの、translateが書いた呼び出し。違うものがあれば、すべて持つ。
#[derive(Default)]
pub struct Written(FxHashMap<Origin, Vec<Site>>);

impl Written {
    pub fn of(translated: &Program) -> Written {
        let mut written = Written::default();
        for function in &translated.functions {
            for (at, call, mask) in calls(function) {
                let apply = match call {
                    Call::Direct(..) => None,
                    Call::Apply { yields, .. } => Some(*yields),
                    _ => continue,
                };
                if let Some(origin) = origin(&function.scopes, at) {
                    let within = function.yields;
                    let site = Site {
                        apply,
                        mask,
                        within,
                    };
                    let sites = written.0.entry(origin).or_default();
                    if !sites.contains(&site) {
                        sites.push(site);
                    }
                }
            }
        }
        written
    }

    fn at(&self, scopes: &[Scope], at: At) -> &[Site] {
        origin(scopes, at)
            .and_then(|origin| self.0.get(&origin))
            .map_or(&[], Vec::as_slice)
    }
}

fn origin(scopes: &[Scope], at: At) -> Option<Origin> {
    Some((scopes[at.scope.0 as usize].source, at.loc?))
}

fn calls(function: &CoreFn) -> impl Iterator<Item = (At, &Call, Option<MaskRef>)> {
    let stmts = function.blocks.iter().flat_map(|block| &block.stmts);
    stmts.filter_map(|stmt| match &stmt.kind {
        StmtKind::Let {
            var: _,
            rhs: Rhs::Call { call, mask },
        } => Some((stmt.at, call, *mask)),
        _ => None,
    })
}

fn items(program: &Program, mask: Option<MaskRef>) -> &[MaskItem] {
    mask.map_or(&[], |mask| &program.masks[mask])
}

/// 関数を呼ぶときに`evv`になければならない、1つのエフェクトのevidenceの数。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Read {
    effect: u32,
    /// 再開する`perform`が読む。
    resumable: bool,
    count: u32,
}

/// 数の上限。型の付くプログラムの数は、rowのラベルの数を超えない。書き換えの誤りが作った、回るごとに増える輪を止める。
const LIMIT: u32 = 1 << 12;

impl Read {
    /// `items`の内側で読むものを、外側で数えたもの。
    fn outside(self, items: &[MaskItem]) -> Read {
        let skipped = items
            .iter()
            .find(|item| item.effect == self.effect && self.count > item.keep)
            .map_or(0, |item| item.skip);
        Read {
            count: self.count.saturating_add(skipped).min(LIMIT),
            ..self
        }
    }
}

fn raise(reads: &mut Vec<Read>, more: Read) -> bool {
    let same = |read: &&mut Read| (read.effect, read.resumable) == (more.effect, more.resumable);
    match reads.iter_mut().find(same) {
        Some(read) if read.count >= more.count => false,
        Some(read) => {
            read.count = more.count;
            true
        }
        None => {
            reads.push(more);
            more.count > 0
        }
    }
}

/// 呼ぶ文を見つけた関数と、その呼び出しの`mask`、呼ぶ間だけ設けるhandlerのエフェクト。
struct Caller {
    function: usize,
    mask: Option<MaskRef>,
    handled: Option<u32>,
}

/// 関数ごとの、読むevidence。`perform`から、呼ぶ相手の分かる呼び出しだけを逆にたどる。
fn reads(program: &Program) -> Vec<Vec<Read>> {
    let mut reads = vec![Vec::new(); program.functions.len()];
    let mut callers: Vec<Vec<Caller>> = Vec::new();
    callers.resize_with(program.functions.len(), Vec::new);
    for (function, body) in program.functions.iter().enumerate() {
        let closures = closures(body);
        for (_, call, mask) in calls(body) {
            for item in items(program, mask) {
                let read = Read {
                    effect: item.effect,
                    resumable: false,
                    count: item.keep.saturating_add(item.skip).min(LIMIT),
                };
                raise(&mut reads[function], read);
            }
            let mut called = |callee: FnIdx, handled| {
                callers[callee.0 as usize].push(Caller {
                    function,
                    mask,
                    handled,
                });
            };
            match call {
                Call::Direct(callee, _) => called(*callee, None),
                Call::Perform {
                    effect, resumable, ..
                } => {
                    let read = Read {
                        effect: *effect,
                        resumable: *resumable,
                        count: 1,
                    };
                    raise(&mut reads[function], read);
                }
                Call::Handle {
                    effect,
                    init: _,
                    body,
                    clauses,
                    ret,
                } => {
                    let outer = clauses.iter().chain([ret]).map(|&clause| (clause, None));
                    for (value, handled) in outer.chain([(*body, Some(*effect))]) {
                        if let Some((callee, _)) = known(&closures, value) {
                            called(callee, handled);
                        }
                    }
                }
                Call::Apply { .. } | Call::Clause { .. } | Call::Par { .. } => {}
            }
        }
    }
    let mut pending: Vec<usize> = (0..reads.len()).collect();
    while let Some(callee) = pending.pop() {
        for caller in &callers[callee] {
            let mut grown = false;
            for at in 0..reads[callee].len() {
                let mut read = reads[callee][at].outside(items(program, caller.mask));
                read.count -= u32::from(caller.handled == Some(read.effect) && read.count > 0);
                grown |= raise(&mut reads[caller.function], read);
            }
            if grown {
                pending.push(caller.function);
            }
        }
    }
    reads
}

/// `closure f(..)`で束縛した変数の、関数と渡した引数の数。
fn closures(function: &CoreFn) -> FxHashMap<u32, (FnIdx, usize)> {
    let stmts = function.blocks.iter().flat_map(|block| &block.stmts);
    let made = stmts.filter_map(|stmt| match &stmt.kind {
        StmtKind::Let {
            var,
            rhs: Rhs::MakeClosure(target, given),
        } => Some((var.0, (*target, given.len()))),
        _ => None,
    });
    made.collect()
}

/// 関数の値`value`の、関数と渡してある引数の数。
fn known(closures: &FxHashMap<u32, (FnIdx, usize)>, value: Atom) -> Option<(FnIdx, usize)> {
    match value {
        Atom::Fn(function) => Some((function, 0)),
        Atom::Var(var) => closures.get(&var.0).copied(),
        _ => None,
    }
}

/// `optimize`の後の`program`を、translateが書いた呼び出しと合わせて確かめる。
pub fn verify_reads(program: &Program, written: &Written) -> Result<(), VerifyError> {
    let reads = reads(program);
    let starts = starts(program);
    for (index, function) in program.functions.iter().enumerate() {
        let own = &reads[index];
        let refuse = |message: String| VerifyError {
            function: function.name.clone(),
            message,
        };
        let name = |effect: u32| &program.effects[effect as usize].name;
        if starts[index]
            && let Some(read) = own.iter().find(|read| read.count > 0)
        {
            let effect = name(read.effect);
            return Err(refuse(format!(
                "a function that starts with no evidence reads `{effect}`"
            )));
        }
        if !function.yields
            && let Some(read) = own.iter().find(|read| read.resumable && read.count > 0)
        {
            let effect = name(read.effect);
            return Err(refuse(format!(
                "a function without the `yields` mark performs `{effect}`"
            )));
        }
        verify_calls(program, written, &reads, function).map_err(refuse)?;
    }
    Ok(())
}

/// 関数ごとの、空の`evv`で動き始めるか。
fn starts(program: &Program) -> Vec<bool> {
    let entries = [
        RuntimeEntry::StartTask,
        RuntimeEntry::ResumeTask,
        RuntimeEntry::ResumeIo,
    ];
    let functions = program.functions.iter();
    let mut starts: Vec<bool> = functions
        .map(|function| entries.iter().any(|entry| entry.name() == function.name))
        .collect();
    for idx in program.root.into_iter().chain([program.entry]) {
        starts[idx.0 as usize] = true;
    }
    for body in &program.functions {
        for (_, call, _) in calls(body) {
            if let Call::Par { left, right, .. } = call {
                let closures = closures(body);
                for child in [left, right] {
                    // 引数をまだ待つ関数の本体は、子の中では動かない
                    if let Some((child, given)) = known(&closures, *child)
                        && program.function(child).params().len() == given + 1
                    {
                        starts[child.0 as usize] = true;
                    }
                }
            }
        }
    }
    starts
}

/// translateの`mask`が残っているか、外してよいことを確かめる。
fn verify_calls(
    program: &Program,
    written: &Written,
    reads: &[Vec<Read>],
    function: &CoreFn,
) -> Result<(), String> {
    let name = |item: &MaskItem| &program.effects[item.effect as usize].name;
    let resumes = |item: &MaskItem| {
        let operations = &program.effects[item.effect as usize].operations;
        operations.iter().all(|operation| operation.resumable)
    };
    // 展開したスコープごとの、展開で外れた項目。親は子より前にある
    let mut left: Vec<Vec<MaskItem>> = Vec::with_capacity(function.scopes.len());
    for scope in &function.scopes {
        let mut own = Vec::new();
        if let Some(at) = scope.parent
            && called(program, scope.source, &function.scopes, at)
        {
            own.clone_from(&left[at.scope.0 as usize]);
            // 同じ出どころのどの呼び出しだったかは分からないので、どれにもある項目だけを外れたと見る
            if let Some((first, rest)) = written.at(&function.scopes, at).split_first() {
                let shared = items(program, first.mask).iter().filter(|item| {
                    let mut rest = rest.iter();
                    rest.all(|site| items(program, site.mask).contains(item))
                });
                own.extend(shared);
            }
            if let Some(item) = own.iter().find(|item| !resumes(item)) {
                return Err(format!("a call that masks `{}` is inlined", name(item)));
            }
        }
        left.push(own);
    }
    for (at, call, mask) in calls(function) {
        let performed;
        let inner: &[Read] = match call {
            Call::Direct(callee, _) => &reads[callee.0 as usize],
            Call::Perform {
                effect, resumable, ..
            } => {
                performed = [Read {
                    effect: *effect,
                    resumable: *resumable,
                    count: 1,
                }];
                &performed
            }
            _ => &[],
        };
        let present = items(program, mask);
        let past = |item: &MaskItem| {
            let mut inner = inner.iter().map(|read| read.outside(present));
            inner.any(|read| read.effect == item.effect && read.count > item.keep)
        };
        if let Some(item) = left[at.scope.0 as usize].iter().find(|item| past(item)) {
            let effect = name(item);
            return Err(format!("a call inlined out of its mask reads `{effect}`"));
        }
        let apply = match call {
            Call::Direct(callee, _) => {
                let callee = program.function(*callee).scopes[0].source;
                if mask.is_none() && !called(program, callee, &function.scopes, at) {
                    continue;
                }
                None
            }
            Call::Apply { yields, .. } => Some(*yields),
            _ => continue,
        };
        let yields = match call {
            Call::Direct(callee, _) => program.function(*callee).yields,
            _ => apply == Some(true),
        };
        // 印は下がるだけなので、印のある関数の自分のコードは、印のある関数から来た
        let marked = function.yields && at.scope.0 == 0;
        let became = |site: &Site| {
            // yieldしない`apply`が、印の保守的な関数を呼んでいたことがある
            let silent = !yields || site.apply == Some(false);
            let items = items(program, site.mask);
            let mut lost = items.iter().filter(|item| !present.contains(item));
            (site.within || !marked)
                && (apply.is_none() || apply == site.apply)
                && present.iter().all(|item| items.contains(item))
                && lost.all(|item| silent && resumes(item) && !past(item))
        };
        let sites = written.at(&function.scopes, at);
        if !sites.is_empty() && !sites.iter().any(became) {
            return Err("a call lost or changed its `mask` or its `yields` mark".to_string());
        }
    }
    Ok(())
}

/// ソース`inner`の関数を呼ぶ、または展開した所`at`が、ソースの呼び出しか。handlerへの特殊化は、`return`、`jump`、
/// `perform`の出どころに、節、`return`の節、handleの本体、同じ関数から切り出した関数の呼び出しを作る。同じ出どころに
/// ソースの呼び出しもあるので、この区別がないと、作った呼び出しに`mask`を求めてしまう。
fn called(program: &Program, inner: SourceId, scopes: &[Scope], at: At) -> bool {
    let kind = &program.sources[inner.0 as usize].kind;
    let source = matches!(
        kind,
        SourceKind::Function | SourceKind::Local(_) | SourceKind::Lambda
    );
    source && inner != scopes[at.scope.0 as usize].source
}
