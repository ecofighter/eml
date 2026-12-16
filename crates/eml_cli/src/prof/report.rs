//! `eml prof report`の表 (docs/spec/profile.mdの「道具の表示」)。採取の戻り番地を、`Load`の記録の記号と出どころの表
//! だけでソースのフレームに戻す。フレームを分けるのに、パスや名前を比べない。

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::Arc;

use eml_native::{Callee, Point, Role, Source, SourceKind};
use eml_prof::record::{Sample, Stop, Walk};

use super::account::{Accounting, account};
use super::read::{Code, Recorded};

/// 表の種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By {
    Function,
    Line,
    Role,
    Worker,
}

/// `eml prof report`のフラグ。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    pub by: By,
    /// 採取を、最も内側の利用者のフレームに付ける。
    pub user: bool,
    /// 関数の下に記号とエントリを並べる。
    pub split: bool,
    /// 表の行の数の上限。
    pub top: Option<usize>,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            by: By::Function,
            user: false,
            split: false,
            top: None,
        }
    }
}

/// 自分の時間の種類。8つの役割と、補助の関数の中の時間`glue`である。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    Role(u8),
    Glue,
}

impl Category {
    pub fn name(self) -> &'static str {
        match self {
            Category::Role(number) => ROLES
                .iter()
                .find(|role| **role as u8 == number)
                .map_or("?", |role| role.name()),
            Category::Glue => "glue",
        }
    }
}

pub(super) const ROLES: [Role; 8] = [
    Role::Code,
    Role::Call,
    Role::Alloc,
    Role::Rc,
    Role::Box,
    Role::Ev,
    Role::Yield,
    Role::Check,
];

/// 最も内側のemlのフレームの呼び出し点が名指す、その上のフレーム。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Leaf {
    /// ランタイムのエントリの記号と`Class`の名前。
    Entry(String, &'static str),
    /// 利用者のCの関数の名前。
    C(String),
}

impl Leaf {
    pub fn label(&self) -> String {
        match self {
            Leaf::Entry(symbol, class) => format!("{symbol} [{class}]"),
            Leaf::C(name) => format!("{name} [C]"),
        }
    }
}

/// ソースのフレーム。添字は`Rows`の行である。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame {
    pub function: usize,
    pub line: Option<usize>,
    /// フレームのある記号。インラインで展開されたフレームは、展開された先の記号を持つ。
    pub symbol: usize,
    /// 鎖のたどりで同じ戻り番地が続いた回数 (直接の自己再帰の深さ)。同じ物理的なフレームから展開したフレームは
    /// 同じ数を持ち、まとめて繰り返す。`pc`のフレームは1である。
    pub count: u32,
    /// 鎖の中の物理的なフレームの番号 (`pc`のフレームが0)。1つの戻り番地から展開したフレームは同じ番号を持つ。
    pub physical: usize,
}

/// 採取の行き先。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// 根に着かなかった。
    Broken,
    /// 根に着いたが、戻り番地でない語がある。
    Untrusted,
    /// 戻り番地が読み込みのコードにない (workerのループ、スケジューラ、runの始めと終わり)。
    Worker,
    /// emlのフレーム。内側から外側の順で、空でない。
    Stack {
        frames: Vec<Frame>,
        leaf: Option<Leaf>,
        category: Category,
    },
}

/// 1つの採取を戻した結果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attribution {
    pub place: Place,
    pub rooted: bool,
    pub trusted: bool,
    /// 鎖の外の語から呼び出し元のフレームを1つ戻した。
    pub restored: bool,
}

/// 関数の行。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FnRow {
    pub name: String,
    /// 標準ライブラリのものでも生成したものでもない。
    pub user: bool,
    /// 行を初めて作った読み込みの番号。同じ名前の行を決まった順に並べるのに使う。
    pub load: usize,
}

type SourceKey = (Arc<str>, SourceKind, bool, Option<(Arc<str>, (u32, u32))>);

