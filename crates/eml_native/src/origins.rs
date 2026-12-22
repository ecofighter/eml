//! 出どころの表と、それを読む型 (docs/spec/native.mdの「出どころの表」)。表は読み込み1回ごとに1つで、その読み込みが
//! 定義したプログラムの関数ごとに、コードのオフセットの範囲から点を引ける。点は、インラインで展開されたフレームの列と
//! 命令の役割を持つ。表はIRもマシンもほかの読み込みも指さず、コードを記号の名前とオフセットだけで名指す。
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

use eml_lir::{At, LirFn, Loc, Program, SourceId};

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

/// 出どころのソース。`std`は、宣言が標準ライブラリのモジュールにあることである。表の文字列は、同じ値を1つの`Arc`で
/// 分け合う。だから読み戻した表の大きさは、文字列を何度指すかによらず、バイト列の長さに比例する。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub name: Arc<str>,
    pub kind: SourceKind,
    pub std: bool,
    pub span: Option<SourceSpan>,
}

impl Source {
    /// フレームの名前は、ソースの名前に種類で決まる後ろを足したものである。プロファイラとバックトレースが
    /// 同じ名前で関数を指すために、付け方をここに1つだけ置く (docs/spec/profile.mdの「道具の表示」)。
    pub fn frame_name(&self) -> String {
        let name = &self.name;
        match &self.kind {
            SourceKind::Function | SourceKind::Generated => name.to_string(),
            SourceKind::Local(local) => format!("{name}.{local}"),
            SourceKind::Lambda => format!("{name}.<fn>"),
            SourceKind::Handle => format!("{name}.<handle>"),
            SourceKind::Clause(op) => format!("{name}.<{op}>"),
            SourceKind::Return => format!("{name}.<return>"),
            SourceKind::Guard => format!("{name}.<guard>"),
        }
    }

    /// 利用者のフレームかは、`std`と種類だけで決める (docs/spec/profile.mdの「道具の表示」)。
    pub fn is_user(&self) -> bool {
        !self.std && self.kind != SourceKind::Generated
    }
}

/// ソースの種類。LIRの`SourceKind`と同じ種類を持つ。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SourceKind {
    Function,
    /// 局所の関数とその名前。
    Local(Arc<str>),
    Lambda,
    Handle,
    /// handlerの節と、その操作の`<Effect>.<op>`。
    Clause(Arc<str>),
    /// handlerの`return`の節。
    Return,
    /// `match`の腕のガードの式を持ち上げた関数。
    Guard,
    Generated,
}

/// ソースの範囲。行と列は1から数え、両端を含む。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceSpan {
    pub path: Arc<str>,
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
    paths: Vec<Arc<str>>,
    sources: Vec<Source>,
    /// 入る先の名前。点が持つものだけを、初めて持った順に入れる。
    names: Vec<Arc<str>>,
    functions: Vec<FnTable>,
    /// 記号の名前の順に並べた`functions`の添字。
    by_symbol: Vec<u32>,
}

