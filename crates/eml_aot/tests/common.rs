//! テストのプログラムと、objectを読む道具。objectは`object` crateで読み、リンカは使わない。
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};

use eml_lir::Trusted;
use object::{
    BinaryFormat, Object, ObjectSection, ObjectSymbol, RelocationTarget, SectionIndex, SectionKind,
    SymbolKind,
};

/// 手書きのLIRのプログラム。
pub fn program(text: &str) -> Trusted {
    let program = eml_lir::text::read(text).unwrap_or_else(|error| panic!("{error}"));
    // SAFETY: 手書きのLIRの約束はテストが負う。ここのプログラムはobjectに書くだけで、動かさない
    unsafe { Trusted::new(program) }.unwrap_or_else(|error| panic!("{error}"))
}

/// 関数1つ、文字列の定数1つ、ハンドルを返す`blocking`のCの関数1つを持つプログラム。直接呼ぶCの関数と、エントリの
/// 呼び出しも持つ。
pub const SMALL: &str = "\
chandle \"M.H\" drop \"c_close\" link []
cfn \"M.open\" symbol \"c_open\" blocking link [] (i64) -> handle \"M.H\"
cfn \"M.add\" symbol \"c_add\" pure link [] (i64) -> i64
entry entry$main
fn entry$main() -> unit {
  let t.0: int = extern submit M.open(1)
  let a.1: int = extern M.add(2)
  let s.2: obj = const \"hello\"
  let u.3: unit = extern std.Prelude.println(s.2) @\"main.em\":4:3
  return u.3
}
";

/// `SMALL`の形に、ハンドルを作るCの関数、プログラムの関数の呼び出しと末尾呼び出し、記号がハッシュの形になる長い名前の
/// 関数を足したプログラム。
pub fn wide() -> String {
    let long = format!("g{}", "a".repeat(1100));
    format!(
        "\
chandle \"M.H\" drop \"c_close\" link []
cfn \"M.open\" symbol \"c_open\" blocking link [] (i64) -> handle \"M.H\"
cfn \"M.make\" symbol \"c_make\" link [] (i64) -> handle \"M.H\"
cfn \"M.add\" symbol \"c_add\" pure link [] (i64) -> i64
entry entry$main
fn {long}(n.0: int) -> int {{
  return n.0
}}
fn h(s.0: obj) -> unit {{
  let u.1: unit = extern std.Prelude.println(s.0)
  return u.1
}}
fn entry$main() -> unit {{
  let t.0: int = extern submit M.open(1)
  let h.1: obj lin = extern M.make(2) @\"main.em\":2:3
  let u.2: unit = drop h.1
  let a.3: int = extern M.add(2)
  let b.4: int = call {long}(a.3)
  let s.5: obj = const \"hello\"
  tail call h(s.5)
}}
"
    )
}

/// 浮動小数点の定数、関数の値、クロージャ、部分適用、`par`、アトミックな加算を持つプログラム。`eml$apply$..`と
/// `eml$pap$..`の補助の関数と、関数の値のslotを生む。
pub const SHAPES: &str = "\
layout (,) { (,)(tobj, tobj) }
entry entry$main
fn one(p.0: unit) -> tobj {
  let n.1: tobj = box 1
  return n.1
}
fn first(a.0: tobj, b.1: tobj) -> tobj {
  decref b.1
  return a.0
}
fn partial(x.0: tobj) -> tobj {
  tail apply &first(x.0)
}
fn close(x.0: tobj) -> tobj {
  let c.1: tobj = closure first(x.0)
  return c.1
}
fn both(g.0: tobj) -> obj {
  let t.1: obj = par (,) #0(&one, g.0)
  return t.1
}
fn count(c.0: int) -> int {
  let r.1: int = extern std.Atomic.add(3, c.0)
  return r.1
}
fn half() -> float {
  return 1.5
}
fn entry$main() -> unit {
  return ()
}
";

/// objectのバイトと、データの物の記号ごとの名前か札。
pub struct Listed {
    pub bytes: Vec<u8>,
    pub labels: HashMap<String, String>,
}

pub fn listed(text: &str) -> Listed {
    let listing = eml_aot::listing(&program(text)).unwrap_or_else(|error| panic!("{error:?}"));
    Listed {
        bytes: listing.object.bytes,
        labels: listing.data.into_iter().collect(),
    }
}

/// 記号の名前。Mach-Oは記号ごとに頭に`_`を1つ足すので、それを除く。
pub fn symbol_name(file: &object::File, symbol: &object::Symbol) -> String {
    let name = symbol.name().expect("a symbol name is UTF-8");
    match file.format() {
        BinaryFormat::MachO => name.strip_prefix('_').unwrap_or(name).to_string(),
        _ => name.to_string(),
    }
}

/// 節の中の位置。節の頭からのバイト数である。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Place {
    pub section: SectionIndex,
    pub offset: u64,
}

/// 再配置の行き先。
#[derive(Debug, Clone)]
pub enum Target {
    /// objectが定義しない記号と、足す数。
    Import(String, i64),
    /// objectの中の位置。
    Here(Place),
}

