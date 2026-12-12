//! `Load`の記録の中身 (docs/spec/profile.mdの「読み込みの記録」)。`eml_prof`には不透明なバイト列で、書くのも読むのもこの
//! crateである。読み手はどのバイト列でもpanicせず、確かめていない長さから確保しない。ファイルは壊れて残りうるからである。

use std::fmt;

use eml_jit::NativeMachine;
use eml_native::Origins;
use eml_runtime::Class;
use eml_runtime::mode::Fast;

/// 中身の形式の版。
pub const VERSION: u8 = 1;

/// 1回の読み込みについて、道具が採取を読むのに要るもの。
#[derive(Debug, Clone)]
pub struct Load {
    /// 読み込みの出どころの表。
    pub origins: Origins,
    /// マシンが定義したコードの記号。
    pub symbols: Vec<Symbol>,
    /// 速いモードのランタイムのエントリ。
    pub entries: Vec<EntryRow>,
}

/// マシンが定義したコードの記号。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbol {
    pub name: String,
    pub address: u64,
    pub size: u32,
}

/// ランタイムのエントリの記号と仕事の種類。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryRow {
    pub symbol: String,
    pub class: Class,
}

/// 中身を読めない。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MalformedLoad;

impl fmt::Display for MalformedLoad {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a malformed Load record")
    }
}

impl std::error::Error for MalformedLoad {}

/// 番号のエントリの種類。番号は`Class`が決めていて、ファイルに残る。後ろの`match`は`Class`を網羅するので、種類が
/// 増えるとここがコンパイルできなくなる。下の`const`は、どの番号もその種類の番号に戻ることをコンパイルの時に確かめる。
const fn class(number: u8) -> Option<Class> {
    let class = match number {
        0 => Class::Alloc,
        1 => Class::Free,
        2 => Class::RcSlow,
        3 => Class::Share,
        4 => Class::Reuse,
        5 => Class::Audit,
        6 => Class::Row,
        7 => Class::Task,
        8 => Class::Service,
        _ => return None,
    };
    match class {
        Class::Alloc
        | Class::Free
        | Class::RcSlow
        | Class::Share
        | Class::Reuse
        | Class::Audit
        | Class::Row
        | Class::Task
        | Class::Service => Some(class),
    }
}

const _: () = {
    let mut number: u16 = 0;
    while number < 256 {
        if let Some(class) = class(number as u8) {
            assert!(class as u16 == number);
        }
        number += 1;
    }
};

impl Load {
    /// 読み込みを終えたマシンの中身。表の最後がこの読み込みのものである。表がなければ`None`である。
    pub fn of(machine: &NativeMachine) -> Option<Load> {
        let origins = machine.origins().last()?.clone();
        let symbols = machine
            .symbols()
            .iter()
            .map(|symbol| Symbol {
                name: symbol.name.clone(),
                address: symbol.address.addr() as u64,
                size: symbol.size,
            })
            .collect();
        let entries = eml_runtime::entries::<Fast>()
            .map(|entry| EntryRow {
                symbol: entry.symbol.to_string(),
                class: entry.class,
            })
            .collect();
        Some(Load {
            origins,
            symbols,
            entries,
        })
    }

    /// 中身のバイト列。数はリトルエンディアンで、文字列と列はu32の長さを前に置く。大きさがu32に収まらなければ
    /// `None`である。
    pub fn encode(&self) -> Option<Vec<u8>> {
        let mut out = vec![VERSION];
        put_bytes(&mut out, &self.origins.encode())?;
        put_len(&mut out, self.symbols.len())?;
        for symbol in &self.symbols {
            put_bytes(&mut out, symbol.name.as_bytes())?;
            out.extend_from_slice(&symbol.address.to_le_bytes());
            out.extend_from_slice(&symbol.size.to_le_bytes());
        }
        put_len(&mut out, self.entries.len())?;
        for entry in &self.entries {
            put_bytes(&mut out, entry.symbol.as_bytes())?;
            out.push(entry.class as u8);
        }
        Some(out)
    }

    /// `encode`のバイト列を戻す。読めないところがあるか、後ろにバイトが残れば断る。
    pub fn decode(bytes: &[u8]) -> Result<Load, MalformedLoad> {
        let mut input = Input(bytes);
        if input.u8()? != VERSION {
            return Err(MalformedLoad);
        }
        let origins = Origins::decode(input.bytes()?).map_err(|_| MalformedLoad)?;
        // 数の欄は確かめていない長さなので、確保の大きさにしない。読めた要素だけを積む。どの要素も1バイト以上を使う
        let mut symbols = Vec::new();
        for _ in 0..input.u32()? {
            symbols.push(Symbol {
                name: input.string()?,
                address: input.u64()?,
                size: input.u32()?,
            });
        }
        let mut entries = Vec::new();
        for _ in 0..input.u32()? {
            let symbol = input.string()?;
            let class = class(input.u8()?).ok_or(MalformedLoad)?;
            entries.push(EntryRow { symbol, class });
        }
        if !input.0.is_empty() {
            return Err(MalformedLoad);
        }
        Ok(Load {
            origins,
            symbols,
            entries,
        })
    }
}

fn put_len(out: &mut Vec<u8>, n: usize) -> Option<()> {
    out.extend_from_slice(&u32::try_from(n).ok()?.to_le_bytes());
    Some(())
}

fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) -> Option<()> {
    put_len(out, bytes.len())?;
    out.extend_from_slice(bytes);
    Some(())
}

/// まだ読んでいないバイト。
struct Input<'a>(&'a [u8]);

impl<'a> Input<'a> {
    fn array<const N: usize>(&mut self) -> Result<[u8; N], MalformedLoad> {
        let (head, rest) = self.0.split_first_chunk::<N>().ok_or(MalformedLoad)?;
        self.0 = rest;
        Ok(*head)
    }

    fn u8(&mut self) -> Result<u8, MalformedLoad> {
        self.array::<1>().map(|[n]| n)
    }

    fn u32(&mut self) -> Result<u32, MalformedLoad> {
        self.array().map(u32::from_le_bytes)
    }

    fn u64(&mut self) -> Result<u64, MalformedLoad> {
        self.array().map(u64::from_le_bytes)
    }

    fn bytes(&mut self) -> Result<&'a [u8], MalformedLoad> {
        let len = usize::try_from(self.u32()?).map_err(|_| MalformedLoad)?;
        let (head, rest) = self.0.split_at_checked(len).ok_or(MalformedLoad)?;
        self.0 = rest;
        Ok(head)
    }

    fn string(&mut self) -> Result<String, MalformedLoad> {
        let bytes = self.bytes()?;
        std::str::from_utf8(bytes)
            .map(str::to_string)
            .map_err(|_| MalformedLoad)
    }
}
