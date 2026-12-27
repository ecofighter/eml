//! `:type` の問い合わせの型を書く (docs/spec/types.md の「REPL の入力」)。

use std::borrow::Cow;

use eml_hir::{ClassId, Program};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::store::TypeStore;
use crate::table::{Exporter, Row, RowVar, Table, Tail, Ty, TyShape, VarNames};
use crate::walk::{PostOrder, Step};

/// 型を書く順(矢印は引数、rowのラベルの型引数、rowの変数、結果)にたどった、型変数の代表とrow変数の現れ。
/// 書いた型の木の上で数えるが、共有した部分を広げず、型の節点と位置の符号の組(状態)の上で求める
/// (docs/spec/types.mdの「REPL の入力」)。
struct Occurrences {
    types: Vec<Ty>,
    /// 最初に現れた順。
    rows: Vec<RowOccurrence>,
}

struct RowOccurrence {
    var: RowVar,
    /// 書いた型の木の上の現れの数。名前を付けるかは2回以上かだけで決まるので、2で止める。
    count: u8,
    negative: bool,
}

impl RowOccurrence {
    /// 正の位置に1回だけ現れる row 変数は、閉じて書ける。負の位置で閉じると、本当の型が受け付ける引数を、書いた型が
    /// 受け付けなくなる (docs/spec/types.md の「REPL の入力」)。
    fn named(&self) -> bool {
        self.count > 1 || self.negative
    }
}

/// 型の節点と、それが負の位置にあるか。負の位置は矢印の引数で反転し、データ型の引数では変性を調べずに保つ。
type State = (Ty, bool);

/// 状態の子。rowの変数の現れは、木の上の順を保つために子の列の中に置く。
#[derive(Clone, Copy)]
enum Visit {
    State(State),
    /// row変数と、その現れを負の位置とみなすか。
    Tail(RowVar, bool),
}

/// 状態の子を、型を書く順に`f`に渡す。矢印は引数、rowのラベルの型引数、rowの変数、結果の順である。rowの型引数の
/// 変位は求めていないので、データ型のrowの変数は負の位置とみなして閉じない(docs/spec/types.mdの「row の型引数」)。
fn each_visit(table: &Table<'_>, (ty, negative): State, mut f: impl FnMut(Visit)) {
    let state = |ty: Ty, negative: bool| Visit::State((table.resolve(ty), negative));
    let row = |row: &Row, tail_negative: bool, f: &mut dyn FnMut(Visit)| {
        for label in table.resolved_labels(row) {
            label.args.iter().for_each(|&arg| f(state(arg, negative)));
        }
        if let Tail::Var(var) = table.resolved_tail(row) {
            f(Visit::Tail(var, tail_negative));
        }
    };
    match table.shape(ty) {
        TyShape::Con(_, args, rows) => {
            args.iter().for_each(|&arg| f(state(arg, negative)));
            rows.iter().for_each(|effects| row(effects, true, &mut f));
        }
        TyShape::Tuple(elements) => elements
            .iter()
            .for_each(|&element| f(state(element, negative))),
        TyShape::Fn {
            param,
            row: effects,
            ret,
            ..
        } => {
            f(state(*param, !negative));
            row(effects, negative, &mut f);
            f(state(*ret, negative));
        }
        TyShape::Var(_) | TyShape::Rigid(_) | TyShape::Error => {}
    }
}

