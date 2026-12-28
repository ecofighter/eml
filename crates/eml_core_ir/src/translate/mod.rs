//! 型付き HIR から、前向きの辺だけを持つブロックの列への変換 (docs/spec/core-ir.md)。式の値の渡し先 (行き先) と、
//! 条件の分かれ方という制御の骨組みをここに置く。ブロックの組み立ては crate の `builder.rs`、式ごとの変換は `expr.rs`、
//! パターンの決定木と case-of-case は `pattern.rs`、関数の表と包む関数は `program.rs`、型から決まる Repr は
//! `types.rs`、導出した instance とタプルの instance の生成器は `derive.rs`、REPL の式の入力の値を書く表示関数の生成器は `display.rs` にある。

mod derive;
mod display;
mod expr;
mod instances;
mod names;
mod pattern;
mod program;
mod types;

use std::cell::Cell;
use std::collections::BTreeSet;
use std::num::NonZeroU32;
use std::rc::Rc;

use eml_diagnostics::{FileId, SourceFiles, TextRange, TextSize};
use eml_extern::Extern;
use eml_hir::{
    Body, Closure, ExprId, ExprKind, FunctionId, FunctionKind, InputKind, LocalId, MatchArm,
    NamesView, PatId, PatKind, Program as HirProgram, Res, Stmt as HirStmt, ValueItem,
};
use eml_types::{
    BodyTypes, CShape, InputDisplay, Lin, RowYield, TypeId, TypeKind, TypeStore, TypedProgram,
};
use la_arena::ArenaMap;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::{CoreFn, Program, Rhs, StmtKind, TermKind};
use eml_lir::origins::{At, Source as Origin, SourceId, SourceKind, Span};
use eml_lir::{
    Atom, Ctor, FALSE, Fields, FnIdx, Loc, Mark, MaskItem, MaskRef, Repr, TRUE, VarId, VarInfo,
};

use crate::bound::listable;
use crate::builder::{FnBuilder, Label};
use expr::{ExternTarget, SplitPath, extern_target};
use instances::{InstanceKind, Part, Target, function_base, wrapper_name};
use names::NameTable;
use pattern::{Known, MatchCtx, OccId, Occs, Path, Scrutinee, destructures};
use program::{
    EffectIndex, EntryAfter, EntryCall, ProgramBuilder, ShowTarget, Shown, effect_table,
    recursive_types,
};
use types::{StructTypes, split_arrows};

// extern の表の行と std の宣言を照らし合わせる結合テスト (tests/externs.rs) が、translate の箱の位置の Repr の規則で型の Repr を決める。
// extern の行に構造体は現れないので、構造体にする型も箱の位置の `obj` として読む
pub use types::boxed_repr;
pub(crate) use types::tuple_struct;

/// 節の `k` の変換の形 (docs/spec/core-ir.md)。
#[derive(Clone, Copy, PartialEq, Eq)]
enum ContinuationForm {
    /// `k` を生の継続のまま持ち、呼び出しを `Call::Resume` にする。`k` を捕まえた入れ子の関数でも生の継続のままである。
    Direct,
    /// 節のエントリで、生の継続を `$cont$` か `$cont$state` のクロージャに包み、それを `k` とする。
    Wrapped,
}

/// 本体の中の局所変数ごとの参照の数。`continuation_forms` と同じく arena の式を全部見て数えるので、入れ子のラムダや
/// handle の中の参照も、別の制御の道の参照も同じ数に入る。戻らない呼び出しの前の暗黙の `drop`
/// (`BodyTypes::implicit_drops`) も1つの参照に数える。数えないと、別の枝の `match` だけが参照する `con` の変数を
/// 決定木が開き、`drop` が残す `con` とフィールドを二重に持つためである (docs/spec/core-ir.md の「translate が決める印」と「戻らない呼び出しの前の `drop`」)。
fn references(
    body: &Body,
    implicit_drops: &FxHashMap<ExprId, Vec<LocalId>>,
) -> ArenaMap<LocalId, u32> {
    let mut counts = ArenaMap::default();
    for (_, expr) in body.exprs.iter() {
        if let ExprKind::Path(Res::Local(local)) = expr.kind {
            *counts.entry(local).or_insert(0) += 1;
        }
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "局所変数ごとに数を足すだけで、回る順は結果に届かない"
    )]
    for &local in implicit_drops.values().flatten() {
        *counts.entry(local).or_insert(0) += 1;
    }
    counts
}

/// 本体の中の節の継続の名前ごとの変換の形。名前の出現がすべて、引数をそろえた呼び出しの呼ばれる式か`drop`の値なら
/// 直接の形にする。`as`やorパターンで1つの継続に名前がいくつも付いても、形は名前ごとに決める。式の種類ごとに子を
/// たどらず、arenaの式を全部見て出現を数える。式の種類が増えて直接の呼び出しとして数え漏らした出現があっても、
/// 包む形になるだけで、生の継続を関数の値として`apply`することはない。ただしこれは、生の継続に結ぶ局所変数がどれも
/// `Body::continuations`にあることを前提にする。handleの変換が、節ごとにこれを`assert!`で確かめる。継続の局所変数は
/// 本体の中で一意なので、入れ子のラムダやhandleの中の出現も同じ数に入る。
fn continuation_forms(body: &Body) -> ArenaMap<LocalId, ContinuationForm> {
    // 出現の数と、そのうち直接の形で扱える出現の数
    let mut counts: ArenaMap<LocalId, (usize, usize)> = body
        .continuations
        .iter()
        .map(|(local, _)| (local, (0, 0)))
        .collect();
    let continuation = |expr: ExprId| match body.exprs[expr].kind {
        ExprKind::Path(Res::Local(local)) => {
            body.continuations.get(local).map(|&arity| (local, arity))
        }
        _ => None,
    };
    for (_, expr) in body.exprs.iter() {
        // `k` を置いた位置と、そこで渡す引数の数。`drop` は引数の数によらない
        let (operand, args) = match &expr.kind {
            ExprKind::Path(Res::Local(local)) => {
                if let Some((uses, _)) = counts.get_mut(*local) {
                    *uses += 1;
                }
                continue;
            }
            ExprKind::Call { callee, args } => (*callee, Some(args.len())),
            ExprKind::Drop(value) => (*value, None),
            _ => continue,
        };
        if let Some((local, arity)) = continuation(operand)
            && args.is_none_or(|args| args >= arity)
        {
            counts[local].1 += 1;
        }
    }
    counts
        .iter()
        .map(|(local, &(uses, direct))| {
            let form = if uses == direct {
                ContinuationForm::Direct
            } else {
                ContinuationForm::Wrapped
            };
            (local, form)
        })
        .collect()
}

/// 本体の中で関数を作る式の番号。`$lambdaN`、`$handleN`、`$externN`、`$guardN`のNである。`var`の範囲の`$varN`のNは、
/// 本体の中の変数の番号 (`eml_hir::Body::vars`の順)である。変換の順に依らず、同じinstance
/// なら同じ名前になるように、本体を変換する前に式のIDの順で振る (docs/spec/core-ir.md)。externで結んだメソッドの
/// 参照は行き先がinstanceごとに違うので、`$externN`の番号は同じ本体でもinstanceごとに変わりうる。
struct Numbering {
    /// ローカル関数を定義するラムダは数えない。
    lambdas: ArenaMap<ExprId, u32>,
    handlers: ArenaMap<ExprId, u32>,
    /// 値として使う extern の参照 (引数をそろえて呼ぶ位置にない参照と、部分適用の呼ばれる式)。extern で結んだ
    /// メソッドの参照を含む。
    externs: ArenaMap<ExprId, u32>,
    /// `match`の腕のガードの式。
    guards: ArenaMap<ExprId, u32>,
    /// ローカル関数を定義するラムダから、持ち上げた関数の名前の接尾辞 (`let$go`、`let$go#2`) への表
    /// (docs/spec/core-ir.md の「ローカル関数の持ち上げ」)。
    local_functions: ArenaMap<ExprId, String>,
}

