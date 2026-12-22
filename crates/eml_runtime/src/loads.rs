//! マシンが読み込んだプログラムの表の列。読み込みごとに`Image`を1つ足し、足したものは動かさず変えない。workerは
//! 関数、PAPのアダプタ、エントリ、Cの関数の行をここで引く (docs/spec/native.mdの「実行の始めと終わり」)。
#![allow(unsafe_code)]

use eml_sched::error::{CodeAt, RunFault, RuntimeError, SourceLocation};

use crate::image::{CRow, FnRow, Image, NO_EFFECT, NO_FILE};
use crate::worker::NATIVE_CODE;

/// 読み込みの列。1回だけ読み込むマシンでは読み込みは1つである。
#[derive(Default)]
pub struct Loads {
    loads: Vec<Load>,
    /// `rest`個の引数を待つPAPのアダプタの、読み込みの添字と、その`image.paps`の行の添字。添字が`rest - 1`で、マシン全体で
    /// 1つの表である。PAPは呼ぶ先より少ない
    /// 引数を待つので、どの読み込みが呼ぶ先を作り、どの読み込みのコードがPAPを適用しても、要るアダプタはどれかの読み込みが
    /// 定義した (docs/spec/native.mdの「関数の値」)。
    paps: Vec<Option<(usize, usize)>>,
}

/// 読み込み1つの`Image`と、それを引く並べ替えた添字。どれも`push`で1回だけ作る。
struct Load {
    image: Image,
    /// `image.functions`の添字をコードのアドレスの順に並べたもの。アドレスから関数を探す冷たい道が使う。
    by_code: Vec<usize>,
    /// `image.entries`を (アドレス, 署名の語) の組にして、アドレスの順に並べたもの。`code`の監査が、呼び出しの先をここで探す。
    by_entry: Vec<(usize, u64)>,
    /// この読み込みの`image.c`の最初の行の、マシンを通した番号。前の読み込みの行の数の和である。
    c_base: u32,
}

impl Loads {
    pub fn new() -> Loads {
        Loads::default()
    }

    /// `image`だけを持つ列。
    ///
    /// # Safety
    /// `push`と同じ。
    pub unsafe fn one(image: &Image) -> Loads {
        let mut loads = Loads::new();
        // SAFETY: 呼ぶ側の約束
        unsafe { loads.push(image) };
        loads
    }

    /// `image`を列の後ろに足す。
    ///
    /// # Safety
    /// `image`の表は`self`が落ちるまで生きていて変わらず、どの`Str`もUTF-8を持つ。
    pub unsafe fn push(&mut self, image: &Image) {
        // SAFETY: 呼ぶ側の約束
        let functions = unsafe { image.functions.as_slice() };
        let mut by_code: Vec<usize> = (0..functions.len()).collect();
        by_code.sort_by_key(|&i| functions[i].code.addr());
        // SAFETY: 呼ぶ側の約束
        for (row, pap) in unsafe { image.paps.as_slice() }.iter().enumerate() {
            // 引数を待たないPAPはないので、`rest`が0の行は引かれない
            let Some(index) = pap.rest.checked_sub(1) else {
                continue;
            };
            let index = index as usize;
            if self.paps.len() <= index {
                self.paps.resize(index + 1, None);
            }
            self.paps[index] = Some((self.loads.len(), row));
        }
        // SAFETY: 呼ぶ側の約束
        let rows = unsafe { image.entries.as_slice() };
        let mut by_entry: Vec<(usize, u64)> =
            rows.iter().map(|row| (row.code.addr(), row.sig)).collect();
        by_entry.sort_unstable();
        let c_base = self
            .loads
            .last()
            .map_or(0, |load| load.c_base + load.image.c.len as u32);
        self.loads.push(Load {
            image: *image,
            by_code,
            by_entry,
            c_base,
        });
    }

    /// 列のどの`Image`も、足した順に。
    pub(crate) fn images(&self) -> impl Iterator<Item = &Image> {
        self.loads.iter().map(|load| &load.image)
    }