/// 状態の上の1回の後順の歩きで、`Enter`の前順が型変数とrow変数の最初の現れの順を、`Leave`の後順が数える順を
/// 与える。最初に訪ねる前順は、木の歩きの最初の現れの順に等しい。2度目に訪ねた状態の下は、どれも前に現れているから
/// である。現れの数は、状態ごとの木の上の現れの数(2で止める)を、逆の後順で親から子へ足して求める。費用は、型の
/// 節点の数の2倍の状態と、その辺の数に比例する。型に閉路はないので、逆の後順は親を子より先に並べる。
fn occurrences(table: &Table<'_>, root: Ty) -> Occurrences {
    let mut found = Occurrences {
        types: Vec::new(),
        rows: Vec::new(),
    };
    let mut shown_types = FxHashSet::default();
    let mut row_index: FxHashMap<RowVar, usize> = FxHashMap::default();
    let mut index: FxHashMap<State, usize> = FxHashMap::default();
    let mut post = Vec::new();
    let root = (table.resolve(root), false);
    let mut walk = PostOrder::new(Visit::State(root));
    let mut children = Vec::new();
    while let Some(step) = walk.next() {
        match step {
            Step::Enter(Visit::Tail(var, _)) => {
                row_index.entry(var).or_insert_with(|| {
                    found.rows.push(RowOccurrence {
                        var,
                        count: 0,
                        negative: false,
                    });
                    found.rows.len() - 1
                });
            }
            Step::Enter(Visit::State(state)) => {
                if index.contains_key(&state) {
                    continue;
                }
                index.insert(state, index.len());
                if let TyShape::Var(_) = table.shape(state.0)
                    && shown_types.insert(state.0)
                {
                    found.types.push(state.0);
                }
                each_visit(table, state, |visit| children.push(visit));
                walk.expand(Visit::State(state), children.drain(..));
            }
            Step::Leave(Visit::State(state)) => post.push(state),
            Step::Leave(Visit::Tail(..)) => unreachable!("a row variable has no children"),
        }
    }
    let mut counts = vec![0u8; index.len()];
    counts[index[&root]] = 1;
    for &state in post.iter().rev() {
        let here = counts[index[&state]];
        each_visit(table, state, |visit| match visit {
            Visit::State(child) => {
                let count = &mut counts[index[&child]];
                *count = (*count + here).min(2);
            }
            Visit::Tail(var, tail_negative) => {
                let row = &mut found.rows[row_index[&var]];
                row.count = (row.count + here).min(2);
                row.negative |= tail_negative;
            }
        });
    }
    found
}

/// 書く型に現れる型変数の代表。問い合わせの残りの制約を、文脈と `Unit` に分けるのに使う。
pub(super) fn shown_vars(table: &Table<'_>, ty: Ty) -> FxHashSet<Ty> {
    occurrences(table, ty).types.into_iter().collect()
}

/// `a`、`b`、`c`、`d`、`f`、…、`z`、`a1`、`b1`、…。`e` で始まる名前は row 変数のために使わない。
fn type_var_name(index: usize) -> String {
    const LETTERS: &[u8] = b"abcdfghijklmnopqrstuvwxyz";
    let letter = LETTERS[index % LETTERS.len()] as char;
    match index / LETTERS.len() {
        0 => letter.to_string(),
        round => format!("{letter}{round}"),
    }
}

fn row_var_name(index: usize) -> String {
    match index {
        0 => "e".to_string(),
        _ => format!("e{index}"),
    }
}

/// 問い合わせの型 `ty` と文脈 `context` (型変数への制約) を、`Show a => a -> String` の形に書く。
pub(super) fn render(
    program: &Program,
    table: &Table<'_>,
    ty: Ty,
    context: &[(ClassId, Ty)],
) -> String {
    let found = occurrences(table, ty);
    let mut names = VarNames::default();
    for (index, &var) in found.types.iter().enumerate() {
        names.types.insert(var, type_var_name(index));
    }
    // 名前のない row 変数は閉じた row として書く
    for (index, row) in found.rows.iter().filter(|row| row.named()).enumerate() {
        names.rows.insert(row.var, row_var_name(index));
    }
    let mut types = TypeStore::new(program, table.data_kinds().clone());
    let id = Exporter::named(table, &mut types, &names).export(ty);
    // 問い合わせの答えはREPLの出力なので、エントリの場所から綴る (docs/spec/modules.mdの「標準ライブラリ」)
    let shown = types.display(id, &program.names.view(None)).to_string();
    let constraints = context_text(program, table, &found.types, &names, context);
    match constraints.as_slice() {
        [] => shown,
        [one] => format!("{one} => {shown}"),
        many => format!("({}) => {shown}", many.join(", ")),
    }
}

