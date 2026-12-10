//! プロファイルのファイルの記録。どのビルドにもあり、samplerの項目を使わない。ファイルは8バイトの`MAGIC`で始まり、
//! 記録`(種類: u8, 長さ: u32, 中身)`が続く。数はすべてリトルエンディアンである。読み手はどのバイト列でもpanicせず、
//! 確かめていない長さから確保しない。切れた末尾、壊れた記録、知らない種類で止まり、それより前の記録はすべて読める
//! (docs/implementation/architecture.mdの「`eml_prof`の内部」)。記録が名指すのはworkerの番号ではなく登録の番号`reg`
//! である。workerの番号は、同じ記録を分け合うrun (テストのrunや、1つの`RunConfig`の写しで始めたいくつものrun) の
//! 間で繰り返すからである (docs/spec/profile.mdの「ファイル」)。

use std::error::Error;
use std::fmt;

/// ファイルの最初の8バイト。
pub const MAGIC: [u8; 8] = *b"EMLPROF\0";

/// `Header`が書く形式の版。
pub const VERSION: u32 = 1;

const HEADER: u8 = 1;
const LOAD: u8 = 2;
const SAMPLE: u8 = 3;
const SAME: u8 = 4;
const STATE: u8 = 5;
const BEAT: u8 = 6;
const START: u8 = 7;
const END: u8 = 8;

/// 記録の種類と長さの5バイト。
const HEAD: usize = 5;

/// 鎖をたどり終えた理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Walk {
    /// 保存したフレームポインタが0だった。
    End = 0,
    /// 登録した関数の枠に着いた。
    Top = 1,
    /// 記録が読めないか、上へ進まなかった。
    Broken = 2,
    /// 記録の数の上限に着いた。
    Deep = 3,
}

impl Walk {
    fn from_u8(n: u8) -> Option<Walk> {
        [Walk::End, Walk::Top, Walk::Broken, Walk::Deep]
            .into_iter()
            .find(|walk| *walk as u8 == n)
    }
}

/// 記録を始めたときに読んだ、実行ファイルとライブラリの実行できる写像。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image<'a> {
    pub start: u64,
    pub end: u64,
    /// ファイルの中での`start`の位置。
    pub offset: u64,
    pub path: &'a str,
}

/// ファイルの最初の記録。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header<'a> {
    pub version: u32,
    pub arch: &'a str,
    pub os: &'a str,
    pub hz: u32,
    /// 刻みの番号0の時計の値 (ナノ秒)。
    pub origin: u64,
    /// 番地のバイト数。
    pub width: u8,
    /// 状態の番号ごとの名前。
    pub states: Vec<&'a str>,
    /// 写像の一覧。OSがそれを与えないときは`None`である。
    pub images: Option<Vec<Image<'a>>>,
}

/// 繰り返しを数えた戻り番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub addr: u64,
    /// 続けて同じ番地が現れた回数。
    pub count: u32,
}

/// 登録の始まり。登録の記録のうち最初のもので、workerの番号を持つのはこれだけである。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Start {
    pub tick: u64,
    /// ファイルの中で登録を名指す番号。
    pub reg: u64,
    /// workerの番号。ラベルにすぎず、同じ番号の登録がいくつあってもよい。
    pub id: u32,
    /// 最初に読んだ状態。
    pub state: u8,
}

/// 1つの登録の1回の採取。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sample {
    pub tick: u64,
    pub reg: u64,
    /// 登録の失った採取の数。ハンドラが読んだ値である。
    pub lost: u64,
    pub walk: Walk,
    pub pc: u64,
    /// たどった記録の数。
    pub walked: u32,
    /// 鎖の外の2語 (aarch64の`lr`、x86_64のスタックポインタの所の2語)。
    pub aux: [Option<u64>; 2],
    /// `slots`のうち、内側から並べた葉の側の数。残りは根の側である。
    pub leaf: u32,
    pub slots: Vec<Slot>,
}

/// 同じ登録の直前の採取と同じ採取。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Same {
    pub tick: u64,
    pub reg: u64,
}

/// 登録の状態が変わった。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    pub tick: u64,
    pub reg: u64,
    pub state: u8,
}

/// 登録が終わった。その登録の記録はこれより後にない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct End {
    pub tick: u64,
    pub reg: u64,
}

/// 吸い出しごとの記録。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Beat {
    pub tick: u64,
    /// 時計の値 (ナノ秒)。
    pub time: u64,
    /// 登録の見つからなかったシグナルの数。
    pub foreign: u64,
    /// 登録しないで動いた本体の数。
    pub unregistered: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Record<'a> {
    Header(Header<'a>),
    /// 読み込みの記録。中身はこのcrateには不透明である。
    Load(&'a [u8]),
    Start(Start),
    State(State),
    Sample(Sample),
    Same(Same),
    End(End),
    Beat(Beat),
}

/// 記録が長さの欄に収まらない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooLarge;

impl fmt::Display for TooLarge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a profile record is larger than 4 GiB")
    }
}

impl Error for TooLarge {}