/// 位置。`file`は`Origins.paths`の添字である。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    symbol: Arc<str>,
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
            .binary_search_by(|&index| (*self.functions[index as usize].symbol).cmp(symbol))
            .ok()?;
        Some(FnOrigins {
            origins: self,
            table: &self.functions[self.by_symbol[index] as usize],
        })
    }

    /// 表をバイト列にする。`decode`が読み戻す (docs/spec/native.mdの「出どころの表」)。
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Encoder::default();
        out.uint(self.paths.len());
        for path in &self.paths {
            out.string(path);
        }
        out.uint(self.sources.len());
        for source in &self.sources {
            let (tag, text) = kind_tag(&source.kind);
            let flags = tag | u8::from(source.std) << 3 | u8::from(source.span.is_some()) << 4;
            out.body.push(flags);
            out.string(&source.name);
            if let Some(text) = text {
                out.string(text);
            }
            if let Some(span) = &source.span {
                // 範囲のパスは、点の届くパスの表に入るとは限らないので、文字列で書く
                out.string(&span.path);
                out.uint(span.start.0 as usize);
                out.uint(span.start.1 as usize);
                out.signed(i64::from(span.end.0) - i64::from(span.start.0));
                out.uint(span.end.1 as usize);
            }
        }
        out.uint(self.names.len());
        for name in &self.names {
            out.string(name);
        }
        out.uint(self.functions.len());
        for function in &self.functions {
            out.string(&function.symbol);
            out.uint(function.scopes.len());
            for scope in &function.scopes {
                out.uint(scope.source as usize);
                match scope.parent {
                    None => out.uint(0),
                    Some((at, parent)) => {
                        out.uint(parent as usize + 1);
                        out.place(at, &mut 0);
                    }
                }
            }
            out.uint(function.points.len());
            // 文1つの部分の点は続いて作られ、出どころが同じなので、前の点と同じ出どころは印1つで書く
            let (mut line, mut previous) = (0, (0, None));
            for point in &function.points {
                let callee = point.callee.map_or(0, |callee| callee.kind as u8 + 1);
                let same = (point.scope, point.at) == previous;
                out.body
                    .push(point.role as u8 | callee << 3 | u8::from(same) << 5);
                if let Some(callee) = point.callee {
                    out.uint(callee.name as usize);
                }
                if !same {
                    out.uint(point.scope as usize);
                    out.place(point.at, &mut line);
                    previous = (point.scope, point.at);
                }
            }
            out.uint(function.rows.len());
            // 行の多くは前の行のすぐ後に続くので、隙間があるかを点の差の最下位のビットに入れる
            let (mut end, mut last) = (0u32, 0u32);
            for (range, point) in &function.rows {
                let gap = range.start - end;
                let delta = zigzag(i64::from(*point) - i64::from(last));
                leb128(&mut out.body, delta << 1 | u64::from(gap != 0));
                if gap != 0 {
                    out.uint(gap as usize);
                }
                out.uint((range.end - range.start) as usize);
                (end, last) = (range.end, *point);
            }
        }
        out.finish()
    }

    /// `encode`のバイト列を表に戻す。`encode`が作らないバイト列はどれも断り、panicしない。かかる時間とメモリは、
    /// バイト列の長さにほぼ比例する。読み戻した表は、どの添字も範囲にあり、行は昇順で重ならず、スコープの親は自分より
    /// 前にあるので、読み手は表のどこを読んでもpanicしない。
    pub fn decode(bytes: &[u8]) -> Result<Origins, Malformed> {
        let mut input = Decoder { bytes, at: 0 };
        if input.byte()? != VERSION {
            return Err(Malformed);
        }
        let count = input.count()?;
        let mut texts = Texts {
            strings: Vec::with_capacity(count),
            referenced: 0,
        };
        let mut seen = HashSet::with_capacity(count);
        for _ in 0..count {
            let length = input.count()?;
            let text = &input.bytes[input.at..input.at + length];
            input.at += length;
            let text = std::str::from_utf8(text).map_err(|_| Malformed)?;
            // `encode`は同じ文字列を1度だけ入れる
            if !seen.insert(text) {
                return Err(Malformed);
            }
            texts.strings.push(Arc::<str>::from(text));
        }
        let string =
            |texts: &mut Texts, input: &mut Decoder| texts.take(input).map(|(_, text)| text);
        let count = input.count()?;
        let paths = (0..count)
            .map(|_| string(&mut texts, &mut input))
            .collect::<Result<Vec<_>, _>>()?;
        let count = input.count()?;
        let mut sources = Vec::with_capacity(count);
        for _ in 0..count {
            let flags = input.byte()?;
            if flags >> 5 != 0 {
                return Err(Malformed);
            }
            let name = string(&mut texts, &mut input)?;
            let kind = match flags & 7 {
                0 => SourceKind::Function,
                1 => SourceKind::Local(string(&mut texts, &mut input)?),
                2 => SourceKind::Lambda,
                3 => SourceKind::Handle,
                4 => SourceKind::Clause(string(&mut texts, &mut input)?),
                5 => SourceKind::Return,
                6 => SourceKind::Generated,
                7 => SourceKind::Guard,
                _ => return Err(Malformed),
            };
            let span = if flags & 1 << 4 != 0 {
                let path = string(&mut texts, &mut input)?;
                let start = (input.u32()?, input.u32()?);
                let line = i64::from(start.0)
                    .checked_add(input.signed()?)
                    .and_then(|line| u32::try_from(line).ok())
                    .ok_or(Malformed)?;
                Some(SourceSpan {
                    path,
                    start,
                    end: (line, input.u32()?),
                })
            } else {
                None
            };
            sources.push(Source {
                name,
                kind,
                std: flags & 1 << 3 != 0,
                span,
            });
        }
        let count = input.count()?;
        let names = (0..count)
            .map(|_| string(&mut texts, &mut input))
            .collect::<Result<Vec<_>, _>>()?;
        let count = input.count()?;
        let mut functions = Vec::with_capacity(count);
        // 文字列の表の値はどれも違うので、記号が同じかは文字列の番号で分かる
        let mut symbols = HashSet::with_capacity(count);
        for _ in 0..count {
            let (index, symbol) = texts.take(&mut input)?;
            if !symbols.insert(index) {
                return Err(Malformed);
            }
            let count = input.count()?;
            // 根のスコープがなければ`root`も`frames`も読めない
            if count == 0 {
                return Err(Malformed);
            }
            let mut scopes = Vec::with_capacity(count);
            for index in 0..count {
                let source = input.index(sources.len())?;
                // 根だけが親を持たず、ほかのスコープの親は自分より前にある (docs/spec/lir.mdの「出どころ」)
                let parent = match (input.index(index + 1)?, index) {
                    (0, 0) => None,
                    (0, _) | (_, 0) => return Err(Malformed),
                    (parent, _) => Some((input.place(paths.len(), &mut 0)?, parent - 1)),
                };
                scopes.push(ScopeRow { source, parent });
            }
            let count = input.count()?;
            let mut points = Vec::with_capacity(count);
            let (mut line, mut previous) = (0, (0, None));
            for _ in 0..count {
                let flags = input.byte()?;
                let role = ROLES[usize::from(flags & 7)];
                let callee = match flags >> 3 & 3 {
                    0 => None,
                    kind @ 1..=3 => Some(CalleeRow {
                        kind: [CalleeKind::Entry, CalleeKind::C, CalleeKind::Helper]
                            [usize::from(kind - 1)],
                        name: input.index(names.len())?,
                    }),
                    _ => return Err(Malformed),
                };
                if flags >> 6 != 0 {
                    return Err(Malformed);
                }
                if flags & 1 << 5 == 0 {
                    let next = (
                        input.index(scopes.len())?,
                        input.place(paths.len(), &mut line)?,
                    );
                    // 前の点と同じ出どころなら、`encode`は印で書く
                    if next == previous {
                        return Err(Malformed);
                    }
                    previous = next;
                }
                let (scope, at) = previous;
                points.push(PointRow {
                    at,
                    scope,
                    role,
                    callee,
                });
            }
            let count = input.count()?;
            let mut rows = Vec::with_capacity(count);
            let (mut end, mut last) = (0u32, 0i64);
            for _ in 0..count {
                let packed = input.uint()?;
                let delta = unzigzag(packed >> 1);
                let gap = match packed & 1 {
                    0 => 0,
                    // 隙間の印は隙間があるときだけ立つ
                    _ => Some(input.u32()?)
                        .filter(|&gap| gap != 0)
                        .ok_or(Malformed)?,
                };
                let start = end.checked_add(gap).ok_or(Malformed)?;
                let length = input.u32()?;
                end = start.checked_add(length).ok_or(Malformed)?;
                // 空の範囲は行にならない
                if length == 0 {
                    return Err(Malformed);
                }
                last = last.checked_add(delta).ok_or(Malformed)?;
                let point = u32::try_from(last).map_err(|_| Malformed)?;
                if point as usize >= points.len() {
                    return Err(Malformed);
                }
                rows.push((start..end, point));
            }
            functions.push(FnTable {
                symbol,
                scopes,
                points,
                rows,
            });
        }
        // どの文字列も指されていなければならない。ほかの形の決まりと合わせて、受け入れるのは`encode`が作るバイト列だけになる
        if input.at != bytes.len() || texts.referenced != texts.strings.len() {
            return Err(Malformed);
        }
        Ok(Origins::new(paths, sources, names, functions))
    }

    fn new(
        paths: Vec<Arc<str>>,
        sources: Vec<Source>,
        names: Vec<Arc<str>>,
        functions: Vec<FnTable>,
    ) -> Origins {
        let mut by_symbol: Vec<u32> = (0..functions.len() as u32).collect();
        by_symbol.sort_by(|&a, &b| {
            functions[a as usize]
                .symbol
                .cmp(&functions[b as usize].symbol)
        });
        Origins {
            paths,
            sources,
            names,
            functions,
            by_symbol,
        }
    }
}

