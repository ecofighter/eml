//! 文と終端の出どころ (docs/spec/lir.mdの「出どころ」)。Core IRとLIRが同じ型を使う。出どころは、ソースの位置と、
//! 関数の中のインラインのスコープの組である。スコープの表は関数ごとに持ち、スコープが指すソースの表はプログラムに
//! 1つ持つ。

use crate::{LirFn, Loc, Program};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// 関数の`scopes`の添字。0は関数そのもののスコープ (根) である。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ScopeId(pub u32);

impl ScopeId {
    pub const ROOT: ScopeId = ScopeId(0);
}

/// `Program.sources`の添字。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SourceId(pub u32);

/// 文か終端の出どころ。位置を持たない出どころもスコープは持つ。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct At {
    pub loc: Option<Loc>,
    pub scope: ScopeId,
}

impl At {
    /// 根のスコープの、位置のない出どころ。テキストの形で後置きを書かない文が持つ。
    pub const NONE: At = At {
        loc: None,
        scope: ScopeId::ROOT,
    };

    pub const fn unplaced(scope: ScopeId) -> At {
        At { loc: None, scope }
    }

    // `At::unplaced`と対になる名前で、位置を持つ出どころを作る。`new`では位置の有無が読めない
    #[allow(clippy::self_named_constructors)]
    pub const fn at(loc: Loc, scope: ScopeId) -> At {
        At {
            loc: Some(loc),
            scope,
        }
    }
}

/// 関数のスコープの表の項目。根のほかのスコープは、展開された地点の出どころ`parent`を持つ。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Scope {
    pub source: SourceId,
    pub parent: Option<At>,
}

/// 出どころが指すソースの関数。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Source {
    pub name: String,
    pub kind: SourceKind,
    /// 宣言が標準ライブラリのモジュールにある。
    pub std: bool,
    pub span: Option<Span>,
}

impl Source {
    /// 読み込みとパスが作る関数の既定のソース。宣言のない、関数と同じ名前の`Generated`である。
    pub fn generated(name: &str) -> Source {
        Source {
            name: name.to_string(),
            kind: SourceKind::Generated,
            std: false,
            span: None,
        }
    }
}

/// ソースの範囲。`file`は`Program.files`の添字で、行と列は`Loc`と同じく1から数える。両端を含む。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Span {
    pub file: u32,
    pub start: (u32, u32),
    pub end: (u32, u32),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SourceKind {
    Function,
    /// 局所の関数とその名前。
    Local(String),
    Lambda,
    Handle,
    /// handlerの節と、その操作の`<Effect>.<op>`。
    Clause(String),
    /// handlerの`return`の節。
    Return,
    /// `match`の腕のガードの式を持ち上げた関数。
    Guard,
    Generated,
}

/// `sources`に既定のソースを足し、それだけを持つスコープの表を返す。関数の名前はプログラムの中で1つなので、同じ
/// ソースはまだ表にない。
pub fn default_scopes(sources: &mut Vec<Source>, name: &str) -> Vec<Scope> {
    sources.push(Source::generated(name));
    vec![Scope {
        source: SourceId(sources.len() as u32 - 1),
        parent: None,
    }]
}

/// `default_scopes`が作る表か。テキストの形はこの表のスコープの行を書かない。
pub fn is_default(sources: &[Source], name: &str, scopes: &[Scope]) -> bool {
    match scopes {
        [
            Scope {
                source,
                parent: None,
            },
        ] => sources
            .get(source.0 as usize)
            .is_some_and(|source| *source == Source::generated(name)),
        _ => false,
    }
}

/// 写した関数の出どころを、写した先の表の番号に移す。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shift {
    offset: u32,
}

impl Shift {
    pub fn apply(self, at: At) -> At {
        At {
            loc: at.loc,
            scope: ScopeId(at.scope.0 + self.offset),
        }
    }
}

/// `guest`のスコープの表を`host`の後ろに足す。`guest`の根は`at`で展開されたスコープになり、ほかのスコープの親は
/// 足した先の番号に移す。写した文と終端の出どころには、返す`Shift`を当てる (docs/spec/lir.mdの「出どころ」)。
pub fn graft(host: &mut Vec<Scope>, guest: &[Scope], at: At) -> Shift {
    let shift = Shift {
        offset: host.len() as u32,
    };
    host.extend(guest.iter().enumerate().map(|(index, scope)| Scope {
        source: scope.source,
        parent: if index == 0 {
            Some(at)
        } else {
            scope.parent.map(|parent| shift.apply(parent))
        },
    }));
    shift
}

/// スコープの表の最も深い展開の鎖の長さ。根は0で、ほかのスコープは親のスコープより1つ深い。親の番号は自分より
/// 小さいので、表を前から1回たどれば決まる (docs/spec/lir.mdの「出どころ」)。
pub fn depth(scopes: &[Scope]) -> usize {
    let mut depths = vec![0; scopes.len()];
    for (index, scope) in scopes.iter().enumerate() {
        // 表の外や自分より後ろを指す親はverifierが報告するので、ここでは根と同じに数える
        depths[index] = scope.parent.map_or(0, |parent| {
            depths[..index]
                .get(parent.scope.0 as usize)
                .map_or(0, |depth| depth + 1)
        });
    }
    depths.into_iter().max().unwrap_or(0)
}