impl Record<'_> {
    /// 記録を`out`に足す。失敗したときは`out`を変えない。
    pub fn encode(&self, out: &mut Vec<u8>) -> Result<(), TooLarge> {
        let mut body = Vec::new();
        let kind = match self {
            Record::Header(header) => {
                put_u32(&mut body, header.version);
                put_str(&mut body, header.arch)?;
                put_str(&mut body, header.os)?;
                put_u32(&mut body, header.hz);
                put_u64(&mut body, header.origin);
                body.push(header.width);
                put_len(&mut body, header.states.len())?;
                for state in &header.states {
                    put_str(&mut body, state)?;
                }
                match &header.images {
                    None => body.push(0),
                    Some(images) => {
                        body.push(1);
                        put_len(&mut body, images.len())?;
                        for image in images {
                            put_u64(&mut body, image.start);
                            put_u64(&mut body, image.end);
                            put_u64(&mut body, image.offset);
                            put_str(&mut body, image.path)?;
                        }
                    }
                }
                HEADER
            }
            Record::Load(payload) => {
                body.extend_from_slice(payload);
                LOAD
            }
            Record::Start(start) => {
                put_u64(&mut body, start.tick);
                put_u64(&mut body, start.reg);
                put_u32(&mut body, start.id);
                body.push(start.state);
                START
            }
            Record::Sample(sample) => {
                put_u64(&mut body, sample.tick);
                put_u64(&mut body, sample.reg);
                put_u64(&mut body, sample.lost);
                body.push(sample.walk as u8);
                let flags =
                    u8::from(sample.aux[0].is_some()) | u8::from(sample.aux[1].is_some()) << 1;
                body.push(flags);
                put_u64(&mut body, sample.pc);
                put_u32(&mut body, sample.walked);
                for aux in sample.aux {
                    put_u64(&mut body, aux.unwrap_or(0));
                }
                put_u32(&mut body, sample.leaf);
                put_len(&mut body, sample.slots.len())?;
                for slot in &sample.slots {
                    put_u64(&mut body, slot.addr);
                    put_u32(&mut body, slot.count);
                }
                SAMPLE
            }
            Record::Same(same) => {
                put_u64(&mut body, same.tick);
                put_u64(&mut body, same.reg);
                SAME
            }
            Record::State(state) => {
                put_u64(&mut body, state.tick);
                put_u64(&mut body, state.reg);
                body.push(state.state);
                STATE
            }
            Record::End(end) => {
                put_u64(&mut body, end.tick);
                put_u64(&mut body, end.reg);
                END
            }
            Record::Beat(beat) => {
                put_u64(&mut body, beat.tick);
                put_u64(&mut body, beat.time);
                put_u64(&mut body, beat.foreign);
                put_u64(&mut body, beat.unregistered);
                BEAT
            }
        };
        let len = u32::try_from(body.len()).map_err(|_| TooLarge)?;
        out.push(kind);
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&body);
        Ok(())
    }
}

fn put_u32(out: &mut Vec<u8>, n: u32) {
    out.extend_from_slice(&n.to_le_bytes());
}

fn put_u64(out: &mut Vec<u8>, n: u64) {
    out.extend_from_slice(&n.to_le_bytes());
}

fn put_len(out: &mut Vec<u8>, n: usize) -> Result<(), TooLarge> {
    put_u32(out, u32::try_from(n).map_err(|_| TooLarge)?);
    Ok(())
}

fn put_str(out: &mut Vec<u8>, s: &str) -> Result<(), TooLarge> {
    put_len(out, s.len())?;
    out.extend_from_slice(s.as_bytes());
    Ok(())
}

/// バイト列が`MAGIC`で始まらない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotAProfile;

impl fmt::Display for NotAProfile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not an eml profile")
    }
}

impl Error for NotAProfile {}

/// 読み手が止まった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// 最後の記録の終わりでバイト列が終わった。
    End,
    /// 最後の記録が途中で切れている。
    Truncated,
    /// 記録の中身が、その種類の形に合わない。
    Malformed,
    /// 知らない種類の記録である。
    Unknown(u8),
}

/// 記録を順に読む。
pub struct Reader<'a> {
    rest: &'a [u8],
    stop: Option<Stop>,
}

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Result<Reader<'a>, NotAProfile> {
        match bytes.split_first_chunk::<8>() {
            Some((magic, rest)) if *magic == MAGIC => Ok(Reader { rest, stop: None }),
            _ => Err(NotAProfile),
        }
    }

    /// 読み終えた後の、止まった理由。まだ止まっていなければ`None`である。
    pub fn stop(&self) -> Option<Stop> {
        self.stop
    }
}

impl<'a> Iterator for Reader<'a> {
    type Item = Record<'a>;

    fn next(&mut self) -> Option<Record<'a>> {
        if self.stop.is_some() {
            return None;
        }
        match read(self.rest) {
            Ok((record, rest)) => {
                self.rest = rest;
                Some(record)
            }
            Err(stop) => {
                self.stop = Some(stop);
                None
            }
        }
    }
}