/// 文脈の制約を、型変数が現れた順、クラスの表示の名前の順 (同じなら定義の順) に並べる。同じ制約と、ほかの制約の上位
/// クラスでたどれる制約は書かない。
fn context_text(
    program: &Program,
    table: &Table<'_>,
    order: &[Ty],
    names: &VarNames,
    context: &[(ClassId, Ty)],
) -> Vec<String> {
    let position: FxHashMap<Ty, usize> = order
        .iter()
        .enumerate()
        .map(|(position, &var)| (var, position))
        .collect();
    let mut pairs: Vec<(ClassId, Ty)> = context
        .iter()
        .map(|&(class, var)| (class, table.resolve(var)))
        .collect();
    pairs.sort_by_key(|&(class, var)| (var, class));
    pairs.dedup();
    let names_view = program.names.view(None);
    let mut kept: Vec<(usize, Cow<'_, str>, ClassId, Ty)> = Vec::new();
    // 並べた後は同じ変数の制約が続くので、上位クラスはその続きの中だけで探す
    for same in pairs.chunk_by(|a, b| a.1 == b.1) {
        for &(class, var) in same {
            let implied = same
                .iter()
                .any(|&(other, _)| other != class && program.superclasses(other).contains(&class));
            if implied {
                continue;
            }
            let position = *position
                .get(&var)
                .expect("a constraint of the context is on a shown variable");
            kept.push((position, names_view.class(class), class, var));
        }
    }
    kept.sort();
    kept.into_iter()
        .map(|(_, class, _, var)| format!("{class} {}", names.types[&var]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::test_context;

    /// 木として2^64の大きさの型。木の歩きなら終わらない
    const DOUBLINGS: usize = 64;

    fn open(tail: RowVar) -> Row {
        Row {
            labels: Vec::new(),
            tail: Tail::Var(tail),
        }
    }

    fn rows(found: &Occurrences) -> Vec<(RowVar, usize, bool)> {
        found
            .rows
            .iter()
            .map(|row| (row.var, usize::from(row.count), row.negative))
            .collect()
    }

    #[test]
    fn occurrences_of_a_doubling_type_do_not_expand_it() {
        let context = test_context();
        let mut table = Table::new(&context);
        let (a, b, tail) = (table.fresh_var(), table.fresh_var(), table.fresh_row_var());
        let mut ty = table.function(a, open(tail), b);
        for _ in 0..DOUBLINGS {
            ty = table.function(ty, Row::pure(), ty);
        }
        let found = occurrences(&table, ty);
        assert_eq!(found.types, vec![a, b]);
        assert_eq!(rows(&found), vec![(tail, 2, true)]);
    }

    #[test]
    fn a_row_reached_once_positively_stays_unnamed() {
        let context = test_context();
        let mut table = Table::new(&context);
        let (a, tail) = (table.fresh_var(), table.fresh_row_var());
        // 引数は何度も共有するが、rowは根の戻りの下に1回だけ現れる
        let mut shared = a;
        for _ in 0..DOUBLINGS {
            shared = table.tuple(vec![shared, shared]);
        }
        let reached = table.function(table.int, open(tail), table.int);
        let ty = table.function(shared, Row::pure(), reached);
        let found = occurrences(&table, ty);
        assert_eq!(found.types, vec![a]);
        assert_eq!(rows(&found), vec![(tail, 1, false)]);
        assert!(!found.rows[0].named());
    }

    #[test]
    fn a_row_shared_in_positive_positions_is_named() {
        let context = test_context();
        let mut table = Table::new(&context);
        let tail = table.fresh_row_var();
        // 正の位置だけに現れ、名前は共有した節点の2回の現れだけで付く
        let function = table.function(table.int, open(tail), table.int);
        let ty = table.tuple(vec![function, function]);
        let found = occurrences(&table, ty);
        assert_eq!(rows(&found), vec![(tail, 2, false)]);
        assert!(found.rows[0].named());
    }

    #[test]
    fn a_row_under_a_shared_parameter_is_negative() {
        let context = test_context();
        let mut table = Table::new(&context);
        let tail = table.fresh_row_var();
        let parameter = table.function(table.int, open(tail), table.int);
        let mut shared = table.function(parameter, Row::pure(), table.int);
        for _ in 0..DOUBLINGS {
            shared = table.tuple(vec![shared, shared]);
        }
        let found = occurrences(&table, shared);
        assert_eq!(rows(&found), vec![(tail, 2, true)]);
        assert!(found.rows[0].named());
    }
}
