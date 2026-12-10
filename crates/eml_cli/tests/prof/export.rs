use std::collections::BTreeMap;

use eml_cli::prof::export;
use eml_prof::record::{Header, MAGIC, Record, VERSION};

use super::report::{
    ROOT, RUN, RUNTIME, Stream, fib_sample, glue, main_calls, main_enters, mixed, program, sample,
    stream,
};

/// 道具の書く形式の版。Firefox Profilerの`PROCESSED_PROFILE_VERSION`である。
const PROCESSED_PROFILE_VERSION: u64 = 79;

/// 検査に要る分だけの、JSONの読み手。数は`f64`で読む。
#[derive(Debug, Clone, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Array(Vec<Json>),
    Object(BTreeMap<String, Json>),
}

impl Json {
    fn parse(text: &str) -> Json {
        let mut parser = Parser {
            rest: text.as_bytes(),
        };
        let value = parser.value();
        parser.space();
        assert!(parser.rest.is_empty(), "trailing text after the value");
        value
    }

    fn get(&self, key: &str) -> &Json {
        match self {
            Json::Object(map) => map.get(key).unwrap_or_else(|| panic!("no key {key}")),
            other => panic!("{other:?} is not an object"),
        }
    }

    fn at(&self, index: usize) -> &Json {
        &self.array()[index]
    }

    fn array(&self) -> &[Json] {
        match self {
            Json::Array(items) => items,
            other => panic!("{other:?} is not an array"),
        }
    }

    fn num(&self) -> f64 {
        match self {
            Json::Num(number) => *number,
            other => panic!("{other:?} is not a number"),
        }
    }

    fn index(&self) -> usize {
        self.num() as usize
    }

    fn str(&self) -> &str {
        match self {
            Json::Str(text) => text,
            other => panic!("{other:?} is not a string"),
        }
    }
}

struct Parser<'a> {
    rest: &'a [u8],
}

impl Parser<'_> {
    fn space(&mut self) {
        while let [b' ' | b'\n' | b'\r' | b'\t', rest @ ..] = self.rest {
            self.rest = rest;
        }
    }

    fn eat(&mut self, byte: u8) {
        self.space();
        assert_eq!(self.rest.first(), Some(&byte), "expected {}", byte as char);
        self.rest = &self.rest[1..];
    }

    fn word(&mut self, word: &str, value: Json) -> Json {
        assert!(self.rest.starts_with(word.as_bytes()), "expected {word}");
        self.rest = &self.rest[word.len()..];
        value
    }

    fn value(&mut self) -> Json {
        self.space();
        match self.rest.first().copied() {
            Some(b'{') => {
                self.eat(b'{');
                let mut map = BTreeMap::new();
                self.space();
                if self.rest.first() == Some(&b'}') {
                    self.eat(b'}');
                    return Json::Object(map);
                }
                loop {
                    self.space();
                    let key = self.string();
                    self.eat(b':');
                    let value = self.value();
                    assert!(
                        map.insert(key.clone(), value).is_none(),
                        "duplicate key {key}"
                    );
                    self.space();
                    match self.rest.first() {
                        Some(b',') => self.eat(b','),
                        _ => break,
                    }
                }
                self.eat(b'}');
                Json::Object(map)
            }
            Some(b'[') => {
                self.eat(b'[');
                let mut items = Vec::new();
                self.space();
                if self.rest.first() == Some(&b']') {
                    self.eat(b']');
                    return Json::Array(items);
                }
                loop {
                    items.push(self.value());
                    self.space();
                    match self.rest.first() {
                        Some(b',') => self.eat(b','),
                        _ => break,
                    }
                }
                self.eat(b']');
                Json::Array(items)
            }
            Some(b'"') => Json::Str(self.string()),
            Some(b't') => self.word("true", Json::Bool(true)),
            Some(b'f') => self.word("false", Json::Bool(false)),
            Some(b'n') => self.word("null", Json::Null),
            Some(_) => {
                let end = self
                    .rest
                    .iter()
                    .position(|byte| {
                        !matches!(byte, b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')
                    })
                    .unwrap_or(self.rest.len());
                let text = std::str::from_utf8(&self.rest[..end]).unwrap();
                let number = text
                    .parse()
                    .unwrap_or_else(|_| panic!("bad number {text:?}"));
                self.rest = &self.rest[end..];
                Json::Num(number)
            }
            None => panic!("the text ends inside a value"),
        }
    }

    fn string(&mut self) -> String {
        self.eat(b'"');
        let mut out = Vec::new();
        loop {
            let byte = *self.rest.first().expect("the text ends inside a string");
            self.rest = &self.rest[1..];
            match byte {
                b'"' => break,
                b'\\' => {
                    let escape = *self.rest.first().unwrap();
                    self.rest = &self.rest[1..];
                    match escape {
                        b'"' | b'\\' | b'/' => out.push(escape),
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'u' => {
                            let hex = std::str::from_utf8(&self.rest[..4]).unwrap();
                            let code = u32::from_str_radix(hex, 16).unwrap();
                            self.rest = &self.rest[4..];
                            let ch = char::from_u32(code).expect("a lone surrogate");
                            out.extend_from_slice(ch.to_string().as_bytes());
                        }
                        other => panic!("bad escape \\{}", other as char),
                    }
                }
                // JSONの文字列に、制御文字をそのまま書いてはならない
                byte if byte < 0x20 => panic!("a raw control character {byte:#x} in a string"),
                byte => out.push(byte),
            }
        }
        String::from_utf8(out).expect("the string is not UTF-8")
    }
}