/// `targets` は、この instance の本体の中の参照の行き先である。
fn numbering(hir: &HirProgram, body: &Body, targets: &ArenaMap<ExprId, Target>) -> Numbering {
    let extern_of = |expr: ExprId| match body.exprs[expr].kind {
        ExprKind::Path(Res::Item(ValueItem::Function(function))) => extern_target(hir, function),
        ExprKind::Path(Res::Item(ValueItem::Method(_))) => match targets.get(expr) {
            Some(Target::Extern(row)) => Some(ExternTarget::Std(*row)),
            Some(Target::Function(_)) | None => None,
        },
        _ => None,
    };
    // 引数をそろえて呼ぶ extern の参照は `Rhs::Extern` になり、包む関数を作らない
    let saturated: FxHashSet<ExprId> = body
        .exprs
        .iter()
        .filter_map(|(_, expr)| match &expr.kind {
            ExprKind::Call { callee, args } => {
                let target = extern_of(*callee)?;
                (args.len() >= target.arity(hir)).then_some(*callee)
            }
            _ => None,
        })
        .collect();
    let mut lambdas = Vec::new();
    let mut handlers = Vec::new();
    let mut externs = Vec::new();
    let mut guards = Vec::new();
    for (id, expr) in body.exprs.iter() {
        match &expr.kind {
            ExprKind::Lambda(_) if !body.defining.contains_idx(id) => lambdas.push(id),
            ExprKind::Handle { .. } => handlers.push(id),
            ExprKind::Match { arms, .. } => guards.extend(arms.iter().filter_map(|arm| arm.guard)),
            ExprKind::Path(Res::Item(_)) if extern_of(id).is_some() && !saturated.contains(&id) => {
                externs.push(id)
            }
            _ => {}
        }
    }
    // 同じ名前の2つ目から `#2`、`#3` を付ける。`LocalId` の順は HIR の順である
    let mut seen: FxHashMap<&str, u32> = FxHashMap::default();
    let local_functions = body
        .local_functions
        .iter()
        .map(|(local, &lambda)| {
            let name = body.locals[local].name.as_str();
            let count = seen.entry(name).or_insert(0);
            *count += 1;
            let suffix = match *count {
                1 => format!("let${name}"),
                n => format!("let${name}#{n}"),
            };
            (lambda, suffix)
        })
        .collect();
    // `match`の式の順に集めたので、ガードの式のIDの順に並べ直す。番号を式のIDの順に振る規則に合わせるためである
    guards.sort_unstable();
    let number = |ids: Vec<ExprId>| ids.into_iter().zip(0..).collect();
    Numbering {
        lambdas: number(lambdas),
        handlers: number(handlers),
        externs: number(externs),
        guards: number(guards),
        local_functions,
    }
}

/// 持ち上げたローカル関数。`captured` は持ち上げの捕まえる変数で、`LocalId` の順に並び、ローカル関数を含まない。
/// 再帰する組の関数は同じ `captured` を持つ (docs/spec/core-ir.md の「ローカル関数の持ち上げ」)。
struct Lifted {
    target: FnIdx,
    captured: Vec<LocalId>,
    /// 組が環境を持つなら、その鍵と、この関数が使うフィールドの変数。このとき`captured`は鍵だけである。
    environment: Option<(LocalId, Vec<LocalId>)>,
}

/// 本体のローカル関数の持ち上げの表。
#[derive(Default)]
struct LiftedTable {
    functions: ArenaMap<LocalId, Lifted>,
    /// 組の環境。鍵は、環境を持つ組の最初の関数である。持ち上げた関数は値を持たないので、鍵の局所変数が環境の値を
    /// 指す。
    environments: ArenaMap<LocalId, Environment>,
}

/// 呼び出しごとに並べるには多い変数を捕まえる組が、代わりに1つの値で受け渡す環境
/// (docs/spec/core-ir.mdの「ローカル関数の持ち上げ」)。
struct Environment {
    ctor: Ctor,
    /// フィールドに入れる変数。フィールドの順に並ぶ。
    fields: Vec<LocalId>,
    slots: FxHashMap<LocalId, u32>,
}

/// HIR の捕まえる変数 `captured` のうちローカル関数を、その持ち上げの捕まえる変数に置き換える。持ち上げの捕まえる
/// 変数はローカル関数を含まないので、置き換えは1段で済む。
fn lifted_captures(
    lifted: &LiftedTable,
    captured: impl IntoIterator<Item = LocalId>,
) -> Vec<LocalId> {
    let mut locals = BTreeSet::new();
    for local in captured {
        match lifted.functions.get(local) {
            Some(function) => locals.extend(function.captured.iter().copied()),
            None => {
                locals.insert(local);
            }
        }
    }
    locals.into_iter().collect()
}

/// 本体のローカル関数の、関数の番号と持ち上げの捕まえる変数の表。自分と組の相手への参照と、後で変換する入れ子の関数
/// からの参照のために、どのローカル関数を変換するより前に作る。再帰する組の関数は、メンバーが捕まえる変数の和を共通の
/// 追加の引数として受け取る。そのため、組の中の呼び出しは、受け取った追加の引数をそのまま相手に渡せる。組の外の関数で
/// 参照できるのは前の組の関数だけで、`local_groups` は外側の組を入れ子の組より先に並べるので、組の順に1回ずつ求めれば
/// よい (docs/spec/core-ir.md の「ローカル関数の持ち上げ」)。組の名前は本体より先に束縛するので、関数の番号を取る
/// 定義の順は `LocalId` の順と同じである。
fn lifted_functions(
    hir: &HirProgram,
    store: &TypeStore,
    types: &BodyTypes,
    body: &Body,
    program: &mut ProgramBuilder,
) -> LiftedTable {
    let mut lifted = LiftedTable::default();
    for (index, group) in (0u32..).zip(&body.local_groups) {
        // 再帰しない組のメンバーは互いを参照しないので、捕まえる変数を共有しなくてよい。共有すると、あるメンバーが
        // 捕まえた `Lin` の値を、ほかのメンバーの呼び出しも受け渡して複製してしまう。再帰する組が捕まえるのは `Unr`
        // の値だけなので、共有しても複製してよい (docs/spec/linearity.md の「基本の規則」)
        let sharing: Vec<&[LocalId]> = if group.recursive {
            vec![&group.members]
        } else {
            group.members.iter().map(std::slice::from_ref).collect()
        };
        for members in sharing {
            let closure = |member| local_closure(body, body.local_functions[member]);
            let captures = |lifted: &LiftedTable, members: &[LocalId]| {
                let hir_captured = members
                    .iter()
                    .flat_map(|&member| body.closure_captures(closure(member)))
                    // 再帰する組のメンバーは組を引く表で見分ける。捕まえる変数ごとにメンバーの並びを回ると、組の大きさの
                    // 2乗になる。再帰しない組の`members`は1つだけである
                    .filter(|&captured| match group.recursive {
                        true => body
                            .group_member(captured)
                            .is_none_or(|member| member.group != index),
                        false => !members.contains(&captured),
                    });
                lifted_captures(lifted, hir_captured)
            };
            let mut captured = captures(&lifted, members);
            let mut key = None;
            // 呼び出しごとに並べると、多くの変数を捕まえる関数を何度も呼ぶコードが、捕獲と呼び出しの数の積で育つ
            if !listable(captured.len()) {
                let reprs = captured
                    .into_iter()
                    .map(|local| {
                        let repr = match lifted.environments.contains_idx(local) {
                            true => Repr::Obj,
                            false => program.repr(hir, store, types.locals[local]),
                        };
                        (local, repr)
                    })
                    .collect();
                let first = members[0];
                lifted
                    .environments
                    .insert(first, program.environment(reprs));
                captured = vec![first];
                key = Some(first);
            }
            for &member in members {
                let target = program.reserve(captured.len() + closure(member).params.len());
                let environment = key.map(|key| (key, captures(&lifted, &[member])));
                lifted.functions.insert(
                    member,
                    Lifted {
                        target,
                        captured: captured.clone(),
                        environment,
                    },
                );
            }
        }
    }
    lifted
}

