//! 領域の行の本体のテスト。失敗の道もworkerを読まない本体を直接呼ぶので、Miriでも流す
//! (docs/implementation/testing.mdの「`eml_runtime`の検証」)。どのテストの番地も、切り出したブロックの中か、
//! 登録していないページか、大きい物体のページの終わりにある (docs/spec/object-model.mdの「検査モードの約束」)。ファイル
//! 全体がテストだが、テストを1つのmoduleに入れて`cfg(test)`を付ける。`eml_native`の`tests/placement.rs`の走査は、
//! ファイルでなくこの属性でテストのコードを見分けるためである。
#![allow(unsafe_code)]

#[cfg(test)]
mod cells {

    use std::sync::Arc;

    use eml_heap::layout::{EXTENDED_FIRST, slot_byte_offset};
    use eml_heap::{
        Buffering, Checked, Control, Ctx, Fast, HeapError, HostRef, Limits, Mode, Owners, StdHost,
        Word,
    };
    use eml_sched::error::RunFault;

    use super::super::body::{
        HeapArenaClose, HeapArenaNew, HeapArenaOpen, HeapGet, HeapNew, HeapSet, HeapSwap,
    };
    use super::super::{FIRST_CAP, NEWEST};

    fn host() -> HostRef {
        HostRef::new(Arc::new(StdHost::new(
            Box::new(std::io::sink()),
            Box::new(std::io::sink()),
            std::path::PathBuf::new(),
            Buffering::Block,
        )))
    }

    fn ctx<M: Mode>() -> Box<Ctx<M>> {
        Box::new(Ctx::new(Arc::new(Control::new(Limits::default())), host()))
    }

    /// 生きている物体の数。不死の物体とダミーも数えるので、前後の数を比べる。
    fn live<M: Mode>(ctx: &mut Ctx<M>) -> usize {
        // SAFETY: 列挙は物体に触れず、ヒープを入れ替えない
        unsafe { ctx.heap_mut() }.live_objects().len()
    }

    /// chunk `chunk`の物理の添字`p`の語の番地。エントリに渡す`Ref`の語と同じ形である。
    fn slot_of(chunk: Word, p: usize) -> i64 {
        (chunk.bits() + slot_byte_offset(p)) as i64
    }

    /// 領域`rg`のchunkを新しい順に並べる。
    ///
    /// # Safety
    /// `rg`は`ctx`の生きている領域である。
    unsafe fn chunks<M: Mode>(ctx: &mut Ctx<M>, rg: Word) -> Vec<Word> {
        // SAFETY: 呼ぶ側の約束。chunkのつなぎは`()`か生きているchunkである
        unsafe {
            let heap = ctx.heap();
            let mut out = Vec::new();
            let mut c = heap.field(rg, NEWEST).unwrap();
            while c.is_ptr() {
                out.push(c);
                c = heap.field(c, EXTENDED_FIRST).unwrap();
            }
            out
        }
    }

    /// 領域`rg`に`x`を持つslotを作る。
    ///
    /// # Safety
    /// `rg`は`ctx`の生きている領域で、`x`は即値か`ctx`の生きている物体で、その参照はslotへ移る。
    unsafe fn new_cell<M: Mode>(ctx: &mut Ctx<M>, rg: Word, x: Word) -> Result<i64, RunFault> {
        // SAFETY: 呼ぶ側の約束。名札は生きている領域のものである
        unsafe {
            let region = HeapArenaOpen(ctx, rg)?;
            HeapNew(ctx, region, x)
        }
    }

    /// `n`個のslotを作り、`i`番目には`values(i)`を入れる。番地を作った順に返す。
    ///
    /// # Safety
    /// `rg`は`ctx`の生きている領域で、`values`の語は即値か`ctx`の生きている物体で、その参照はslotへ移る。
    unsafe fn fill<M: Mode>(
        ctx: &mut Ctx<M>,
        rg: Word,
        n: usize,
        values: impl Fn(&mut Ctx<M>, usize) -> Word,
    ) -> Vec<i64> {
        (0..n)
            .map(|i| {
                let x = values(ctx, i);
                // SAFETY: 呼ぶ側の約束
                unsafe { new_cell(ctx, rg, x) }.unwrap()
            })
            .collect()
    }