/// `Origins::decode`が、`Origins::encode`の作ったものでないバイト列に返す誤り。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Malformed;

impl std::fmt::Display for Malformed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("malformed origin tables")
    }
}

impl std::error::Error for Malformed {}

/// 符号の版。符号の形を変えたら上げる。
const VERSION: u8 = 1;

const ROLES: [Role; 8] = [
    Role::Code,
    Role::Call,
    Role::Alloc,
    Role::Rc,
    Role::Box,
    Role::Ev,
    Role::Yield,
    Role::Check,
];

fn kind_tag(kind: &SourceKind) -> (u8, Option<&str>) {
    match kind {
        SourceKind::Function => (0, None),
        SourceKind::Local(name) => (1, Some(name)),
        SourceKind::Lambda => (2, None),
        SourceKind::Handle => (3, None),
        SourceKind::Clause(op) => (4, Some(op)),
        SourceKind::Return => (5, None),
        SourceKind::Generated => (6, None),
        SourceKind::Guard => (7, None),
    }
}

/// 符号を書く。文字列は表に1度だけ入れ、本体は文字列の番号を書く。数はLEB128、差はzigzagにしたLEB128である。
#[derive(Default)]
struct Encoder<'a> {
    strings: Vec<&'a str>,
    string_of: HashMap<&'a str, usize>,
    body: Vec<u8>,
}