/// ローカル関数を定義するラムダの中身。
fn local_closure(body: &Body, lambda: ExprId) -> &Closure {
    match &body.exprs[lambda].kind {
        ExprKind::Lambda(closure) => closure,
        _ => unreachable!("a local function is defined by a lambda"),
    }
}

/// 表の各ローカル関数を、外側の instance の名前を根にした内部の関数に変換する。
fn lower_local_functions(ctx: BodyCtx<'_>, program: &mut ProgramBuilder) {
    for (local, function) in ctx.lifted.functions.iter() {
        let lambda = ctx.body.local_functions[local];
        let closure = local_closure(ctx.body, lambda);
        let name = format!(
            "{}${}",
            ctx.root_name, ctx.numbering.local_functions[lambda]
        );
        let lambda_ty = ctx.types.exprs[lambda];
        if cfg!(debug_assertions) {
            let captured: Vec<TypeId> = ctx
                .body
                .closure_captures(closure)
                .iter()
                .map(|&captured| ctx.types.locals[captured])
                .collect();
            ctx.check_captures(lambda_ty, closure.params.len(), &captured, "local function");
        }
        let (params, ret) = ctx.lambda_signature(program, lambda_ty, &closure.params);
        let yields = ctx.resolve(
            *ctx.types
                .lambda_yields
                .get(lambda)
                .expect("every lambda has its row classified"),
        );
        let captured = ctx.typed_captures(program, &function.captured);
        let kind = SourceKind::Local(ctx.body.locals[local].name.clone());
        let root = ctx.nested_source(program, kind, ctx.body.exprs[lambda].range);
        // ローカル関数は直接呼ばれるために生まれるので、内部の関数でない。値として使う所も、型どおりの ABI のまま
        // 同じ関数を指す (docs/spec/lir.md の「関数の ABI」)
        let mut lowering = FnLowering::new(ctx, program, yields);
        lowering.environment = function.environment.as_ref();
        let core = lowering.lower(&name, false, &captured, &params, closure.body, ret, root);
        program.finish(function.target, core);
    }
}

/// 誤りのない型付き HIR を Core IR にする。RC の命令と末尾呼び出しは、LIR の Perceus と縮約が作る。
pub(crate) fn translate(
    hir: &HirProgram,
    typed: &TypedProgram,
    entry: FunctionId,
    files: &SourceFiles,
) -> Program {
    let mut instances = instances::collect(hir, typed, entry);
    let struct_types = StructTypes::new(hir, typed, &mut instances.store, recursive_types(hir));
    let mut builder = ProgramBuilder::new(hir, typed, struct_types);
    let effects = builder.effects.clone();
    let store = &instances.store;
    let indices: Vec<FnIdx> = instances
        .list
        .iter()
        .map(|instance| match &instance.kind {
            InstanceKind::Function(function) => {
                let body = hir
                    .body(function.function)
                    .expect("a program without errors has an equation for every function");
                builder.reserve(body.params.len())
            }
            InstanceKind::Generated(generated) => {
                builder.reserve(generated.generated.method.arity())
            }
            // `(acc, budget, depth, prec, x)` (docs/spec/core-ir.md の「表示関数」)
            InstanceKind::Display(_) => builder.reserve(5),
        })
        .collect();
    #[expect(
        clippy::disallowed_methods,
        reason = "表から表へ写すだけで、回る順は結果に届かない"
    )]
    let runtime = instances
        .runtime
        .iter()
        .map(|(&entry, instance)| (entry, indices[instance.0]))
        .collect();
    builder.runtime = runtime;
    // 同じ本体のinstanceは、同じ`mask`を使う
    let mut body_masks: FxHashMap<FunctionId, Rc<[MaskRef]>> = FxHashMap::default();
    for (instance, &index) in instances.list.iter().zip(&indices) {
        let function = match &instance.kind {
            InstanceKind::Function(function) => function,
            InstanceKind::Generated(generated) => {
                let core = derive::generate(
                    hir,
                    store,
                    &mut builder,
                    &indices,
                    &instance.name,
                    generated,
                );
                builder.finish(index, core);
                continue;
            }
            InstanceKind::Display(display) => {
                let core =
                    display::generate(hir, store, &mut builder, &indices, &instance.name, display);
                builder.finish(index, core);
                continue;
            }
        };
        let id = function.function;
        let body = hir.body(id).expect("checked above");
        let (param_types, ret) = split_arrows(store, function.signature, body.params.len());
        let params: Vec<Param> = body
            .params
            .iter()
            .zip(&param_types)
            .map(|(&pat, &ty)| {
                (
                    Some(pat),
                    builder.repr(hir, store, ty),
                    builder.mark(hir, store, ty),
                )
            })
            .collect();
        let forms = continuation_forms(body);
        let numbers = numbering(hir, body, &function.targets);
        let types = function
            .types
            .as_deref()
            .unwrap_or_else(|| typed.bodies.get(id).expect("every body is type-checked"));
        let masks = body_masks
            .entry(id)
            .or_insert_with(|| masks(&mut builder, types))
            .clone();
        let lifted = lifted_functions(hir, store, types, body, &mut builder);
        let references = references(body, &types.implicit_drops);
        let ret = (builder.repr(hir, store, ret), builder.mark(hir, store, ret));
        let file_id = hir.modules[id.module].file;
        let file = builder.files.intern(files.path(file_id));
        let line = Cell::new(None);
        let function_name = function_base(hir, &instances.names, id);
        let ctx = BodyCtx {
            hir,
            effects: &effects,
            body,
            store,
            types,
            masks: &masks,
            bits: &function.bits,
            targets: &function.targets,
            indices: &indices,
            root_name: &instance.name,
            names: &instances.names,
            numbering: &numbers,
            continuation_forms: &forms,
            references: &references,
            lifted: &lifted,
            c_shapes: &typed.c_shapes,
            source: Source {
                files,
                file_id,
                file,
                line: &line,
            },
            function: &function_name,
            std: hir.modules[id.module].origin.is_builtin(),
        };
        lower_local_functions(ctx, &mut builder);
        let yields = ctx.resolve(types.body_yield);
        let root = builder.source(Origin {
            name: function_name.clone(),
            kind: SourceKind::Function,
            std: ctx.std,
            span: Some(ctx.span(body_range(body))),
        });
        let core = FnLowering::new(ctx, &mut builder, yields).lower(
            &instance.name,
            false,
            &[],
            &params,
            body.root,
            ret,
            root,
        );
        builder.finish(index, core);
    }
    let InstanceKind::Function(entry_instance) = &instances.list[instances.entry.0].kind else {
        unreachable!("the entry is a function of the program")
    };
    // エントリの関数とその中の `()` の呼び出しの印は、宣言の型の最初の矢印から決める (docs/spec/core-ir.md の
    // 「`yields` の印」)
    let first_arrow = typed
        .bodies
        .get(entry)
        .expect("every body is type-checked")
        .first_arrow_yield;
    let after = entry_after(hir, typed, entry, &instances, &indices);
    let target = indices[instances.entry.0];
    // `main`とREPLの入力の包みは、根の待つ所で2つに分かれる。始めの関数が根のタスクを始めて`Task`を返し、エンジンが
    // それをエントリに渡す (docs/spec/core-ir.mdの「変換の規則」)
    let (call, root) = match instances.bottom {
        None => (EntryCall::Unit, None),
        Some(bottom) => {
            let start = builder.start(
                hir,
                store,
                target,
                entry,
                entry_instance.signature,
                indices[bottom.0],
            );
            (EntryCall::Task, Some(start))
        }
    };
    let entry_fn = builder.entry(
        hir,
        store,
        target,
        entry,
        entry_instance.signature,
        instances::resolve(first_arrow, &entry_instance.bits),
        after,
        call,
    );
    Program {
        functions: builder
            .functions
            .into_iter()
            .map(|function| function.expect("every reserved function is lowered"))
            .collect(),
        entry: entry_fn,
        root,
        strings: builder.strings.values,
        layouts: builder.layouts,
        structs: builder.structs,
        masks: builder.masks,
        effects: effect_table(hir, store, typed, &builder.struct_types),
        files: builder.files.values,
        sources: builder.sources,
        c_functions: builder.c_functions,
        c_handles: builder.c_handles,
    }
}