fn exported(stream: &Stream) -> (String, Json) {
    let text = export(&stream.read());
    let json = Json::parse(&text);
    (text, json)
}

/// 表の列がすべて同じ長さで、どの添字も表の中を指し、スタックの表は親が先に来る順である。Firefox Profilerが
/// 読み込むときに頼る約束で、書き手がこれを破ると、画面が空になる。
fn check_tables(json: &Json) {
    let shared = json.get("shared");
    let strings = shared.get("stringArray").array().len();
    let table = |name: &str, columns: &[&str]| {
        let table = shared.get(name);
        let length = table.get("length").index();
        for column in columns {
            assert_eq!(table.get(column).array().len(), length, "{name}.{column}");
        }
        length
    };
    let stacks = table("stackTable", &["frame", "prefixOffset"]);
    let frames = table(
        "frameTable",
        &[
            "flags",
            "address",
            "lib",
            "category",
            "subcategory",
            "func",
            "nativeSymbol",
            "innerWindowID",
            "line",
            "column",
            "originalLocation",
        ],
    );
    let funcs = table(
        "funcTable",
        &[
            "flags",
            "name",
            "resource",
            "source",
            "lineNumber",
            "columnNumber",
            "originalLocation",
        ],
    );
    let categories = json.get("meta").get("categories").array().len();
    for (index, offset) in shared
        .get("stackTable")
        .get("prefixOffset")
        .array()
        .iter()
        .enumerate()
    {
        assert!(offset.index() <= index, "stack {index} has a later parent");
    }
    for frame in shared.get("stackTable").get("frame").array() {
        assert!(frame.index() < frames);
    }
    let frame_table = shared.get("frameTable");
    for index in 0..frames {
        assert!(frame_table.get("func").at(index).index() < funcs);
        assert!(frame_table.get("category").at(index).index() < categories);
    }
    for name in shared.get("funcTable").get("name").array() {
        assert!(name.index() < strings);
    }
    for thread in json.get("threads").array() {
        let samples = thread.get("samples");
        let length = samples.get("length").index();
        for column in ["stack", "time", "weight"] {
            assert_eq!(
                samples.get(column).array().len(),
                length,
                "samples.{column}"
            );
        }
        for stack in samples.get("stack").array() {
            assert!(stack.index() < stacks);
        }
        let times: Vec<f64> = samples.get("time").array().iter().map(Json::num).collect();
        assert!(times.is_sorted(), "sample times go backwards");
    }
}

/// 登録ごとのスレッドが1つあり、版と表の形が読み込む側の約束どおりである。`End`のある登録は`unregisterTime`を持ち、
/// ない登録は`null`である。
#[test]
fn the_json_parses_and_has_one_thread_per_registration() {
    let (_, json) = exported(&mixed());
    let meta = json.get("meta");
    assert_eq!(
        meta.get("preprocessedProfileVersion").num() as u64,
        PROCESSED_PROFILE_VERSION
    );
    assert_eq!(meta.get("interval").num(), 1.0);
    check_tables(&json);
    let threads = json.get("threads").array();
    assert_eq!(threads.len(), 2);
    let names: Vec<&str> = threads
        .iter()
        .map(|thread| thread.get("name").str())
        .collect();
    assert_eq!(names, ["worker 0", "worker 1"]);
    assert_eq!(threads[0].get("registerTime").num(), 0.0);
    assert_eq!(threads[0].get("unregisterTime").num(), 12.0);
    assert_eq!(threads[1].get("registerTime").num(), 0.0);
    assert_eq!(threads[1].get("unregisterTime"), &Json::Null);
    // 採取は、重みを持つものだけがスレッドに入る。`lost`の増えた採取の重みは0である
    let weights = |thread: &Json| -> Vec<f64> {
        thread
            .get("samples")
            .get("weight")
            .array()
            .iter()
            .map(Json::num)
            .collect()
    };
    assert_eq!(weights(&threads[0]), [1.0, 2.0, 1.0, 6.0]);
    assert_eq!(weights(&threads[1]), [2.0, 3.0, 1.0, 1.0]);
}