impl<'a> Encoder<'a> {
    fn uint(&mut self, value: usize) {
        leb128(&mut self.body, value as u64);
    }

    fn signed(&mut self, value: i64) {
        leb128(&mut self.body, zigzag(value));
    }

    fn string(&mut self, text: &'a str) {
        let next = self.strings.len();
        let index = *self.string_of.entry(text).or_insert(next);
        if index == next {
            self.strings.push(text);
        }
        self.uint(index);
    }

    /// 位置。ファイルの番号に1を足して書き、0は位置がないことを表す。点の行は、関数の中の前の点の行からの差で書く。
    fn place(&mut self, place: Option<Place>, line: &mut u32) {
        match place {
            None => self.uint(0),
            Some(place) => {
                self.uint(place.file as usize + 1);
                self.signed(i64::from(place.line) - i64::from(*line));
                self.uint(place.column as usize);
                *line = place.line;
            }
        }
    }

    fn finish(self) -> Vec<u8> {
        let mut out = vec![VERSION];
        leb128(&mut out, self.strings.len() as u64);
        for text in &self.strings {
            leb128(&mut out, text.len() as u64);
            out.extend_from_slice(text.as_bytes());
        }
        out.extend(self.body);
        out
    }
}

fn zigzag(value: i64) -> u64 {
    ((value << 1) ^ (value >> 63)) as u64
}

fn unzigzag(value: u64) -> i64 {
    (value >> 1) as i64 ^ -((value & 1) as i64)
}

fn leb128(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

/// 読み戻した文字列の表。文字列は指すたびに写さず、1つの`Arc`を分け合う。写すと、1バイトの添字ごとに長い文字列を
/// 確保したり比べたりできてしまう。
struct Texts {
    strings: Vec<Arc<str>>,
    /// これまでに指された文字列の数。`encode`は文字列を初めて指した順に表に入れるので、まだ指されていない文字列を
    /// 指すときは、その次の番号でなければならない。
    referenced: usize,
}

impl Texts {
    fn take(&mut self, input: &mut Decoder) -> Result<(u32, Arc<str>), Malformed> {
        let index = input.index(self.strings.len())?;
        match (index as usize).cmp(&self.referenced) {
            std::cmp::Ordering::Less => {}
            std::cmp::Ordering::Equal => self.referenced += 1,
            std::cmp::Ordering::Greater => return Err(Malformed),
        }
        Ok((index, self.strings[index as usize].clone()))
    }
}

/// 符号を読む。どの読み出しも、残りのバイトが足りなければ断る。
struct Decoder<'b> {
    bytes: &'b [u8],
    at: usize,
}

