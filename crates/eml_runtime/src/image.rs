//! ネイティブの実行系がプログラムについて読む事実 (docs/spec/native.md の「`Image`」)。
#![allow(unsafe_code)]

use eml_cabi::{CCall, Dtor};
use eml_extern::{CParam, CRet};
use eml_heap::MaskItem;

use crate::Thunk;
use crate::run::WORKER_STACK;

/// JITのホストが持つUTF-8の文字列。
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct Str {
    pub ptr: *const u8,
    pub len: usize,
}

impl Str {
    pub fn new(s: &str) -> Str {
        Str {
            ptr: s.as_ptr(),
            len: s.len(),
        }
    }

    /// # Safety
    /// `ptr`と`len`は、`'a`の間生きている正しいUTF-8を指す。
    pub unsafe fn as_str<'a>(&self) -> &'a str {
        // SAFETY: 呼ぶ側の約束
        unsafe { std::str::from_utf8_unchecked(raw_slice(self.ptr, self.len)) }
    }
}

/// JITのホストが持つ配列。
#[repr(C)]
#[derive(Debug)]
pub struct Slice<T> {
    pub ptr: *const T,
    pub len: usize,
}

// deriveでは`T: Copy`を求めてしまう
impl<T> Clone for Slice<T> {
    fn clone(&self) -> Slice<T> {
        *self
    }
}

impl<T> Copy for Slice<T> {}

impl<T> Slice<T> {
    pub fn new(items: &[T]) -> Slice<T> {
        Slice {
            ptr: items.as_ptr(),
            len: items.len(),
        }
    }

    /// # Safety
    /// `ptr`と`len`は、`'a`の間生きている初期化した要素を指す。
    pub unsafe fn as_slice<'a>(&self) -> &'a [T] {
        // SAFETY: 呼ぶ側の約束
        unsafe { raw_slice(self.ptr, self.len) }
    }
}

/// `from_raw_parts`は要素がなくてもnullでないポインタを求めるが、空の`Slice`はnullを持ちうる。
unsafe fn raw_slice<'a, T>(ptr: *const T, len: usize) -> &'a [T] {
    if len == 0 {
        &[]
    } else {
        // SAFETY: 呼ぶ側の約束
        unsafe { std::slice::from_raw_parts(ptr, len) }
    }
}

/// 位置のない地点の`SiteRow.file`。
pub const NO_FILE: u32 = u32::MAX;

/// faultの地点のソースの位置。`Image.files`の添字、行、列である。
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct SiteRow {
    pub file: u32,
    pub line: u32,
    pub column: u32,
}

/// 関数1つ。名前、コードの範囲`[code, code + size)`、その関数のfaultの地点と、関数の静的なクロージャのslot (なければ
/// null) である。
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct FnRow {
    pub name: Str,
    pub code: *const u8,
    pub size: u32,
    pub sites: Slice<SiteRow>,
    pub value: *mut u64,
}

pub const DATUM_STRING: u32 = 0;
pub const DATUM_BIG_INT: u32 = 1;
pub const DATUM_FLOAT: u32 = 2;
pub const DATUM_FN: u32 = 3;
pub const DATUM_EMPTY_MUT_ARRAY: u32 = 4;
pub const DATUM_EFFECT: u32 = 5;
pub const DATUM_MASK: u32 = 6;
/// `sig_word`が書けないエントリの署名に、imageが与える署名の語の読み込み時の値。runは`bits`をそのままslotに書く
/// (docs/spec/native.mdの「`Image`」)。
pub const DATUM_SIG: u32 = 7;
/// `blocking`のCの関数の行。`bits`はこのimageの`c`の添字で、runはその行の番地をslotに書く。生成したコードはslotの
/// 値を`eml_x_c_submit`と`eml_x_c_take`に渡す (docs/spec/native.mdの「Cの関数の呼び出し」)。
pub const DATUM_C: u32 = 8;