/// 関数の出どころ`ats`のどれも届かないスコープを表から除き、残りの番号を詰める。根と、届くスコープの親は残す。
/// 順番を保つので、親の番号は自分より小さいままである (docs/spec/lir.mdの「出どころ」)。
pub fn compact<'a>(scopes: &mut Vec<Scope>, ats: impl IntoIterator<Item = &'a mut At>) {
    // 根はいつも残る
    if scopes.len() == 1 {
        return;
    }
    let mut ats: Vec<&mut At> = ats.into_iter().collect();
    let renumber = Renumber::new(scopes, ats.iter().map(|at| at.scope));
    let mut index = 0;
    scopes.retain_mut(|scope| {
        let keep = renumber.kept[index];
        index += 1;
        scope.parent = scope.parent.map(|parent| renumber.apply(parent));
        keep
    });
    for at in &mut ats {
        **at = renumber.apply(**at);
    }
}

/// `scopes`のうち、出どころ`ats`から届くスコープだけを`compact`と同じ規則で詰めた表と、元の出どころを詰めた表の
/// 番号に移す写しを返す。展開は写す本体の表をこの表にしてから継ぐ。本体のどの文も終端も指さないスコープを写さない
/// ので、継いだ表の大きさは本体の生きたコードが要る分にとどまる (docs/spec/lir.mdの「出どころ」)。
pub fn live(scopes: &[Scope], ats: impl IntoIterator<Item = At>) -> (Vec<Scope>, Renumber) {
    let renumber = Renumber::new(scopes, ats.into_iter().map(|at| at.scope));
    let kept = scopes
        .iter()
        .zip(&renumber.kept)
        .filter(|&(_, &keep)| keep)
        .map(|(scope, _)| Scope {
            source: scope.source,
            parent: scope.parent.map(|parent| renumber.apply(parent)),
        })
        .collect();
    (kept, renumber)
}

/// 届くスコープだけを残した表への番号の写し (`compact`、`live`)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Renumber {
    kept: Vec<bool>,
    numbers: Vec<ScopeId>,
}

impl Renumber {
    /// `reached`のスコープと根と、届くスコープの親を残す。表の外を指す番号は印を付けずにそのまま残す。詰めた後も
    /// 表の外を指すので、verifierが報告する。
    fn new(scopes: &[Scope], reached: impl IntoIterator<Item = ScopeId>) -> Renumber {
        let mut kept = vec![false; scopes.len()];
        if let Some(root) = kept.first_mut() {
            *root = true;
        }
        for scope in reached {
            if let Some(mark) = kept.get_mut(scope.0 as usize) {
                *mark = true;
            }
        }
        // 親の番号は自分より小さいので、後ろからたどれば親へ1回で伝わる
        for index in (1..scopes.len()).rev() {
            if kept[index]
                && let Some(parent) = scopes[index].parent
                && let Some(mark) = kept.get_mut(parent.scope.0 as usize)
            {
                *mark = true;
            }
        }
        let mut numbers = Vec::with_capacity(scopes.len());
        let mut next = 0;
        for &keep in &kept {
            numbers.push(ScopeId(next));
            next += u32::from(keep);
        }
        Renumber { kept, numbers }
    }

    pub fn apply(&self, at: At) -> At {
        At {
            loc: at.loc,
            scope: self
                .numbers
                .get(at.scope.0 as usize)
                .copied()
                .unwrap_or(at.scope),
        }
    }
}

/// プログラムの出どころの不変条件 (docs/spec/lir.mdの「出どころ」)。ソースの範囲のパスは表にある。関数ごとに、
/// どのスコープの番号も表にあり、根は親を持たず、ほかのスコープの親は自分より小さい番号を持つ。スコープのソースと
/// 位置のパスは表にあり、位置は範囲を持つソースの範囲に入る。`functions`は関数の名前、スコープの表、文と終端の
/// 出どころの組である。誤りは、誤りのあるソースか関数の名前と文言の組である。
pub fn check<'a, I>(
    files: &[String],
    sources: &[Source],
    functions: impl IntoIterator<Item = (&'a str, &'a [Scope], I)>,
) -> Result<(), (String, String)>
where
    I: IntoIterator<Item = At>,
{
    for source in sources {
        if let Some(span) = source.span
            && span.file as usize >= files.len()
        {
            return Err((
                source.name.clone(),
                format!(
                    "the source `{}` names the file #{}, which is not in the table",
                    source.name, span.file
                ),
            ));
        }
    }
    for (name, scopes, ats) in functions {
        scopes_and_ats(files, sources, scopes, ats)
            .map_err(|message| (name.to_string(), message))?;
    }
    Ok(())
}

