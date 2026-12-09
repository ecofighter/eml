//! 出どころの表と、それを読む型 (docs/spec/native.mdの「出どころの表」)。表は読み込み1回ごとに1つで、その読み込みが
//! 定義したプログラムの関数ごとに、コードのオフセットの範囲から点を引ける。点は、インラインで展開されたフレームの列と
//! 命令の役割を持つ。表はIRもマシンもほかの読み込みも指さず、コードを記号の名前とオフセットだけで名指す。
use std::collections::HashMap;
use std::ops::Range;

use eml_lir::{At, LirFn, Loc, Program, SourceId, SourceKind};

/// 点の命令の役割。番号と名前は決まっていて、変えない。
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    Code = 0,
    Call = 1,
    Alloc = 2,
    Rc = 3,
    Box = 4,
    Ev = 5,
    Yield = 6,
    Check = 7,
}

impl Role {
    pub const fn name(self) -> &'static str {
        match self {
            Role::Code => "code",
            Role::Call => "call",
            Role::Alloc => "alloc",
            Role::Rc => "rc",
            Role::Box => "box",
            Role::Ev => "ev",
            Role::Yield => "yield",
            Role::Check => "check",
        }
    }
}

/// 点の呼び出し命令が入る先。ランタイムのエントリの記号、利用者のCの関数の名前、補助の関数の記号である。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Callee<'a> {
    Entry(&'a str),
    C(&'a str),
    Helper(&'a str),
}

/// 下ろしが点に付ける、呼び出し命令の入る先。表に入るときに`Callee`の名前の表へ移す。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Called {
    Entry(String),
    C(String),
    Helper(&'static str),
}

/// 下ろしが作る点。出どころ、役割、呼び出しの入る先の組である。
pub(crate) type PointKey = (At, Role, Option<Called>);

/// 表の中の入る先。`name`は`Origins.names`の添字である。
#[derive(Debug, Clone, Copy)]
struct CalleeRow {
    kind: CalleeKind,
    name: u32,
}

#[derive(Debug, Clone, Copy)]
enum CalleeKind {
    Entry,
    C,
    Helper,
}

/// 出どころのソース。`std`は、宣言が標準ライブラリのモジュールにあることである。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub name: String,
    pub kind: SourceKind,
    pub std: bool,
    pub span: Option<SourceSpan>,
}

/// ソースの範囲。行と列は1から数え、両端を含む。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceSpan {
    pub path: String,
    pub start: (u32, u32),
    pub end: (u32, u32),
}

/// フレームの位置。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position<'a> {
    pub path: &'a str,
    pub line: u32,
    pub column: u32,
}

/// 点のフレームの1つ。ソースと、その中の位置である。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame<'a> {
    pub source: &'a Source,
    pub at: Option<Position<'a>>,
}

/// 読み込み1回の出どころの表。
#[derive(Debug, Clone)]
pub struct Origins {
    paths: Vec<String>,
    sources: Vec<Source>,
    /// 入る先の名前。点が持つものだけを、初めて持った順に入れる。
    names: Vec<String>,
    functions: Vec<FnTable>,
    /// 記号の名前の順に並べた`functions`の添字。
    by_symbol: Vec<u32>,
}

/// 位置。`file`は`Origins.paths`の添字である。
#[derive(Debug, Clone, Copy)]
struct Place {
    file: u32,
    line: u32,
    column: u32,
}

/// スコープ。`source`は`Origins.sources`の添字で、根でないスコープは、展開された地点の位置と親のスコープを持つ。
#[derive(Debug, Clone, Copy)]
struct ScopeRow {
    source: u32,
    parent: Option<(Option<Place>, u32)>,
}

#[derive(Debug, Clone, Copy)]
struct PointRow {
    at: Option<Place>,
    scope: u32,
    role: Role,
    callee: Option<CalleeRow>,
}

/// 関数1つの表。スコープは、点が届くものだけを元の順で持つ。行はオフセットの昇順で、重ならない。
#[derive(Debug, Clone)]
struct FnTable {
    symbol: String,
    scopes: Vec<ScopeRow>,
    points: Vec<PointRow>,
    rows: Vec<(Range<u32>, u32)>,
}