/// 読み込み時の値1つ。種類、中身 (大きい`int`と`float`とエフェクトの番号と署名の語は`bits`、文字列は`text`、静的な
/// クロージャは`bits`の引数の数と`code`のエントリのコード、マスクは`items`) と、runが埋めるデータのslotである。runは、
/// ヒープの種類のslotには物体の語を、エフェクトのslotには番号そのものを、署名の語のslotには語そのものを、マスクの
/// slotには項目を`MaskItem`として書く。マスクのslotは`mask_bytes(items.len)`バイトで、ほかのslotは1語である。
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct DatumRow {
    pub kind: u32,
    pub bits: u64,
    pub text: Str,
    pub code: *const u8,
    pub slot: *mut u64,
    pub items: Slice<MaskRow>,
}

/// マスクの項目1つ。`eml_heap::MaskItem`の欄で、エフェクトはマシンの番号である。
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaskRow {
    pub effect: u16,
    pub keep: u32,
    pub skip: u32,
}

// マスクのデータの物は8にそろうので、runはそこへ`MaskItem`を書ける
const _: () = assert!(align_of::<MaskItem>() <= 8);

/// 項目を`n`個持つマスクのデータの物のバイト数。
pub fn mask_bytes(n: usize) -> usize {
    n * size_of::<MaskItem>()
}

/// `CRow.params`の、引数1つの類の番号。`eml_extern::CParam`の変種の順である。`Int`はCの幅を持たない。`blocking`の
/// 呼び出しは、`Int`の引数を生の語のまま渡すためである。
pub const C_PARAM_INT: u8 = 0;
pub const C_PARAM_FLOAT: u8 = 1;
pub const C_PARAM_UNBOXED_ARRAY: u8 = 2;
pub const C_PARAM_MUT_UNBOXED_ARRAY: u8 = 3;
pub const C_PARAM_TEXT: u8 = 4;
pub const C_PARAM_HANDLE: u8 = 5;
pub const C_PARAM_NO_ARG: u8 = 6;

/// `CRow.ret`の、結果の類の番号。`eml_extern::CRet`の変種の順である。
pub const C_RET_VOID: u8 = 0;
pub const C_RET_INT: u8 = 1;
pub const C_RET_FLOAT: u8 = 2;
pub const C_RET_HANDLE: u8 = 3;

/// 引数`param`の類の番号。
pub fn c_param_class(param: CParam) -> u8 {
    match param {
        CParam::Int(_) => C_PARAM_INT,
        CParam::Float => C_PARAM_FLOAT,
        CParam::UnboxedArray => C_PARAM_UNBOXED_ARRAY,
        CParam::MutUnboxedArray => C_PARAM_MUT_UNBOXED_ARRAY,
        CParam::Text => C_PARAM_TEXT,
        CParam::Handle(_) => C_PARAM_HANDLE,
        CParam::NoArg => C_PARAM_NO_ARG,
    }
}

/// 結果`ret`の類の番号。
pub fn c_ret_class(ret: CRet) -> u8 {
    match ret {
        CRet::Void => C_RET_VOID,
        CRet::Int(_) => C_RET_INT,
        CRet::Float => C_RET_FLOAT,
        CRet::Handle(_) => C_RET_HANDLE,
    }
}

/// `blocking`のCの関数1つ。宣言の名前、引数ごとの類の番号 (`C_PARAM_*`)、結果の類の番号 (`C_RET_*`)、つないだ橋渡しと
/// 呼ぶ先、結果がハンドルならその型のdtorである。どの欄も静的なデータで書けるので、宣言を指すポインタは持たない。
/// `blocking`の呼び出しのエントリが読む (docs/spec/native.mdの「Cの関数の呼び出し」)。
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct CRow {
    pub name: Str,
    pub params: Slice<u8>,
    pub ret: u8,
    pub call: CCall,
    pub dtor: Option<Dtor>,
}

/// PAPのアダプタ1つ。`rest`個の引数を待つPAPのエントリのコードである。
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct PapRow {
    pub rest: u32,
    pub code: *const u8,
}

/// 関数の値1つのエントリのコード。クロージャのエントリ`c<k>:<f>`かPAPのアダプタと、その署名の語である。語は`sig_word`の
/// ものか、`sig_word`が書けない署名では、下の16ビットがすべて1で上のビットも立つ、imageだけの語である。後者は、同じ
/// 署名の`DATUM_SIG`の行の`bits`に等しい (docs/spec/native.mdの「`Image`」)。
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct CodeRow {
    pub code: *const u8,
    pub sig: u64,
}