    /// 3つのchunkの境をまたいで作ったslotが、どれも自分の値を持ち、鎖が新しい順につながる。検査モードでは`get`で読み
    /// 戻す。速いモードのエントリは番地を引けないので、chunkの上の`field`で確かめる。
    fn crosses_three_boundaries<M: Mode>() {
        let n = FIRST_CAP + 31 + 63 + 1;
        let mut ctx = ctx::<M>();
        let before = live(&mut ctx);
        // SAFETY: 領域と値はこのテストが作り、slotの参照は領域が持つ
        unsafe {
            let rg = HeapArenaNew(&mut ctx, 0).unwrap();
            let text = ctx.heap_mut().alloc_string("kept");
            let addresses = fill(&mut ctx, rg, n, |ctx, i| {
                if i == 20 {
                    // 物体の値も、領域とともに1度だけ解放される
                    ctx.heap_mut().dup(text).unwrap();
                    text
                } else {
                    Word::imm(i as i64)
                }
            });
            let chain = chunks(&mut ctx, rg);
            let caps: Vec<usize> = chain
                .iter()
                .map(|&c| ctx.heap().scanned_len(c).unwrap() - 1)
                .collect();
            assert_eq!(caps, [127, 63, 31, 15]);
            let mut k = 0;
            for &c in chain.iter().rev() {
                let cap = ctx.heap().scanned_len(c).unwrap() - 1;
                for j in 1..=cap {
                    if k == n {
                        break;
                    }
                    let p = EXTENDED_FIRST + j;
                    assert_eq!(addresses[k], slot_of(c, p));
                    let expected = if k == 20 { text } else { Word::imm(k as i64) };
                    assert_eq!(ctx.heap().field(c, p), Ok(expected));
                    k += 1;
                }
            }
            assert_eq!(k, n);
            if M::CHECKED {
                for (i, &a) in addresses.iter().enumerate() {
                    let v = HeapGet(&mut ctx, a).unwrap();
                    if i == 20 {
                        assert_eq!(v, text);
                        ctx.heap_mut().decref(v).unwrap();
                    } else {
                        assert_eq!(v, Word::imm(i as i64));
                    }
                }
            }
            ctx.heap_mut().decref(text).unwrap();
            HeapArenaClose(&mut ctx, rg).unwrap();
        }
        assert_eq!(live(&mut ctx), before);
    }

    #[test]
    fn new_crosses_three_chunk_boundaries() {
        crosses_three_boundaries::<Fast>();
        crosses_three_boundaries::<Checked>();
    }

    /// 検査モードの`set`と`swap`は、slotの値を替える。`set`は古い値を手放し、`swap`は古い値を返す。
    #[test]
    fn set_and_swap_replace_the_value() {
        let mut ctx = ctx::<Checked>();
        let before = live(&mut ctx);
        // SAFETY: 上と同じ
        unsafe {
            let rg = HeapArenaNew(&mut ctx, 0).unwrap();
            let a = new_cell(&mut ctx, rg, Word::imm(1)).unwrap();
            let s = ctx.heap_mut().alloc_string("old");
            assert_eq!(HeapSet(&mut ctx, a, s), Ok(()));
            let t = ctx.heap_mut().alloc_string("new");
            assert_eq!(HeapSwap(&mut ctx, a, t), Ok(s));
            ctx.heap_mut().decref(s).unwrap();
            assert_eq!(HeapSet(&mut ctx, a, Word::imm(3)), Ok(()));
            assert_eq!(HeapGet(&mut ctx, a), Ok(Word::imm(3)));
            HeapArenaClose(&mut ctx, rg).unwrap();
        }
        assert_eq!(live(&mut ctx), before);
        ctx.check_invariants().unwrap();
    }

    /// `f`が内部の誤りを返し、生きている物体の数を変えず、不変条件を崩さない。
    fn refused(ctx: &mut Ctx<Checked>, f: impl FnOnce(&mut Ctx<Checked>) -> Result<i64, RunFault>) {
        let before = live(ctx);
        let r = f(ctx);
        assert!(matches!(r, Err(RunFault::Internal(_))), "{r:?}");
        assert_eq!(live(ctx), before);
        ctx.check_invariants().unwrap();
    }

    /// 検査モードのエントリの3つが、`a`をどれも断る。値の引数は即値なので、断っても数は変わらない。
    fn all_refuse(ctx: &mut Ctx<Checked>, a: i64) {
        // SAFETY: エントリは番地を確かめてから記憶に触る。`ctx`は生きている
        unsafe {
            refused(ctx, |c| HeapGet(c, a).map(|w| w.bits() as i64));
            refused(ctx, |c| HeapSet(c, a, Word::imm(9)).map(|()| 0));
            refused(ctx, |c| {
                HeapSwap(c, a, Word::imm(9)).map(|w| w.bits() as i64)
            });
        }
    }