impl Decoder<'_> {
    fn byte(&mut self) -> Result<u8, Malformed> {
        let byte = *self.bytes.get(self.at).ok_or(Malformed)?;
        self.at += 1;
        Ok(byte)
    }

    fn uint(&mut self) -> Result<u64, Malformed> {
        let mut value = 0u64;
        for shift in (0..64).step_by(7) {
            let byte = self.byte()?;
            let bits = u64::from(byte & 0x7f);
            if shift == 63 && bits > 1 {
                return Err(Malformed);
            }
            value |= bits << shift;
            if byte & 0x80 == 0 {
                // 余計な0のバイトで長くした数は、`encode`が書かない
                if byte == 0 && shift > 0 {
                    return Err(Malformed);
                }
                return Ok(value);
            }
        }
        Err(Malformed)
    }

    fn u32(&mut self) -> Result<u32, Malformed> {
        u32::try_from(self.uint()?).map_err(|_| Malformed)
    }

    fn signed(&mut self) -> Result<i64, Malformed> {
        Ok(unzigzag(self.uint()?))
    }

    /// 要素の数か文字列の長さ。どの要素も1バイト以上なので、残りのバイトより多ければ、確保する前に断る。
    fn count(&mut self) -> Result<usize, Malformed> {
        let count = self.uint()?;
        if count > (self.bytes.len() - self.at) as u64 {
            return Err(Malformed);
        }
        Ok(count as usize)
    }

    /// `length`より小さい添字。
    fn index(&mut self, length: usize) -> Result<u32, Malformed> {
        let index = self.u32()?;
        if index as usize >= length {
            return Err(Malformed);
        }
        Ok(index)
    }

    fn place(&mut self, paths: usize, line: &mut u32) -> Result<Option<Place>, Malformed> {
        let file = self.index(paths + 1)?;
        if file == 0 {
            return Ok(None);
        }
        let value = i64::from(*line)
            .checked_add(self.signed()?)
            .ok_or(Malformed)?;
        *line = u32::try_from(value)
            .ok()
            .filter(|&line| line != 0)
            .ok_or(Malformed)?;
        Ok(Some(Place {
            file: file - 1,
            line: *line,
            column: self.u32()?,
        }))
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
        let name = &**self.origins.names.get(row.name as usize)?;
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
pub struct OriginTable {
    pub(crate) points: Vec<PointKey>,
    pub(crate) rows: Vec<(Range<u32>, u32)>,
}

/// 読み込み1回の`Origins`を、関数ごとに足して作る。パス、ソース、入る先の名前は、点が届くものだけを、初めて届いた順に
/// 入れる。
pub struct OriginsBuilder<'p> {
    program: &'p Program,
    /// 表の文字列。同じ値は1つの`Arc`を分け合う。
    texts: HashSet<Arc<str>>,
    paths: Vec<Arc<str>>,
    path_of: HashMap<u32, u32>,
    sources: Vec<Source>,
    source_of: HashMap<SourceId, u32>,
    names: Vec<Arc<str>>,
    name_of: HashMap<Arc<str>, u32>,
    functions: Vec<FnTable>,
}

impl<'p> OriginsBuilder<'p> {
    pub fn new(program: &'p Program) -> OriginsBuilder<'p> {
        OriginsBuilder {
            program,
            texts: HashSet::new(),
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
    pub fn add(&mut self, symbol: String, function: &LirFn, table: OriginTable) {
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
        let symbol = self.text(&symbol);
        self.functions.push(FnTable {
            symbol,
            scopes: rows,
            points,
            rows: table.rows,
        });
    }

    pub fn finish(self) -> Origins {
        Origins::new(self.paths, self.sources, self.names, self.functions)
    }

    fn text(&mut self, text: &str) -> Arc<str> {
        if let Some(shared) = self.texts.get(text) {
            return shared.clone();
        }
        let shared = Arc::<str>::from(text);
        self.texts.insert(shared.clone());
        shared
    }

    fn path(&mut self, file: u32) -> u32 {
        if let Some(&index) = self.path_of.get(&file) {
            return index;
        }
        let path = self.text(&self.program.files[file as usize]);
        self.paths.push(path);
        let index = self.paths.len() as u32 - 1;
        self.path_of.insert(file, index);
        index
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
                let name = self.text(name);
                self.names.push(name.clone());
                let index = self.names.len() as u32 - 1;
                self.name_of.insert(name, index);
                index
            }
        };
        CalleeRow { kind, name }
    }

    fn source(&mut self, id: SourceId) -> u32 {
        if let Some(&index) = self.source_of.get(&id) {
            return index;
        }
        let program = self.program;
        let source = &program.sources[id.0 as usize];
        let span = source.span.map(|span| SourceSpan {
            path: self.text(&program.files[span.file as usize]),
            start: span.start,
            end: span.end,
        });
        let kind = match &source.kind {
            eml_lir::SourceKind::Function => SourceKind::Function,
            eml_lir::SourceKind::Local(name) => SourceKind::Local(self.text(name)),
            eml_lir::SourceKind::Lambda => SourceKind::Lambda,
            eml_lir::SourceKind::Handle => SourceKind::Handle,
            eml_lir::SourceKind::Clause(op) => SourceKind::Clause(self.text(op)),
            eml_lir::SourceKind::Return => SourceKind::Return,
            eml_lir::SourceKind::Generated => SourceKind::Generated,
            eml_lir::SourceKind::Guard => SourceKind::Guard,
        };
        let source = Source {
            name: self.text(&source.name),
            kind,
            std: source.std,
            span,
        };
        self.sources.push(source);
        let index = self.sources.len() as u32 - 1;
        self.source_of.insert(id, index);
        index
    }
}