/// `eml_rt_audit_code`の`expect`の語のうち、値自身のタグが待つ引数の数の一様な署名を求めるもの。
pub const CODE_OF_TAG: i64 = -1;

/// エントリの署名`tail (ctx, clo, params..) -> ret`の語。`params`の数に、`F64`の結果ならビット16を、`F64`の引数`i`ならビット
/// `17 + i`を足したものである。引数`n`個の一様な署名は語`n`になる。添字47以降の引数が`F64`のとき、引数が65535個より
/// 多いとき、引数が65535個でそのどれかか結果が`F64`のときは`None`である。
pub fn sig_word(params: &[crate::Kind], ret: crate::Kind) -> Option<u64> {
    let mut word = u64::try_from(params.len())
        .ok()
        .filter(|&n| n <= u64::from(u16::MAX))?;
    if word == u64::from(u16::MAX) {
        // 引数が65535個なら数が下の16ビットをすべて使うので、語を持つのは一様な署名だけで、その語はタグ65535の語0xFFFFである
        let uniform =
            ret == crate::Kind::I64 && params.iter().all(|&kind| kind == crate::Kind::I64);
        return uniform.then_some(word);
    }
    if ret == crate::Kind::F64 {
        word |= 1 << 16;
    }
    for (i, &kind) in params.iter().enumerate() {
        if kind == crate::Kind::F64 {
            if i > 46 {
                return None;
            }
            word |= 1 << (17 + i);
        }
    }
    Some(word)
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct Image {
    pub functions: Slice<FnRow>,
    pub files: Slice<Str>,
    pub data: Slice<DatumRow>,
    pub paps: Slice<PapRow>,
    /// このimageの関数の値が持ちうるエントリのコードすべて。検査モードのマシンが埋め、速いモードのマシンは空のままにする。
    pub entries: Slice<CodeRow>,
    /// このimageが`c:`のslotを定義する`blocking`のCの関数の行。`DATUM_C`の行の`bits`がその添字である。
    pub c: Slice<CRow>,
    /// 組み込みの`Panic`と`IO`のマシンの番号。プログラムのエフェクトの表になければ`NO_EFFECT`である。
    pub panic_effect: u32,
    pub io_effect: u32,
}

/// `Image.panic_effect`と`Image.io_effect`で、エフェクトがプログラムにないことを表す値。
pub const NO_EFFECT: u32 = u32::MAX;

// SAFETY: 安全なAPIはどれも`Image`のポインタの先を読み書きしない。読み書きするのは`unsafe fn`の`run`だけである。
// slotに`DatumRow.slot`を通して書くのは呼ぶスレッドで、runごとに1回、そのrunのどのworkerのスレッドも始まる前に書く。
// その後、呼ぶ側が待っている間に、workerのスレッドが表とslotを読む。1つの`Image`のrunは重ならない (`run`の約束で、JITの
// ホストの`run`と`call`は`&mut self`を取る) ので、書く間にslotを読むコードはなく、workerのスレッドを始めることが、書いた
// slotをそのスレッドに見せる。書く大きさは、ヒープの種類とエフェクトと署名の語では1語、マスクでは`mask_bytes(items.len)`
// バイトである。ほかはどれも読むだけである。コードはslotとその指す定数を同期なしに読むので、runのコードを動かすどの
// workerのヒープも、コードを動かす前にそのrunの塊を付ける
unsafe impl Sync for Image {}

/// `eml_enter`が呼ぶ関数1つ。`thunk`を`code`と項ごとの`argv`で呼ぶ。`params`は`thunk`が`argv`から読んで渡す語の数で、
/// ふつうは`code`の関数の仮引数の数である。`job`の`Door`だけは、`thunk`が読んだ1語の後に`()`を足す。runは根の項に
/// 入る前に、どの`Door`についても、この数をrunが渡す数と比べる。始めの関数のないrunの`main`だけは、呼ぶ側が引数を
/// `argv`に置いてよく、そのとき`params`は0である (`run::run`の約束、docs/spec/native.mdの「実行の始めと終わり」)。
#[derive(Debug, Clone, Copy)]
pub struct Door {
    pub thunk: Thunk,
    pub code: *const u8,
    pub params: u32,
}

/// runがコードに入る所である (docs/spec/native.mdの「`Image`」)。`main`と`argv`は、根の項の`eml_enter`の引数である。
/// タスクの項と仕事の項は、workerの自分の語で入る。`root_result`があれば、`main`は始めの関数で、`root_result`は根の
/// `Task`を受け取るエントリである。`start`、`resume`、`resume_io`、`job`は、タスクの項と仕事の項がコードに入る所である。どれも、
/// 入る先のコードをプログラムが持つときだけあり、ないものに入る項は、runが内部の誤りで断る。`argv`が何をどのReprで
/// 持つかは、それぞれの欄に書く。
#[derive(Debug, Clone, Copy)]
pub struct Entrances {
    pub main: Door,
    pub argv: *mut u64,
    /// エントリの結果が、runの手放す数える語かどうか。エントリは、`root_result`があればそれで、なければ`main`である。
    pub result_rc: bool,
    /// `Some(max)`なら、runはエントリの結果を手放す代わりに、先頭の`max`文字を`Ctx::copy_string`で写して返す。
    /// 結果を数える語で返すエントリのときだけ使え、ほかはrunがどの項も動かす前に断る (docs/spec/native.mdの「セッション」)。
    pub shown: Option<usize>,
    pub root_result: Option<Door>,
    /// タスクを始めるときに入る所。`argv[0]`はタスクの閉包で、始める行が`Registry::start`に渡した語を、タスクのIDへ
    /// 移し戻したものである。`std/Async.em`では、これは`Std.Async.start_task`の引数で、型は`Unit -> <IO, Async> Unit`
    /// なので、動かすには`Async`のハンドラが要る。
    pub start: Option<Door>,
    /// 待っていたタスクを`Resume`の項で再開するときに入る所。`argv[0]`は継続である。`argv[1]`は起こしで、`Wake`の
    /// 生のタグ (`cells::WOKE`、`cells::CANCELLED`) を`enum`のReprで持つ。これは箱に入れた語ではない。継続は関数の
    /// 値なので、引数を箱に入れて受け取る。`argv[2]`は`()`である。これらは`Std.Async.resume_task`の引数を、その仮引数の
    /// Reprで並べたものである。
    pub resume: Option<Door>,
    /// 操作の待ちからタスクを`ResumeIo`の項で再開するときに入る所。`argv[0]`と`argv[1]`は`resume`と同じで、`argv[2]`は
    /// 操作の番号を生の`int` (`OpId`のRepr) で持つ。これらは`Std.Async.resume_io`の引数を、その仮引数のReprで並べた
    /// ものである。項の種類ごとに入る所を分けるので、どの`Door`も自分の仮引数に合わない項を受けない。
    pub resume_io: Option<Door>,
    /// 仕事の項が入る所。`argv[0]`は仕事の閉包で、`Door`は仕事の終わりを`argv[0]`に残す。
    pub job: Option<Door>,
}

// SAFETY: 安全なAPIはどれも`Entrances`のポインタの先を読み書きしない。ポインタを使うのは`unsafe fn`の`run`だけで、
// 呼ぶ側が待っている間のworkerのスレッドから使う
unsafe impl Sync for Entrances {}

/// 静的なデータで書ける`Door`。`thunk`が`None`なら、その入る所はない。
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct DoorRow {
    pub thunk: Option<Thunk>,
    pub code: *const u8,
    pub params: u32,
}

impl DoorRow {
    /// ない入る所。
    pub const ABSENT: DoorRow = DoorRow {
        thunk: None,
        code: std::ptr::null(),
        params: 0,
    };

    fn door(&self) -> Option<Door> {
        Some(Door {
            thunk: self.thunk?,
            code: self.code,
            params: self.params,
        })
    }
}

/// 1回のrunが入る所を、静的なデータで書ける形にしたもの (docs/spec/native.mdの「`Image`」)。欄は`Entrances`の同じ名前の
/// 欄に当たる。`result_rc`は0でなければ真である。`argv`は根の項の`argv`に要る語の数で、0にならない。
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct Doors {
    pub main: DoorRow,
    pub root_result: DoorRow,
    pub start: DoorRow,
    pub resume: DoorRow,
    pub resume_io: DoorRow,
    pub job: DoorRow,
    pub result_rc: u32,
    pub argv: u32,
}

impl Doors {
    /// この入る所の`Entrances`。`argv`は根の項の引数と結果の場所で、呼ぶ側が`self.argv`語を用意する。ポインタは運ぶだけで、
    /// 読み書きするのは`run`である。テストの外で`Entrances`を作るのは、この関数だけである。
    ///
    /// # Panics
    /// `main`がないとき。どのrunにも根の項があるためである。
    pub fn entrances(&self, argv: *mut u64, shown: Option<usize>) -> Entrances {
        Entrances {
            main: self.main.door().expect("a run has a main door"),
            argv,
            result_rc: self.result_rc != 0,
            shown,
            root_result: self.root_result.door(),
            start: self.start.door(),
            resume: self.resume.door(),
            resume_io: self.resume_io.door(),
            job: self.job.door(),
        }
    }
}

/// アプリの根。プログラムが組み込まれた実行系のABIの印`abi`、`Image`、入る所である (docs/spec/native.mdの「`Image`」)。
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct App {
    pub abi: *const u8,
    pub image: Image,
    pub doors: Doors,
}

// SAFETY: `Image`と同じく、安全なAPIはどれも`App`のポインタの先を読み書きしない。`abi`は番地を比べるだけで、読まない
unsafe impl Sync for App {}

/// 成功したrunの終わりに、ヒープに残った物体を数えるか。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Census {
    Skip,
    Check,
}