/// 本体の`mask`をプログラムの表に入れ、`BodyTypes::mask_table`の順の番号を返す。型検査は項目をラベルの正規順に
/// 記録するので、ここでエフェクトの番号の順に並べる(docs/spec/core-ir.mdの「変換の規則」)。
fn masks(builder: &mut ProgramBuilder, types: &BodyTypes) -> Rc<[MaskRef]> {
    let ProgramBuilder { effects, masks, .. } = builder;
    let table = types.mask_table.iter();
    table
        .map(|items| {
            let item = |item: &eml_types::MaskItem| MaskItem {
                effect: effects.of(item.effect),
                keep: item.keep,
                skip: item.skip,
            };
            let mut items: Vec<MaskItem> = items.iter().map(item).collect();
            items.sort_unstable_by_key(|item| item.effect);
            masks.intern(items)
        })
        .collect()
}

/// エントリの関数がエントリの結果をどう扱うか。REPL の入力なら、`let` は根に置き、式は値を書いた文字列を返す
/// (docs/spec/core-ir.md の「REPL の入力」)。
fn entry_after(
    hir: &HirProgram,
    typed: &TypedProgram,
    entry: FunctionId,
    instances: &instances::Instances,
    indices: &[FnIdx],
) -> EntryAfter {
    let FunctionKind::Input(kind) = hir[entry].kind else {
        return EntryAfter::Return;
    };
    match (kind, &typed.inputs[entry].display) {
        (InputKind::Let(binding), _) => EntryAfter::Store(hir[binding].root),
        (InputKind::Expr, InputDisplay::Unit) => EntryAfter::Return,
        (InputKind::Expr, InputDisplay::Value | InputDisplay::Typed(_)) => {
            let shown = match instances.display.expect("a shown input has a display") {
                Part::Display(instance) => Shown::Display(indices[instance.0]),
                Part::Show(Target::Function(instance)) => {
                    Shown::Show(ShowTarget::Function(indices[instance.0]))
                }
                Part::Show(Target::Extern(row)) => Shown::Show(ShowTarget::Extern(row)),
                Part::Function => Shown::Function,
                Part::Extern => Shown::Extern,
                Part::Ellipsis => unreachable!("the value of an input is never cut"),
            };
            EntryAfter::Shown(shown)
        }
        (InputKind::Query, _) => unreachable!("a query is checked but never lowered"),
    }
}

/// 関数の引数のパターンと、受ける値の Repr と印。パターンが `None` なら名前のない引数 (handle の本体が受ける `()`) である。
type Param = (Option<PatId>, Repr, Mark);

/// 式の値の渡し先 (docs/spec/core-ir.md)。
#[derive(Clone, Copy)]
enum Exit {
    Return,
    /// 値を引数にしてラベルへ向かう。値の `if` の続きに使う。
    Jump(Label),
    /// 値をそのまま調べる。値が分かれば、作らずに行き先を選ぶ。
    Scrutinize(CtxId),
}

#[derive(Clone, Copy)]
struct CtxId(usize);

/// 値をそのまま調べる文脈 (docs/spec/core-ir.md)。
enum Ctx {
    /// 条件の文脈 `[True] -> on_true | [False] -> on_false`。どちらのラベルも引数を持たない。値が分からなければ、
    /// `unknown` に値を渡し、そこで `switch` する。
    Bool {
        on_true: Label,
        on_false: Label,
        unknown: Label,
    },
    /// `match`、分解する `let`、分解する引数の文脈。枝のパターンと枝ごとのラベルを持つ (`pattern.rs`)。
    Match(MatchCtx),
}

/// 位置 (`Loc`) を作るための、本体のファイル。`file`は、そのパスの`Program.files`での番号である。本体のどの文も
/// 位置を持つので、本体を変換する前に表に入れる (docs/spec/core-ir.mdの「位置」)。
#[derive(Clone, Copy)]
struct Source<'a> {
    files: &'a SourceFiles,
    file_id: FileId,
    file: u32,
    /// 最後に求めた位置の行。本体の文はほとんどが前の文と同じ行か近くにあるので、同じ行なら行の表を探さずに、
    /// 前の位置から列を数え足す。
    line: &'a Cell<Option<Line>>,
}

/// `Source::line`の中身。`start`から`end`までが1つの行で、`end`は改行かファイルの終わりの位置である。
/// その中の位置`offset`が`column`列目にある。
#[derive(Clone, Copy)]
struct Line {
    start: TextSize,
    end: TextSize,
    number: NonZeroU32,
    offset: TextSize,
    column: u32,
}

/// 本体の式とパターンをすべて含む、いちばん小さい範囲。トップレベルの関数のソースの範囲にする
/// (docs/spec/core-ir.mdの「位置」)。
fn body_range(body: &Body) -> TextRange {
    body.exprs
        .iter()
        .map(|(_, expr)| expr.range)
        .chain(body.pats.iter().map(|(_, pat)| pat.range))
        .reduce(|joined, range| joined.cover(range))
        .unwrap_or_else(|| body.exprs[body.root].range)
}