    /// 番地の確かめの順のどの段でも断る (docs/spec/object-model.mdの「領域とchunk」)。
    #[test]
    fn the_entries_refuse_what_is_not_a_slot_of_a_live_chunk() {
        let mut ctx = ctx::<Checked>();
        // SAFETY: 上と同じ
        unsafe {
            let rg = HeapArenaNew(&mut ctx, 0).unwrap();
            // 5つ目のchunkは容量255で、大きい物体のページにある
            let n = FIRST_CAP + 31 + 63 + 127 + 1;
            let addresses = fill(&mut ctx, rg, n, |_, i| Word::imm(i as i64));
            let chain = chunks(&mut ctx, rg);
            let (large, first) = (chain[0], chain[chain.len() - 1]);
            assert_eq!(ctx.heap().scanned_len(large), Ok(256));
            // 語に揃わない番地
            all_refuse(&mut ctx, addresses[0] + 4);
            // 番地0
            all_refuse(&mut ctx, 0);
            // 数の語とつなぎの語
            all_refuse(&mut ctx, slot_of(first, 0));
            all_refuse(&mut ctx, slot_of(first, EXTENDED_FIRST));
            // 小さいブロックのchunkの、最後のslotの後ろの語。ブロックの大きさの級の余りの中にある
            let past = slot_of(first, EXTENDED_FIRST + FIRST_CAP + 1);
            assert_eq!(
                ctx.heap().block_at(past as usize),
                Ok((first, EXTENDED_FIRST + FIRST_CAP + 1))
            );
            all_refuse(&mut ctx, past);
            // 大きい物体のページのchunkの、最後のslotの後ろの語。ブロックはページの終わりまでなので、表で断る
            let end = slot_of(large, EXTENDED_FIRST + 256);
            assert_eq!(
                ctx.heap().block_at(end as usize),
                Err(HeapError::UnknownPage)
            );
            all_refuse(&mut ctx, end);
            // 利用者の`Array`の要素
            let array = ctx.array_make(3, Word::imm(0), false).unwrap();
            all_refuse(&mut ctx, slot_of(array, EXTENDED_FIRST + 1));
            ctx.heap_mut().decref(array).unwrap();
            // 別の論理のworker
            let other = ctx.heap_mut().fork_worker();
            let evv = ctx.switch_task(Word::UNIT, other);
            all_refuse(&mut ctx, addresses[0]);
            let back = ctx.switch_task(evv, 0);
            assert_eq!(back, Word::UNIT);
            assert_eq!(ctx.heap_mut().retire_worker(other), Ok(()));
            // 領域を手放した後の古い番地。空けたchunkは隔離されている
            HeapArenaClose(&mut ctx, rg).unwrap();
            all_refuse(&mut ctx, addresses[0]);
            all_refuse(&mut ctx, addresses[n - 1]);
        }
        assert!(ctx.leaks().is_empty());
    }

    /// `ref`も、検査モードでは生きている領域の名札のほかを断る。値は即値なので、断っても数は変わらない。
    #[test]
    fn new_refuses_what_is_not_a_live_region() {
        let mut ctx = ctx::<Checked>();
        // SAFETY: 上と同じ
        unsafe {
            let rg = HeapArenaNew(&mut ctx, 0).unwrap();
            let region = HeapArenaOpen(&mut ctx, rg).unwrap();
            let cell = HeapNew(&mut ctx, region, Word::imm(1)).unwrap();
            let array = ctx.array_make(3, Word::imm(0), false).unwrap();
            let at = region.bits();
            for a in [0, at + 4, at + 8, cell as usize, array.bits()] {
                refused(&mut ctx, |c| HeapNew(c, Word::from_bits(a), Word::imm(9)));
            }
            ctx.heap_mut().decref(array).unwrap();
            // 線形な物体でも、走査する語の数が違えば領域でない
            let pair = ctx.heap_mut().alloc_data(0, 2, 1, true);
            refused(&mut ctx, |c| HeapNew(c, pair, Word::imm(9)));
            ctx.heap_mut().decref(pair).unwrap();
            assert_eq!(HeapArenaClose(&mut ctx, rg), Ok(()));
            refused(&mut ctx, |c| HeapNew(c, region, Word::imm(9)));
        }
        assert!(ctx.leaks().is_empty());
    }

    /// 失敗しない行は、確保量の上限を使い切った`Ctx`でも`Ok`を返す。上限は安全点で読む
    /// (docs/spec/scheduler.mdの「上限と割り込み」)。
    #[test]
    fn region_rows_return_ok_on_an_exhausted_budget() {
        let mut ctx = Box::new(Ctx::<Checked>::new(
            Arc::new(Control::new(Limits {
                max_bytes: 0,
                ..Limits::default()
            })),
            host(),
        ));
        // SAFETY: 上と同じ
        unsafe {
            let rg = HeapArenaNew(&mut ctx, 0).unwrap();
            let a = fill(&mut ctx, rg, FIRST_CAP + 1, |_, i| Word::imm(i as i64));
            assert_eq!(
                HeapGet(&mut ctx, a[FIRST_CAP]),
                Ok(Word::imm(FIRST_CAP as i64))
            );
            assert_eq!(HeapSwap(&mut ctx, a[0], Word::imm(-1)), Ok(Word::imm(0)));
            HeapArenaClose(&mut ctx, rg).unwrap();
        }
    }