#[derive(Debug, Clone, Copy)]
pub struct Options {
    pub census: Census,
    /// workerのスタックに予約するバイト数。スタックの上限はこの値から決めるので、どの値も安全の約束を破らない。
    /// 小さすぎる値は深さの誤りかガードページでの中止になり、大きすぎる値はworkerを作れない内部の誤りになる
    /// (docs/spec/lir.mdの「エンジンの約束」)。
    pub stack: usize,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            census: Census::Skip,
            stack: WORKER_STACK,
        }
    }
}

/// `eml_rt_failed`の`at`のうち、関数の入口を表す語。入口は地点の表に行を持たない。サービスは、この語では先に安全点として
/// 決め、上げるときは純粋さ`Effectful`で上げる。本体の定数と同じ値なら、Craneliftはそれを1つの値にして本体で生かし
/// 続けうる。そこで、下ろし方が自分では出さない負の値を選ぶ。地点を詰めた語は負にならず、整数の割り算と符号の反転は、
/// 確認のために`i64::MIN`を作る。本体がこの値を作るのは、プログラムがこの値を書いたときだけである
/// (docs/spec/native.mdの「安全点」)。
pub const ENTRY_AT: i64 = i64::MIN + 2;
// `at_word`の語は負にならないので、負の`ENTRY_AT`はどの地点の語とも重ならない
const _: () = assert!(ENTRY_AT < 0);

