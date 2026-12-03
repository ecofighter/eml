/// 計測の前に、大きい物体のページを1回留めて外す。プログラムのどこにも留めがないと、コンパイラは大きい物体を
/// 空ける道から留めの確かめを消し、計測は`eml`が実行しない解放を測る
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
