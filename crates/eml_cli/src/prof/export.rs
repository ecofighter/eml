//! `eml prof export`のJSON (docs/spec/profile.mdの「道具の表示」)。Firefox Profilerが読み込む、processed profileの
//! 形式である。依存を増やさないので、JSONは自分で書く。

use std::collections::HashMap;
use std::fmt::Write as _;

use eml_native::Role;

use super::account::account;
use super::read::{EventKind, Recorded};
use super::report::{Attributor, Category, ELIDED, MAX_DEPTH, ROLES, Shown};

/// 書く形式の版。Firefox Profilerの`PROCESSED_PROFILE_VERSION` (`src/app-logic/constants.ts`) で、読み込む側が
/// 知る版より大きいと読み込まれない。
pub const PROCESSED_PROFILE_VERSION: u32 = 79;

/// `meta.version`。processed profileが元にしたGeckoの形式の版 (`GECKO_PROFILE_VERSION`) で、読み込む側は
/// processed profileの版だけを見る。
const GECKO_PROFILE_VERSION: u32 = 38;

/// JSONの値。
enum Json {
    Null,
    Bool(bool),
    /// 書いたままの数。
    Num(String),
    Str(String),
    Array(Vec<Json>),
    Object(Vec<(&'static str, Json)>),
}

impl Json {
    fn int(value: impl Into<u64>) -> Json {
        Json::Num(value.into().to_string())
    }

    fn ints(values: impl IntoIterator<Item = usize>) -> Json {
        Json::Array(
            values
                .into_iter()
                .map(|value| Json::Num(value.to_string()))
                .collect(),
        )
    }

    fn strs<'a>(values: impl IntoIterator<Item = &'a str>) -> Json {
        Json::Array(
            values
                .into_iter()
                .map(|value| Json::Str(value.to_string()))
                .collect(),
        )
    }

    fn write(&self, out: &mut String) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
            Json::Num(text) => out.push_str(text),
            Json::Str(text) => string(out, text),
            Json::Array(items) => {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    item.write(out);
                }
                out.push(']');
            }
            Json::Object(fields) => {
                out.push('{');
                for (index, (key, value)) in fields.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    string(out, key);
                    out.push(':');
                    value.write(out);
                }
                out.push('}');
            }
        }
    }
}

/// JSONの文字列。引用符、バックスラッシュ、制御文字を書き換える。ほかの文字はUTF-8のまま書く。
fn string(out: &mut String, text: &str) {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if ch < ' ' => {
                let _ = write!(out, "\\u{:04x}", u32::from(ch));
            }
            ch => out.push(ch),
        }
    }
    out.push('"');
}

/// 刻みの数のミリ秒。1刻みはナノ秒の整数なので、小数は正確に書ける。
fn ms(ticks: u64, period_ns: u64) -> Json {
    let ns = u128::from(ticks) * u128::from(period_ns);
    let (whole, fraction) = (ns / 1_000_000, ns % 1_000_000);
    if fraction == 0 {
        return Json::Num(whole.to_string());
    }
    let fraction = format!("{fraction:06}");
    Json::Num(format!("{whole}.{}", fraction.trim_end_matches('0')))
}

/// 役割のカテゴリの番号。0は役割に当たらない行 (`[broken]`など) の`other`である。
fn category_index(category: Category) -> usize {
    match category {
        Category::Role(number) => 1 + usize::from(number),
        Category::Glue => 1 + ROLES.len(),
    }
}

/// カテゴリの色。`grey`は既定のカテゴリ`other`だけが持つ。
const COLORS: [&str; 10] = [
    "grey",
    "blue",
    "lightblue",
    "orange",
    "purple",
    "yellow",
    "magenta",
    "brown",
    "red",
    "darkgrey",
];

fn categories() -> Json {
    let names = std::iter::once("other")
        .chain((0..ROLES.len() as u8).map(|number| Category::Role(number).name()))
        .chain([Category::Glue.name()]);
    Json::Array(
        names
            .zip(COLORS)
            .map(|(name, color)| {
                Json::Object(vec![
                    ("name", Json::Str(name.to_string())),
                    ("color", Json::Str(color.to_string())),
                    ("subcategories", Json::strs(["Other"])),
                ])
            })
            .collect(),
    )
}