/// `eml_rt_failed`の`at`の、地点の添字の下の3ビット。失敗した行の純粋さ (`CAUSE_PURE`、`CAUSE_PANICS`、
/// `CAUSE_EFFECTFUL`。値は`eml_extern::Purity`の宣言の順) か、サービスが置く算術の失敗 (`CAUSE_ZERO`、
/// `CAUSE_OVERFLOW`。純粋さ`Panics`で上げる) である (docs/spec/native.mdの「externの失敗」)。
pub const CAUSE_PURE: i64 = 0;
pub const CAUSE_PANICS: i64 = 1;
pub const CAUSE_EFFECTFUL: i64 = 2;
pub const CAUSE_ZERO: i64 = 3;
pub const CAUSE_OVERFLOW: i64 = 4;
/// `at`の中の原因のビットの数。
pub const CAUSE_BITS: u32 = 3;

/// 地点`site`で原因`cause`の失敗を上げる`at`の語。
pub const fn at_word(site: u32, cause: i64) -> i64 {
    ((site as i64) << CAUSE_BITS) | cause
}

/// `eml_rt_failed`の結果の類。`RAISE_NONE`は入口の安全点が何も起こさなかったことで、`RAISE_PANIC`では`out`に
/// `[節, evidence, 文言]`を、`RAISE_IO`では`[節, evidence, 種類, 文言]`を書いてある。`eml$raise`はその節を呼び、
/// 類を返す。`RAISE_BOTTOM`は、捕まえるハンドラのない`Panic`で底までの中断を始めたことで、`eml$raise`は何も呼ばずに
/// 類を返す (docs/spec/native.mdの「externの失敗」)。
pub const RAISE_NONE: i64 = 0;
pub const RAISE_PANIC: i64 = 1;
pub const RAISE_IO: i64 = 2;
pub const RAISE_BOTTOM: i64 = 3;

