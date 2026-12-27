//! 型から決まる値の表現 (Repr) と Kind の印。

use eml_hir::{Program as HirProgram, TypeDefId, TypeDefKind};
use eml_types::{Lin, TypeId, TypeKind, TypeStore, TypedProgram};
use rustc_hash::{FxHashMap, FxHashSet};

use eml_lir::{LayoutId, MAX_STRUCT_DEPTH, Mark, Repr, StructShape, Structs, data_repr};

use super::instances::constructor_fields;

/// 構造体にする型の、開いた後の葉の語の数の上限
/// (docs/spec/core-ir.md の「構造体にする型」)。
pub(super) const MAX_STRUCT_WORDS: usize = 6;

/// 型を持たない組のRepr。開いた後の葉の語の数と形の深さが上限に収まれば構造体に、収まらなければ`obj`にする
/// (docs/spec/core-ir.md の「構造体にする型」)。translate の `var` の組と、
/// optimize の状態を渡す形の複製が返す組が使う。
pub(crate) fn tuple_struct(
    structs: &mut Structs,
    layout: LayoutId,
    fields: Vec<(Repr, Mark)>,
) -> Repr {
    let words: usize = fields
        .iter()
        .map(|&(repr, _)| match repr {
            Repr::Struct(id) => structs.words(id),
            Repr::Unit => 0,
            _ => 1,
        })
        .sum();
    let depth = 1 + fields
        .iter()
        .map(|&(repr, _)| match repr {
            Repr::Struct(id) => structs.depth(id),
            _ => 0,
        })
        .max()
        .unwrap_or(0);
    if (1..=MAX_STRUCT_WORDS).contains(&words) && depth <= MAX_STRUCT_DEPTH {
        Repr::Struct(structs.intern(StructShape { layout, fields }))
    } else {
        Repr::Obj
    }
}

/// 箱の位置の Repr (docs/spec/core-ir.md の「型の Repr」)。構造体にする型も、箱に入れた形の `obj` として読む。
/// 構造体が現れない所 (extern の行、操作の表) はこの Repr を使う
/// (docs/spec/core-ir.md の「型の Repr」)。変数の Repr は、構造体を
/// 決める `ProgramBuilder::repr` が決める。関数の値と型変数の値は、即値 (捕まえた変数のない関数、引数のない
/// コンストラクタ) にもヒープの物体にもなるので `tobj` にする。
pub fn boxed_repr(types: &TypeStore, ty: TypeId, hir: &HirProgram) -> Repr {
    match types.kind(ty) {
        // row は値を持たないので、表し方は型構成子だけで決まる
        TypeKind::Con {
            id,
            args: _,
            rows: _,
        } => type_def_repr(*id, hir),
        TypeKind::Fn { .. }
        | TypeKind::Rigid(_)
        | TypeKind::OpVar(_, _)
        | TypeKind::Flexible(_) => Repr::TObj,
        // 要素のないタプルは `Unit` で、値は `()` である。要素のあるタプルはヒープの物体にする
        TypeKind::Tuple(elements) if elements.is_empty() => Repr::Unit,
        TypeKind::Tuple(_) => Repr::Obj,
        TypeKind::Error => Repr::Unit,
    }
}

/// 型構成子 `id` の値の Repr。型引数によらない。
pub(super) fn type_def_repr(id: TypeDefId, hir: &HirProgram) -> Repr {
    match &hir[id].kind {
        TypeDefKind::Extern(row) => {
            row.expect(
                "an extern type outside the standard library is E1033, and Core IR receives only programs without errors",
            )
            .row()
            .repr
        }
        TypeDefKind::Data { constructors } => {
            data_repr(constructors.iter().map(|&ctor| hir[ctor].fields.len()))
        }
        TypeDefKind::CHandle { .. } => Repr::Obj,
    }
}

/// 型の線形性が決める印。決まらない型 (`Poly`) は、呼び出し側が決めるので `poly` にする。`TypeStore` は `Var` に
/// 依存する型の値を `Poly` として持つので、2つの読み方のどちらも `Var` を返さない (docs/spec/types.md の
/// 「型の線形性」)。
pub(super) fn mark_of(lin: Lin) -> Mark {
    match lin {
        Lin::Unr => Mark::Unr,
        Lin::Lin => Mark::Lin,
        Lin::Poly => Mark::Poly,
        Lin::Var(_) => unreachable!("the store gives a Kind variable's type the value `Poly`"),
    }
}

