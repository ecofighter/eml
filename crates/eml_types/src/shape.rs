//! シグネチャの閉じた型の形(docs/spec/types.mdの「推論」)。閉じた形は推論の表を指さず、変数をすべてスキームの
//! 中の番号で持つ。シグネチャが必須なので、宣言の型の形はシグネチャだけで決まり、本体の検査は呼び出し先の形だけを
//! 見ればよい。書いた型を表に下ろす処理は`written`にある。

use eml_hir::{
    Constructor, Generics, Operation, RowVarId, Signature, TypeDef, TypeDefId, TypeVarId,
};
use la_arena::ArenaMap;
use rustc_hash::FxHashMap;

use crate::context::Context;
use crate::effects::EffectRow;
use crate::kind::KindVar;
use crate::kind::eval::SchemeFacts;
use crate::kind::problem::OwnVars;
use crate::store::{Lin, RowTail, RowType, TypeId, TypeKind, TypeStore};
use crate::table::{ArrowLin, RigidVar, Row, RowVar, Table, Tail, Token, Ty, TyShape};
use crate::ty::Linearity;
use crate::walk::{PostOrder, Step, any_preorder};
use crate::written::{self, Arrows};

mod fields;

pub(crate) use fields::{FieldNodes, FieldTable, Fields};

/// 関数ごとの、シグネチャの型変数と row 変数。本体の注釈も同じ変数を指す (docs/spec/types.md の「推論」)。
pub(crate) struct Rigids {
    tys: ArenaMap<TypeVarId, Ty>,
    rows: ArenaMap<RowVarId, RowVar>,
    vars: Vec<RigidVar>,
    /// 1つのコンストラクタが隠した領域の型と、その最初の番号。`vars`では型引数の後に並ぶ。
    hidden: (u32, Vec<Ty>),
}

impl Rigids {
    pub fn new(table: &mut Table, generics: &Generics) -> Rigids {
        let mut rigids = Rigids {
            tys: ArenaMap::default(),
            rows: ArenaMap::default(),
            vars: Vec::new(),
            hidden: (0, Vec::new()),
        };
        for (id, var) in generics.type_vars().iter() {
            let (ty, rigid) = table.fresh_rigid(&var.name);
            rigids.tys.insert(id, ty);
            rigids.vars.push(rigid);
        }
        for (id, var) in generics.row_vars().iter() {
            rigids.rows.insert(id, table.fresh_rigid_row(&var.name));
        }
        rigids
    }

    /// rigid な型変数の型。
    pub fn ty(&self, var: TypeVarId) -> Ty {
        self.tys[var]
    }

    /// 隠した領域の型。`index`は`TypeDef::hidden`の番号である。
    pub fn hidden(&self, index: u32) -> Ty {
        self.hidden.1[(index - self.hidden.0) as usize]
    }

    /// rigidなrow変数の、表のrow変数。
    pub fn row(&self, var: RowVarId) -> RowVar {
        self.rows[var]
    }

    /// rigid な型変数。`Generics` の並びの順である。
    pub fn vars(&self) -> &[RigidVar] {
        &self.vars
    }

    /// rigid な row 変数。`Generics` の並びの順である。
    pub fn row_vars(&self) -> Vec<RowVar> {
        self.rows.values().copied().collect()
    }

    /// 操作の `Generics` の先頭に写した、エフェクトの型引数の型。
    pub fn effect_args(&self, operation: &Operation) -> Vec<Ty> {
        operation
            .signature
            .generics
            .type_vars()
            .iter()
            .take(operation.effect_params)
            .map(|(id, _)| self.tys[id])
            .collect()
    }
}

/// 宣言の閉じた型の形。節点は`nodes`に並ぶIDの形で、子のIDはいつも親より小さい。節点は最初に現れた所の深さ優先の
/// 後順に並び、どの節点も`root`から届く。そのため、子から先に組み立てる歩きは配列を前から読むだけで済み、
/// 形の深さはスタックの深さにならない(docs/implementation/architecture.mdの「各段階の規律」)。共有された部分は
/// 1つの節点になる。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Shape {
    nodes: Vec<ShapeNode>,
    root: ShapeId,
    /// rigid な型変数。`Generics` の並びの順に、名前と Kind 変数 `μ` の番号を持つ。
    /// コンストラクタの形では、隠した領域がその後に並ぶ。
    pub rigids: Vec<(String, KindVar)>,
    /// `rigids`の終わりに並ぶ、隠した領域の数 (docs/spec/types.mdの「隠した領域」)。
    pub hidden: usize,
    /// 領域の型変数の、`rigids`の番号。具体化した変数を、決まらなければ空の領域に決めるのに使う。
    regions: Vec<usize>,
    /// rigid な row 変数。`Generics` の並びの順に、名前と Kind 変数 `σ` の番号を持つ。
    pub rows: Vec<(String, KindVar)>,
    /// 線形性の Kind 変数 (`μ` と矢印の `m`) の数。
    pub lin_vars: usize,
    /// 多重度の Kind 変数 (`σ`) の数。
    pub mult_vars: usize,
}

/// `Shape::nodes`の番号。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ShapeId(u32);

impl ShapeId {
    fn index(self) -> usize {
        self.0 as usize
    }
}

/// 閉じた形の節点。推論用の変数は、シグネチャから作る型に現れないので持たない。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ShapeNode {
    /// 型の型引数と row の型引数を、それぞれの種類の中の順で分けて持つ。
    Con(TypeDefId, Vec<ShapeId>, Vec<ShapeRow>),
    Tuple(Vec<ShapeId>),
    Fn {
        param: ShapeId,
        lin: ShapeLin,
        row: ShapeRow,
        ret: ShapeId,
    },
    /// `Shape::rigids` の番号。
    Rigid(usize),
    /// 空の領域。REPLの入力の型にだけ現れる。
    EmptyRegion,
    Error,
}