impl Origins {
    /// この読み込みが定義したプログラムの関数。定義した順である。
    pub fn functions(&self) -> impl Iterator<Item = FnOrigins<'_>> {
        self.functions.iter().map(|table| FnOrigins {
            origins: self,
            table,
        })
    }

    /// 記号の名前 (`Symbol.name`) が`symbol`の関数。この読み込みが定義したプログラムの関数でなければ`None`である。
    pub fn function(&self, symbol: &str) -> Option<FnOrigins<'_>> {
        let index = self
            .by_symbol
            .binary_search_by(|&index| self.functions[index as usize].symbol.as_str().cmp(symbol))
            .ok()?;
        Some(FnOrigins {
            origins: self,
            table: &self.functions[self.by_symbol[index] as usize],
        })
    }
}

/// 関数1つの表を読む。
#[derive(Clone, Copy)]
pub struct FnOrigins<'a> {
    origins: &'a Origins,
    table: &'a FnTable,
}

impl std::fmt::Debug for FnOrigins<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("FnOrigins")
            .field(&self.table.symbol)
            .finish()
    }
}

impl<'a> FnOrigins<'a> {
    pub fn symbol(&self) -> &'a str {
        &self.table.symbol
    }

    /// 関数そのもののソース。
    pub fn root(&self) -> &'a Source {
        &self.origins.sources[self.table.scopes[0].source as usize]
    }

    /// 関数のコードのバイトのオフセット`offset`の点。どの行にもない命令 (前置きと後始末) では`None`である。
    pub fn resolve(&self, offset: u32) -> Option<Point<'a>> {
        let rows = &self.table.rows;
        let index = rows.partition_point(|(range, _)| range.end <= offset);
        let (range, point) = rows.get(index)?;
        range.contains(&offset).then(|| self.point(*point))
    }

    /// 行。オフセットの昇順で、重ならない。
    pub fn rows(&self) -> impl Iterator<Item = (Range<u32>, Point<'a>)> + use<'a> {
        let this = *self;
        self.table
            .rows
            .iter()
            .map(move |(range, point)| (range.clone(), this.point(*point)))
    }

    fn point(self, index: u32) -> Point<'a> {
        let row = &self.table.points[index as usize];
        Point {
            role: row.role,
            callee: row.callee.and_then(|callee| self.callee(callee)),
            function: self,
            index,
        }
    }

    fn callee(self, row: CalleeRow) -> Option<Callee<'a>> {
        let name = self.origins.names.get(row.name as usize)?.as_str();
        Some(match row.kind {
            CalleeKind::Entry => Callee::Entry(name),
            CalleeKind::C => Callee::C(name),
            CalleeKind::Helper => Callee::Helper(name),
        })
    }

    fn position(self, place: Option<Place>) -> Option<Position<'a>> {
        let place = place?;
        Some(Position {
            path: self.origins.paths.get(place.file as usize)?,
            line: place.line,
            column: place.column,
        })
    }
}

/// 表の点。命令の役割と、呼び出しなら入る先を持つ。
#[derive(Debug, Clone, Copy)]
pub struct Point<'a> {
    pub role: Role,
    pub callee: Option<Callee<'a>>,
    function: FnOrigins<'a>,
    index: u32,
}

impl<'a> Point<'a> {
    /// インラインで展開されたフレームの列。内側から外側の順で、空でなく、最後は関数そのもののスコープである。
    pub fn frames(&self) -> impl Iterator<Item = Frame<'a>> + use<'a> {
        let function = self.function;
        let point = function.table.points.get(self.index as usize);
        let mut next = point.map(|point| (point.scope, point.at));
        std::iter::from_fn(move || {
            let (scope, at) = next.take()?;
            let row = function.table.scopes.get(scope as usize)?;
            // 親のスコープの番号は自分より小さいので、列はいつか根で終わる
            next = row
                .parent
                .filter(|&(_, parent)| parent < scope)
                .map(|(at, parent)| (parent, at));
            Some(Frame {
                source: function.origins.sources.get(row.source as usize)?,
                at: function.position(at),
            })
        })
    }
}

/// 下ろしが関数1つについて残すもの。点は出どころ、役割、呼び出しの入る先の組で、行はコードのオフセットの範囲と
/// 点の番号である。
pub(crate) struct Table {
    pub points: Vec<PointKey>,
    pub rows: Vec<(Range<u32>, u32)>,
}

