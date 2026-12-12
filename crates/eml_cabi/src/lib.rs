//! Cの関数を呼ぶコードのポインタ。呼ぶ先とdtorは`eml_clink`が解決し、橋渡しはJITのホストの表かAOTのobjectが持つ。
//! ネイティブのコードは呼ぶ先を直接呼び、`blocking`の仕事は橋渡しを通して呼ぶ。
//! `Ctx`に関わらないので、`eml_heap`に依存せず、`eml_extern`だけに依存する葉のcrateにする。

use eml_extern::{CFunction, CHandleType};

/// 引数の語の列を読んで C の関数を呼び、結果を1語で返す。
pub type Bridge = unsafe extern "C" fn(callee: *const (), args: *const u64) -> u64;

pub type Dtor = unsafe extern "C" fn(*mut core::ffi::c_void);

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct CCall {
    pub bridge: Bridge,
    pub callee: *const (),
}

// SAFETY: 2つのポインタが指すコードは、プロセスが終わるまで外さない。橋渡しの関数は状態を持たないので、
// どのスレッドから呼んでもよい (docs/spec/native.md の「橋渡しの関数」、docs/spec/native.md の「ライブラリと記号」)。
unsafe impl Send for CCall {}
unsafe impl Sync for CCall {}

/// `Program::c_functions`と`Program::c_handles`に並びをそろえた、Cの関数の呼ぶ先とハンドルの型のdtor。ネイティブのコードは
/// ポインタを確かめずに各呼ぶ先を直接呼ぶので、欄を非公開にし、作るのを`unsafe`の`new`に限る。空の`default`は何も
/// 呼ばないので安全である。ポインタを保証するのはつないだときの宣言なので、`Linked`はその宣言の写しを持ち、読み込む側が
/// `fits`でプログラムの表と比べる。別のプログラムのためにつないだ`Linked`を渡しても、その宣言が保証しない呼び方でCの
/// 関数やdtorを呼ばないためである。橋渡しは持たない。橋渡しは署名だけで決まるので、ホストが持つ
/// (docs/spec/native.mdの「橋渡しの関数」)。
#[derive(Clone, Debug, Default)]
pub struct Linked {
    functions: Vec<CFunction>,
    callees: Vec<*const ()>,
    handles: Vec<CHandleType>,
    dtors: Vec<Option<Dtor>>,
}

// SAFETY: 呼ぶ先のポインタが指すコードは、プロセスが終わるまで外さない。`Linked`はポインタを運ぶだけで、参照外ししない
// (docs/spec/native.mdの「ライブラリと記号」)。
unsafe impl Send for Linked {}
unsafe impl Sync for Linked {}

impl Linked {
    /// `calls`はCの関数の表の順の (宣言, 呼ぶ先)、`dtors`はハンドルの型の表の順の (宣言, dtor) である。
    ///
    /// # Safety
    /// `calls`のそれぞれの呼ぶ先は、組にした宣言の記号を、プログラムの`links`を合わせた並びから解決して得た関数で、
    /// その宣言の`c_signature()`の署名を持つ。`dtors`のそれぞれは、宣言がdtorを持つときに限り`Some`で、そのdtorの記号を
    /// 同じ並びから解決して得た、`void f(void*)`として呼べる関数である。Cの記号の名前空間はプログラムに1つなので、同じ
    /// 記号はどの宣言でも同じアドレスである。読み込む側はこれも確かめる。どのポインタも、プロセスが終わるまで有効な
    /// コードを指す (docs/spec/native.mdの「ライブラリと記号」)。宣言が読み込むプログラムの表と同じことは、読み込む側が
    /// `fits`で確かめる。
    pub unsafe fn new(
        calls: Vec<(CFunction, *const ())>,
        dtors: Vec<(CHandleType, Option<Dtor>)>,
    ) -> Linked {
        let (functions, callees) = calls.into_iter().unzip();
        let (handles, dtors) = dtors.into_iter().unzip();
        Linked {
            functions,
            callees,
            handles,
            dtors,
        }
    }

    /// Cの関数の表の順の呼ぶ先。
    pub fn callees(&self) -> &[*const ()] {
        &self.callees
    }

    /// ハンドルの型の表の順の dtor。
    pub fn dtors(&self) -> &[Option<Dtor>] {
        &self.dtors
    }

    /// つないだときの宣言がプログラムの表と同じか。ハンドルの型の番号は表の位置なので、`load` が番号を付け直す前の
    /// 表と比べる。読み込む側が、呼ぶ前に確かめるために使う。
    pub fn fits(&self, functions: &[CFunction], handles: &[CHandleType]) -> bool {
        self.functions == functions && self.handles == handles
    }
}