/// 関数型の先頭の `count` 個の引数の型と、残りの型。
pub(super) fn split_arrows(types: &TypeStore, ty: TypeId, count: usize) -> (Vec<TypeId>, TypeId) {
    let mut params = Vec::new();
    let mut ty = ty;
    for _ in 0..count {
        let TypeKind::Fn { param, ret, .. } = types.kind(ty) else {
            unreachable!("the type checker matched parameters with arrows");
        };
        params.push(*param);
        ty = *ret;
    }
    (params, ty)
}

/// 関数型の先頭の`count`個の矢印を飛ばした残りの型。引数の列を区切りごとに渡す所は、前の区切りの残りから飛ばすので、
/// 矢印を合わせて1回ずつしか歩かない。
pub(super) fn skip_arrows(types: &TypeStore, ty: TypeId, count: usize) -> TypeId {
    (0..count).fold(ty, |ty, _| {
        let TypeKind::Fn { ret, .. } = types.kind(ty) else {
            unreachable!("the type checker matched parameters with arrows");
        };
        *ret
    })
}

/// 構造体にしうる値の形。タプルか、コンストラクタが1つでフィールドを持ち、再帰の組に入らない `data` である。
#[derive(Clone, Copy)]
pub(super) enum Composite {
    Tuple(usize),
    Data(TypeDefId),
}

/// 型を構造体にするかの判定 (docs/spec/core-ir.md の「構造体にする型」)。
/// 変換は型の表を読むだけなので、`data` の型のフィールドの型と、構造体にする型の葉の語の数は、変換の前に求めておく。
pub(super) struct StructTypes {
    /// 再帰の組に入る型の宣言 (`program.rs` の `recursive_types`)。
    recursive: FxHashSet<TypeDefId>,
    /// 構造体にしうる `data` の型ごとの、具体化したフィールドの型。
    fields: FxHashMap<TypeId, Vec<TypeId>>,
    /// 構造体にする型ごとの、開いた後の葉の語の数と形の深さ。
    sizes: FxHashMap<TypeId, Size>,
    /// 入れ子のどこかに `_` の葉を持つので、構造体にしない型。
    uniform: FxHashSet<TypeId>,
}

impl StructTypes {
    /// 表のどの型からも引けるよう、構造体にしうる `data` の型をすべて調べる。代入で足した型も、フィールドの型として
    /// 引かれうるので、足した型がなくなるまで調べる。再帰の組に入らない宣言のフィールドは、組の外の宣言の型だけを
    /// 含むので、足す型はいつか尽きる。語の数は型ごとに1回だけ求める。部分を共有する型 (`((a, a), (a, a))`) を
    /// たどり直すと、手間が型の深さの指数になるためである。
    pub(super) fn new(
        hir: &HirProgram,
        typed: &TypedProgram,
        store: &mut TypeStore,
        recursive: FxHashSet<TypeDefId>,
    ) -> StructTypes {
        let mut fields = FxHashMap::default();
        let mut seen = 0;
        loop {
            let fresh: Vec<TypeId> = store.ids().skip(seen).collect();
            if fresh.is_empty() {
                break;
            }
            seen += fresh.len();
            for ty in fresh {
                let TypeKind::Con { id, args, .. } = store.kind(ty) else {
                    continue;
                };
                if !composite_data(hir, &recursive, *id) {
                    continue;
                }
                let (id, args) = (*id, args.clone());
                let [only] =
                    <[Vec<TypeId>; 1]>::try_from(constructor_fields(hir, typed, store, id, &args))
                        .expect("a composite data type has one constructor");
                fields.insert(ty, only);
            }
        }
        let mut types = StructTypes {
            recursive,
            fields,
            sizes: FxHashMap::default(),
            uniform: FxHashSet::default(),
        };
        let mut memo = FxHashMap::default();
        for ty in store.ids() {
            match types.count(hir, store, ty, &mut memo) {
                Leaves::Struct(size) => {
                    types.sizes.insert(ty, size);
                }
                Leaves::Uniform => {
                    types.uniform.insert(ty);
                }
                Leaves::Boxed => {}
            }
        }
        types
    }

