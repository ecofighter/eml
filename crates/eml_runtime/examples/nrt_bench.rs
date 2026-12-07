//! エントリのstubと、2つのエントリの形の費用を測る (docs/implementation/benchmarks.md の「命令の数の測り方」)。
use std::hint::black_box;
use std::sync::Arc;

use eml_heap::{Buffering, Control, Ctx, Fast, Heap, HostRef, Limits, StdHost};
use eml_runtime::{Fatal, eml_enter};

eml_runtime::entries! {
    const BENCH;

    plain[Service] fn eml_t_plain(ctx, a: i64) -> i64 {
        let _ = ctx;
        a + 1
    }

    shim[Service] fn eml_t_shim(ctx, a: i64) -> i64 {
        let _ = ctx;
        Ok::<i64, Fatal>(a + 1)
    }
}

unsafe extern "C" fn add_one(_ctx: *mut std::ffi::c_void, _entry: *const u8, argv: *mut u64) {
    unsafe { *argv += 1 };
}

fn main() {
    let case = std::env::args().nth(1).unwrap_or_default();
    let host = StdHost::new(
        Box::new(std::io::sink()),
        Box::new(std::io::sink()),
        std::path::PathBuf::new(),
        Buffering::Block,
    );
    let mut ctx = Box::new(Ctx::<Fast>::new(
        Arc::new(Control::new(Limits::default())),
        HostRef::new(Arc::new(host)),
    ));
    let raw: *mut Ctx<Fast> = &mut *ctx;
    let plain = black_box(BENCH::<eml_heap::Fast>()[0].address)();
    let shim = black_box(BENCH::<eml_heap::Fast>()[1].address)();
    type F = unsafe extern "C" fn(*mut Ctx<Fast>, i64) -> i64;
    let mut x = 0i64;
    match case.as_str() {
        "empty" => {}
        "enter" => {
            let mut argv = [0u64];
            for _ in 0..10_000_000 {
                unsafe {
                    Fatal::entered(eml_enter(
                        raw.cast(),
                        black_box(add_one),
                        std::ptr::null(),
                        argv.as_mut_ptr(),
                    ))
                    .unwrap()
                };
            }
            x = argv[0] as i64;
        }
        "entry-plain" => {
            let f = unsafe { std::mem::transmute::<*const u8, F>(plain) };
            for _ in 0..100_000_000 {
                x = unsafe { f(raw, x) };
            }
        }
        "entry-shim" => {
            let f = unsafe { std::mem::transmute::<*const u8, F>(shim) };
            for _ in 0..100_000_000 {
                x = unsafe { f(raw, x) };
            }
        }
        other => panic!("a case: empty, enter, entry-plain, entry-shim; got {other:?}"),
    }
    println!("{x}");
    pin_one_page();
}

/// 計測の後に、大きい物体のページを1回留めて外す。プログラムのどこにも留めがないと、コンパイラは大きい物体を
/// 空ける道から留めの確かめを消すことがあり、計測は`eml`が実行しない解放を測る。計測の前に呼ぶと計測のループが
/// 繰り返しごとに1命令変わったので、計測の後に呼ぶ
/// (docs/implementation/benchmarks.mdの「計測のプログラムのページの留め」)。
fn pin_one_page() {
    let mut heap = Heap::<Fast>::new();
    // 小さい物体の上限の128語を超える長さにして、大きい物体のページに置く
    let w = heap.alloc_unboxed(1024, 0, false);
    // SAFETY: wはこのヒープで確保した生きている物体である。
    let pin = unsafe { heap.pin(w) }
        .unwrap()
        .expect("a large array is pinned");
    // SAFETY: wの参照を1つ持っている。留めている間にページは取り置かれ、留めを落とすときにOSに返る。
    unsafe { heap.decref(w) }.unwrap();
    drop(pin);
}