#[derive(Hash, PartialEq, Eq)]
enum FuncKey {
    /// `Rows`の関数の行。
    Function(usize),
    /// 特別な行と葉の名前。
    Label(String),
}

/// 全スレッドで共有する表。
#[derive(Default)]
struct Tables {
    strings: Vec<String>,
    by_string: HashMap<String, usize>,
    funcs: HashMap<FuncKey, usize>,
    func_names: Vec<usize>,
    /// 関数、行、カテゴリごとのフレーム。
    frames: HashMap<(usize, Option<u32>, usize), usize>,
    frame_flags: Vec<u8>,
    frame_category: Vec<usize>,
    frame_func: Vec<usize>,
    frame_line: Vec<u32>,
    /// 親のスタックと、フレームごとのスタック。親は子より前にある。
    stacks: HashMap<(Option<usize>, usize), usize>,
    stack_frame: Vec<usize>,
    stack_prefix_offset: Vec<usize>,
}

/// `FrameFlag`のビット。
const HAS_CATEGORY: u8 = 1 << 2;
const HAS_LINE: u8 = 1 << 4;

impl Tables {
    fn string(&mut self, text: &str) -> usize {
        if let Some(&index) = self.by_string.get(text) {
            return index;
        }
        self.strings.push(text.to_string());
        self.by_string
            .insert(text.to_string(), self.strings.len() - 1);
        self.strings.len() - 1
    }

    fn func(&mut self, key: FuncKey, name: &str) -> usize {
        if let Some(&index) = self.funcs.get(&key) {
            return index;
        }
        let name = self.string(name);
        self.func_names.push(name);
        self.funcs.insert(key, self.func_names.len() - 1);
        self.func_names.len() - 1
    }

    fn frame(&mut self, func: usize, line: Option<u32>, category: usize) -> usize {
        if let Some(&index) = self.frames.get(&(func, line, category)) {
            return index;
        }
        self.frame_flags
            .push(HAS_CATEGORY | if line.is_some() { HAS_LINE } else { 0 });
        self.frame_category.push(category);
        self.frame_func.push(func);
        self.frame_line.push(line.unwrap_or(0));
        self.frames
            .insert((func, line, category), self.frame_func.len() - 1);
        self.frame_func.len() - 1
    }

    fn stack(&mut self, prefix: Option<usize>, frame: usize) -> usize {
        if let Some(&index) = self.stacks.get(&(prefix, frame)) {
            return index;
        }
        let index = self.stack_frame.len();
        self.stack_frame.push(frame);
        self.stack_prefix_offset
            .push(prefix.map_or(0, |prefix| index - prefix));
        self.stacks.insert((prefix, frame), index);
        index
    }