    /// 速いモードのエントリは番地を引けないので、生きているslotの番地でも内部の誤りを返し、slotに触らない。
    #[test]
    fn fast_entries_do_not_touch_memory() {
        let mut ctx = ctx::<Fast>();
        let before = live(&mut ctx);
        // SAFETY: 上と同じ
        unsafe {
            let rg = HeapArenaNew(&mut ctx, 0).unwrap();
            let a = new_cell(&mut ctx, rg, Word::imm(7)).unwrap();
            let c = chunks(&mut ctx, rg)[0];
            assert!(matches!(HeapGet(&mut ctx, a), Err(RunFault::Internal(_))));
            assert!(matches!(
                HeapSet(&mut ctx, a, Word::imm(8)),
                Err(RunFault::Internal(_))
            ));
            assert!(matches!(
                HeapSwap(&mut ctx, a, Word::imm(8)),
                Err(RunFault::Internal(_))
            ));
            assert_eq!(ctx.heap().field(c, EXTENDED_FIRST + 1), Ok(Word::imm(7)));
            HeapArenaClose(&mut ctx, rg).unwrap();
        }
        assert_eq!(live(&mut ctx), before);
    }

    /// 領域を、同じ`Control`の2つ目の`Ctx`の論理のworkerへ`share`で移す。受け手は自分のスレッドで、移したchunkを
    /// 検査モードのエントリで読み書きし、chunkの境をまたいで新しいslotを作る。
    #[test]
    fn a_moved_region_is_usable_on_the_receiver() {
        let control = Arc::new(Control::new(Limits {
            workers: 1,
            ..Limits::default()
        }));
        let owners = Owners::new();
        let mut a = Box::new(Ctx::<Checked>::for_worker(
            Arc::clone(&control),
            &owners,
            host(),
            0,
        ));
        let b = Box::new(Ctx::<Checked>::for_worker(control, &owners, host(), 1));
        let before = live(&mut a);
        // SAFETY: 領域と値はこのテストが作る。`share`の後、領域とchunkは受け手のものになり、送り手は触らない
        let (rg, addresses, receiver) = unsafe {
            let rg = HeapArenaNew(&mut a, 0).unwrap();
            let addresses = fill(&mut a, rg, FIRST_CAP, |ctx, i| {
                if i == 0 {
                    ctx.heap_mut().alloc_string("moved")
                } else {
                    Word::imm(i as i64)
                }
            });
            let receiver = a.heap_mut().fork_worker();
            a.heap_mut().share(rg, receiver).unwrap();
            (rg, addresses, receiver)
        };
        let b = std::thread::scope(|scope| {
            scope
                .spawn(move || {
                    let mut b = b;
                    // SAFETY: 受け手は移した領域とchunkだけに触り、送り手のスレッドは待っている
                    unsafe {
                        let evv = b.switch_task(Word::UNIT, receiver);
                        let s = HeapGet(&mut b, addresses[0]).unwrap();
                        b.heap_mut().decref(s).unwrap();
                        assert_eq!(HeapGet(&mut b, addresses[1]), Ok(Word::imm(1)));
                        let t = b.heap_mut().alloc_string("set");
                        HeapSet(&mut b, addresses[1], t).unwrap();
                        assert_eq!(
                            HeapSwap(&mut b, addresses[2], Word::imm(-2)),
                            Ok(Word::imm(2))
                        );
                        assert_eq!(HeapGet(&mut b, addresses[2]), Ok(Word::imm(-2)));
                        // 最初のchunkは満ちているので、次のslotは受け手のヒープの新しいchunkにある
                        let next = new_cell(&mut b, rg, Word::imm(99)).unwrap();
                        assert_eq!(chunks(&mut b, rg).len(), 2);
                        assert_eq!(HeapGet(&mut b, next), Ok(Word::imm(99)));
                        b.heap_mut().decref(rg).unwrap();
                        b.switch_task(evv, 0);
                    }
                    b
                })
                .join()
                .unwrap()
        });
        let mut b = b;
        a.reclaim();
        // SAFETY: 受け手のスレッドは終わり、IDの物体はどれも手放した
        assert_eq!(unsafe { a.heap_mut() }.retire_worker(receiver), Ok(()));
        assert_eq!(live(&mut a), before);
        a.check_invariants().unwrap();
        b.check_invariants().unwrap();
        assert!(a.leaks().is_empty());
        assert!(b.leaks().is_empty());
    }
}