#[cfg(test)]
mod tests {
    use super::{DoorRow, Doors, sig_word};
    use crate::Kind::{F64, I64};

    unsafe extern "C" fn thunk(_: *mut std::ffi::c_void, _: *const u8, _: *mut u64) {}

    fn doors(main: DoorRow) -> Doors {
        Doors {
            main,
            root_result: DoorRow::ABSENT,
            start: DoorRow::ABSENT,
            resume: DoorRow::ABSENT,
            resume_io: DoorRow::ABSENT,
            job: DoorRow::ABSENT,
            result_rc: 1,
            argv: 1,
        }
    }

    #[test]
    fn the_doors_give_their_entrances() {
        let main = DoorRow {
            thunk: Some(thunk),
            code: std::ptr::null(),
            params: 2,
        };
        let mut argv = [0u64; 1];
        let mut rows = doors(main);
        rows.job = main;
        let entrances = rows.entrances(argv.as_mut_ptr(), Some(3));
        assert_eq!(entrances.main.params, 2);
        assert!(entrances.result_rc);
        assert_eq!(entrances.shown, Some(3));
        assert_eq!(entrances.argv, argv.as_mut_ptr());
        assert!(entrances.job.is_some_and(|job| job.params == 2));
        // `thunk`のない行は、ない入る所である
        assert!(entrances.root_result.is_none());
        assert!(entrances.start.is_none() && entrances.resume.is_none());
        assert!(entrances.resume_io.is_none());
    }

    #[test]
    #[should_panic(expected = "a run has a main door")]
    fn doors_without_main_have_no_entrances() {
        let mut argv = [0u64; 1];
        doors(DoorRow::ABSENT).entrances(argv.as_mut_ptr(), None);
    }

    #[test]
    fn the_signature_word_tells_signatures_apart() {
        // 引数`n`個の一様な署名は語`n`である
        assert_eq!(sig_word(&[], I64), Some(0));
        assert_eq!(sig_word(&[I64, I64, I64], I64), Some(3));
        // `F64`の結果と、`F64`の引数のそれぞれが、別のビットを立てる
        assert_eq!(sig_word(&[I64, I64], F64), Some(2 | 1 << 16));
        assert_eq!(sig_word(&[F64, I64], I64), Some(2 | 1 << 17));
        assert_eq!(sig_word(&[I64, F64], I64), Some(2 | 1 << 18));
        let mut words = [
            sig_word(&[I64], I64),
            sig_word(&[I64], F64),
            sig_word(&[F64], I64),
            sig_word(&[I64, I64], I64),
        ];
        words.sort_unstable();
        assert!(words.windows(2).all(|pair| pair[0] != pair[1]));
        // 添字46までの`F64`の引数は語に収まり、47からは収まらない
        let mut params = vec![I64; 47];
        params[46] = F64;
        assert_eq!(sig_word(&params, I64), Some(47 | 1 << 63));
        params.push(I64);
        params[47] = F64;
        assert_eq!(sig_word(&params, I64), None);
    }

    #[test]
    fn the_uniform_signature_of_65535_parameters_has_a_word() {
        // 数が下の16ビットをすべて使う。語を持つのは一様な署名だけで、その語はタグ65535に等しい。同じ長さのほかの署名は
        // 語を持たない
        let mut params = vec![I64; 65535];
        assert_eq!(sig_word(&params, I64), Some(0xFFFF));
        assert_eq!(sig_word(&params, F64), None);
        params[0] = F64;
        assert_eq!(sig_word(&params, I64), None);
        params[0] = I64;
        params.push(I64);
        assert_eq!(sig_word(&params, I64), None);
    }
}
