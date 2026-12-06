//! `blocking`の呼び出しのテストが使うCの関数と、その`CRow`の表。Cの関数の代わりはRustの`extern "C" fn`で、slotの
//! 位置を参照外ししない。Miriの`-Zmiri-strict-provenance`の下では、整数から位置を作れないためである。位置を書く
//! 呼ばれる関数は、代役のテスト (Miriでは流さない) だけが使う。
#![allow(unsafe_code)]
// Miriは代役のテストを流さないので、それだけが使う関数が残る
#![cfg_attr(miri, allow(dead_code))]

use std::collections::{HashMap, HashSet};
use std::sync::{Condvar, Mutex, PoisonError};
use std::thread::{self, ThreadId};
use std::time::Duration;

use eml_cabi::{Bridge, CCall, Dtor};
use eml_extern::{CFunction, CHandleId, CInt, CParam, CRet};

use crate::image::CRow;

/// Cの関数の宣言と、その行。行は宣言の位置を持つので、宣言の`Vec`は作った後に変えない。
pub(crate) struct Table {
    /// 行が指す宣言。持つだけで、読むのは行である。
    _functions: Vec<CFunction>,
    pub(crate) rows: Vec<CRow>,
}

// SAFETY: 行の`function`は、この表が持ち、変えない宣言を指す。`CFunction`は`Sync`で、`CCall`はどのスレッドから
// 呼んでもよく (`eml_cabi`)、`Dtor`は関数のポインタである。表は読むだけである
unsafe impl Sync for Table {}
// SAFETY: 上と同じ。宣言の`Vec`のバッファは表を移しても動かない
unsafe impl Send for Table {}

/// 表の1行の作り方。
pub(crate) struct Def {
    pub(crate) params: Vec<CParam>,
    pub(crate) ret: CRet,
    pub(crate) bridge: Bridge,
    pub(crate) callee: *const (),
    pub(crate) dtor: Option<Dtor>,
}

impl Table {
    pub(crate) fn new(defs: Vec<Def>) -> Table {
        let functions: Vec<CFunction> = defs
            .iter()
            .enumerate()
            .map(|(i, def)| {
                CFunction::new(
                    format!("Test.f{i}"),
                    format!("f{i}"),
                    Vec::new(),
                    false,
                    true,
                    def.params.clone(),
                    def.ret,
                )
            })
            .collect();
        let rows = defs
            .iter()
            .zip(&functions)
            .map(|(def, function)| CRow {
                function: function as *const CFunction,
                call: CCall {
                    bridge: def.bridge,
                    callee: def.callee,
                },
                dtor: def.dtor,
            })
            .collect();
        Table {
            _functions: functions,
            rows,
        }
    }

    /// 行`i`の`DATUM_C`の値。生成したコードと同じく、行の番地である。
    pub(crate) fn cfn(&self, i: usize) -> i64 {
        (&raw const self.rows[i]).addr() as i64
    }

    /// 行`i`。
    pub(crate) fn row(&self, i: usize) -> &CRow {
        &self.rows[i]
    }
}

/// `(I64) -> I64`の橋渡し。
///
/// # Safety
/// `callee`はこの署名の関数で、`args`は1つのslotを読める。
pub(crate) unsafe extern "C" fn i64_to_i64(callee: *const (), args: *const u64) -> u64 {
    // SAFETY: 呼ぶ側の約束
    unsafe {
        let f = std::mem::transmute::<*const (), extern "C" fn(i64) -> i64>(callee);
        f(*args as i64) as u64
    }
}

/// `(I64, I64) -> void`の橋渡し。
///
/// # Safety
/// `callee`はこの署名の関数で、`args`は2つのslotを読める。
pub(crate) unsafe extern "C" fn i64_i64_to_void(callee: *const (), args: *const u64) -> u64 {
    // SAFETY: 呼ぶ側の約束
    unsafe {
        let f = std::mem::transmute::<*const (), extern "C" fn(i64, i64)>(callee);
        f(*args as i64, *args.add(1) as i64);
    }
    0
}

/// `(I64, I64, I64) -> void`の橋渡し。
///
/// # Safety
/// `callee`はこの署名の関数で、`args`は3つのslotを読める。
pub(crate) unsafe extern "C" fn i64x3_to_void(callee: *const (), args: *const u64) -> u64 {
    // SAFETY: 呼ぶ側の約束
    unsafe {
        let f = std::mem::transmute::<*const (), extern "C" fn(i64, i64, i64)>(callee);
        f(*args as i64, *args.add(1) as i64, *args.add(2) as i64);
    }
    0
}

/// 呼ばれたスレッドを`key`の番号で覚えてから、`x + 1`を返す。
pub(crate) extern "C" fn add_one(x: i64) -> i64 {
    note(x, thread::current().id());
    x + 1
}

/// tagを32ビット上に詰めた、nullでないハンドルを返す。`tag`が負ならnullを返す。
pub(crate) extern "C" fn made(tag: i64) -> i64 {
    if tag < 0 { 0 } else { (tag << 32) | 1 }
}

/// 受けたハンドルのtagを番号として、dtorを走らせたスレッドを覚える。位置は参照外ししない。
///
/// # Safety
/// どの値で呼んでもよい。
pub(crate) unsafe extern "C" fn destroyed(h: *mut std::ffi::c_void) {
    note(-((h.addr() as i64) >> 32), thread::current().id());
}