/// トップレベルの本体1つを変換する間に変わらない参照。持ち上げた入れ子の関数も同じものを使う。
#[derive(Clone, Copy)]
struct BodyCtx<'a> {
    hir: &'a HirProgram,
    /// エフェクトの番号の表。
    effects: &'a EffectIndex,
    body: &'a Body,
    /// 型の表。型検査の表に、単相化の代入の結果を足したもの。本体の変換は読むだけである。
    store: &'a TypeStore,
    types: &'a BodyTypes,
    /// `BodyTypes::mask_table`と同じ順の、`Program.masks`の番号。
    masks: &'a [MaskRef],
    /// トップレベルの関数の instance の row のビット。本体の中の `RowYield::Var` を解く。
    bits: &'a [bool],
    /// 本体の中の、定義された関数とメソッドへの参照の行き先。
    targets: &'a ArenaMap<ExprId, Target>,
    /// instance の番号から関数の番号への表。
    indices: &'a [FnIdx],
    /// ラムダ、handle、extern を包む関数の名前に使う、トップレベルの関数の instance の名前。
    root_name: &'a str,
    /// 型ごとの包む関数の名前に使う表 (`instances::wrapper_name`)。
    names: &'a NameTable,
    numbering: &'a Numbering,
    /// 本体の中の節の `k` の変換の形。持ち上げた入れ子の関数も同じ表を見て、捕まえた `k` を同じ形で扱う。
    continuation_forms: &'a ArenaMap<LocalId, ContinuationForm>,
    /// 局所変数ごとの参照の数 (`references`)。
    references: &'a ArenaMap<LocalId, u32>,
    /// 本体のローカル関数ごとの持ち上げた関数 (`lifted_functions`)。
    lifted: &'a LiftedTable,
    /// 型検査が確かめた C の関数の形。呼び出しを変換するときに C の表の行を作る。
    c_shapes: &'a FxHashMap<FunctionId, CShape>,
    source: Source<'a>,
    /// トップレベルの関数の、型引数を付ける前の名前。本体から持ち上げる関数のソースも、この名前を持つ
    /// (docs/spec/core-ir.mdの「位置」)。
    function: &'a str,
    /// トップレベルの関数の宣言が標準ライブラリのモジュールにあるか。
    std: bool,
}

impl BodyCtx<'_> {
    /// 本体のファイルの中の位置`offset`。
    fn loc(&self, offset: TextSize) -> Loc {
        let Source {
            files,
            file_id,
            file,
            line: cache,
        } = self.source;
        let text = files.text(file_id);
        let line = match cache.get() {
            Some(mut line) if line.start <= offset && offset <= line.end => {
                let (from, column) = if line.offset <= offset {
                    (line.offset, line.column)
                } else {
                    (line.start, 1)
                };
                let count = text[usize::from(from)..usize::from(offset)].chars().count();
                line.offset = offset;
                line.column = column + u32::try_from(count).expect("line too long");
                line
            }
            _ => {
                let position = files.line_col(file_id, offset);
                let at = usize::from(offset);
                let start = text[..at].rfind('\n').map_or(0, |index| index + 1);
                let end = text[at..].find('\n').map_or(text.len(), |index| at + index);
                let size = |index: usize| TextSize::try_from(index).expect("source file too large");
                Line {
                    start: size(start),
                    end: size(end),
                    number: NonZeroU32::new(position.line).expect("lines count from 1"),
                    offset,
                    column: position.column,
                }
            }
        };
        cache.set(Some(line));
        Loc {
            file,
            line: line.number,
            column: line.column,
        }
    }

    /// 本体のファイルの中の範囲。終わりは範囲の後ろの端の位置である。
    fn span(&self, range: TextRange) -> Span {
        let (start, end) = (self.loc(range.start()), self.loc(range.end()));
        Span {
            file: self.source.file,
            start: (start.line.get(), start.column),
            end: (end.line.get(), end.column),
        }
    }

    /// 本体から持ち上げる関数の、範囲`range`を持つ種類`kind`のソース。名前と`std`はトップレベルの関数のものである。
    fn nested_source(
        &self,
        program: &mut ProgramBuilder,
        kind: SourceKind,
        range: TextRange,
    ) -> SourceId {
        program.source(Origin {
            name: self.function.to_string(),
            kind,
            std: self.std,
            span: Some(self.span(range)),
        })
    }

    /// 本体の中で記録した row の分類を、この instance の row のビットで解く。
    fn resolve(&self, row: RowYield) -> bool {
        instances::resolve(row, self.bits)
    }

    /// 定義された関数かメソッドへの参照 `expr` の行き先の関数。
    fn target(&self, expr: ExprId) -> FnIdx {
        match self.targets.get(expr) {
            Some(Target::Function(instance)) => self.indices[instance.0],
            Some(Target::Extern(_)) => {
                unreachable!("a method bound to an extern is called through `extern_target`")
            }
            None => unreachable!("every reference to a defined function or method has a target"),
        }
    }

    /// `extern` で結んだメソッドへの参照 `expr` なら、その行。
    fn extern_target(&self, expr: ExprId) -> Option<Extern> {
        match self.targets.get(expr) {
            Some(Target::Extern(row)) => Some(*row),
            Some(Target::Function(_)) | None => None,
        }
    }

    /// 作るクロージャの型`closure_ty`の、まだ待つ`arity`個の引数の矢印を順に見て、`Unr`の矢印に着いたら、捕まえる
    /// 値の型`captured`と前の引数の型がすべて`Unr`であることを確かめる。後の矢印は部分適用の結果の矢印で、その結果は
    /// 捕まえた値と前の引数を持つためである。参照の検査と操作の検査は両側を比べるので、両側が同じに誤った印
    /// (`Lin`の値を持つ`unr`のクロージャ)には気づけない(docs/spec/core-ir.mdの「食い違いがないことの検査」)。
    fn check_captures(&self, closure_ty: TypeId, arity: usize, captured: &[TypeId], what: &str) {
        let store = self.store;
        let restricted = |ty: &TypeId| store.linearity(*ty) != Lin::Unr;
        let mut held = captured.iter().copied().find(restricted);
        let mut arrow = closure_ty;
        for _ in 0..arity {
            let &TypeKind::Fn {
                param, lin, ret, ..
            } = store.kind(arrow)
            else {
                unreachable!("the type checker matched parameters with arrows");
            };
            if let (Lin::Unr, Some(ty)) = (lin, held) {
                let names = NamesView::canonical(&self.hir.names);
                panic!(
                    "internal error: in `{}`, a {what} of type `{}` reaches the unr arrow of `{}` holding a value of type `{}`, whose linearity is {:?}",
                    self.root_name,
                    store.display_linear(closure_ty, &names),
                    store.display_linear(arrow, &names),
                    store.display_linear(ty, &names),
                    store.linearity(ty),
                );
            }
            held = held.or(Some(param).filter(restricted));
            arrow = ret;
        }
    }

    /// 型 `ty` の値の Repr と印。
    fn typed(&self, program: &mut ProgramBuilder, ty: TypeId) -> (Repr, Mark) {
        (
            program.repr(self.hir, self.store, ty),
            program.mark(self.hir, self.store, ty),
        )
    }

    /// 型が `lambda_ty` のラムダの引数と、本体の値の Repr と印。
    fn lambda_signature(
        &self,
        program: &mut ProgramBuilder,
        lambda_ty: TypeId,
        pats: &[PatId],
    ) -> (Vec<Param>, (Repr, Mark)) {
        let (param_types, ret_ty) = split_arrows(self.store, lambda_ty, pats.len());
        let params = pats
            .iter()
            .zip(&param_types)
            .map(|(&pat, &ty)| {
                let (repr, mark) = self.typed(program, ty);
                (Some(pat), repr, mark)
            })
            .collect();
        (params, self.typed(program, ret_ty))
    }

    /// 捕まえる変数と、その値の Repr と印。
    fn typed_captures(
        &self,
        program: &mut ProgramBuilder,
        captured: &[LocalId],
    ) -> Vec<(LocalId, Repr, Mark)> {
        captured
            .iter()
            .map(|&local| {
                let (repr, mark) = self.typed_capture(program, local);
                (local, repr, mark)
            })
            .collect()
    }

    /// 捕まえる変数`local`の値のReprと印。環境の鍵が指すのは関数でなく環境で、印は関数の型の印と同じである。
    fn typed_capture(&self, program: &mut ProgramBuilder, local: LocalId) -> (Repr, Mark) {
        let ty = *self.types.locals.get(local).expect("every local is typed");
        let (repr, mark) = self.typed(program, ty);
        match self.lifted.environments.contains_idx(local) {
            true => (Repr::Obj, mark),
            false => (repr, mark),
        }
    }
}