    /// `ty`の葉の判定。`memo`は求め終えた型の答えである。型の入れ子は宣言の鎖の長さまで深くなるので、再帰せず、
    /// フィールドの型を先に求める後順を明示のスタックでたどる。再帰の組に入る宣言は構造体にしないので、輪はない。
    fn count(
        &self,
        hir: &HirProgram,
        types: &TypeStore,
        ty: TypeId,
        memo: &mut FxHashMap<TypeId, Leaves>,
    ) -> Leaves {
        // 2つ目の値は、フィールドの型をすでに積んだかである
        let mut work = vec![(ty, false)];
        while let Some((current, expanded)) = work.pop() {
            if memo.contains_key(&current) {
                continue;
            }
            let Some((_, fields)) = self.composite(hir, types, current) else {
                memo.insert(current, Leaves::Boxed);
                continue;
            };
            if !expanded {
                work.push((current, true));
                work.extend(
                    fields
                        .iter()
                        .filter(|&field| !memo.contains_key(field))
                        .map(|&field| (field, false)),
                );
                continue;
            }
            let leaves = leaf_words(hir, types, fields, |field| memo[&field]);
            memo.insert(current, leaves);
        }
        memo[&ty]
    }

    /// instanceの代入をかけた型の印(docs/spec/core-ir.mdの「translate が決める印」)。宣言に対して相対的な型は
    /// 現れないので、`TypeStore::linearity`で読む。
    pub(super) fn mark(&self, hir: &HirProgram, types: &TypeStore, ty: TypeId) -> Mark {
        self.mark_by(hir, types, ty, |ty| types.linearity(ty))
    }

    /// 宣言の型を代入せずに読む所(操作の表)の印。`Rigid`と`Var`に依存する型は`poly`になる。保守的なので、
    /// `(a, FileIn)`も`lin`でなく`poly`になる。
    pub(super) fn declared_mark(&self, hir: &HirProgram, types: &TypeStore, ty: TypeId) -> Mark {
        self.mark_by(hir, types, ty, |ty| types.linearity_or_poly(ty))
    }

    /// 型の印を決めるただ1つの所。資源を持たない値は、型のKindによらず`unr`である。後始末でRCの対象にならない値
    /// (`eml_lir::Structs::rc_target`が偽)がそれに当たり、スカラーと、印が`unr`でないRCの葉を持たない構造体である。
    /// 印は参照のRCと`lin`のビットを守るためのもので、こうした値とその箱は資源を持たない。1回だけ使うことは型検査が
    /// 守る。構造体は葉に開かれ、葉の消費は構造体を取り出した持ち主を手放さない。そのため`lin`の印を付けると、
    /// translateの落とす規則が持ち主を手放さず、Perceusの`decref`をV1が拒む(docs/spec/core-ir.mdの
    /// 「translate が決める印」)。
    /// 葉の印は形の葉と同じく、それを含むフィールドの印との小さいほうである(docs/spec/lir.mdの「構造体の形」)。
    /// そこで、その読みで型の線形性が`Unr`のフィールドは、下を数えずに飛ばす。そのフィールドの印は、資源を持つか
    /// によらず`unr`になるためである。この関数が決める印から作る形の`rc_target`と、ここで数えたものは
    /// 一致する。歩きは構造体にする型の中だけを進み、再帰せずに明示の作業の列でたどる。
    fn mark_by(
        &self,
        hir: &HirProgram,
        types: &TypeStore,
        ty: TypeId,
        lin: impl Fn(TypeId) -> Lin,
    ) -> Mark {
        let mut work = vec![ty];
        let mut counted = false;
        while let Some(current) = work.pop() {
            match self.split(hir, types, current) {
                Some((_, fields)) => work.extend(
                    fields
                        .iter()
                        .copied()
                        .filter(|&field| mark_of(lin(field)) != Mark::Unr),
                ),
                None if boxed_repr(types, current, hir).is_rc() => {
                    counted = true;
                    break;
                }
                None => {}
            }
        }
        if counted { mark_of(lin(ty)) } else { Mark::Unr }
    }

    /// 構造体にしうる `data` の型の宣言か。
    pub(super) fn composite_data(&self, hir: &HirProgram, id: TypeDefId) -> bool {
        composite_data(hir, &self.recursive, id)
    }

