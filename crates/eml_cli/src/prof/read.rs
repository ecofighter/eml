//! プロファイルのファイルを、読み込みと登録ごとの記録の列に読む (docs/spec/profile.mdの「数え方」)。ファイルの単位は
//! 登録なので、記録は`reg`で分ける。workerの番号は`Start`だけが持つラベルである。

use std::collections::HashMap;
use std::fmt;

use eml_native::FnOrigins;
use eml_prof::record::{Reader, Record, Sample, Stop};

use super::load::Load;

/// 読んだプロファイル。
#[derive(Debug)]
pub struct Recorded {
    pub hz: u32,
    pub arch: String,
    pub os: String,
    /// 番号ごとの状態の名前。
    pub states: Vec<String>,
    /// 記録を始めたときの写像の`[start, end)`。OSが一覧を与えないときは`None`である。
    pub images: Option<Vec<(u64, u64)>>,
    pub loads: Vec<Load>,
    /// どの読み込みの記号も、番地の順に並べたもの。
    code: Vec<Code>,
    /// ファイルにある`Sample`。`Event`はこの添字で指す。
    pub samples: Vec<Sample>,
    /// `Start`の順の登録。
    pub registrations: Vec<Registration>,
    /// 最後の`Beat`の刻み、登録の見つからなかったか答えるシグナルのなかったSIGPROFの数、登録しないで動いた本体の数。
    pub last_beat: Option<(u64, u64, u64)>,
    /// 読み手が止まった理由。
    pub stop: Option<Stop>,
}

/// 1つの登録。1つのスレッドが`registered`の中にいた1回である。
#[derive(Debug, Clone)]
pub struct Registration {
    pub reg: u64,
    /// workerの番号。
    pub id: u32,
    pub start: u64,
    /// `Start`が読んだ状態。
    pub state: u8,
    /// `Start`より後の記録。ファイルの順である。
    pub events: Vec<Event>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Event {
    pub tick: u64,
    pub kind: EventKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    /// `Recorded.samples`の添字。
    Sample(usize),
    /// 繰り返した`Sample`の添字。
    Same(usize),
    State(u8),
    End,
}

impl EventKind {
    /// 書き留めた記録か。同じ刻みでは採取が先である。
    pub fn is_note(self) -> bool {
        matches!(self, EventKind::State(_) | EventKind::End)
    }
}

/// 番地の範囲`[address, end)`を持つ記号。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Code {
    pub address: u64,
    pub end: u64,
    pub load: usize,
    pub symbol: usize,
}

/// プロファイルとして読めない。`message`は`error: `の後に表示する。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unreadable {
    pub message: String,
}

impl fmt::Display for Unreadable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Unreadable {}