    /// `address`をコードに含む関数の行と、それを持つ`Image`。
    pub(crate) fn function(&self, address: usize) -> Option<(&FnRow, &Image)> {
        self.loads.iter().find_map(|load| {
            // SAFETY: `push`の約束
            let functions = unsafe { load.image.functions.as_slice() };
            let after = load
                .by_code
                .partition_point(|&i| functions[i].code.addr() <= address);
            let row = &functions[*load.by_code.get(after.checked_sub(1)?)?];
            (address - row.code.addr() < row.size as usize).then_some((row, &load.image))
        })
    }

    /// 組み込みの`Panic`と`IO`のマシンの番号。番号は名前で振るので、それを持つどの読み込みでも同じである。持つ読み込みが
    /// なければ`NO_EFFECT`である。
    pub(crate) fn raise_effects(&self) -> (u32, u32) {
        let first = |of: fn(&Image) -> u32| {
            self.loads
                .iter()
                .map(|load| of(&load.image))
                .find(|&n| n != NO_EFFECT)
                .unwrap_or(NO_EFFECT)
        };
        (
            first(|image| image.panic_effect),
            first(|image| image.io_effect),
        )
    }

    /// `address`にあるエントリのコードの署名の語。どの読み込みもそのエントリを持たなければ`None`。
    pub(crate) fn entry_sig(&self, address: usize) -> Option<u64> {
        self.loads.iter().find_map(|load| {
            let i = load
                .by_entry
                .binary_search_by_key(&address, |&(code, _)| code)
                .ok()?;
            Some(load.by_entry[i].1)
        })
    }

    /// 番地`address`にある`Image.c`の行と、そのマシンを通した番号。生成したコードが渡す語は`DATUM_C`の値なので、どの
    /// 行の番地でもないものは`None`である。行は番地の比較だけで選び、語をポインタとしては使わない。
    pub(crate) fn c_row(&self, address: usize) -> Option<(u32, &CRow)> {
        self.loads.iter().find_map(|load| {
            // SAFETY: `push`の約束
            let rows = unsafe { load.image.c.as_slice() };
            let offset = address.checked_sub(rows.as_ptr().addr())?;
            if offset % size_of::<CRow>() != 0 {
                return None;
            }
            let index = offset / size_of::<CRow>();
            let row = rows.get(index)?;
            Some((load.c_base.checked_add(u32::try_from(index).ok()?)?, row))
        })
    }

    /// `rest`個の引数を待つPAPのアダプタのコード。
    pub(crate) fn pap(&self, rest: u32) -> Option<*const u8> {
        let (load, row) = (*self.paps.get((rest as usize).checked_sub(1)?)?)?;
        // SAFETY: `push`の約束
        Some(unsafe { self.loads[load].image.paps.as_slice() }[row].code)
    }

    /// `at`での`fault`の誤り。関数の名前は、そのアドレスをコードに含む関数のもので、位置のファイルは、その関数を持つ
    /// 読み込みの`files`で引く。
    pub(crate) fn error_at(&self, fault: RunFault, at: Option<CodeAt>) -> RuntimeError {
        let Some((row, image)) = at.and_then(|at| self.function(at.function)) else {
            return RuntimeError::Fault {
                fault,
                function: NATIVE_CODE.to_string(),
                at: None,
                trace: None,
            };
        };
        // SAFETY: `push`の約束
        let (name, sites) = unsafe { (row.name.as_str(), row.sites.as_slice()) };
        let site = at
            .and_then(|at| at.site)
            .and_then(|i| sites.get(i as usize));
        let at = site.filter(|s| s.file != NO_FILE).map(|s| {
            // SAFETY: `push`の約束
            let files = unsafe { image.files.as_slice() };
            SourceLocation {
                // SAFETY: `push`の約束
                path: unsafe { files[s.file as usize].as_str() }.to_string(),
                line: s.line,
                column: s.column,
            }
        });
        RuntimeError::Fault {
            fault,
            function: name.to_string(),
            at,
            trace: None,
        }
    }
}