/// workerの番号が同じ登録は、別のスレッドである。始まりの順に並ぶ。
#[test]
fn registrations_of_one_id_are_separate_threads() {
    let mut stream = stream();
    stream
        .start(0, 0, 3, RUN)
        .end(5, 0)
        .start(8, 1, 3, RUN)
        .sample(fib_sample(9, 1))
        .beat(10);
    let (_, json) = exported(&stream);
    check_tables(&json);
    let threads = json.get("threads").array();
    assert_eq!(threads.len(), 2);
    for thread in threads {
        assert_eq!(thread.get("name").str(), "worker 3");
    }
    assert_eq!(threads[0].get("samples").get("length").index(), 0);
    assert_eq!(threads[1].get("samples").get("length").index(), 1);
    assert_eq!(threads[0].get("unregisterTime").num(), 5.0);
    assert_eq!(threads[1].get("registerTime").num(), 8.0);
    assert_eq!(threads[1].get("unregisterTime"), &Json::Null);
    assert_ne!(threads[0].get("tid"), threads[1].get("tid"));
}

/// 採取のカテゴリは役割で、補助の関数の中の時間は`glue`である。スタックの最も内側のフレームがその採取のカテゴリを
/// 持つ。
#[test]
fn categories_are_the_roles() {
    let mut stream = stream();
    let calls = main_enters("eml_x_Println");
    stream
        .start(0, 0, 0, RUN)
        .sample(fib_sample(1, 0))
        .sample(sample(2, 0, RUNTIME, &[calls, ROOT]))
        .sample(sample(3, 0, glue("eml$apply"), &[main_calls(), ROOT]));
    let (_, json) = exported(&stream);
    check_tables(&json);
    let names: Vec<&str> = json
        .get("meta")
        .get("categories")
        .array()
        .iter()
        .map(|category| category.get("name").str())
        .collect();
    assert_eq!(
        names,
        [
            "other", "code", "call", "alloc", "rc", "box", "ev", "yield", "check", "glue"
        ]
    );
    let shared = json.get("shared");
    let funcs = shared.get("funcTable").get("name");
    let strings = shared.get("stringArray");
    let leaf = |sample: usize| -> (String, &str) {
        let stack = json
            .get("threads")
            .at(0)
            .get("samples")
            .get("stack")
            .at(sample)
            .index();
        let frame = shared.get("stackTable").get("frame").at(stack).index();
        let func = shared.get("frameTable").get("func").at(frame).index();
        let category = shared.get("frameTable").get("category").at(frame).index();
        let name = strings.at(funcs.at(func).index()).str().to_string();
        (name, names[category])
    };
    assert_eq!(leaf(0), ("fib".to_string(), "code"));
    assert_eq!(leaf(1), ("eml_x_Println [Row]".to_string(), "call"));
    assert_eq!(leaf(2), ("main".to_string(), "glue"));
}

/// 文字列の中の引用符、バックスラッシュ、制御文字は、JSONの文字列として書き出され、UTF-8の文字はそのまま残る。
#[test]
fn strings_are_escaped() {
    let os = "li\"nu\\x\n\t\u{1}é";
    let mut stream = Stream(MAGIC.to_vec());
    stream.push(Record::Header(Header {
        version: VERSION,
        arch: "x86_64",
        os,
        hz: 1000,
        origin: 0,
        width: 8,
        states: vec!["run", "idle", "join", "park"],
        images: None,
    }));
    stream
        .load(program())
        .start(0, 0, 0, RUN)
        .sample(fib_sample(1, 0));
    let (text, json) = exported(&stream);
    assert_eq!(json.get("meta").get("oscpu").str(), os);
    assert!(text.contains(r#"li\"nu\\x\n\t\u0001é"#), "{text}");
    assert!(
        !text.trim_end().chars().any(|ch| ch < ' '),
        "a raw control character"
    );
}