/// 道具の行。出どころの表から読んだものを、自分の持つ値に移して番号を振る。
#[derive(Debug, Default)]
pub struct Rows {
    functions: Vec<FnRow>,
    by_source: HashMap<SourceKey, usize>,
    lines: Vec<(String, u32)>,
    by_line: HashMap<(String, u32), usize>,
    symbols: Vec<String>,
    by_symbol: HashMap<String, usize>,
}

impl Rows {
    pub fn function(&self, index: usize) -> &FnRow {
        &self.functions[index]
    }

    pub fn line(&self, index: usize) -> (&str, u32) {
        let (path, line) = &self.lines[index];
        (path, *line)
    }

    pub fn symbol(&self, index: usize) -> &str {
        &self.symbols[index]
    }

    /// 同じソースの関数 (インスタンス、写し、変種、継続の関数) は1つの行である。
    fn intern_function(&mut self, source: &Source, load: usize) -> usize {
        let key = (
            source.name.clone(),
            source.kind.clone(),
            source.std,
            source
                .span
                .as_ref()
                .map(|span| (span.path.clone(), span.start)),
        );
        if let Some(&index) = self.by_source.get(&key) {
            return index;
        }
        let name = &source.name;
        let name = match &source.kind {
            SourceKind::Function | SourceKind::Generated => name.to_string(),
            SourceKind::Local(local) => format!("{name}.{local}"),
            SourceKind::Lambda => format!("{name}.<fn>"),
            SourceKind::Handle => format!("{name}.<handle>"),
            SourceKind::Clause(op) => format!("{name}.<{op}>"),
            SourceKind::Return => format!("{name}.<return>"),
            SourceKind::Guard => format!("{name}.<guard>"),
        };
        // 利用者のフレームかは、`std`と種類だけで決める (docs/spec/profile.mdの「道具の表示」)
        let user = !source.std && source.kind != SourceKind::Generated;
        self.functions.push(FnRow { name, user, load });
        self.by_source.insert(key, self.functions.len() - 1);
        self.functions.len() - 1
    }

    fn intern_line(&mut self, path: &str, line: u32) -> usize {
        let key = (path.to_string(), line);
        if let Some(&index) = self.by_line.get(&key) {
            return index;
        }
        self.lines.push(key.clone());
        self.by_line.insert(key, self.lines.len() - 1);
        self.lines.len() - 1
    }

    fn intern_symbol(&mut self, name: &str) -> usize {
        if let Some(&index) = self.by_symbol.get(name) {
            return index;
        }
        self.symbols.push(name.to_string());
        self.by_symbol
            .insert(name.to_string(), self.symbols.len() - 1);
        self.symbols.len() - 1
    }
}

/// 採取を戻す。行を積みながら戻すので、同じ関数は何度採取に現れても1つの行である。
pub struct Attributor<'a> {
    recorded: &'a Recorded,
    pub rows: Rows,
}

/// 番地の点。補助の関数か、点のないオフセットなら`None`である。
fn point_at(recorded: &Recorded, code: Code, address: u64) -> Option<Point<'_>> {
    let offset = u32::try_from(address.checked_sub(code.address)?).ok()?;
    recorded.origins(code)?.resolve(offset)
}

/// 呼び出し点か。本当の戻り番地の1つ前のバイトは、いつも呼び出し点にある (docs/spec/native.mdの「出どころの表」)。
fn is_call_point(point: &Point<'_>) -> bool {
    point.role == Role::Call || point.callee.is_some()
}

