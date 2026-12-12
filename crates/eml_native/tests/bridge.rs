//! 橋渡しの関数のテスト (docs/spec/native.mdの「橋渡しの関数」)。テストが作るmoduleに`eml_native::bridge::define`で
//! 橋渡しを定義し、Rustの関数をCの関数として呼ぶ。
#![cfg(not(miri))]

use std::sync::Mutex;
use std::sync::atomic::{AtomicI64, Ordering};

use cranelift_codegen::ir::{ArgumentExtension, types};
use cranelift_codegen::isa::CallConv;
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{Linkage, Module, default_libcall_names};
use eml_cabi::{Bridge, CCall};
use eml_extern::{CSignature, CType};
use eml_native::bridge;

fn signature(params: &[CType], ret: Option<CType>) -> CSignature {
    CSignature {
        params: params.to_vec(),
        ret,
    }
}

/// テストが作ったmodule。落とさずに持ち続けて、コードをプロセスの間残す。`Box::leak`ではなくstaticから辿れるように
/// 置くのは、LeakSanitizerが辿れない領域を漏れとして報告するためである。
static MODULES: Mutex<Vec<JITModule>> = Mutex::new(Vec::new());

/// `signature`の橋渡しを新しいmoduleに作る。
fn make(signature: CSignature) -> Bridge {
    let isa = eml_native::abi::isa(false).expect("Cranelift supports this machine");
    let mut module = JITModule::new(JITBuilder::with_isa(isa, default_libcall_names()));
    let id = module
        .declare_function("bridge", Linkage::Local, &bridge::signature(&module))
        .unwrap();
    bridge::define(&mut module, id, &signature).unwrap();
    module.finalize_definitions().unwrap();
    let code = module.get_finalized_function(id);
    MODULES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push(module);
    // SAFETY: `bridge::define`が`bridge::signature`で作り、finalizeを済ませた関数で、その署名は`Bridge`と同じである。
    // moduleは`MODULES`にあり、落ちない
    unsafe { std::mem::transmute::<*const u8, Bridge>(code) }
}

fn c_call(bridge: Bridge, callee: *const ()) -> CCall {
    CCall { bridge, callee }
}

/// 橋渡しを通して呼ぶ。
fn call(c: CCall, args: &[u64]) -> u64 {
    // SAFETY: テストは`args`を、呼ぶ関数のCの署名のslotの数だけ渡す
    unsafe { (c.bridge)(c.callee, args.as_ptr()) }
}

fn add_signature() -> CSignature {
    signature(&[CType::I32, CType::I32], Some(CType::I32))
}

extern "C" fn add_i32(a: i32, b: i32) -> i32 {
    a.wrapping_add(b)
}

#[allow(clippy::too_many_arguments)]
extern "C" fn sum12(
    a: i32,
    b: i64,
    c: i32,
    d: usize,
    e: i32,
    f: i32,
    g: i32,
    h: i32,
    i: i32,
    j: i32,
    x: f64,
    y: f64,
) -> i64 {
    [a, c, e, f, g, h, i, j]
        .into_iter()
        .map(i64::from)
        .sum::<i64>()
        + b
        + d as i64
        + (x + y) as i64
}

extern "C" fn neg() -> i32 {
    -7
}