/// 受けた位置`p`を`key`の番号で覚える。参照外ししない。
pub(crate) extern "C" fn keep(p: i64, key: i64) {
    PLACES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_default()
        .insert(key, p);
}

/// 位置`p`の`n`個の`i64`に`i + 1`を書き、`p`を番号`n`で覚える。
pub(crate) extern "C" fn fill(p: i64, n: i64) {
    keep(p, n);
    // SAFETY: 実行系は一意な`MutUnboxedArray Int`の要素0の位置を渡し、呼び手は`n`を要素の数にする
    let a = unsafe {
        std::slice::from_raw_parts_mut(
            std::ptr::with_exposed_provenance_mut::<i64>(p as usize),
            n as usize,
        )
    };
    for (i, x) in a.iter_mut().enumerate() {
        *x = i as i64 + 1;
    }
}

/// 位置`p`を番号`gate`で覚え、鍵`gate`を開け、鍵`gate + 1`を待ってから`p`の`n`個の`i64`に`i + 1`を書き、鍵`gate + 2`
/// を開ける。見張りで開かなければ何も書かない。
pub(crate) extern "C" fn fill_gated(p: i64, n: i64, gate: i64) {
    keep(p, gate);
    open(gate);
    if !wait(gate + 1) {
        return;
    }
    // SAFETY: `fill`と同じ。runが見捨てた後も、留めがページを残している
    let a = unsafe {
        std::slice::from_raw_parts_mut(
            std::ptr::with_exposed_provenance_mut::<i64>(p as usize),
            n as usize,
        )
    };
    for (i, x) in a.iter_mut().enumerate() {
        *x = i as i64 + 1;
    }
    open(gate + 2);
}

/// 番号ごとに覚えたスレッド。テストは互いに違う番号を使う。
static THREADS: Mutex<Option<HashMap<i64, Vec<ThreadId>>>> = Mutex::new(None);

fn note(key: i64, thread: ThreadId) {
    THREADS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_default()
        .entry(key)
        .or_default()
        .push(thread);
}

/// 番号`key`で覚えたスレッドを取り除いて返す。dtorの番号はtagの符号を変えたものである。
pub(crate) fn noted(key: i64) -> Vec<ThreadId> {
    THREADS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_default()
        .remove(&key)
        .unwrap_or_default()
}

/// 番号ごとに覚えた位置。テストは互いに違う番号を使う。
static PLACES: Mutex<Option<HashMap<i64, i64>>> = Mutex::new(None);

/// 番号`key`で覚えた位置を取り除いて返す。
pub(crate) fn kept(key: i64) -> Option<i64> {
    PLACES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_default()
        .remove(&key)
}

/// 開いた鍵の番号。待ちが消費する。
static GATES: Mutex<Option<HashSet<i64>>> = Mutex::new(None);
static GATES_CHANGED: Condvar = Condvar::new();

/// テストが壊れて鍵が開かないときに、プロセスを止めないための見張り。ふつうのrunでは届かない。
const WATCHDOG: Duration = Duration::from_secs(10);

/// 鍵`id`を開く。開いた鍵は1回の`wait`が消費する。
pub(crate) fn open(id: i64) {
    GATES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_default()
        .insert(id);
    GATES_CHANGED.notify_all();
}

/// 鍵`id`が開くまで待って消費し、真を返す。見張りの間に開かなければ偽を返す。
pub(crate) fn wait(id: i64) -> bool {
    let gates = GATES.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut gates, _) = GATES_CHANGED
        .wait_timeout_while(gates, WATCHDOG, |open| {
            !open.as_ref().is_some_and(|open| open.contains(&id))
        })
        .unwrap_or_else(PoisonError::into_inner);
    gates.get_or_insert_default().remove(&id)
}

/// `(Int) -> Int`の行。
pub(crate) fn add_one_def() -> Def {
    Def {
        params: vec![CParam::Int(CInt::I64)],
        ret: CRet::Int(CInt::I64),
        bridge: i64_to_i64,
        callee: add_one as *const (),
        dtor: None,
    }
}

/// `(Int) -> Handle`の行。dtorは`destroyed`である。
pub(crate) fn made_def() -> Def {
    Def {
        params: vec![CParam::Int(CInt::I64)],
        ret: CRet::Handle(CHandleId(0)),
        bridge: i64_to_i64,
        callee: made as *const (),
        dtor: Some(destroyed),
    }
}

/// 引数`param`と`Int`を受け、何も返さず、位置を覚えるだけの行。
pub(crate) fn keep_def(param: CParam) -> Def {
    Def {
        params: vec![param, CParam::Int(CInt::I64)],
        ret: CRet::Void,
        bridge: i64_i64_to_void,
        callee: keep as *const (),
        dtor: None,
    }
}

/// `(MutUnboxedArray, Int) -> ()`の`fill`の行。
pub(crate) fn fill_def() -> Def {
    Def {
        params: vec![CParam::MutUnboxedArray, CParam::Int(CInt::I64)],
        ret: CRet::Void,
        bridge: i64_i64_to_void,
        callee: fill as *const (),
        dtor: None,
    }
}

/// `(MutUnboxedArray, Int, Int) -> ()`の`fill_gated`の行。
pub(crate) fn fill_gated_def() -> Def {
    Def {
        params: vec![
            CParam::MutUnboxedArray,
            CParam::Int(CInt::I64),
            CParam::Int(CInt::I64),
        ],
        ret: CRet::Void,
        bridge: i64x3_to_void,
        callee: fill_gated as *const (),
        dtor: None,
    }
}