    fn json(&self) -> Json {
        let length = |count: usize| Json::Num(count.to_string());
        let frames = self.frame_func.len();
        let funcs = self.func_names.len();
        let zeros = |count: usize| Json::ints(std::iter::repeat_n(0, count));
        let empty = || Json::Array(Vec::new());
        Json::Object(vec![
            (
                "stackTable",
                Json::Object(vec![
                    ("frame", Json::ints(self.stack_frame.iter().copied())),
                    (
                        "prefixOffset",
                        Json::ints(self.stack_prefix_offset.iter().copied()),
                    ),
                    ("length", length(self.stack_frame.len())),
                ]),
            ),
            (
                "frameTable",
                Json::Object(vec![
                    (
                        "flags",
                        Json::ints(self.frame_flags.iter().map(|&flag| usize::from(flag))),
                    ),
                    ("address", zeros(frames)),
                    ("lib", zeros(frames)),
                    ("category", Json::ints(self.frame_category.iter().copied())),
                    ("subcategory", zeros(frames)),
                    ("func", Json::ints(self.frame_func.iter().copied())),
                    ("nativeSymbol", zeros(frames)),
                    ("innerWindowID", zeros(frames)),
                    (
                        "line",
                        Json::ints(self.frame_line.iter().map(|&line| line as usize)),
                    ),
                    ("column", zeros(frames)),
                    ("originalLocation", zeros(frames)),
                    ("length", length(frames)),
                ]),
            ),
            (
                "funcTable",
                Json::Object(vec![
                    ("flags", zeros(funcs)),
                    ("name", Json::ints(self.func_names.iter().copied())),
                    ("resource", zeros(funcs)),
                    ("source", zeros(funcs)),
                    ("lineNumber", zeros(funcs)),
                    ("columnNumber", zeros(funcs)),
                    ("originalLocation", zeros(funcs)),
                    ("length", length(funcs)),
                ]),
            ),
            (
                "resourceTable",
                Json::Object(vec![
                    ("length", length(0)),
                    ("name", empty()),
                    ("host", empty()),
                    ("type", empty()),
                ]),
            ),
            (
                "nativeSymbols",
                Json::Object(vec![
                    ("libIndex", empty()),
                    ("address", empty()),
                    ("name", empty()),
                    ("functionSize", empty()),
                    ("length", length(0)),
                ]),
            ),
            (
                "stringArray",
                Json::strs(self.strings.iter().map(String::as_str)),
            ),
            (
                "sources",
                Json::Object(vec![
                    ("length", length(0)),
                    ("id", empty()),
                    ("filename", empty()),
                    ("startLine", empty()),
                    ("startColumn", empty()),
                    ("sourceMapURL", empty()),
                    ("content", empty()),
                    ("generatedSource", empty()),
                ]),
            ),
            (
                "sourceLocationTable",
                Json::Object(vec![
                    ("source", empty()),
                    ("line", empty()),
                    ("column", empty()),
                    ("length", length(0)),
                ]),
            ),
        ])
    }
}

/// 1つのスレッドの採取。
#[derive(Default)]
struct Series {
    stack: Vec<usize>,
    time: Vec<Json>,
    weight: Vec<usize>,
}

/// Firefox Profilerのprocessed profile。スレッドは登録で、名前は`worker <id>`、始まりの順に並ぶ。`registerTime`と
/// `unregisterTime`は`Start`と`End`の時刻で、`End`のない登録の`unregisterTime`は`null`である。採取の重みは刻みの
/// 数で、`lost`の増えた間と採取のない間は採取にならないので書かない。
pub fn export(recorded: &Recorded) -> String {
    let period_ns = recorded.period_ns();
    let accounting = account(recorded);
    let mut attributor = Attributor::new(recorded);
    let mut tables = Tables::default();
    let call = category_index(Category::Role(Role::Call as u8));
    let mut stacks: HashMap<usize, usize> = HashMap::new();
    let mut series: HashMap<u64, Series> = HashMap::new();
    for weighed in &accounting.samples {
        if weighed.ticks == 0 {
            continue;
        }
        let stack = *stacks.entry(weighed.sample).or_insert_with(|| {
            let attribution = attributor.attribute(&recorded.samples[weighed.sample]);
            let shown = attributor.shown(&attribution.place, false, MAX_DEPTH);
            stack_of(&mut tables, &attributor, shown, call)
        });
        let thread = series.entry(weighed.reg).or_default();
        thread.stack.push(stack);
        thread.time.push(ms(weighed.tick, period_ns));
        thread
            .weight
            .push(usize::try_from(weighed.ticks).unwrap_or(usize::MAX));
    }
    let threads = recorded
        .registrations
        .iter()
        .map(|registration| {
            let series = series.remove(&registration.reg).unwrap_or_default();
            let ended = registration
                .events
                .iter()
                .find_map(|event| matches!(event.kind, EventKind::End).then_some(event.tick));
            let length = series.stack.len();
            Json::Object(vec![
                ("processType", Json::Str("default".to_string())),
                ("processStartupTime", Json::int(0u64)),
                ("processShutdownTime", Json::Null),
                ("registerTime", ms(registration.start, period_ns)),
                (
                    "unregisterTime",
                    ended.map_or(Json::Null, |tick| ms(tick, period_ns)),
                ),
                ("pausedRanges", Json::Array(Vec::new())),
                ("name", Json::Str(format!("worker {}", registration.id))),
                ("isMainThread", Json::Bool(false)),
                ("processName", Json::Str("eml".to_string())),
                ("pid", Json::Str("1".to_string())),
                ("tid", Json::int(registration.reg)),
                (
                    "samples",
                    Json::Object(vec![
                        ("stack", Json::ints(series.stack)),
                        ("time", Json::Array(series.time)),
                        ("weight", Json::ints(series.weight)),
                        ("weightType", Json::Str("samples".to_string())),
                        ("length", Json::Num(length.to_string())),
                    ]),
                ),
                (
                    "markers",
                    Json::Object(vec![
                        ("data", Json::Array(Vec::new())),
                        ("name", Json::Array(Vec::new())),
                        ("startTime", Json::Array(Vec::new())),
                        ("endTime", Json::Array(Vec::new())),
                        ("phase", Json::Array(Vec::new())),
                        ("category", Json::Array(Vec::new())),
                        ("length", Json::int(0u64)),
                    ]),
                ),
            ])
        })
        .collect();
    let meta = Json::Object(vec![
        ("interval", ms(1, period_ns)),
        ("startTime", Json::int(0u64)),
        ("processType", Json::int(0u64)),
        ("categories", categories()),
        ("product", Json::Str("eml".to_string())),
        ("stackwalk", Json::int(1u64)),
        ("debug", Json::Bool(false)),
        ("version", Json::int(GECKO_PROFILE_VERSION)),
        (
            "preprocessedProfileVersion",
            Json::int(PROCESSED_PROFILE_VERSION),
        ),
        ("abi", Json::Str(recorded.arch.clone())),
        ("oscpu", Json::Str(recorded.os.clone())),
        ("symbolicated", Json::Bool(true)),
        ("markerSchema", Json::Array(Vec::new())),
        ("usesOnlyOneStackType", Json::Bool(true)),
        ("sourceCodeIsNotOnSearchfox", Json::Bool(true)),
        ("keepProfileThreadOrder", Json::Bool(true)),
    ]);
    let profile = Json::Object(vec![
        ("meta", meta),
        ("libs", Json::Array(Vec::new())),
        ("shared", tables.json()),
        ("threads", Json::Array(threads)),
    ]);
    let mut out = String::new();
    profile.write(&mut out);
    out.push('\n');
    out
}