struct FnLowering<'a> {
    ctx: BodyCtx<'a>,
    program: &'a mut ProgramBuilder,
    builder: FnBuilder,
    /// 局所変数の値。関数ごとに作るので、本体の`LocalId`の数でなく、この関数が束縛する数だけの大きさにする。
    /// 番号で引く表は最も大きな番号まで伸びるので、本体のローカル関数やガードの関数を変換するたびに、本体の大きさに
    /// 比例する手間がかかる。
    locals: FxHashMap<LocalId, Atom>,
    contexts: Vec<Ctx>,
    /// この関数で `con` で作った変数の中身。決定木が頭のコンストラクタを知るのに使う。
    cons: FxHashMap<VarId, Known>,
    /// 効いている更新の分け。分けた道と、その`unpack`のフィールドの変数を、外側の更新から順に積む。分けた道の読みは
    /// この変数になる (docs/spec/core-ir.mdの「変換の規則」)。持ち上げた本体は新しい`FnLowering`が変換するので、
    /// 空から始まる。
    splits: Vec<(SplitPath, Vec<VarId>)>,
    /// 参照が1つでない局所変数に束縛したか、値かガードを調べる決定木の枝が受け取った`con`の変数。決定木はこれを開かない
    /// (docs/spec/core-ir.mdの「translate が決める印」)。
    shared: FxHashSet<VarId>,
    /// 決定木を出している道 (`pattern.rs`の`Path`)。
    path: Path,
    /// この関数の値の出現(`pattern.rs`の`Occs`)。
    occs: Occs,
    /// 持ち上げたガードの関数と、その捕まえる変数。ガードの節点は木の葉の数だけ出うるが、関数は1つである
    /// (docs/spec/core-ir.mdの「変換の規則」)。
    guards: FxHashMap<ExprId, (FnIdx, Vec<LocalId>)>,
    /// 作っている関数が yield しうるか (docs/spec/core-ir.md の
    /// 「`yields` の印」)。この関数の中の handle の節も同じ印にする。
    yields: bool,
    /// 環境を持つ組のローカル関数の本体なら、その環境の鍵と、この関数が使うフィールドの変数。
    environment: Option<&'a (LocalId, Vec<LocalId>)>,
}

impl<'a> FnLowering<'a> {
    fn new(ctx: BodyCtx<'a>, program: &'a mut ProgramBuilder, yields: bool) -> Self {
        FnLowering {
            ctx,
            program,
            yields,
            builder: FnBuilder::new(),
            locals: FxHashMap::default(),
            contexts: Vec::new(),
            cons: FxHashMap::default(),
            splits: Vec::new(),
            shared: FxHashSet::default(),
            path: Path::default(),
            occs: Occs::default(),
            guards: FxHashMap::default(),
            environment: None,
        }
    }

    /// ラムダと handle の本体と節は、捕まえた変数を先頭の引数に持つ (docs/spec/core-ir.md)。トップレベルの関数では
    /// `captured` は空である。捕まえた変数と引数は、その値の Repr と印と組にして渡す。`ret` は本体の値の Repr と印で、
    /// 関数の `ret` と `ret_mark` になる。`internal` は、値として生まれる関数 (ラムダ、handle の本体と節) なら真である。
    /// `source`は関数の根のスコープのソースである。
    #[expect(clippy::too_many_arguments, reason = "the parts of one function")]
    fn lower(
        mut self,
        name: &str,
        internal: bool,
        captured: &[(LocalId, Repr, Mark)],
        params: &[Param],
        root: ExprId,
        ret: (Repr, Mark),
        source: SourceId,
    ) -> CoreFn {
        let body = self.ctx.body;
        // 本体より前の文 (`k`を包む閉包) は本体の式の位置を持つ。分解する引数の決定木は、そのパターンの位置に移る
        self.enter(body.exprs[root].range.start());
        for &(local, repr, mark) in captured {
            let var = self
                .builder
                .param(VarInfo::new(&body.locals[local].name, repr, mark));
            self.locals.insert(local, Atom::Var(var));
        }
        let mut wrapped = Vec::new();
        let mut destructured = Vec::new();
        for &(pat, repr, mark) in params {
            // 値を調べるか分解するパターンは名前のない引数で受け、本体の前で分解する
            let pattern = pat.filter(|&pat| destructures(body, self.ctx.hir, pat));
            // 分解しないパターンの名前は、どれも引数そのものを指す (`x as y`は2つ)
            let locals = match pat {
                Some(pat) if pattern.is_none() => body.pat_bindings(pat),
                _ => Vec::new(),
            };
            let name = locals
                .first()
                .map_or("p", |&local| body.locals[local].name.as_str());
            let var = self.builder.param(VarInfo::new(name, repr, mark));
            for local in locals {
                self.locals.insert(local, Atom::Var(var));
                if self.ctx.continuation_forms.get(local) == Some(&ContinuationForm::Wrapped) {
                    wrapped.push((local, var));
                }
            }
            if let Some(pattern) = pattern {
                destructured.push((pattern, var, repr, mark));
            }
        }
        // 引数の変数をすべて作ってから包み、分解する。関数の引数の番号を、ほかの変数より前にそろえるため
        for (local, var) in wrapped {
            let wrapper = self.continuation_wrapper(local);
            // 包んだ `k` は生の継続と同じ値なので、`k` の型の矢印の線形性で決める
            let k_mark =
                self.program
                    .mark(self.ctx.hir, self.ctx.store, self.ctx.types.locals[local]);
            let closure = self.closure(wrapper, vec![Atom::Var(var)], k_mark);
            self.locals.insert(local, closure);
        }
        self.open_environment();
        for (pat, var, repr, mark) in destructured {
            let occ = self.occs.atom(Atom::Var(var));
            self.destructure(pat, Scrutinee::Occ(occ, repr, mark));
        }
        self.tail_expr(root, Exit::Return);
        let (ret, ret_mark) = ret;
        self.builder.finish(
            name.to_string(),
            internal,
            self.yields,
            ret,
            ret_mark,
            source,
        )
    }

    /// 節の `k` (局所変数 `local`) を包む、`k` の型ごとの関数。名前の型引数は、再開の値と状態 (状態のある handler
    /// だけ) と結果の型である (docs/spec/lir.md の「関数の ABI」)。
    fn continuation_wrapper(&mut self, local: LocalId) -> FnIdx {
        let (hir, store) = (self.ctx.hir, self.ctx.store);
        let arity = self.ctx.body.continuations[local];
        let (params, result) = split_arrows(store, self.ctx.types.locals[local], arity);
        let base = if arity == 2 { "$cont$state" } else { "$cont$" };
        let mut args = params.clone();
        args.push(result);
        let name = wrapper_name(store, self.ctx.names, base, &args);
        self.program
            .continuation_wrapper(hir, store, name, &params, result)
    }