/// 関数1つのスコープの表と出どころ。ソースの範囲のパスは`check`が先に確かめている。
fn scopes_and_ats(
    files: &[String],
    sources: &[Source],
    scopes: &[Scope],
    ats: impl IntoIterator<Item = At>,
) -> Result<(), String> {
    if scopes.is_empty() {
        return Err("the function has no scope".to_string());
    }
    for (index, scope) in scopes.iter().enumerate() {
        if scope.source.0 as usize >= sources.len() {
            return Err(format!(
                "scope s{index} names the source #{}, which is not in the table",
                scope.source.0
            ));
        }
        match (index, scope.parent) {
            (0, None) => {}
            (0, Some(_)) => return Err("the root scope s0 has a parent".to_string()),
            (_, None) => return Err(format!("scope s{index} has no parent")),
            (_, Some(parent)) => {
                if parent.scope.0 as usize >= index {
                    return Err(format!(
                        "scope s{index} has the parent scope s{}, which is not before it",
                        parent.scope.0
                    ));
                }
                placed(files, sources, scopes, parent)
                    .map_err(|message| format!("the parent of scope s{index}: {message}"))?;
            }
        }
    }
    ats.into_iter()
        .try_for_each(|at| placed(files, sources, scopes, at))
}

/// 出どころ1つの番号と位置。スコープは表にある。位置のパスは表にあり、スコープのソースが範囲を持てばそこに入る。
fn placed(files: &[String], sources: &[Source], scopes: &[Scope], at: At) -> Result<(), String> {
    let scope = scopes.get(at.scope.0 as usize).ok_or_else(|| {
        format!(
            "an origin names the scope s{}, which is not in the table",
            at.scope.0
        )
    })?;
    let Some(loc) = at.loc else {
        return Ok(());
    };
    if loc.file as usize >= files.len() {
        return Err(format!(
            "a position names the file #{}, which is not in the table",
            loc.file
        ));
    }
    // ソースの番号はスコープの表を確かめるときに確かめる。親の出どころは、それより前に確かめたスコープだけを指す
    let Some(span) = sources
        .get(scope.source.0 as usize)
        .and_then(|source| source.span)
    else {
        return Ok(());
    };
    let point = (loc.line.get(), loc.column);
    if loc.file != span.file || point < span.start || point > span.end {
        return Err(format!(
            "the position {}:{} in scope s{} is outside its source",
            loc.line, loc.column, at.scope.0
        ));
    }
    Ok(())
}

/// 関数の出どころのダイジェスト (docs/spec/lir.mdの「追記」)。文と終端を順に、出どころのフレームの列を値で畳む。
/// フレームは、ソース (種類、名前、`std`、範囲とそのパス) と位置 (パス、行、列) の組である。ファイル、ソース、
/// スコープの番号は畳まないので、番号の振り方が違っても、同じ名前の関数が同じ出どころを持てば同じ値になる。
/// スコープごとに親の鎖のハッシュを1回だけ求めるので、長さは文の数とスコープの数の和に比例する。
pub fn digest(program: &Program, function: &LirFn) -> u64 {
    let path = |file: u32| program.files.get(file as usize).map(String::as_str);
    let hash_loc = |hasher: &mut DefaultHasher, loc: Option<Loc>| {
        loc.map(|loc| (path(loc.file), loc.line, loc.column))
            .hash(hasher)
    };
    // 鎖のハッシュは親が先に決まる (親の番号は自分より小さい)。表の外を指す番号は、検査が先に断るので0に畳む
    let mut chains: Vec<u64> = Vec::with_capacity(function.scopes.len());
    for scope in &function.scopes {
        let mut hasher = DefaultHasher::new();
        match program.sources.get(scope.source.0 as usize) {
            Some(source) => {
                (&source.name, &source.kind, source.std).hash(&mut hasher);
                source
                    .span
                    .map(|span| (path(span.file), span.start, span.end))
                    .hash(&mut hasher);
            }
            None => 0u8.hash(&mut hasher),
        }
        match scope.parent {
            Some(parent) => {
                1u8.hash(&mut hasher);
                hash_loc(&mut hasher, parent.loc);
                chains
                    .get(parent.scope.0 as usize)
                    .copied()
                    .unwrap_or(0)
                    .hash(&mut hasher);
            }
            None => 0u8.hash(&mut hasher),
        }
        chains.push(hasher.finish());
    }
    let mut hasher = DefaultHasher::new();
    for block in &function.blocks {
        let ats = block
            .stmts
            .iter()
            .map(|stmt| stmt.at)
            .chain([block.term.at]);
        for at in ats {
            hash_loc(&mut hasher, at.loc);
            chains.get(at.scope.0 as usize).copied().hash(&mut hasher);
        }
        // 文の数の違いを、ブロックの境で区別する
        u8::MAX.hash(&mut hasher);
    }
    hasher.finish()
}