/// `bytes`の最初の記録と残り。
fn read(bytes: &[u8]) -> Result<(Record<'_>, &[u8]), Stop> {
    if bytes.is_empty() {
        return Err(Stop::End);
    }
    let Some((&[kind, a, b, c, d], rest)) = bytes.split_first_chunk::<HEAD>() else {
        return Err(Stop::Truncated);
    };
    let len = usize::try_from(u32::from_le_bytes([a, b, c, d])).map_err(|_| Stop::Truncated)?;
    let Some((body, rest)) = rest.split_at_checked(len) else {
        return Err(Stop::Truncated);
    };
    let mut body = Bytes(body);
    let record = match kind {
        HEADER => header(&mut body),
        LOAD => Some(Record::Load(std::mem::take(&mut body.0))),
        START => start(&mut body),
        SAMPLE => sample(&mut body),
        SAME => same(&mut body),
        STATE => state(&mut body),
        END => end(&mut body),
        BEAT => beat(&mut body),
        kind => return Err(Stop::Unknown(kind)),
    };
    match record {
        Some(record) if body.0.is_empty() => Ok((record, rest)),
        _ => Err(Stop::Malformed),
    }
}

fn header<'a>(body: &mut Bytes<'a>) -> Option<Record<'a>> {
    let version = body.u32()?;
    let arch = body.str()?;
    let os = body.str()?;
    let hz = body.u32()?;
    let origin = body.u64()?;
    let width = body.u8()?;
    // 数の欄は確かめない長さなので、確保の大きさにせず、読めた要素だけを積む。要素はどれも1バイト以上を使う
    let mut states = Vec::new();
    for _ in 0..body.u32()? {
        states.push(body.str()?);
    }
    let images = match body.u8()? {
        0 => None,
        1 => {
            let mut images = Vec::new();
            for _ in 0..body.u32()? {
                images.push(Image {
                    start: body.u64()?,
                    end: body.u64()?,
                    offset: body.u64()?,
                    path: body.str()?,
                });
            }
            Some(images)
        }
        _ => return None,
    };
    Some(Record::Header(Header {
        version,
        arch,
        os,
        hz,
        origin,
        width,
        states,
        images,
    }))
}

fn start<'a>(body: &mut Bytes<'a>) -> Option<Record<'a>> {
    Some(Record::Start(Start {
        tick: body.u64()?,
        reg: body.u64()?,
        id: body.u32()?,
        state: body.u8()?,
    }))
}

fn same<'a>(body: &mut Bytes<'a>) -> Option<Record<'a>> {
    Some(Record::Same(Same {
        tick: body.u64()?,
        reg: body.u64()?,
    }))
}

fn state<'a>(body: &mut Bytes<'a>) -> Option<Record<'a>> {
    Some(Record::State(State {
        tick: body.u64()?,
        reg: body.u64()?,
        state: body.u8()?,
    }))
}

fn end<'a>(body: &mut Bytes<'a>) -> Option<Record<'a>> {
    Some(Record::End(End {
        tick: body.u64()?,
        reg: body.u64()?,
    }))
}

fn beat<'a>(body: &mut Bytes<'a>) -> Option<Record<'a>> {
    Some(Record::Beat(Beat {
        tick: body.u64()?,
        time: body.u64()?,
        foreign: body.u64()?,
        unregistered: body.u64()?,
    }))
}

fn sample<'a>(body: &mut Bytes<'a>) -> Option<Record<'a>> {
    let tick = body.u64()?;
    let reg = body.u64()?;
    let lost = body.u64()?;
    let walk = Walk::from_u8(body.u8()?)?;
    let flags = body.u8()?;
    if flags & !0b11 != 0 {
        return None;
    }
    let pc = body.u64()?;
    let walked = body.u32()?;
    let mut aux = [None, None];
    for (k, slot) in aux.iter_mut().enumerate() {
        let word = body.u64()?;
        if flags >> k & 1 == 1 {
            *slot = Some(word);
        } else if word != 0 {
            return None;
        }
    }
    let leaf = body.u32()?;
    let n = usize::try_from(body.u32()?).ok()?;
    // 確保する前に、残りの長さが枠の数にちょうど合うことを確かめる
    if Some(body.0.len()) != n.checked_mul(12) || usize::try_from(leaf).ok()? > n {
        return None;
    }
    let mut slots = Vec::with_capacity(n);
    for _ in 0..n {
        slots.push(Slot {
            addr: body.u64()?,
            count: body.u32()?,
        });
    }
    Some(Record::Sample(Sample {
        tick,
        reg,
        lost,
        walk,
        pc,
        walked,
        aux,
        leaf,
        slots,
    }))
}

/// 記録の中身の、まだ読んでいない部分。
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(head)
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(*head)
    }

    fn u8(&mut self) -> Option<u8> {
        self.array::<1>().map(|[n]| n)
    }

    fn u32(&mut self) -> Option<u32> {
        self.array().map(u32::from_le_bytes)
    }

    fn u64(&mut self) -> Option<u64> {
        self.array().map(u64::from_le_bytes)
    }

    fn str(&mut self) -> Option<&'a str> {
        let len = usize::try_from(self.u32()?).ok()?;
        std::str::from_utf8(self.take(len)?).ok()
    }
}