    /// `root` を、捕まえた変数を先頭の引数に持つ関数に持ち上げ、そのクロージャを作る (docs/spec/core-ir.md)。ラムダと、
    /// handle の本体と節に使う。`captured` は HIR の捕まえる変数で、ローカル関数はその持ち上げの捕まえる変数に置き換えて
    /// 受ける (docs/spec/core-ir.md の「ローカル関数の持ち上げ」)。関数の番号は持ち上げる前に取るので、入れ子の持ち上げは
    /// 外側より後ろの番号になる。
    /// `yields` は持ち上げた関数の印である。クロージャの印は、型のあるラムダなら `typed` で、型のない handle の本体と
    /// 節では捕まえた値の印の結びにする
    /// (docs/spec/core-ir.md の「translate が決める印」)。持ち上げた関数は値として生まれるので、捕獲より後ろの引数と
    /// 結果を一様にする (docs/spec/lir.md の「関数の ABI」)。`source`は持ち上げた関数のソースである。
    #[expect(
        clippy::too_many_arguments,
        reason = "the parts of one lifted function"
    )]
    fn lift(
        &mut self,
        name: String,
        yields: bool,
        captured: Vec<LocalId>,
        params: &[Param],
        root: ExprId,
        ret: (Repr, Mark),
        typed: Option<Mark>,
        source: SourceId,
    ) -> Atom {
        let (function, captured) = self.reserve_lifted(captured, params.len());
        self.lower_lifted(function, name, yields, &captured, params, root, ret, source);
        self.lifted_closure(function, &captured, typed)
    }

    // `lift`の3つの段は、入れ子の持ち上げで再帰の上に残るフレームを小さくするために分ける
    // (docs/implementation/testing.mdの「深さのコーパス」)
    #[inline(never)]
    fn reserve_lifted(
        &mut self,
        captured: Vec<LocalId>,
        params: usize,
    ) -> (FnIdx, Vec<(LocalId, Repr, Mark)>) {
        let captured = self
            .ctx
            .typed_captures(self.program, &lifted_captures(self.ctx.lifted, captured));
        let function = self.program.reserve(captured.len() + params);
        (function, captured)
    }

    #[inline(never)]
    #[expect(
        clippy::too_many_arguments,
        reason = "the parts of one lifted function"
    )]
    fn lower_lifted(
        &mut self,
        function: FnIdx,
        name: String,
        yields: bool,
        captured: &[(LocalId, Repr, Mark)],
        params: &[Param],
        root: ExprId,
        ret: (Repr, Mark),
        source: SourceId,
    ) {
        let mut core = FnLowering::new(self.ctx, &mut *self.program, yields)
            .lower(&name, true, captured, params, root, ret, source);
        core.split = Some(captured.len() as u32);
        self.program.finish(function, core);
    }

    #[inline(never)]
    fn lifted_closure(
        &mut self,
        function: FnIdx,
        captured: &[(LocalId, Repr, Mark)],
        typed: Option<Mark>,
    ) -> Atom {
        let closure_mark = typed.unwrap_or_else(|| {
            captured
                .iter()
                .fold(Mark::Unr, |joined, &(_, _, mark)| joined.join(mark))
        });
        let atoms = captured
            .iter()
            .map(|&(local, _, _)| self.locals[&local])
            .collect();
        self.closure(function, atoms, closure_mark)
    }

    /// 関数と渡した引数の値。引数がなければ関数の値にし、クロージャを確保しない (docs/spec/core-ir.md)。関数の値は
    /// 型によらず `tobj` である (`types.rs` の `repr`)。`mark` はクロージャを作るときの印である。
    fn closure(&mut self, target: FnIdx, args: Vec<Atom>, mark: Mark) -> Atom {
        if args.is_empty() {
            return Atom::Fn(target);
        }
        self.bind("c", Repr::TObj, mark, Rhs::MakeClosure(target, args))
    }

    fn pat_type(&self, pat: PatId) -> TypeId {
        self.ctx
            .types
            .pats
            .get(pat)
            .copied()
            .expect("every pattern is typed")
    }

    /// 式の位置。呼ばれる側の範囲の先頭 (演算子のトークンか extern の名前) を渡す (docs/spec/core-ir.md)。
    fn loc(&self, expr: ExprId) -> Loc {
        self.ctx.loc(self.ctx.body.exprs[expr].range.start())
    }

    /// これから足す文と終端に、今のスコープで位置`offset`を持たせ、前の出どころを返す。式とパターンを変換し終えたら
    /// 前の出どころに戻す (docs/spec/core-ir.mdの「位置」)。
    pub(super) fn enter(&mut self, offset: TextSize) -> At {
        let at = At::at(self.ctx.loc(offset), self.builder.at().scope);
        self.builder.set_at(at)
    }

    /// 式の値を `exit` に渡す。`if`、`match` と、文の後に続く値は、同じ行き先のまま中へ進む。条件の `if` が入れ子でも、
    /// 内側の枝は外側の文脈に直接値を渡すので、真偽値を作らずに分かれる。
    fn tail_expr(&mut self, id: ExprId, exit: Exit) {
        let previous = self.enter(self.ctx.body.exprs[id].range.start());
        self.tail_expr_here(id, exit);
        self.builder.set_at(previous);
    }

    /// `tail_expr`の本体。出どころは式の位置にしてある。
    fn tail_expr_here(&mut self, id: ExprId, exit: Exit) {
        let body = self.ctx.body;
        match &body.exprs[id].kind {
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => self.branch(*condition, *then_branch, *else_branch, exit),
            ExprKind::Match {
                scrutinee, arms, ..
            } => self.lower_match(*scrutinee, None, arms, exit),
            ExprKind::Block { stmts, tail, .. } => match self.fused_match(stmts, *tail) {
                Some((local, init, arms)) => {
                    self.stmts(&stmts[..stmts.len() - 1]);
                    self.lower_match(init, Some(local), arms, exit);
                }
                None => {
                    self.stmts(stmts);
                    match tail {
                        Some(tail) => self.tail_expr(*tail, exit),
                        None => {
                            let unit = self.occs.atom(Atom::Unit);
                            self.deliver(exit, unit);
                        }
                    }
                }
            },
            ExprKind::Annot { expr, .. } => self.tail_expr(*expr, exit),
            _ => {
                let value = self.occurrence(id);
                self.deliver(exit, value);
            }
        }
    }

    /// `let x = S` の直後の本体が `match x` である形なら、`x`、`S` と `match` の枝。`S` を `match` の文脈で変換し、
    /// `x` は値全体を使う枝にだけ渡す (docs/spec/core-ir.md)。
    fn fused_match(
        &self,
        stmts: &[HirStmt],
        tail: Option<ExprId>,
    ) -> Option<(LocalId, ExprId, &'a [MatchArm])> {
        let body = self.ctx.body;
        let ExprKind::Match {
            scrutinee, arms, ..
        } = &body.exprs[tail?].kind
        else {
            return None;
        };
        let ExprKind::Path(Res::Local(local)) = body.exprs[*scrutinee].kind else {
            return None;
        };
        let Some(HirStmt::Let { pat, init, .. }) = stmts.last() else {
            return None;
        };
        matches!(body.pats[*pat].kind, PatKind::Bind(bound) if bound == local).then_some((
            local,
            *init,
            arms.as_slice(),
        ))
    }

    /// 値を `exit` に渡す。`return` と続きのラベルには値を作って渡し、文脈には出現のまま渡す。
    fn deliver(&mut self, exit: Exit, value: OccId) {
        match exit {
            Exit::Return => {
                let value = self.materialize(value);
                self.builder.terminate(TermKind::Return(value));
            }
            Exit::Jump(label) => {
                let value = self.materialize(value);
                self.builder.jump(label, vec![value]);
            }
            Exit::Scrutinize(ctx) => self.select(ctx, value),
        }
    }

    /// 文脈に値を渡す。値が分かれば行き先へ直接向かい、分からなければ値の分からない枝の終わりとして扱う。
    fn select(&mut self, ctx: CtxId, value: OccId) {
        match &self.contexts[ctx.0] {
            &Ctx::Bool {
                on_true,
                on_false,
                unknown,
            } => match self.occs.as_atom(value) {
                Some(Atom::Tag(TRUE)) => self.builder.jump(on_true, Vec::new()),
                Some(Atom::Tag(FALSE)) => self.builder.jump(on_false, Vec::new()),
                _ => {
                    let value = self.materialize(value);
                    self.builder.jump(unknown, vec![value]);
                }
            },
            Ctx::Match(_) => self.select_arm(ctx, value),
        }
    }

    /// `if c a b` を `match c with True -> a | False -> b` と同じに扱う (docs/spec/core-ir.md)。
    /// 条件は `Bool` の文脈で変換し、値が分からなかった位置にだけ `switch` を置く。枝は then、else の順に、そこへ
    /// 向かうブロックがあるときだけ変換する。
    fn branch(
        &mut self,
        condition: ExprId,
        then_branch: ExprId,
        else_branch: Option<ExprId>,
        exit: Exit,
    ) {
        let on_true = self.builder.new_label(Vec::new());
        let on_false = self.builder.new_label(Vec::new());
        let ty = self.ty(condition);
        let info = self.var_info("c", ty);
        let unknown = self.builder.new_label(vec![info]);
        self.contexts.push(Ctx::Bool {
            on_true,
            on_false,
            unknown,
        });
        let ctx = CtxId(self.contexts.len() - 1);
        self.tail_expr(condition, Exit::Scrutinize(ctx));
        if let Some(args) = self.builder.resolve(unknown) {
            let [scrutinee] = args[..] else {
                unreachable!("the unknown label takes the value");
            };
            self.switch_bool(scrutinee, on_true, on_false);
        }
        if self.builder.resolve(on_true).is_some() {
            self.tail_expr(then_branch, exit);
        }
        if self.builder.resolve(on_false).is_some() {
            match else_branch {
                Some(else_branch) => self.tail_expr(else_branch, exit),
                // `else` のない `if` の値は `()` である
                None => {
                    let unit = self.occs.atom(Atom::Unit);
                    self.deliver(exit, unit);
                }
            }
        }
    }

    /// 真偽値で分かれる `switch`。行き先は新しいブロックで、それぞれ枝のラベルへ向かう。枝のラベルに2本以上が
    /// 向かえば、行き先のブロックは `jump` だけを持つ辺のブロックになる (docs/spec/core-ir.md の R3)。
    fn switch_bool(&mut self, scrutinee: Atom, on_true: Label, on_false: Label) {
        let layout = self
            .program
            .data_layout(self.ctx.hir, self.ctx.store, self.ctx.hir.lang.bool);
        let (false_block, true_block) = self.builder.branch_bool(scrutinee, layout);
        for (block, label) in [(false_block, on_false), (true_block, on_true)] {
            self.builder.reopen(block);
            self.builder.jump(label, Vec::new());
        }
    }

    fn stmts(&mut self, stmts: &[HirStmt]) {
        for stmt in stmts {
            match stmt {
                HirStmt::Let { pat, init, .. } => {
                    if destructures(self.ctx.body, self.ctx.hir, *pat) {
                        self.destructure(*pat, Scrutinee::Expr(*init));
                    } else {
                        let value = self.atom(*init);
                        self.bind_pat(*pat, value);
                    }
                }
                // 本体を変換する前に持ち上げてあるので、文の位置で出すのは環境だけである
                // (docs/spec/core-ir.mdの「ローカル関数の持ち上げ」)
                HirStmt::Functions(functions) => {
                    for function in functions {
                        for local in self.ctx.body.pat_bindings(function.pat) {
                            self.make_environment(local);
                        }
                    }
                }
                // 式文の値は `Unit` なので捨ててよい
                HirStmt::Expr(expr) => {
                    self.atom(*expr);
                }
            }
        }
    }

    /// `local`が組の環境の鍵なら、環境を作る。環境は、ラムダの閉包と同じく、捕まえた値を定義から所有する。
    fn make_environment(&mut self, local: LocalId) {
        let ctx = self.ctx;
        let Some(environment) = ctx.lifted.environments.get(local) else {
            return;
        };
        let lambda = ctx.body.local_functions[local];
        let previous = self.enter(ctx.body.exprs[lambda].range.start());
        let args: Vec<Atom> = environment
            .fields
            .iter()
            .map(|field| self.locals[field])
            .collect();
        let (repr, mark) = ctx.typed_capture(self.program, local);
        if cfg!(debug_assertions) {
            // `unr`の環境は複製してよいので、`unr`でない値を入れると2重に所有する
            for (&field, &arg) in environment.fields.iter().zip(&args) {
                let Atom::Var(var) = arg else { continue };
                assert!(
                    mark.at_least(self.builder.mark(var)),
                    "internal error: in `{}`, the environment of `{}` is {} but holds `{}`, which is {}",
                    ctx.root_name,
                    ctx.body.locals[local].name,
                    mark.name(),
                    ctx.body.locals[field].name,
                    self.builder.mark(var).name(),
                );
            }
        }
        let value = self.bind(
            &ctx.body.locals[local].name,
            repr,
            mark,
            Rhs::Con {
                ctor: environment.ctor,
                args,
            },
        );
        self.locals.insert(local, value);
        self.builder.set_at(previous);
    }

    /// 環境から、この関数が使うフィールドを入口で取り出す。使う所で読むと、後の読みが環境を生かし、取り出した値の参照が
    /// 2つになるので、消費する所でその場で更新できない(docs/spec/core-ir.mdの「ローカル関数の持ち上げ」)。
    fn open_environment(&mut self) {
        let Some((key, used)) = self.environment else {
            return;
        };
        let ctx = self.ctx;
        let environment = &ctx.lifted.environments[*key];
        let Atom::Var(value) = self.locals[key] else {
            unreachable!("an environment is a variable")
        };
        // すべてを使うなら1つの`unpack`で取り出す。`unr`でない環境は、`unr`でないフィールドを残せないので、いつも
        // この形になる。組のほかの関数だけが使うフィールドは束縛しない。どの関数もすべてを束縛すると、コードが関数と
        // フィールドの数の積で育つ
        let whole = used.len() == environment.fields.len();
        let locals = if whole { &environment.fields } else { used };
        let mut fields = Vec::with_capacity(locals.len());
        for &local in locals {
            let (repr, mark) = ctx.typed_capture(self.program, local);
            let field = self
                .builder
                .var(VarInfo::new(&ctx.body.locals[local].name, repr, mark));
            self.locals.insert(local, Atom::Var(field));
            fields.push(field);
        }
        let ctor = environment.ctor;
        if whole {
            self.builder.emit(StmtKind::Unpack {
                value,
                ctor,
                fields: Fields::every(fields.clone()),
            });
            self.drop_unbound(value, &fields);
        } else {
            for (local, field) in used.iter().zip(fields) {
                self.builder.emit(StmtKind::Unpack {
                    value,
                    ctor,
                    fields: Fields::at(environment.slots[local], field),
                });
            }
        }
    }

    /// `_` と `()` で受けた値は以後使われないので、Perceus が decref する。
    fn bind_pat(&mut self, pat: PatId, value: Atom) {
        for local in self.ctx.body.pat_bindings(pat) {
            self.bind_local(local, value);
        }
    }

    /// 局所変数を値に対応させる。参照が1つでない局所変数に `con` の変数を束縛すると、その変数は `shared` に入る。
    /// `con` の変数をほかの制御の道でも使うときに、決定木が開いて引数を読むと、Perceus が引数を `dup` するためである。
    fn bind_local(&mut self, local: LocalId, value: Atom) {
        if let Atom::Var(var) = value
            && self.ctx.references.get(local).copied().unwrap_or(0) != 1
        {
            self.shared.insert(var);
        }
        self.locals.insert(local, value);
    }
}