/// # Safety
/// `a`と`b`は`n`個の`f64`を指す。
unsafe extern "C" fn dot(a: *const f64, b: *const f64, n: i64) -> f64 {
    let n = usize::try_from(n).unwrap();
    // SAFETY: 上の約束による
    let (a, b) = unsafe {
        (
            std::slice::from_raw_parts(a, n),
            std::slice::from_raw_parts(b, n),
        )
    };
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

extern "C" fn half(x: f64) -> f64 {
    x / 2.0
}

#[test]
fn an_i32_argument_ignores_the_upper_bits() {
    let add = c_call(make(add_signature()), add_i32 as *const ());
    let result = call(add, &[0xFFFF_FFFF_0000_0003, (-5i64) as u64]);
    assert_eq!(result as i64, -2);
}

#[test]
fn twelve_mixed_arguments() {
    let mut params = vec![CType::I32, CType::I64, CType::I32, CType::I64];
    params.extend([CType::I32; 6]);
    params.extend([CType::F64; 2]);
    let sum = c_call(
        make(signature(&params, Some(CType::I64))),
        sum12 as *const (),
    );
    let mut args: Vec<u64> = (1..=10).collect();
    args.extend([1.5f64.to_bits(), 2.5f64.to_bits()]);
    assert_eq!(call(sum, &args) as i64, 59);
}

#[test]
fn negative_i32_result() {
    let neg = c_call(make(signature(&[], Some(CType::I32))), neg as *const ());
    assert_eq!(call(neg, &[]), (-7i64) as u64);
}

#[test]
fn an_f64_result() {
    let half = c_call(
        make(signature(&[CType::F64], Some(CType::F64))),
        half as *const (),
    );
    assert_eq!(f64::from_bits(call(half, &[3.0f64.to_bits()])), 1.5);
    let dot = c_call(
        make(signature(
            &[CType::I64, CType::I64, CType::I64],
            Some(CType::F64),
        )),
        dot as *const (),
    );
    let a = [1.0f64, 2.0, 3.0];
    let b = [4.0f64, 5.0, 6.0];
    let args = [
        a.as_ptr().expose_provenance() as u64,
        b.as_ptr().expose_provenance() as u64,
        3,
    ];
    assert_eq!(f64::from_bits(call(dot, &args)), 32.0);
}

static STORED: AtomicI64 = AtomicI64::new(0);

extern "C" fn store(value: i64) {
    STORED.store(value, Ordering::SeqCst);
}

#[test]
fn a_void_result_is_zero() {
    let store = c_call(make(signature(&[CType::I64], None)), store as *const ());
    assert_eq!(call(store, &[42]), 0);
    assert_eq!(STORED.load(Ordering::SeqCst), 42);
}

#[test]
fn no_arguments() {
    let neg = c_call(make(signature(&[], Some(CType::I32))), neg as *const ());
    // 引数のない橋渡しは`args`を読まないので、nullを渡してよい
    // SAFETY: 署名にslotがない
    let result = unsafe { (neg.bridge)(neg.callee, std::ptr::null()) };
    assert_eq!(result as i64, -7);
}

#[test]
fn eight_threads() {
    let add = c_call(make(add_signature()), add_i32 as *const ());
    let sums: Vec<i64> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..8u64)
            .map(|t| {
                scope.spawn(move || {
                    (0..100_000u64)
                        .map(|i| call(add, &[i, t]) as i64)
                        .sum::<i64>()
                })
            })
            .collect();
        threads.into_iter().map(|t| t.join().unwrap()).collect()
    });
    for (t, sum) in sums.into_iter().enumerate() {
        assert_eq!(sum, 4_999_950_000 + 100_000 * t as i64);
    }
}

extern "C" fn dirty_upper_bits() -> i64 {
    0x1_FFFF_FFFB
}

#[test]
fn an_i32_result_is_extended_by_the_bridge() {
    let dirty = c_call(
        make(signature(&[], Some(CType::I32))),
        dirty_upper_bits as *const (),
    );
    assert_eq!(call(dirty, &[]) as i64, -5);
}

#[test]
fn c_signature_has_no_extension() {
    let signature = bridge::c_signature(
        &signature(&[CType::I32, CType::I64, CType::F64], Some(CType::I32)),
        CallConv::SystemV,
    );
    let params: Vec<_> = signature
        .params
        .iter()
        .map(|param| (param.value_type, param.extension))
        .collect();
    assert_eq!(
        params,
        [
            (types::I32, ArgumentExtension::None),
            (types::I64, ArgumentExtension::None),
            (types::F64, ArgumentExtension::None),
        ]
    );
    let returns: Vec<_> = signature
        .returns
        .iter()
        .map(|ret| (ret.value_type, ret.extension))
        .collect();
    assert_eq!(returns, [(types::I32, ArgumentExtension::None)]);
    assert_eq!(signature.call_conv, CallConv::SystemV);
}