    /// `ty` を構造体にするなら、値の形とフィールドの型。
    pub(super) fn split<'a>(
        &'a self,
        hir: &HirProgram,
        types: &'a TypeStore,
        ty: TypeId,
    ) -> Option<(Composite, &'a [TypeId])> {
        if !self.sizes.contains_key(&ty) {
            return None;
        }
        self.composite(hir, types, ty)
    }

    fn composite<'a>(
        &'a self,
        hir: &HirProgram,
        types: &'a TypeStore,
        ty: TypeId,
    ) -> Option<(Composite, &'a [TypeId])> {
        match types.kind(ty) {
            TypeKind::Tuple(elements) if !elements.is_empty() => {
                Some((Composite::Tuple(elements.len()), elements))
            }
            TypeKind::Con { id, .. } if self.composite_data(hir, *id) => {
                let fields = self
                    .fields
                    .get(&ty)
                    .expect("every composite data type in the store has its fields");
                Some((Composite::Data(*id), fields))
            }
            _ => None,
        }
    }

    /// フィールドの型が `fields` の値を構造体にするなら、開いた後の葉の語の数。
    pub(super) fn words(
        &self,
        hir: &HirProgram,
        types: &TypeStore,
        fields: &[TypeId],
    ) -> Option<usize> {
        let leaves = leaf_words(hir, types, fields, |field| {
            if let Some(&size) = self.sizes.get(&field) {
                Leaves::Struct(size)
            } else if self.uniform.contains(&field) {
                Leaves::Uniform
            } else {
                Leaves::Boxed
            }
        });
        match leaves {
            Leaves::Struct(size) => Some(size.words),
            Leaves::Boxed | Leaves::Uniform => None,
        }
    }

    /// 配置のフィールドの Repr。配置はスキームから決まるので、型変数のフィールドと同じく、構造体の型のフィールドも
    /// 一様な位置の `tobj` にする (docs/spec/core-ir.md の「translate の配置」)。
    pub(super) fn layout_field_repr(
        &self,
        hir: &HirProgram,
        types: &TypeStore,
        ty: TypeId,
    ) -> Repr {
        if self.sizes.contains_key(&ty) {
            Repr::TObj
        } else {
            boxed_repr(types, ty, hir)
        }
    }
}

/// 型の葉の判定。構造体にする型は開いた後の葉の語の数と形の深さを持つ。構造体にしない型は、`_`の葉を持つためか
/// (`Uniform`)、それ以外の理由か (`Boxed`) を分ける。`_` の葉を持つ型を入れ子に持つ型も構造体にしないためである。
#[derive(Clone, Copy)]
enum Leaves {
    Struct(Size),
    Boxed,
    Uniform,
}

/// 構造体にする型の、開いた後の葉の語の数と形の深さ(`eml_lir::Structs::depth`)。
#[derive(Clone, Copy)]
struct Size {
    words: usize,
    depth: usize,
}

/// フィールドの型が `fields` の値の葉の判定。`nested` は、フィールドの型の判定を答える。`unit` の葉は 0 語で、`unit`
/// でない葉が1つ以上要る。一様な位置の型変数 (`_`) の葉を、入れ子のどこかに持てば構造体にしない。呼ぶ側の
/// `(Int, (Float, Int))` と呼ばれる側の `(Int, (_, Int))` で形が違い、形どうしの変換が要るためである。節の型変数
/// (`OpVar`) も、代入では `_` になるので同じに扱う。スキームの型変数 (`Rigid`) は `tobj` の葉である。大きさや `unit`
/// の葉、深さだけのために構造体にしないフィールドの型は、箱の1語の葉になり、深さはその上で1から数え直す。
fn leaf_words(
    hir: &HirProgram,
    types: &TypeStore,
    fields: &[TypeId],
    mut nested: impl FnMut(TypeId) -> Leaves,
) -> Leaves {
    let mut words = 0;
    let mut depth = 1;
    for &field in fields {
        if matches!(
            types.kind(field),
            TypeKind::Flexible(_) | TypeKind::OpVar(_, _)
        ) {
            return Leaves::Uniform;
        }
        words += match nested(field) {
            Leaves::Struct(size) => {
                depth = depth.max(1 + size.depth);
                size.words
            }
            Leaves::Boxed => usize::from(boxed_repr(types, field, hir) != Repr::Unit),
            Leaves::Uniform => return Leaves::Uniform,
        };
    }
    if (1..=MAX_STRUCT_WORDS).contains(&words) && depth <= MAX_STRUCT_DEPTH {
        Leaves::Struct(Size { words, depth })
    } else {
        Leaves::Boxed
    }
}

fn composite_data(hir: &HirProgram, recursive: &FxHashSet<TypeDefId>, id: TypeDefId) -> bool {
    matches!(
        &hir[id].kind,
        TypeDefKind::Data { constructors }
            if constructors.len() == 1 && !hir[constructors[0]].fields.is_empty()
    ) && !recursive.contains(&id)
}