impl ShapeNode {
    /// 直接の子を、表の`TyShape`と同じ順(引数、rowのラベルの型引数、戻り値。型構成子では型の型引数の後にrowの
    /// 型引数)に`f`へ渡す。`..`を使わずにすべての欄を名前で受ける。
    fn for_each_child(&self, mut f: impl FnMut(ShapeId)) {
        match self {
            ShapeNode::Con(_, args, rows) => {
                args.iter().copied().for_each(&mut f);
                rows.iter()
                    .for_each(|row| row.args().iter().copied().for_each(&mut f));
            }
            ShapeNode::Tuple(elements) => elements.iter().copied().for_each(f),
            ShapeNode::Fn {
                param,
                lin: _,
                row,
                ret,
            } => {
                f(*param);
                row.args().iter().copied().for_each(&mut f);
                f(*ret);
            }
            ShapeNode::Rigid(_) | ShapeNode::EmptyRegion | ShapeNode::Error => {}
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShapeLin {
    Known(Linearity),
    Var(KindVar),
}

pub(crate) type ShapeRow = EffectRow<ShapeId, ShapeTail>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShapeTail {
    Closed,
    /// `Shape::rows` の番号。
    Rigid(usize),
    Error,
}

/// 多相な具体化の結果。Kind 変数は `Shape` の番号の順に並ぶ。
pub(crate) struct Instantiated {
    pub ty: Ty,
    /// rigid な型変数を置き換えた新しい変数。`Shape::rigids` の順に並ぶ。隠した領域は入らない。
    pub args: Vec<Ty>,
    /// 隠した領域を置き換えた型。`build`に渡した列の終わりである。
    pub hidden: Vec<Ty>,
    /// rigid な row 変数を置き換えた新しい row 変数。`Shape::rows` の順に並ぶ。
    pub rows: Vec<RowVar>,
    pub lin: Vec<KindVar>,
    pub mult: Vec<KindVar>,
}

/// 自分の本体のための rigid な具体化の結果。
pub(crate) struct Own {
    pub ty: Ty,
    pub rigids: Rigids,
    pub vars: OwnVars,
}

/// 段0: 関数、メソッド、組み込みのシグネチャの形。使い捨ての表に下ろしてから閉じる。下ろす処理を本体の注釈と共有する
/// ため。矢印の線形性は `arrows` に従う。
pub(crate) fn signature_shape(context: &Context, signature: &Signature, arrows: Arrows) -> Shape {
    let mut table = Table::new(context);
    let rigids = Rigids::new(&mut table, &signature.generics);
    let ty = written::lower(&mut table, &signature.types, &rigids, signature.ty, arrows);
    close(&table, ty, &rigids)
}

pub(crate) fn operation_shape(context: &Context, operation: &Operation) -> Shape {
    let mut table = Table::new(context);
    let rigids = Rigids::new(&mut table, &operation.signature.generics);
    let ty = written::lower_operation(&mut table, operation, &rigids);
    close(&table, ty, &rigids)
}

pub(crate) fn constructor_shape(
    context: &Context,
    def: &TypeDef,
    constructor: &Constructor,
) -> Shape {
    let mut table = Table::new(context);
    let mut rigids = Rigids::new(&mut table, &def.generics);
    rigids.hidden.0 = constructor.hidden.start;
    for index in constructor.hidden.clone() {
        let (ty, rigid) = table.fresh_rigid(&def.hidden[index as usize].name);
        rigids.hidden.1.push(ty);
        rigids.vars.push(rigid);
    }
    let ty = written::lower_constructor(&mut table, def, constructor, &rigids);
    close(&table, ty, &rigids)
}

/// 書き出した閉じた型を、型変数もKind変数も持たない閉じた形にする。REPLの入力の関数と`let`の束縛は、推論で
/// 決めた型を宣言の型にするので、後の入力の本体はこの形を参照する(docs/spec/types.mdの「REPL の入力」)。
/// 入力の型はKindを解いた後の定数の矢印と閉じたrowだけを持つ。型の表で共有された部分は、形でも1つの節点のまま
/// 共有する。
pub(crate) fn closed_shape(types: &TypeStore, root: TypeId) -> Shape {
    let mut nodes = Vec::new();
    let mut done: FxHashMap<TypeId, ShapeId> = FxHashMap::default();
    let mut walk = PostOrder::new(root);
    let mut children = Vec::new();
    while let Some(step) = walk.next() {
        match step {
            Step::Enter(ty) => {
                if done.contains_key(&ty) {
                    continue;
                }
                let leaf = match types.kind(ty) {
                    TypeKind::Con { args, rows, .. } => {
                        children.extend(args.iter().copied());
                        children.extend(rows.iter().flat_map(|row| row.args().iter().copied()));
                        None
                    }
                    TypeKind::Tuple(elements) => {
                        children.extend(elements.iter().copied());
                        None
                    }
                    TypeKind::Fn {
                        param, row, ret, ..
                    } => {
                        children.push(*param);
                        children.extend(row.args().iter().copied());
                        children.push(*ret);
                        None
                    }
                    // 決まらない型変数は、誤り(`let`)か`Unit`(式)にしてある。誤りの跡は`Error`として扱う
                    TypeKind::Flexible(_) | TypeKind::Error => Some(ShapeNode::Error),
                    TypeKind::EmptyRegion => Some(ShapeNode::EmptyRegion),
                    TypeKind::Rigid(_) | TypeKind::OpVar(_, _) => {
                        unreachable!(
                            "an input's type has no type variables of a signature or a clause"
                        )
                    }
                };
                match leaf {
                    Some(node) => {
                        done.insert(ty, push_node(&mut nodes, node));
                    }
                    None => walk.expand(ty, children.drain(..)),
                }
            }
            Step::Leave(ty) => {
                let closed = |child: &TypeId| done[child];
                let node = match types.kind(ty) {
                    TypeKind::Con { id, args, rows } => ShapeNode::Con(
                        *id,
                        args.iter().map(closed).collect(),
                        rows.iter().map(|row| closed_row(row, closed)).collect(),
                    ),
                    TypeKind::Tuple(elements) => {
                        ShapeNode::Tuple(elements.iter().map(closed).collect())
                    }
                    TypeKind::Fn {
                        param,
                        lin,
                        row,
                        ret,
                    } => ShapeNode::Fn {
                        param: closed(param),
                        lin: ShapeLin::Known(match lin {
                            Lin::Unr => Linearity::Unr,
                            Lin::Lin => Linearity::Lin,
                            Lin::Poly | Lin::Var(_) => {
                                unreachable!("an input's type has no Kind variables after solving")
                            }
                        }),
                        row: closed_row(row, closed),
                        ret: closed(ret),
                    },
                    TypeKind::Flexible(_)
                    | TypeKind::EmptyRegion
                    | TypeKind::Error
                    | TypeKind::Rigid(_)
                    | TypeKind::OpVar(_, _) => unreachable!("a leaf is closed on entry"),
                };
                let id = push_node(&mut nodes, node);
                done.insert(ty, id);
            }
        }
    }
    let root = done[&root];
    Shape {
        nodes,
        root,
        rigids: Vec::new(),
        hidden: 0,
        regions: Vec::new(),
        rows: Vec::new(),
        lin_vars: 0,
        mult_vars: 0,
    }
}

fn closed_row(row: &RowType, closed: impl Fn(&TypeId) -> ShapeId) -> ShapeRow {
    let tail = match row.tail {
        None => ShapeTail::Closed,
        Some(RowTail::Error) => ShapeTail::Error,
        Some(RowTail::Flexible | RowTail::Rigid(_)) => {
            unreachable!("an input closes its unsolved rows and has no row variables")
        }
    };
    row.map(closed, tail)
}

/// 節点を足し、その番号を返す。子を先に足すので、子の番号はいつも親より小さい。
fn push_node(nodes: &mut Vec<ShapeNode>, node: ShapeNode) -> ShapeId {
    nodes.push(node);
    ShapeId(nodes.len() as u32 - 1)
}

/// 表に下ろした型を閉じた形にする。Kind 変数の番号は、`Table::kind_vars` と同じ順 (外側から、矢印の `m`、row の `σ`、
/// 引数、ラベルの型引数、戻り値の順。型構成子では row の型引数の `σ`、型の型引数、row の型引数のラベルの型引数の順) に
/// たどって、最初に現れた順に振る。型に現れない rigid 変数の Kind 変数は、その後に振る。
fn close(table: &Table<'_>, ty: Ty, rigids: &Rigids) -> Shape {
    // 閉じる歩きは閉路を覚え書きで止めないので、閉路がありうる表(延ばした束ねが残る表)では使わない
    debug_assert!(
        table.window_is_empty(),
        "a shape is closed over a table with deferred binds"
    );
    let mut closer = Closer {
        table,
        rigid_index: rigids
            .vars()
            .iter()
            .enumerate()
            .map(|(index, &rigid)| (rigid, index))
            .collect(),
        row_index: rigids
            .row_vars()
            .into_iter()
            .enumerate()
            .map(|(index, row)| (row, index))
            .collect(),
        lin: FxHashMap::default(),
        mult: FxHashMap::default(),
        nodes: Vec::new(),
        done: FxHashMap::default(),
    };
    let root = closer.close(ty);
    let rigid_list: Vec<_> = rigids
        .vars()
        .iter()
        .map(|&rigid| {
            let mu = closer.lin_var(table.rigid_linearity(rigid));
            (table.rigid_name(rigid).to_string(), mu)
        })
        .collect();
    let row_list = rigids
        .row_vars()
        .into_iter()
        .map(|row| {
            let sigma = closer.mult_var(table.row_multiplicity_var(row));
            (table.row_name(row).to_string(), sigma)
        })
        .collect();
    Shape {
        regions: regions(table.context, &closer.nodes, rigid_list.len()),
        nodes: closer.nodes,
        root,
        rigids: rigid_list,
        hidden: rigids.hidden.1.len(),
        rows: row_list,
        lin_vars: closer.lin.len(),
        mult_vars: closer.mult.len(),
    }
}

/// `rigids`個のrigidな型変数のうち、領域の位置に現れるものの番号。
fn regions(context: &Context, nodes: &[ShapeNode], rigids: usize) -> Vec<usize> {
    let mut found = Vec::new();
    if rigids == 0 {
        return found;
    }
    let mut collect = |regions: &[bool], args: &[ShapeId]| {
        for (&region, arg) in regions.iter().zip(args) {
            if let ShapeNode::Rigid(index) = nodes[arg.index()]
                && region
                && !found.contains(&index)
            {
                found.push(index);
            }
        }
    };
    for node in nodes {
        let rows = match node {
            ShapeNode::Con(id, args, rows) => {
                collect(&context.type_regions[*id], args);
                &rows[..]
            }
            ShapeNode::Fn { row, .. } => std::slice::from_ref(row),
            _ => continue,
        };
        for (effect, args) in rows.iter().flat_map(EffectRow::parametric) {
            collect(&context.effect_regions[effect], args);
        }
    }
    found
}

struct Closer<'t, 'c> {
    table: &'t Table<'c>,
    /// 表の rigid 変数と rigid な row 変数から、`Shape` の番号への対応。
    rigid_index: FxHashMap<RigidVar, usize>,
    row_index: FxHashMap<RowVar, usize>,
    /// 表の Kind 変数から `Shape` の番号への対応。
    lin: FxHashMap<KindVar, KindVar>,
    mult: FxHashMap<KindVar, KindVar>,
    nodes: Vec<ShapeNode>,
    /// 閉じた節点の代表から、その節点の番号への対応。
    done: FxHashMap<Ty, ShapeId>,
}

/// 閉じる歩きが節点の`Enter`から`Leave`まで持つもの。`Enter`で、子より先に矢印の`m`とrowの`σ`に番号を振る。
struct Pending {
    lin: Option<ShapeLin>,
    rows: Vec<Row>,
    tails: Vec<ShapeTail>,
}

impl Closer<'_, '_> {
    fn lin_var(&mut self, var: KindVar) -> KindVar {
        let next = KindVar::from_index(self.lin.len());
        *self.lin.entry(var).or_insert(next)
    }

    fn mult_var(&mut self, var: KindVar) -> KindVar {
        let next = KindVar::from_index(self.mult.len());
        *self.mult.entry(var).or_insert(next)
    }

    /// `root`を閉じる。覚え書きに当たった節点は、前に閉じたときにその下のKind変数にすべて番号を振ってあるので、
    /// 訪ね直さなくても番号は変わらない。
    fn close(&mut self, root: Ty) -> ShapeId {
        let table = self.table;
        let mut walk = PostOrder::new(table.resolve(root));
        let mut pending: Vec<Pending> = Vec::new();
        let mut children = Vec::new();
        while let Some(step) = walk.next() {
            match step {
                Step::Enter(ty) => {
                    if self.done.contains_key(&ty) {
                        continue;
                    }
                    let entered = match table.shape(ty) {
                        TyShape::Con(_, args, rows) => {
                            let rows: Vec<Row> =
                                rows.iter().map(|row| table.resolve_row(row)).collect();
                            let tails = rows.iter().map(|row| self.tail(row.tail)).collect();
                            children.extend(args.iter().copied());
                            children.extend(rows.iter().flat_map(|row| row.args().iter().copied()));
                            Pending {
                                lin: None,
                                rows,
                                tails,
                            }
                        }
                        TyShape::Tuple(elements) => {
                            children.extend(elements.iter().copied());
                            Pending {
                                lin: None,
                                rows: Vec::new(),
                                tails: Vec::new(),
                            }
                        }
                        &TyShape::Fn {
                            param,
                            lin,
                            ref row,
                            ret,
                        } => {
                            let lin = match lin {
                                ArrowLin::Known(l) => ShapeLin::Known(l),
                                ArrowLin::Var(v) => ShapeLin::Var(self.lin_var(v)),
                            };
                            let row = table.resolve_row(row);
                            let tail = self.tail(row.tail);
                            children.push(param);
                            children.extend(row.args().iter().copied());
                            children.push(ret);
                            Pending {
                                lin: Some(lin),
                                rows: vec![row],
                                tails: vec![tail],
                            }
                        }
                        &TyShape::Rigid(rigid) => {
                            self.lin_var(table.rigid_linearity(rigid));
                            let node = ShapeNode::Rigid(self.rigid_index[&rigid]);
                            let id = push_node(&mut self.nodes, node);
                            self.done.insert(ty, id);
                            continue;
                        }
                        TyShape::Error => {
                            let id = push_node(&mut self.nodes, ShapeNode::Error);
                            self.done.insert(ty, id);
                            continue;
                        }
                        TyShape::Var(_) => unreachable!("a signature has no inference variables"),
                    };
                    pending.push(entered);
                    walk.expand(ty, children.drain(..).map(|child| table.resolve(child)));
                }
                Step::Leave(ty) => {
                    let Pending { lin, rows, tails } =
                        pending.pop().expect("an entered node is pending");
                    let closed = |child: &Ty| self.done[&table.resolve(*child)];
                    let row = |row: &Row, tail: ShapeTail| row.map(closed, tail);
                    let node = match table.shape(ty) {
                        TyShape::Con(id, args, _) => ShapeNode::Con(
                            *id,
                            args.iter().map(closed).collect(),
                            rows.iter()
                                .zip(tails)
                                .map(|(r, tail)| row(r, tail))
                                .collect(),
                        ),
                        TyShape::Tuple(elements) => {
                            ShapeNode::Tuple(elements.iter().map(closed).collect())
                        }
                        TyShape::Fn { param, ret, .. } => ShapeNode::Fn {
                            param: closed(param),
                            lin: lin.expect("an arrow has its linearity"),
                            row: row(&rows[0], tails[0]),
                            ret: closed(ret),
                        },
                        TyShape::Rigid(_) | TyShape::Error | TyShape::Var(_) => {
                            unreachable!("a leaf is closed on entry")
                        }
                    };
                    let id = push_node(&mut self.nodes, node);
                    self.done.insert(ty, id);
                }
            }
        }
        self.done[&table.resolve(root)]
    }

    fn tail(&mut self, tail: Tail) -> ShapeTail {
        match tail {
            Tail::Closed => ShapeTail::Closed,
            Tail::Error => ShapeTail::Error,
            // シグネチャの row 変数はどれも rigid である
            Tail::Var(var) => {
                self.mult_var(self.table.row_multiplicity_var(var));
                ShapeTail::Rigid(self.row_index[&var])
            }
        }
    }
}

impl Shape {
    /// 具体化の型引数になるrigidな型変数。隠した領域は入らない。
    pub fn params(&self) -> &[(String, KindVar)] {
        &self.rigids[..self.rigids.len() - self.hidden]
    }

    /// 隠した領域。`rigids`では`params`の後に並ぶ。
    fn hidden(&self) -> &[(String, KindVar)] {
        &self.rigids[self.rigids.len() - self.hidden..]
    }

    fn node(&self, id: ShapeId) -> &ShapeNode {
        &self.nodes[id.index()]
    }

    /// 多相な具体化。rigid な型変数を新しい推論用の変数に、rigid な row 変数を新しい row 変数に、Kind 変数を新しい変数に
    /// する (docs/spec/types.md の「推論」)。
    pub fn instantiate(&self, table: &mut Table<'_>) -> Instantiated {
        self.instantiate_hiding(table, |table, _, mu| table.fresh_var_with(mu))
    }

    /// `instantiate`と同じだが、隠した領域に置く型は、名前とKind変数から`hidden`が作る。
    pub fn instantiate_hiding<'c>(
        &self,
        table: &mut Table<'c>,
        mut hidden: impl FnMut(&mut Table<'c>, &str, KindVar) -> Ty,
    ) -> Instantiated {
        let lin: Vec<KindVar> = (0..self.lin_vars).map(|_| table.fresh_lin_var()).collect();
        let mult: Vec<KindVar> = (0..self.mult_vars)
            .map(|_| table.fresh_mult_var())
            .collect();
        let mut tys: Vec<Ty> = self
            .params()
            .iter()
            .map(|(_, mu)| table.fresh_var_with(lin[mu.index()]))
            .collect();
        for (name, mu) in self.hidden() {
            tys.push(hidden(table, name, lin[mu.index()]));
        }
        let row_vars: Vec<RowVar> = self
            .rows
            .iter()
            .map(|(_, sigma)| table.fresh_row_var_with(mult[sigma.index()]))
            .collect();
        let rows: Vec<Tail> = row_vars.iter().map(|&var| Tail::Var(var)).collect();
        let ty = self.build(table, &tys, &rows, &lin);
        let hidden = tys.split_off(self.params().len());
        Instantiated {
            ty,
            args: tys,
            hidden,
            rows: row_vars,
            lin,
            mult,
        }
    }

    /// 自分の本体のための rigid な具体化。rigid な変数を表の rigid 変数にし、Kind 変数を新しい変数にする。本体の注釈が
    /// 同じ変数を指せるよう、`generics` の ID から表への対応 (`Rigids`) も返す。
    pub fn instantiate_rigid(&self, table: &mut Table<'_>, generics: &Generics) -> Own {
        debug_assert_eq!(generics.type_vars().len(), self.params().len());
        debug_assert_eq!(generics.row_vars().len(), self.rows.len());
        let lin: Vec<KindVar> = (0..self.lin_vars).map(|_| table.fresh_lin_var()).collect();
        let mult: Vec<KindVar> = (0..self.mult_vars)
            .map(|_| table.fresh_mult_var())
            .collect();
        let mut rigids = Rigids {
            tys: ArenaMap::default(),
            rows: ArenaMap::default(),
            vars: Vec::new(),
            hidden: (0, Vec::new()),
        };
        let mut tys = Vec::new();
        for ((id, _), (name, mu)) in generics.type_vars().iter().zip(self.params()) {
            let (ty, rigid) = table.fresh_rigid_with(name, lin[mu.index()]);
            rigids.tys.insert(id, ty);
            rigids.vars.push(rigid);
            tys.push(ty);
        }
        for (name, mu) in self.hidden() {
            let (ty, rigid) = table.fresh_rigid_with(name, lin[mu.index()]);
            rigids.vars.push(rigid);
            tys.push(ty);
        }
        let mut rows = Vec::new();
        for ((id, _), (name, sigma)) in generics.row_vars().iter().zip(&self.rows) {
            let var = table.fresh_rigid_row_with(name, mult[sigma.index()]);
            rigids.rows.insert(id, var);
            rows.push(Tail::Var(var));
        }
        let ty = self.build(table, &tys, &rows, &lin);
        Own {
            ty,
            rigids,
            vars: OwnVars { lin, mult },
        }
    }

    /// handler の操作の節のための具体化。先頭の `effect_args.len()` 個の rigid な型変数をエフェクトの型引数 (handle の
    /// 型引数) にし、残りの型変数と row 変数を新しい rigid 変数にする。節は、操作がどの型で呼ばれても動かなければならない
    /// ため。Kind 変数は新しい変数にし、操作を呼ぶ側がスキームの範囲でどう選んでも節が正しくなるように縛る制約を
    /// `ClauseKinds` で返す。制約の由来は呼ぶ側が付ける (docs/spec/effects.md の「handler の意味」)。操作ごとに
    /// 作ったrigidな型変数とrow変数も`Token`で返す。節の外へ出ないことを本体の推論の後で確かめるためである
    /// (docs/spec/types.mdの「操作の型変数の範囲」)。
    pub fn instantiate_with_effect_args(
        &self,
        table: &mut Table<'_>,
        effect_args: &[Ty],
        arity: usize,
    ) -> (Ty, ClauseKinds, Vec<Token>) {
        debug_assert!(effect_args.len() <= self.rigids.len());
        let lin: Vec<KindVar> = (0..self.lin_vars).map(|_| table.fresh_lin_var()).collect();
        let mult: Vec<KindVar> = (0..self.mult_vars)
            .map(|_| table.fresh_mult_var())
            .collect();
        // 操作ごとの型変数の `OpVar` の Kind は、引数の型に現れるかで決まるので、rigid 変数を作る前に求める
        let (mut kinds, in_params) = self.clause_kinds(arity, effect_args.len());
        let mut tys = Vec::new();
        let mut tokens = Vec::new();
        for (index, (name, mu)) in self.rigids.iter().enumerate() {
            let ty = match effect_args.get(index) {
                Some(&arg) => arg,
                None => {
                    let (ty, rigid) =
                        table.fresh_operation_rigid(name, lin[mu.index()], in_params[index]);
                    tokens.push(Token::Rigid(rigid));
                    ty
                }
            };
            tys.push(ty);
        }
        let rows: Vec<Tail> = self
            .rows
            .iter()
            .map(|(name, sigma)| {
                let var = table.fresh_rigid_row_with(name, mult[sigma.index()]);
                tokens.push(Token::Row(var));
                Tail::Var(var)
            })
            .collect();
        let ty = self.build(table, &tys, &rows, &lin);
        for var in kinds
            .params
            .iter_mut()
            .chain(&mut kinds.results)
            .chain(&mut kinds.linear)
        {
            *var = lin[var.index()];
        }
        kinds.rows = self
            .rows
            .iter()
            .map(|(_, sigma)| mult[sigma.index()])
            .collect();
        (ty, kinds, tokens)
    }

    /// 節での線形性のKind変数の縛り方と、型変数ごとに操作の引数の型に現れるか。番号は形の番号である。エフェクトの
    /// 型引数(先頭の`effect_params`個の型変数)はhandleごとに具体的な型で節を検査するので縛らない。歩きは、
    /// 引数の型の中かどうかの組ごとに節点を1度だけ訪ねる。
    fn clause_kinds(&self, arity: usize, effect_params: usize) -> (ClauseKinds, Vec<bool>) {
        let mut kinds = ClauseKinds::default();
        let mut in_params = vec![false; self.rigids.len()];
        let mut seen = vec![[false; 2]; self.nodes.len()];
        let mut starts = Vec::new();
        let mut spine = self.root;
        for _ in 0..arity {
            let ShapeNode::Fn { param, ret, .. } = self.node(spine) else {
                break;
            };
            starts.push((*param, true));
            spine = *ret;
        }
        starts.push((spine, false));
        for start in starts {
            any_preorder(start, |(id, in_param), stack| {
                if std::mem::replace(&mut seen[id.index()][usize::from(in_param)], true) {
                    return false;
                }
                let node = self.node(id);
                match node {
                    ShapeNode::Rigid(index) if in_param && *index >= effect_params => {
                        in_params[*index] = true;
                    }
                    ShapeNode::Fn {
                        lin: ShapeLin::Var(var),
                        ..
                    } if in_param => kinds.params.push(*var),
                    ShapeNode::Fn {
                        lin: ShapeLin::Var(var),
                        ..
                    } => kinds.results.push(*var),
                    _ => {}
                }
                node.for_each_child(|child| stack.push((child, in_param)));
                false
            });
        }
        for (index, (_, mu)) in self.rigids.iter().enumerate().skip(effect_params) {
            if in_params[index] {
                kinds.params.push(*mu);
            } else {
                kinds.linear.push(*mu);
            }
        }
        (kinds, in_params)
    }

    /// 後の段階に渡す型。rigidな変数は名前で書く。シグネチャの型も本体の型と同じ表に登録する。`scheme`があれば、
    /// スキームで定数に決まる宣言自身の変数を定数に畳み、残りを`Var(i)`にする。`None`はKindを解く前の`check_main`
    /// の使い方で、変数をすべて`Var(i)`にする(docs/implementation/architecture.mdの「`eml_types`の内部」)。
    /// 節点を並びの順に書き出すので、型を登録する順は、形を木として後順にたどったときに最初に現れる順と同じである。
    pub fn export(&self, types: &mut TypeStore, facts: Option<&SchemeFacts>) -> TypeId {
        let arrows = match facts {
            Some(facts) => ArrowKinds::Folded(facts),
            None => ArrowKinds::Vars,
        };
        let mut exported: Vec<TypeId> = Vec::with_capacity(self.nodes.len());
        for node in &self.nodes {
            let id = self.export_node(node, |child| exported[child.index()], types, &arrows);
            exported.push(id);
        }
        exported[self.root.index()]
    }

    /// 1つの節点を書き出す。子の書き出した型は`child`が返す。
    fn export_node(
        &self,
        node: &ShapeNode,
        child: impl Fn(ShapeId) -> TypeId,
        types: &mut TypeStore,
        arrows: &ArrowKinds<'_>,
    ) -> TypeId {
        let row = |row: &ShapeRow| {
            let tail = match row.tail {
                ShapeTail::Closed => None,
                ShapeTail::Rigid(index) => Some(RowTail::Rigid(self.rows[index].0.clone())),
                ShapeTail::Error => Some(RowTail::Error),
            };
            row.map(|&arg| child(arg), tail)
        };
        let kind = match node {
            ShapeNode::Con(id, args, rows) => TypeKind::Con {
                id: *id,
                args: args.iter().map(|&arg| child(arg)).collect(),
                rows: rows.iter().map(row).collect(),
            },
            ShapeNode::Tuple(elements) => {
                TypeKind::Tuple(elements.iter().map(|&element| child(element)).collect())
            }
            ShapeNode::Fn {
                param,
                lin,
                row: arrow_row,
                ret,
            } => TypeKind::Fn {
                param: child(*param),
                lin: arrows.lin(*lin),
                row: row(arrow_row),
                ret: child(*ret),
            },
            // 隠した領域は、開いた領域の定数と同じく`Unit`に消す (docs/spec/types.mdの「隠した領域」)
            ShapeNode::Rigid(index) if *index >= self.params().len() => {
                return types.unit();
            }
            ShapeNode::Rigid(index) => TypeKind::Rigid(self.rigids[*index].0.clone()),
            ShapeNode::EmptyRegion => TypeKind::EmptyRegion,
            ShapeNode::Error => TypeKind::Error,
        };
        types.intern(kind)
    }

    /// 線形性の Kind 変数の表示名。rigid な型変数の `μ` はその型変数、矢印の `m` はその矢印の型で呼ぶ。外側から順に見て、
    /// 最初に現れた部分を使う。スキームに残った制約を表示するのに使う。
    /// 表示用の型は診断の表示と同じく線形性を書かないので、矢印を `Poly` で作る。
    pub fn kind_names(&self, types: &mut TypeStore) -> FxHashMap<KindVar, TypeId> {
        let mut names = FxHashMap::default();
        let mut seen = vec![false; self.nodes.len()];
        // 名前にする部分の書き出しは覚え書きを共有するので、重なる部分を2度書き出さない
        let mut shown: Vec<Option<TypeId>> = vec![None; self.nodes.len()];
        any_preorder(self.root, |id, stack| {
            if std::mem::replace(&mut seen[id.index()], true) {
                return false;
            }
            let node = self.node(id);
            match node {
                ShapeNode::Rigid(index) => {
                    let (name, mu) = &self.rigids[*index];
                    names
                        .entry(*mu)
                        .or_insert_with(|| types.intern(TypeKind::Rigid(name.clone())));
                }
                ShapeNode::Fn {
                    lin: ShapeLin::Var(var),
                    ..
                } => {
                    if !names.contains_key(var) {
                        let ty = self.export_shown(id, types, &mut shown);
                        names.insert(*var, ty);
                    }
                }
                ShapeNode::Fn {
                    lin: ShapeLin::Known(_),
                    ..
                }
                | ShapeNode::Con(_, _, _)
                | ShapeNode::Tuple(_)
                | ShapeNode::EmptyRegion
                | ShapeNode::Error => {}
            }
            node.for_each_child(|child| stack.push(child));
            false
        });
        names
    }

    /// `root`の下の部分だけを、矢印を`Poly`にして書き出す。`shown`は節点ごとの書き出した型である。
    fn export_shown(
        &self,
        root: ShapeId,
        types: &mut TypeStore,
        shown: &mut [Option<TypeId>],
    ) -> TypeId {
        let mut walk = PostOrder::new(root);
        let mut children = Vec::new();
        while let Some(step) = walk.next() {
            match step {
                Step::Enter(id) => {
                    if shown[id.index()].is_none() {
                        self.node(id).for_each_child(|child| children.push(child));
                        walk.expand(id, children.drain(..));
                    }
                }
                Step::Leave(id) => {
                    let ty = self.export_node(
                        self.node(id),
                        |child| shown[child.index()].expect("a child is exported first"),
                        types,
                        &ArrowKinds::Poly,
                    );
                    shown[id.index()] = Some(ty);
                }
            }
        }
        shown[root.index()].expect("the root is exported")
    }

    /// 閉じた形を表に組み立てる。`tys`と`rows`はrigidな変数の置き換え先、`lin`は線形性のKind変数の置き換え先で
    /// ある。共有された節点は1度だけ組み立てる。
    fn build(&self, table: &mut Table<'_>, tys: &[Ty], rows: &[Tail], lin: &[KindVar]) -> Ty {
        // 領域を名指す型は、ここでだけ表に入る。決まらなければ空の領域にする変数を、ここで覚える
        for &index in &self.regions {
            table.wait_region(tys[index]);
        }
        let mut built: Vec<Ty> = Vec::with_capacity(self.nodes.len());
        for node in &self.nodes {
            let ty = build_node(
                table,
                node,
                |child| built[child.index()],
                |_, index| tys[index],
                |_, index| Row::end(rows[index]),
                |var| lin[var.index()],
            );
            built.push(ty);
        }
        built[self.root.index()]
    }

    /// 多重度の Kind 変数の表示名。rigid な row 変数の `σ` はその名前で呼ぶ。
    pub fn row_names(&self) -> FxHashMap<KindVar, String> {
        self.rows
            .iter()
            .map(|(name, sigma)| (*sigma, name.clone()))
            .collect()
    }
}

/// 閉じた形の節点を1つ、表に組み立てる。`child`は組み立てた子を、`ty`と`row`はrigidな変数の番号の置き換え先を、`lin`は
/// 矢印の変数の置き換え先を返す。
fn build_node(
    table: &mut Table<'_>,
    node: &ShapeNode,
    child: impl Fn(ShapeId) -> Ty,
    ty: impl Fn(&Table<'_>, usize) -> Ty,
    row: impl Fn(&Table<'_>, usize) -> Row,
    lin: impl Fn(KindVar) -> KindVar,
) -> Ty {
    let build_row = |table: &Table<'_>, arrow: &ShapeRow| {
        let labels = |tail| arrow.map(|&arg| child(arg), tail);
        match arrow.tail {
            ShapeTail::Closed => labels(Tail::Closed),
            ShapeTail::Rigid(index) => table.concat(&labels(Tail::Closed), &row(table, index)),
            ShapeTail::Error => labels(Tail::Error),
        }
    };
    match node {
        ShapeNode::Con(id, args, rows) => {
            let args = args.iter().map(|&arg| child(arg)).collect();
            let rows = rows.iter().map(|row| build_row(table, row)).collect();
            table.alloc(TyShape::Con(*id, args, rows))
        }
        ShapeNode::Tuple(elements) if elements.is_empty() => table.unit,
        ShapeNode::Tuple(elements) => {
            let elements = elements.iter().map(|&element| child(element)).collect();
            table.alloc(TyShape::Tuple(elements))
        }
        ShapeNode::Fn {
            param,
            lin: arrow,
            row: arrow_row,
            ret,
        } => {
            let arrow = match arrow {
                ShapeLin::Known(l) => ArrowLin::Known(*l),
                ShapeLin::Var(var) => ArrowLin::Var(lin(*var)),
            };
            let arrow_row = build_row(table, arrow_row);
            table.function_with(child(*param), arrow, arrow_row, child(*ret))
        }
        ShapeNode::Rigid(index) => ty(table, *index),
        ShapeNode::EmptyRegion => table.empty_region(),
        ShapeNode::Error => table.error,
    }
}

/// `Shape::export_node`が矢印の線形性を書き出す方法。
enum ArrowKinds<'a> {
    /// スキームで定数に決まる変数を畳む。
    Folded(&'a SchemeFacts),
    /// 変数をすべて `Var(i)` にする。
    Vars,
    /// 変数をすべて `Poly` にする。表示のためだけに作る型に使う。
    Poly,
}

impl ArrowKinds<'_> {
    fn lin(&self, lin: ShapeLin) -> Lin {
        match lin {
            ShapeLin::Known(Linearity::Unr) => Lin::Unr,
            ShapeLin::Known(Linearity::Lin) => Lin::Lin,
            ShapeLin::Var(var) => {
                let index = var.index();
                match self {
                    ArrowKinds::Folded(facts) if facts.fixed_unr[index] => Lin::Unr,
                    ArrowKinds::Folded(facts) if facts.forced_lin[index] => Lin::Lin,
                    ArrowKinds::Folded(_) | ArrowKinds::Vars => Lin::Var(index as u32),
                    ArrowKinds::Poly => Lin::Poly,
                }
            }
        }
    }
}

/// handler の節が操作の型の Kind 変数に付ける制約 (docs/spec/effects.md の「handler の意味」)。
#[derive(Debug, Default)]
pub(crate) struct ClauseKinds {
    /// 引数の型の Kind 変数。操作のスキームと同じく `Unr` 以下にする。
    pub params: Vec<KindVar>,
    /// 結果の型で推論する矢印。節が作って渡す位置の矢印は、呼ぶ側が何回でも呼べるので `Unr` 以下にする。値の中に
    /// 現れない位置 (使われない型引数の中) の矢印も推論するが、縛っても何も変わらないので一緒に入れる
    /// (`Arrows::OperationResult`)。
    pub results: Vec<KindVar>,
    /// 引数の型に現れない操作ごとの型変数の `μ`。呼ぶ側が `Lin` の型で具体化できるので、`Lin` 以上にする。
    pub linear: Vec<KindVar>,
    /// 操作ごとの row 変数の `σ`。呼ぶ側が `multi` の操作を含む row で具体化できるので、`Multi` 以上にする。
    pub rows: Vec<KindVar>,
}

#[cfg(test)]
mod tests {
    use eml_hir::Program;

    use super::*;

    fn program(text: &str) -> Program {
        crate::test_program(text)
    }

    fn context(program: &Program) -> Context {
        Context::new(program)
    }

    /// ソースの最初の関数のシグネチャ。Prelude の関数は飛ばす。
    fn signature(program: &Program) -> &Signature {
        program
            .functions()
            .find(|(id, _)| id.module == program.entry.unwrap())
            .and_then(|(_, function)| function.signature.as_ref())
            .unwrap()
    }

    fn exported(shape: &Shape, program: &Program) -> String {
        let mut types = TypeStore::for_program(program);
        let ty = shape.export(&mut types, None);
        types.display(ty, &program.names.view(None)).to_string()
    }

    const TWICE: &str = "twice : (a -> <e> a) -> a -> <e> a\ntwice f x = f (f x)";

    #[test]
    fn a_shape_is_exported_like_its_signature() {
        let program = program(TWICE);
        let context = context(&program);
        let shape = signature_shape(&context, signature(&program), Arrows::OutermostUnr);
        assert_eq!(exported(&shape, &program), "(a -> <e> a) -> a -> <e> a");
    }

    #[test]
    fn shape_numbers_follow_the_order_of_kind_vars() {
        let program = program(TWICE);
        let context = context(&program);
        let signature = signature(&program);
        let shape = signature_shape(&context, signature, Arrows::OutermostUnr);
        let mut table = Table::new(&context);
        let own = shape.instantiate_rigid(&mut table, &signature.generics);
        assert_eq!(
            table.kind_vars(own.ty),
            (own.vars.lin.clone(), own.vars.mult.clone())
        );
        assert_eq!(table.show(own.ty, &program), "(a -> <e> a) -> a -> <e> a");
    }

    #[test]
    fn shape_numbers_follow_the_order_of_kind_vars_through_row_arguments() {
        let program = program(
            "data Iter <e> a =\n  | Done\n\nf : (b -> <f> b) -> Iter <e> (a -> a) -> <f> Int\nf g it = 0",
        );
        let context = context(&program);
        let signature = signature(&program);
        let shape = signature_shape(&context, signature, Arrows::OutermostUnr);
        let mut table = Table::new(&context);
        let own = shape.instantiate_rigid(&mut table, &signature.generics);
        assert_eq!(
            table.kind_vars(own.ty),
            (own.vars.lin.clone(), own.vars.mult.clone())
        );
        assert_eq!(
            table.show(own.ty, &program),
            "(b -> <f> b) -> Iter <e> (a -> a) -> <f> Int"
        );
    }

    #[test]
    fn clause_instantiation_keeps_effect_arguments_and_makes_the_rest_rigid() {
        let program = program(
            "effect State s where\n  swap : a -> s -> (a, s)\n\nmain : Unit -> Unit\nmain () = ()",
        );
        let context = context(&program);
        let (_, operation) = program
            .operations()
            .find(|(_, operation)| operation.name == "swap")
            .unwrap();
        let shape = operation_shape(&context, operation);
        let mut table = Table::new(&context);
        let int = table.int;
        let (ty, _, _) = shape.instantiate_with_effect_args(&mut table, &[int], operation.arity);
        assert_eq!(table.show(ty, &program), "a -> Int -> <State Int> (a, Int)");
    }

    #[test]
    fn instantiation_replaces_rigid_variables_and_rows() {
        let program = program("f : a -> <e> a\nf x = x");
        let context = context(&program);
        let shape = signature_shape(&context, signature(&program), Arrows::OutermostUnr);
        let mut table = Table::new(&context);
        let first = shape.instantiate(&mut table);
        let second = shape.instantiate(&mut table);
        assert_eq!(table.show(first.ty, &program), "_ -> <_> _");
        assert_ne!(first.lin, second.lin);
        assert_ne!(first.mult, second.mult);
    }

    #[test]
    fn instantiation_returns_the_type_arguments_in_the_order_of_the_rigids() {
        let program = program("f : a -> b -> a\nf x y = x");
        let context = context(&program);
        let shape = signature_shape(&context, signature(&program), Arrows::OutermostUnr);
        let mut table = Table::new(&context);
        let first = shape.instantiate(&mut table);
        let second = shape.instantiate(&mut table);
        assert_eq!(first.args.len(), 2);
        assert_ne!(first.args, second.args);
        let int = table.int;
        assert!(table.unify(first.args[0], int).is_ok());
        assert_eq!(table.show(first.ty, &program), "Int -> _ -> Int");
    }

    #[test]
    fn a_deep_shape_closes_builds_and_exports_without_recursion() {
        const DEPTH: usize = 1 << 18;
        let program = program("main : Unit -> Unit\nmain () = ()");
        let context = context(&program);
        let mut table = Table::new(&context);
        let rigids = Rigids::new(&mut table, &Generics::default());
        let int = table.int;
        let mut ty = int;
        for _ in 0..DEPTH {
            let lin = table.fresh_arrow_lin();
            ty = table.function_with(int, lin, Row::pure(), ty);
        }
        let shape = close(&table, ty, &rigids);
        assert_eq!(shape.lin_vars, DEPTH);
        let instance = shape.instantiate(&mut table);
        assert_eq!(instance.lin.len(), DEPTH);
        let mut types = TypeStore::for_program(&program);
        let exported = shape.export(&mut types, None);
        let mut spine = exported;
        for _ in 0..DEPTH {
            let TypeKind::Fn { ret, .. } = types.kind(spine) else {
                panic!("the exported spine ends early");
            };
            spine = *ret;
        }
        assert_eq!(spine, types.int());
        assert_eq!(shape.kind_names(&mut types).len(), DEPTH);
    }

    #[test]
    fn a_closed_shape_of_a_shared_type_stays_shared() {
        let program = program("main : Unit -> Unit\nmain () = ()");
        let mut types = TypeStore::for_program(&program);
        let mut ty = types.int();
        for _ in 0..60 {
            ty = types.intern(TypeKind::Tuple(vec![ty, ty]));
        }
        let shape = closed_shape(&types, ty);
        assert_eq!(shape.nodes.len(), 61);
        assert_eq!(shape.export(&mut types, None), ty);
        let context = context(&program);
        let mut table = Table::new(&context);
        let mut built = shape.instantiate(&mut table).ty;
        for _ in 0..60 {
            let TyShape::Tuple(elements) = table.shape(built) else {
                panic!("the built type ends early");
            };
            assert_eq!(elements[0], elements[1], "a shared part is built twice");
            built = elements[0];
        }
    }

    #[test]
    fn an_error_row_survives_closing_and_instantiation() {
        let program = program("f : Int -> <Missing> Int\nf x = x");
        let context = context(&program);
        let shape = signature_shape(&context, signature(&program), Arrows::OutermostUnr);
        assert_eq!(exported(&shape, &program), "Int -> <{error}> Int");
        let mut table = Table::new(&context);
        let instance = shape.instantiate(&mut table);
        assert_eq!(table.show(instance.ty, &program), "Int -> <{error}> Int");
    }
}