/// objectの物を、再配置をたどって読む。
pub struct Reader<'a> {
    pub file: object::File<'a>,
    labels: &'a HashMap<String, String>,
    /// 節の中の位置ごとの再配置の行き先。
    relocations: HashMap<Place, Target>,
    /// `target`で引いた位置。
    visited: RefCell<HashSet<Place>>,
}

impl<'a> Reader<'a> {
    pub fn new(listed: &'a Listed) -> Reader<'a> {
        let file = object::File::parse(&*listed.bytes).expect("the object parses");
        let mut relocations = HashMap::new();
        // 読むのはデータの物だけなので、コードの節の再配置は集めない
        for section in file
            .sections()
            .filter(|section| section.kind() != SectionKind::Text)
        {
            let data = section.data().expect("section data");
            for (offset, relocation) in section.relocations() {
                let mut addend = relocation.addend();
                if relocation.has_implicit_addend() {
                    let at = offset as usize;
                    addend += match relocation.size() {
                        64 => i64::from_le_bytes(data[at..at + 8].try_into().unwrap()),
                        32 => i64::from(i32::from_le_bytes(data[at..at + 4].try_into().unwrap())),
                        size => panic!("a relocation of {size} bits"),
                    };
                }
                let target = match relocation.target() {
                    RelocationTarget::Symbol(index) => {
                        let symbol = file.symbol_by_index(index).expect("a symbol");
                        match symbol.section_index() {
                            Some(at) => Target::Here(place(&file, at, symbol.address(), addend)),
                            None => Target::Import(symbol_name(&file, &symbol), addend),
                        }
                    }
                    // Mach-Oの記号のない再配置は、行き先の番地を足す数に持つ
                    RelocationTarget::Section(at) => Target::Here(place(&file, at, 0, addend)),
                    target => panic!("a relocation to {target:?}"),
                };
                let place = Place {
                    section: section.index(),
                    offset,
                };
                relocations.insert(place, target);
            }
        }
        Reader {
            file,
            labels: &listed.labels,
            relocations,
            visited: RefCell::default(),
        }
    }

    /// 名前`name`で定義した記号の位置。
    pub fn symbol(&self, name: &str) -> Place {
        let symbol = self
            .file
            .symbols()
            .find(|symbol| symbol_name(&self.file, symbol) == name && !symbol.is_undefined())
            .unwrap_or_else(|| panic!("`{name}` is not defined"));
        place(
            &self.file,
            symbol.section_index().unwrap(),
            symbol.address(),
            0,
        )
    }

    /// 位置`at`の再配置の行き先。再配置がなければ`None`である。
    pub fn target(&self, at: Place) -> Option<&Target> {
        self.visited.borrow_mut().insert(at);
        self.relocations.get(&at)
    }

    /// `target`で引かなかった再配置の位置。物の名前か札と、物の頭からのバイト数で書く。
    pub fn unvisited(&self) -> BTreeSet<String> {
        let visited = self.visited.borrow();
        self.relocations
            .keys()
            .filter(|at| !visited.contains(at))
            .map(|&at| self.describe(at))
            .collect()
    }

    /// 位置`at`からの`len`バイト。0で埋めた物の節はバイトを持たないので、0を返す。
    pub fn bytes(&self, at: Place, len: usize) -> Vec<u8> {
        let section = self.file.section_by_index(at.section).unwrap();
        let data = section.data().unwrap();
        match data.is_empty() {
            true => vec![0; len],
            false => data[at.offset as usize..at.offset as usize + len].to_vec(),
        }
    }

    pub fn scalar(&self, at: Place, len: usize) -> u64 {
        let mut word = [0u8; 8];
        word[..len].copy_from_slice(&self.bytes(at, len));
        u64::from_le_bytes(word)
    }

    /// 位置`at`を、それを含む物の名前か札と、物の頭からのバイト数で書く。
    pub fn describe(&self, at: Place) -> String {
        let section = self.file.section_by_index(at.section).unwrap();
        let owner = self
            .file
            .symbols()
            .filter(|symbol| {
                symbol.section_index() == Some(at.section)
                    && !matches!(symbol.kind(), SymbolKind::Section | SymbolKind::File)
                    && symbol.address() - section.address() <= at.offset
            })
            .max_by_key(|symbol| symbol.address())
            .unwrap_or_else(|| panic!("no object holds {at:?}"));
        let symbol = symbol_name(&self.file, &owner);
        let name = self
            .labels
            .get(&symbol)
            .cloned()
            .or_else(|| eml_native::names::name(&symbol))
            .unwrap_or(symbol);
        let offset = at.offset - (owner.address() - section.address());
        format!("{name}+{offset}")
    }
}

fn place(file: &object::File, section: SectionIndex, address: u64, addend: i64) -> Place {
    let base = file.section_by_index(section).unwrap().address();
    Place {
        section,
        offset: (address as i64 + addend) as u64 - base,
    }
}

impl Place {
    pub fn at(self, offset: usize) -> Place {
        Place {
            section: self.section,
            offset: self.offset + offset as u64,
        }
    }
}