/// 記録の種類の名前。誤りのメッセージが記録を名指すのに使う。
fn kind(record: &Record<'_>) -> &'static str {
    match record {
        Record::Header(_) => "Header",
        Record::Load(_) => "Load",
        Record::Start(_) => "Start",
        Record::State(_) => "State",
        Record::Sample(_) => "Sample",
        Record::Same(_) => "Same",
        Record::End(_) => "End",
        Record::Beat(_) => "Beat",
    }
}

/// 登録の、読んでいる間の様子。
struct Open {
    index: usize,
    last_sample: Option<usize>,
    ended: bool,
}

/// `bytes`を読む。最初の記録は`Header`でなければならない。切れた末尾と壊れた末尾では止まり、それより前を使う。
/// 書き手の約束 (docs/spec/profile.mdの「ファイル」) を破る記録と、記号の重なる2つの読み込みは誤りである。
pub fn read(bytes: &[u8]) -> Result<Recorded, Unreadable> {
    let mut reader = Reader::new(bytes).map_err(|_| Unreadable {
        message: "not an eml profile".to_string(),
    })?;
    let header = match reader.next() {
        Some(Record::Header(header)) => header,
        Some(other) => {
            return Err(Unreadable {
                message: format!("record 1 ({}) is not a Header", kind(&other)),
            });
        }
        None => {
            return Err(Unreadable {
                message: "the profile has no Header record".to_string(),
            });
        }
    };
    if header.version != eml_prof::record::VERSION {
        return Err(Unreadable {
            message: format!("the profile's format version {} is unknown", header.version),
        });
    }
    let mut recorded = Recorded {
        hz: header.hz,
        arch: header.arch.to_string(),
        os: header.os.to_string(),
        states: header.states.iter().map(|name| name.to_string()).collect(),
        images: header.images.as_ref().map(|images| {
            images
                .iter()
                .map(|image| (image.start, image.end))
                .collect()
        }),
        loads: Vec::new(),
        code: Vec::new(),
        samples: Vec::new(),
        registrations: Vec::new(),
        last_beat: None,
        stop: None,
    };
    let mut open: HashMap<u64, Open> = HashMap::new();
    for (index, record) in reader.by_ref().enumerate() {
        // 番号は1から数え、`Header`が1である
        let number = index + 2;
        let name = kind(&record);
        let refuse = |why: &str| Unreadable {
            message: format!("record {number} ({name}): {why}"),
        };
        let (reg, tick, event) = match &record {
            Record::Header(_) => return Err(refuse("a second Header")),
            Record::Load(payload) => {
                let load = Load::decode(payload).map_err(|error| refuse(&error.to_string()))?;
                recorded
                    .add_load(load)
                    .map_err(|()| refuse("its symbols overlap those of an earlier Load"))?;
                continue;
            }
            Record::Beat(beat) => {
                recorded.last_beat = Some((beat.tick, beat.foreign, beat.unregistered));
                continue;
            }
            Record::Start(start) => {
                if open.contains_key(&start.reg) {
                    return Err(refuse(&format!(
                        "registration {} has a second Start",
                        start.reg
                    )));
                }
                open.insert(
                    start.reg,
                    Open {
                        index: recorded.registrations.len(),
                        last_sample: None,
                        ended: false,
                    },
                );
                recorded.registrations.push(Registration {
                    reg: start.reg,
                    id: start.id,
                    start: start.tick,
                    state: start.state,
                    events: Vec::new(),
                });
                continue;
            }
            Record::Sample(sample) => (sample.reg, sample.tick, None),
            Record::Same(same) => (same.reg, same.tick, Some(EventKind::Same(0))),
            Record::State(state) => (state.reg, state.tick, Some(EventKind::State(state.state))),
            Record::End(end) => (end.reg, end.tick, Some(EventKind::End)),
        };
        let Some(entry) = open.get_mut(&reg) else {
            return Err(refuse(&format!(
                "registration {reg} has no Start before it"
            )));
        };
        if entry.ended {
            return Err(refuse(&format!("registration {reg} has already ended")));
        }
        let event = match (event, record) {
            (None, Record::Sample(sample)) => {
                let at = recorded.samples.len();
                recorded.samples.push(sample);
                entry.last_sample = Some(at);
                EventKind::Sample(at)
            }
            // `Same`は同じ登録の直前の`Sample`を繰り返すので、それがなければ書き手の約束を破っている
            (Some(EventKind::Same(_)), _) => match entry.last_sample {
                Some(sample) => EventKind::Same(sample),
                None => {
                    return Err(refuse(&format!(
                        "registration {reg} has no Sample before it"
                    )));
                }
            },
            (Some(EventKind::End), _) => {
                entry.ended = true;
                EventKind::End
            }
            (Some(kind), _) => kind,
            (None, _) => continue,
        };
        recorded.registrations[entry.index]
            .events
            .push(Event { tick, kind: event });
    }
    recorded.stop = reader.stop();
    Ok(recorded)
}

impl Recorded {
    /// 読み込みの記号を加える。ほかの読み込みの記号と番地が重なれば断る。ファイルの読み込みはファイル全体に効くので、
    /// 重なれば番地がどの読み込みのものか決まらない。
    fn add_load(&mut self, load: Load) -> Result<(), ()> {
        let index = self.loads.len();
        self.code
            .extend(load.symbols.iter().enumerate().map(|(symbol, entry)| Code {
                address: entry.address,
                end: entry.address.saturating_add(u64::from(entry.size)),
                load: index,
                symbol,
            }));
        self.code.sort_by_key(|code| (code.address, code.end));
        // 番地の順に見て、それまでの最も遠い終わりに届く記号がほかの読み込みのものなら重なっている
        let mut reach: Option<(u64, usize)> = None;
        for code in &self.code {
            if let Some((end, load)) = reach
                && code.address < end
                && load != code.load
            {
                return Err(());
            }
            if reach.is_none_or(|(end, _)| code.end > end) {
                reach = Some((code.end, code.load));
            }
        }
        self.loads.push(load);
        Ok(())
    }

    /// 番地`address`を含む記号。戻り番地は`ra - 1`で、`pc`はそのままで引く。
    pub fn code_at(&self, address: u64) -> Option<Code> {
        let at = self.code.partition_point(|code| code.address <= address);
        let code = *self.code.get(at.checked_sub(1)?)?;
        (address < code.end).then_some(code)
    }

    /// 記号の出どころの表。補助の関数なら`None`である。
    pub fn origins(&self, code: Code) -> Option<FnOrigins<'_>> {
        let load = &self.loads[code.load];
        load.origins.function(&load.symbols[code.symbol].name)
    }

    /// 記号の名前。
    pub fn symbol_name(&self, code: Code) -> &str {
        &self.loads[code.load].symbols[code.symbol].name
    }

    /// 番地が、記録を始めたときの写像のどれかにあるか。一覧がなければ`None`である。
    pub fn in_image(&self, address: u64) -> Option<bool> {
        let images = self.images.as_ref()?;
        Some(
            images
                .iter()
                .any(|&(start, end)| start <= address && address < end),
        )
    }

    /// 1刻みのナノ秒。
    pub fn period_ns(&self) -> u64 {
        1_000_000_000 / u64::from(self.hz.max(1))
    }
}