/// 読み込み1回の`Origins`を、関数ごとに足して作る。パス、ソース、入る先の名前は、点が届くものだけを、初めて届いた順に
/// 入れる。
pub(crate) struct Builder<'p> {
    program: &'p Program,
    paths: Vec<String>,
    path_of: HashMap<u32, u32>,
    sources: Vec<Source>,
    source_of: HashMap<SourceId, u32>,
    names: Vec<String>,
    name_of: HashMap<String, u32>,
    functions: Vec<FnTable>,
}

impl<'p> Builder<'p> {
    pub fn new(program: &'p Program) -> Builder<'p> {
        Builder {
            program,
            paths: Vec::new(),
            path_of: HashMap::new(),
            sources: Vec::new(),
            source_of: HashMap::new(),
            names: Vec::new(),
            name_of: HashMap::new(),
            functions: Vec::new(),
        }
    }

    /// 記号`symbol`で定義した`function`の表を足す。スコープは、点が届くものと、その親をたどって届くものだけを残す。
    pub fn add(&mut self, symbol: String, function: &LirFn, table: Table) {
        let scopes = &function.scopes;
        let mut reached = vec![false; scopes.len()];
        reached[0] = true;
        for (at, _, _) in &table.points {
            reached[at.scope.0 as usize] = true;
        }
        // 親の番号は自分より小さいので、後ろからたどれば、親の印は自分を見た後に付き、まだ見ていない所に付く
        for index in (1..scopes.len()).rev() {
            if let (true, Some(parent)) = (reached[index], scopes[index].parent) {
                reached[parent.scope.0 as usize] = true;
            }
        }
        let mut renumbered = vec![0u32; scopes.len()];
        let mut rows = Vec::new();
        for (index, scope) in scopes.iter().enumerate() {
            if !reached[index] {
                continue;
            }
            renumbered[index] = rows.len() as u32;
            let parent = scope
                .parent
                .map(|parent| (self.place(parent.loc), renumbered[parent.scope.0 as usize]));
            rows.push(ScopeRow {
                source: self.source(scope.source),
                parent,
            });
        }
        let points = table
            .points
            .iter()
            .map(|(at, role, callee)| PointRow {
                at: self.place(at.loc),
                scope: renumbered[at.scope.0 as usize],
                role: *role,
                callee: callee.as_ref().map(|callee| self.callee(callee)),
            })
            .collect();
        self.functions.push(FnTable {
            symbol,
            scopes: rows,
            points,
            rows: table.rows,
        });
    }

    pub fn finish(self) -> Origins {
        let mut by_symbol: Vec<u32> = (0..self.functions.len() as u32).collect();
        by_symbol.sort_by(|&a, &b| {
            self.functions[a as usize]
                .symbol
                .cmp(&self.functions[b as usize].symbol)
        });
        Origins {
            paths: self.paths,
            sources: self.sources,
            names: self.names,
            functions: self.functions,
            by_symbol,
        }
    }

    fn path(&mut self, file: u32) -> u32 {
        let (paths, files) = (&mut self.paths, &self.program.files);
        *self.path_of.entry(file).or_insert_with(|| {
            paths.push(files[file as usize].clone());
            paths.len() as u32 - 1
        })
    }

    fn place(&mut self, loc: Option<Loc>) -> Option<Place> {
        let loc = loc?;
        Some(Place {
            file: self.path(loc.file),
            line: loc.line.get(),
            column: loc.column,
        })
    }

    fn callee(&mut self, callee: &Called) -> CalleeRow {
        let (kind, name) = match callee {
            Called::Entry(name) => (CalleeKind::Entry, name.as_str()),
            Called::C(name) => (CalleeKind::C, name.as_str()),
            Called::Helper(name) => (CalleeKind::Helper, *name),
        };
        let name = match self.name_of.get(name) {
            Some(&index) => index,
            None => {
                self.names.push(name.to_string());
                let index = self.names.len() as u32 - 1;
                self.name_of.insert(name.to_string(), index);
                index
            }
        };
        CalleeRow { kind, name }
    }

    fn source(&mut self, id: SourceId) -> u32 {
        if let Some(&index) = self.source_of.get(&id) {
            return index;
        }
        let source = &self.program.sources[id.0 as usize];
        let span = source.span.map(|span| SourceSpan {
            path: self.program.files[span.file as usize].clone(),
            start: span.start,
            end: span.end,
        });
        self.sources.push(Source {
            name: source.name.clone(),
            kind: source.kind.clone(),
            std: source.std,
            span,
        });
        let index = self.sources.len() as u32 - 1;
        self.source_of.insert(id, index);
        index
    }
}