/// 採取の行き先のスタックの節。最も内側のフレームは採取のカテゴリを、その外のフレームは、呼び出し点の役割
/// `call`を持つ。
fn stack_of(tables: &mut Tables, attributor: &Attributor<'_>, shown: Shown, call: usize) -> usize {
    let rows = &attributor.rows;
    // (関数、名前、位置の行) を根から葉の順に並べる。名前は借りるので、深い再帰でも文字列を複製しない
    let mut path: Vec<(FuncKey, std::borrow::Cow<'_, str>, Option<u32>)> = Vec::new();
    let category = match shown {
        Shown::Row(name) => {
            path.push((FuncKey::Label(name.to_string()), name.into(), None));
            0
        }
        Shown::Stack {
            frames,
            elided_at,
            leaf,
            category,
        } => {
            for (index, frame) in frames.iter().enumerate() {
                if elided_at == Some(index) {
                    path.push((FuncKey::Label(ELIDED.to_string()), ELIDED.into(), None));
                }
                let function = rows.function(frame.function);
                let line = frame.line.map(|line| rows.line(line).1);
                path.push((
                    FuncKey::Function(frame.function),
                    function.name.as_str().into(),
                    line,
                ));
            }
            if elided_at == Some(frames.len()) {
                path.push((FuncKey::Label(ELIDED.to_string()), ELIDED.into(), None));
            }
            if let Some(leaf) = leaf {
                let label = leaf.label();
                path.push((FuncKey::Label(label.clone()), label.into(), None));
            }
            category_index(category)
        }
    };
    let last = path.len() - 1;
    let mut stack = None;
    for (index, (key, name, line)) in path.into_iter().enumerate() {
        let func = tables.func(key, &name);
        let frame = tables.frame(func, line, if index == last { category } else { call });
        stack = Some(tables.stack(stack, frame));
    }
    stack.expect("a stack has a frame")
}