impl<'a> Attributor<'a> {
    pub fn new(recorded: &'a Recorded) -> Attributor<'a> {
        Attributor {
            recorded,
            rows: Rows::default(),
        }
    }

    /// 戻り番地`ra`の記号。`ra - 1`で引く。
    fn code_of_return(&self, ra: u64) -> Option<Code> {
        self.recorded.code_at(ra.checked_sub(1)?)
    }

    /// 戻り番地の語が信じられるか。読み込みの記号か写像にあり、出どころのある記号では呼び出し点に戻る。写像の
    /// 一覧がなければ、読み込みのコードの外は確かめない。
    fn trusted_return(&self, ra: u64) -> bool {
        match self.code_of_return(ra) {
            Some(code) => match self.recorded.origins(code) {
                None => true,
                Some(_) => point_at(self.recorded, code, ra - 1).is_some_and(|p| is_call_point(&p)),
            },
            None => ra
                .checked_sub(1)
                .and_then(|address| self.recorded.in_image(address))
                .unwrap_or(true),
        }
    }

    /// 鎖の外の語のうち、`pc`の関数がまだ作っていないか、もう外したフレームの記録の代わりになる最初の語
    /// (docs/spec/profile.mdの「道具の表示」の4つの条件)。
    fn restore(&self, sample: &Sample) -> Option<u64> {
        let recorded = self.recorded;
        let pc_code = recorded.code_at(sample.pc);
        let pc_is_glue = pc_code.is_some_and(|code| point_at(recorded, code, sample.pc).is_none());
        let first = sample.slots.first().map(|slot| slot.addr);
        sample.aux.iter().flatten().copied().find(|&word| {
            // (a) 出どころのある記号の呼び出し点に戻る
            let Some(code) = self.code_of_return(word) else {
                return false;
            };
            let Some(point) = point_at(recorded, code, word - 1).filter(is_call_point) else {
                return false;
            };
            // (b) 最初にたどった戻り番地と違う
            if first == Some(word) {
                return false;
            }
            // (c) `pc`が点に合う
            let fits = match point.callee {
                Some(Callee::Entry(_) | Callee::C(_)) => pc_code.is_none(),
                _ => pc_is_glue,
            };
            // (d) `pc`の記号の中にない
            fits && pc_code != Some(code)
        })
    }

    /// 採取を戻す (docs/spec/profile.mdの「道具の表示」)。
    pub fn attribute(&mut self, sample: &Sample) -> Attribution {
        let recorded = self.recorded;
        let rooted = sample.walk == Walk::Top;
        let trusted = rooted
            && sample
                .slots
                .iter()
                .all(|slot| self.trusted_return(slot.addr));
        let mut attribution = Attribution {
            place: Place::Worker,
            rooted,
            trusted,
            restored: false,
        };
        if !rooted {
            attribution.place = Place::Broken;
            return attribution;
        }
        if !trusted {
            attribution.place = Place::Untrusted;
            return attribution;
        }
        let restored = self.restore(sample);
        attribution.restored = restored.is_some();
        let returns: Vec<(u64, u32)> = restored
            .map(|word| (word, 1))
            .into_iter()
            .chain(sample.slots.iter().map(|slot| (slot.addr, slot.count)))
            .collect();
        if !returns
            .iter()
            .any(|&(ra, _)| self.code_of_return(ra).is_some())
        {
            return attribution;
        }
        // 読み込みのコードの外の戻り番地は、最も外のものより上で切り、内側のものは呼び出し点に畳む。補助の
        // 関数のフレームは隠す
        let mut physical: Vec<(Code, Point<'a>, u32)> = Vec::new();
        for &(ra, count) in &returns {
            if let Some(code) = self.code_of_return(ra)
                && let Some(point) = point_at(recorded, code, ra - 1)
            {
                physical.push((code, point, count));
            }
        }
        let pc_point = recorded
            .code_at(sample.pc)
            .and_then(|code| Some((code, point_at(recorded, code, sample.pc)?)));
        let (leaf, category) = match (&pc_point, physical.first()) {
            (Some((_, point)), _) => (None, Category::Role(point.role as u8)),
            (None, Some((code, point, _))) => match point.callee {
                Some(Callee::Entry(symbol)) => {
                    let class = recorded.loads[code.load]
                        .entries
                        .iter()
                        .find(|entry| entry.symbol == symbol)
                        .map_or("entry", |entry| entry.class.name());
                    (
                        Some(Leaf::Entry(symbol.to_string(), class)),
                        Category::Role(point.role as u8),
                    )
                }
                Some(Callee::C(name)) => (
                    Some(Leaf::C(name.to_string())),
                    Category::Role(point.role as u8),
                ),
                // `eml$raise`は補助の関数だが、その時間は呼び出し点の役割のものである
                Some(Callee::Helper(_)) => (None, Category::Role(point.role as u8)),
                // `pc`が点のある所の外 (補助の部分、点のないオフセット、読み込みのコードの外) にあり、呼び出し点が
                // emlの関数を呼んでいる。その上の時間は呼び出しの継ぎ目のもので、どの役割でもない
                None => (None, Category::Glue),
            },
            (None, None) => return attribution,
        };
        let mut frames = Vec::new();
        let pc_frame = pc_point.map(|(code, point)| (code, point, 1));
        for (index, (code, point, count)) in pc_frame.into_iter().chain(physical).enumerate() {
            let symbol = self.rows.intern_symbol(recorded.symbol_name(code));
            for frame in point.frames() {
                frames.push(Frame {
                    function: self.rows.intern_function(frame.source, code.load),
                    line: frame.at.map(|at| self.rows.intern_line(at.path, at.line)),
                    symbol,
                    count,
                    physical: index,
                });
            }
        }
        attribution.place = Place::Stack {
            frames,
            leaf,
            category,
        };
        attribution
    }

    /// `--user`のとき、利用者のフレームだけを残す。
    fn visible(&self, frames: &[Frame], user: bool) -> Vec<Frame> {
        frames
            .iter()
            .copied()
            .filter(|frame| !user || self.rows.function(frame.function).user)
            .collect()
    }

    /// 採取の行き先を、`eml prof folded`と`export`が書くスタックにする。`max_depth`はスタックのフレームの数の上限である。
    pub(super) fn shown(&self, place: &Place, user: bool, max_depth: usize) -> Shown {
        match place {
            Place::Broken => Shown::Row("[broken]"),
            Place::Untrusted => Shown::Row("[untrusted]"),
            Place::Worker => Shown::Row("[worker]"),
            Place::Stack {
                frames,
                leaf,
                category,
            } => {
                let visible = self.visible(frames, user);
                if visible.is_empty() {
                    return Shown::Row("[no user frame]");
                }
                // 葉のエントリやCの関数は、最も内側のフレームの呼び出し点のものなので、そのフレームを落とすと
                // 葉も落とす
                let keeps_leaf = !user || self.rows.function(frames[0].function).user;
                let (frames, elided_at) = root_first(&visible, max_depth);
                Shown::Stack {
                    frames,
                    elided_at,
                    leaf: leaf.clone().filter(|_| keeps_leaf),
                    category: *category,
                }
            }
        }
    }
}

/// `shown`の結果。
pub(super) enum Shown {
    /// 1つのフレームだけの、特別な行。
    Row(&'static str),
    Stack {
        /// 根から葉の順で、直接の再帰は繰り返しの数だけ並ぶ。
        frames: Vec<Frame>,
        /// 上限で中を省いたとき、省いた所の位置。この位置に省略を示すフレーム`[...]`が入る。
        elided_at: Option<usize>,
        leaf: Option<Leaf>,
        category: Category,
    },
}

/// スタックの省略を示すフレームの名前。
pub(super) const ELIDED: &str = "[...]";

/// 1つのスタックに並べるフレームの数の上限。採取が辿る鎖の長さの上限と同じである (docs/spec/profile.mdの「制限」)。
/// 壊れたファイルの繰り返しの数が、書き出しの大きさを決めないようにする。
pub(super) const MAX_DEPTH: usize = 4_000_000;

/// 内側から外側の順のフレームを、根から葉の順にする。物理的なフレームは、繰り返しの数だけ繰り返す。並べると
/// `max_depth`を超えるなら、根の側の`(max_depth - 1) / 2`個と最も内側の残りを残し、間を省く。省いた位置を返す
/// (そこに`ELIDED`のフレームが入るので、全体で`max_depth`を超えない)。
fn root_first(frames: &[Frame], max_depth: usize) -> (Vec<Frame>, Option<usize>) {
    let mut groups: Vec<&[Frame]> = Vec::new();
    let mut start = 0;
    for end in 1..=frames.len() {
        if end == frames.len() || frames[end].physical != frames[start].physical {
            groups.push(&frames[start..end]);
            start = end;
        }
    }
    let total = groups.iter().fold(0usize, |sum, group| {
        sum.saturating_add(group.len().saturating_mul(group[0].count.max(1) as usize))
    });
    // `from_root`なら根の側から`n`個を根から葉の順に、そうでなければ最も内側の側から`n`個を内側から外側の順に返す
    let take = |n: usize, from_root: bool| {
        let mut out: Vec<Frame> = Vec::new();
        let ordered: Vec<&[Frame]> = if from_root {
            groups.iter().rev().copied().collect()
        } else {
            groups.clone()
        };
        'groups: for group in ordered {
            for _ in 0..group[0].count.max(1) {
                for index in 0..group.len() {
                    if out.len() >= n {
                        break 'groups;
                    }
                    out.push(if from_root {
                        group[group.len() - 1 - index]
                    } else {
                        group[index]
                    });
                }
            }
        }
        out
    };
    if total <= max_depth {
        return (take(total, true), None);
    }
    let head = max_depth.saturating_sub(1) / 2;
    let tail = max_depth.saturating_sub(1) - head;
    let mut out = take(head, true);
    let mut back = take(tail, false);
    back.reverse();
    out.extend(back);
    (out, Some(head))
}

/// 表の行の名前。関数の行か、ほかの行である。
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Key {
    Function(usize),
    Line(usize, Option<usize>),
    Special(&'static str),
}

#[derive(Debug, Default, Clone)]
struct Row {
    own: u64,
    total: u64,
    /// `--split`の下の行、または役割の表の役割ごとの刻み。
    parts: BTreeMap<String, u64>,
    categories: BTreeMap<Category, u64>,
}

/// 集めた刻み。
struct Tally {
    rows: HashMap<Key, Row>,
    categories: BTreeMap<Category, u64>,
    samples: u64,
    rooted: u64,
    trusted: u64,
    restored: u64,
}

impl Tally {
    fn add(&mut self, key: Key, ticks: u64) -> &mut Row {
        let row = self.rows.entry(key).or_default();
        row.own = row.own.saturating_add(ticks);
        row
    }
}

/// 読んだプロファイルの表。最初の行は総計、割合と数である。
pub fn report(recorded: &Recorded, options: &Options) -> String {
    let accounting = account(recorded);
    let mut attributor = Attributor::new(recorded);
    let mut cache: HashMap<usize, Attribution> = HashMap::new();
    let mut tally = Tally {
        rows: HashMap::new(),
        categories: BTreeMap::new(),
        samples: 0,
        rooted: 0,
        trusted: 0,
        restored: 0,
    };
    for weighed in &accounting.samples {
        let attribution = cache
            .entry(weighed.sample)
            .or_insert_with(|| attributor.attribute(&recorded.samples[weighed.sample]));
        tally.samples = tally.samples.saturating_add(1);
        tally.rooted = tally.rooted.saturating_add(u64::from(attribution.rooted));
        tally.trusted = tally.trusted.saturating_add(u64::from(attribution.trusted));
        tally.restored = tally
            .restored
            .saturating_add(u64::from(attribution.restored));
        let ticks = weighed.ticks;
        match &attribution.place {
            Place::Broken => _ = tally.add(Key::Special("[broken]"), ticks),
            Place::Untrusted => _ = tally.add(Key::Special("[untrusted]"), ticks),
            Place::Worker => _ = tally.add(Key::Special("[worker]"), ticks),
            Place::Stack {
                frames,
                leaf,
                category,
            } => {
                let category_total = tally.categories.entry(*category).or_default();
                *category_total = category_total.saturating_add(ticks);
                let shown = attributor.visible(frames, options.user);
                let Some(own) = shown.first() else {
                    tally
                        .add(Key::Special("[no user frame]"), ticks)
                        .categories
                        .entry(*category)
                        .and_modify(|sum| *sum = sum.saturating_add(ticks))
                        .or_insert(ticks);
                    continue;
                };
                let key = match options.by {
                    By::Line => Key::Line(own.function, own.line),
                    _ => Key::Function(own.function),
                };
                let row = tally.add(key, ticks);
                let sum = row.categories.entry(*category).or_default();
                *sum = sum.saturating_add(ticks);
                if options.split {
                    let mut parts = vec![format!("symbol {}", attributor.rows.symbol(own.symbol))];
                    if let Some(leaf) = leaf {
                        parts.push(leaf.label());
                    }
                    for part in parts {
                        let sum = row.parts.entry(part).or_default();
                        *sum = sum.saturating_add(ticks);
                    }
                }
                if options.by == By::Function {
                    let mut seen = HashSet::new();
                    for frame in &shown {
                        if seen.insert(frame.function) {
                            let row = tally.rows.entry(Key::Function(frame.function)).or_default();
                            row.total = row.total.saturating_add(ticks);
                        }
                    }
                }
            }
        }
    }
    let workers = &accounting.workers;
    let lost = saturating_sum(workers.values().map(|worker| worker.lost));
    let unsampled = saturating_sum(workers.values().map(|worker| worker.unsampled));
    tally.add(Key::Special("[lost]"), lost);
    tally.add(Key::Special("[unsampled]"), unsampled);
    let mut out = String::new();
    header(&mut out, recorded, &accounting, &tally);
    let time = |ticks: u64| ms(recorded, ticks);
    let run = accounting.run();
    let share = |ticks: u64| percent(ticks, run);
    let names = |key: &Key| -> String {
        match key {
            Key::Function(index) => attributor.rows.function(*index).name.clone(),
            Key::Line(function, Some(line)) => {
                let (path, line) = attributor.rows.line(*line);
                format!(
                    "{path}:{line}  {}",
                    attributor.rows.function(*function).name
                )
            }
            Key::Line(function, None) => {
                format!("{}  (no line)", attributor.rows.function(*function).name)
            }
            Key::Special(name) => name.to_string(),
        }
    };
    // 特別な行は時間のあるときだけ出す。行は時間で並べ、同じなら名前、読み込み、行の鍵の順に並べるので、出力は
    // いつも同じになる
    let mut rows: Vec<(String, Key, Row)> = tally
        .rows
        .iter()
        .filter(|(key, row)| !matches!(key, Key::Special(_)) || row.own > 0)
        .map(|(key, row)| {
            let mut row = row.clone();
            if matches!(key, Key::Special(_)) {
                row.total = row.own;
            }
            (names(key), key.clone(), row)
        })
        .collect();
    let load = |key: &Key| match key {
        Key::Function(function) | Key::Line(function, _) => {
            Some(attributor.rows.function(*function).load)
        }
        Key::Special(_) => None,
    };
    rows.sort_by(|a, b| {
        b.2.own
            .cmp(&a.2.own)
            .then(b.2.total.cmp(&a.2.total))
            .then(a.0.cmp(&b.0))
            .then(load(&a.1).cmp(&load(&b.1)))
            .then(a.1.cmp(&b.1))
    });
    let rows = top(rows, options.top);
    out.push('\n');
    match options.by {
        By::Function => {
            let _ = writeln!(
                out,
                "{:>10} {:>6} {:>10} {:>6}  function",
                "self ms", "%", "total ms", "%"
            );
            for (name, _, row) in &rows {
                let _ = writeln!(
                    out,
                    "{:>10} {:>6} {:>10} {:>6}  {name}",
                    time(row.own),
                    share(row.own),
                    time(row.total),
                    share(row.total)
                );
                for (part, ticks) in &row.parts {
                    let _ = writeln!(
                        out,
                        "{:>10} {:>6} {:>10} {:>6}    {part}",
                        time(*ticks),
                        share(*ticks),
                        "",
                        ""
                    );
                }
            }
        }
        By::Line => {
            let _ = writeln!(out, "{:>10} {:>6}  line", "self ms", "%");
            for (name, _, row) in &rows {
                let _ = writeln!(out, "{:>10} {:>6}  {name}", time(row.own), share(row.own));
                for (part, ticks) in &row.parts {
                    let _ = writeln!(out, "{:>10} {:>6}    {part}", time(*ticks), share(*ticks));
                }
            }
        }
        By::Role => {
            let _ = writeln!(out, "{:>10} {:>6}  role", "self ms", "%");
            for (category, ticks) in &tally.categories {
                let _ = writeln!(
                    out,
                    "{:>10} {:>6}  {}",
                    time(*ticks),
                    share(*ticks),
                    category.name()
                );
            }
            for (name, key, row) in &rows {
                if matches!(key, Key::Special(_)) && row.categories.is_empty() {
                    let _ = writeln!(out, "{:>10} {:>6}  {name}", time(row.own), share(row.own));
                }
            }
            out.push('\n');
            let _ = writeln!(out, "{:>10} {:>6}  function / role", "self ms", "%");
            for (name, key, row) in &rows {
                if matches!(key, Key::Special(_)) && row.categories.is_empty() {
                    continue;
                }
                let _ = writeln!(out, "{:>10} {:>6}  {name}", time(row.own), share(row.own));
                for (category, ticks) in &row.categories {
                    let _ = writeln!(
                        out,
                        "{:>10} {:>6}    {}",
                        time(*ticks),
                        share(*ticks),
                        category.name()
                    );
                }
            }
        }
        By::Worker => worker_table(&mut out, recorded, &accounting),
    }
    out
}

/// `--top N`の行。特別な行は残し、フレームの行のうち最初のN行より後のものは、1つの行`[K other rows]`にまとめる。
/// だから`--top`の表も、足すと`RUN`の時間になる (docs/spec/profile.mdの「道具の表示」)。
fn top(rows: Vec<(String, Key, Row)>, top: Option<usize>) -> Vec<(String, Key, Row)> {
    let Some(top) = top else {
        return rows;
    };
    let mut kept = Vec::new();
    let mut other = Row::default();
    let mut shown = 0usize;
    let mut others = 0usize;
    for (name, key, row) in rows {
        if matches!(key, Key::Special(_)) || shown < top {
            shown += usize::from(!matches!(key, Key::Special(_)));
            kept.push((name, key, row));
            continue;
        }
        others += 1;
        other.own = other.own.saturating_add(row.own);
        for (category, ticks) in row.categories {
            let sum = other.categories.entry(category).or_default();
            *sum = sum.saturating_add(ticks);
        }
    }
    if others > 0 {
        other.total = other.own;
        kept.push((
            format!("[{}]", counted(others, "other row")),
            Key::Special("[other rows]"),
            other,
        ));
    }
    kept
}

/// workerの番号ごとの、状態ごとの時間。`RUN`の時間のうち、`lost`の増えた間と採取のない間も別に出す。
fn worker_table(out: &mut String, recorded: &Recorded, accounting: &Accounting) {
    let mut states: Vec<u8> = accounting
        .workers
        .values()
        .flat_map(|worker| worker.states.keys().copied())
        .collect();
    states.push(eml_prof::RUN);
    states.sort_unstable();
    states.dedup();
    let name = |state: u8| {
        recorded
            .states
            .get(usize::from(state))
            .cloned()
            .unwrap_or_else(|| format!("state {state}"))
    };
    let _ = write!(out, "{:>6}", "worker");
    for &state in &states {
        let _ = write!(out, " {:>10}", format!("{} ms", name(state)));
    }
    let _ = writeln!(out, " {:>10} {:>14}", "lost ms", "unsampled ms");
    for (id, worker) in &accounting.workers {
        let _ = write!(out, "{id:>6}");
        for &state in &states {
            let ticks = if state == eml_prof::RUN {
                worker.run()
            } else {
                worker.states.get(&state).copied().unwrap_or(0)
            };
            let _ = write!(out, " {:>10}", ms(recorded, ticks));
        }
        let _ = writeln!(
            out,
            " {:>10} {:>14}",
            ms(recorded, worker.lost),
            ms(recorded, worker.unsampled)
        );
    }
}

fn header(out: &mut String, recorded: &Recorded, accounting: &Accounting, tally: &Tally) {
    let run = accounting.run();
    let registrations = recorded.registrations.len();
    let _ = writeln!(
        out,
        "profile: {} {} at {} Hz, run time {} ms over {} ({})",
        recorded.arch,
        recorded.os,
        recorded.hz,
        ms(recorded, run),
        counted(accounting.workers.len(), "worker"),
        [
            counted(registrations, "registration"),
            counted(recorded.loads.len(), "load"),
        ]
        .join(", ")
    );
    let samples = tally.samples;
    let _ = writeln!(
        out,
        "samples: {samples}, rooted {}, trusted {}, broken {}, untrusted {}, restored {}",
        percent(tally.rooted, samples),
        percent(tally.trusted, samples),
        percent(samples - tally.rooted, samples),
        percent(tally.rooted - tally.trusted, samples),
        percent(tally.restored, samples)
    );
    // 登録の`lost`は増える一方なので、最も大きい値がその登録の失った採取の数である
    let mut lost_counts: HashMap<u64, u64> = HashMap::new();
    for registration in &recorded.registrations {
        for event in &registration.events {
            if let super::read::EventKind::Sample(index) = event.kind {
                let lost = lost_counts.entry(registration.reg).or_default();
                *lost = (*lost).max(recorded.samples[index].lost);
            }
        }
    }
    let lost = saturating_sum(lost_counts.values().copied());
    let workers = accounting.workers.values();
    let lost_time = saturating_sum(workers.clone().map(|worker| worker.lost));
    let unsampled = saturating_sum(workers.map(|worker| worker.unsampled));
    let (foreign, unregistered) = recorded
        .last_beat
        .map_or((0, 0), |(_, foreign, unregistered)| (foreign, unregistered));
    let _ = writeln!(
        out,
        "counts: lost {lost} ({} ms), unsampled {} ms, foreign {foreign}, unregistered {unregistered}",
        ms(recorded, lost_time),
        ms(recorded, unsampled)
    );
    match recorded.stop {
        Some(Stop::End) | None => {}
        Some(Stop::Truncated) => {
            let _ = writeln!(out, "note: the file ends in a truncated record");
        }
        Some(Stop::Malformed | Stop::Unknown(_)) => {
            let _ = writeln!(
                out,
                "note: the file ends in a record that cannot be read; the records before it are used"
            );
        }
    }
}

/// 飽和する和。どの記録の列でも道具がpanicしないように、表の和はどれもこれで取る。
fn saturating_sum(values: impl Iterator<Item = u64>) -> u64 {
    values.fold(0, u64::saturating_add)
}

/// 刻みの数をミリ秒で書く。
fn ms(recorded: &Recorded, ticks: u64) -> String {
    let ns = u128::from(ticks) * u128::from(recorded.period_ns());
    format!("{}.{}", ns / 1_000_000, ns % 1_000_000 / 100_000)
}

/// `n`と、1でなければ複数の形の名詞。
fn counted(n: usize, noun: &str) -> String {
    if n == 1 {
        format!("1 {noun}")
    } else {
        format!("{n} {noun}s")
    }
}

/// 千分率を四捨五入した百分率。
fn percent(part: u64, whole: u64) -> String {
    if whole == 0 {
        return "0.0%".to_string();
    }
    let tenths = (u128::from(part) * 2000 / u128::from(whole)).div_ceil(2);
    format!("{}.{}%", tenths / 10, tenths % 10)
}
