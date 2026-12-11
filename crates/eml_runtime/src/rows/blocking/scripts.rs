//! `blocking`のCの関数の受け付けと取り出しの本体を、`eml_sched`の`Scripts`のエンジンの上で呼ぶ筋書き
//! (docs/implementation/testing.mdの「`eml_runtime`の検証」)。`eml_enter`もエントリも通らないので、Miriで流せる。仮想の
//! 時計のテストのdriverは、仕事を受け付けの中で走らせる。Miriは、受け付けが小さい配列と文字列を写し、大きい物体の
//! ページの配列を留めて貸し、ハンドルのセルを仕事に持たせ、仕事がCの戻った後にそれらを落とすこと、取り出しが写しを
//! 書き戻すこと、取り消しで取る取り出しがCの返したハンドルをタスクのworkerの上で壊すことを確かめる。Cの関数の代わりは
//! slotの位置を参照外ししない。
//!
//! ファイル全体がテストだが、moduleにも`cfg(test)`を付ける。`eml_native`の`tests/placement.rs`の走査は、ファイルでなく
//! この属性でテストのコードを見分けるためである。
#![allow(unsafe_code)]

#[cfg(test)]
mod workers {
    use std::sync::Mutex;
    use std::thread;

    use eml_extern::CParam;
    use eml_heap::{Checked, Ctx, Owners, PagePin, Word};
    use eml_io::Clock;
    use eml_sched::cells::{CANCELLED, IO_CANCELLED, Raise, WOKE};
    use eml_sched::config::{RunConfig, Sched};
    use eml_sched::core::WorkerCore;
    use eml_sched::exec::Halt;
    use eml_sched::job::{EntryKind, Item, Root};
    use eml_sched::policy::Standard;
    use eml_sched::script::{Enter, Scripts};
    use eml_sched::sequence::{self, Start};

    use super::super::fixtures::{Table, keep_def, kept, made_def, noted};
    use super::super::{submit, take};
    use crate::rows::task::async_::body as tasks;
    use crate::rows::task::stream::scripts::workers::{close, host, open, row};
    use crate::rows::task::{Aside, TaskCx};
    use crate::worker::{Current, Running};

    /// 大きい物体のページに置かれる配列の要素の数。
    const LARGE: usize = 10_000;

    /// `keep`が位置を覚える番号の始まり。覚えた位置はプロセス全体で1つの表にあり、`tasks.rs`の`fill`は要素の数を
    /// 番号にするので、並んで走るテストと重ならない番号を使う。
    const KEY: usize = 400_000;

    /// 筋書きが項をまたいで持つ物体。小さい配列、大きい配列、文字列である。
    type Lent = Mutex<Option<[Word; 3]>>;

    /// `blocking`の受け付けか取り出しの本体を、`row`と同じく`cur`の項の中で呼び、答えをそのまま返す。
    ///
    /// # Safety
    /// `row`と同じ。
    unsafe fn call<R>(
        core: &mut WorkerCore<Standard>,
        ctx: &mut Ctx<Checked>,
        cur: &mut Current,
        f: impl FnOnce(&mut TaskCx<'_, Checked>) -> Result<R, Aside>,
    ) -> Result<R, Aside> {
        let mut cx = TaskCx {
            core,
            ctx,
            cur,
            spent: false,
            drivers: eml_sched::driver::DriverKind::Virtual,
            marked: &mut 0,
        };
        f(&mut cx)
    }

    /// 根のタスク1は、4つの`blocking`の呼び出しを1つずつ受け付けて`AsyncParkIo`で待ち、取り出す。1つ目は小さい
    /// `MutUnboxedArray`を写して渡し、2つ目は大きい物体のページの配列を留めてその場の位置を貸し、3つ目は文字列の中身を
    /// 写して渡す。4つ目はハンドルを返す呼び出しで、取り消しの起こしで取る。取り出しは答えを落として取り消しの失敗を
    /// 投げ、返ったハンドルはタスクのworkerのスレッドで1回だけ壊れる。runの終わりの検査は、何も残っていないことを
    /// 確かめる。
    #[test]
    fn blocking_calls_lend_copy_and_drop_on_the_owners_thread() {
        let table = Table::new(vec![
            keep_def(CParam::MutUnboxedArray),
            keep_def(CParam::Text),
            made_def(),
        ]);
        let handle = Mutex::new(None::<Word>);
        let lent: Lent = Mutex::new(None);
        let seen = Mutex::new(Vec::<String>::new());
        let enter = |core: &mut WorkerCore<Standard>, ctx: &mut Ctx<Checked>, item: Item| {
            let kind = match &item {
                Item::Root(root) => Running::Root(*root),
                Item::Entry(entry) => Running::Task(entry.cell),
                Item::Job(job) => Running::Job(job.done),
            };
            let mut cur = Current {
                kind,
                outcome: None,
                hold: None,
                rooted: false,
            };
            // 行`i`の呼び出しを受け付けて、継続`k`で待つ
            let submit_and_park = |core: &mut WorkerCore<Standard>,
                                   ctx: &mut Ctx<Checked>,
                                   cur: &mut Current,
                                   i: usize,
                                   argv: &[Word],
                                   k: i64| {
                // SAFETY: 筋書きは、ループが開いた項の中で、表の行と、項のヒープの物体か即値の引数を渡す
                unsafe {
                    let t = row(core, ctx, cur, |cx| {
                        submit(cx, table.row(i), i as u32, argv)
                    });
                    row(core, ctx, cur, |cx| tasks::AsyncParkIo(cx, t, Word::imm(k)));
                }
            };
            // SAFETY: 筋書きは、ループが開いた項の中で、その項のworkerの核と`Ctx`で行を呼び、即値か、項のヒープに
            // 作った物体か、行が返した語だけを渡す
            unsafe {
                match item {
                    Item::Root(Root::Main) => {
                        let h = row(core, ctx, &mut cur, |cx| {
                            tasks::AsyncRootStart(cx, Word::imm(1))
                        });
                        *handle.lock().unwrap() = Some(h);
                    }
                    Item::Root(Root::Result) => {
                        let h = handle.lock().unwrap().take().unwrap();
                        let value = row(core, ctx, &mut cur, |cx| tasks::AsyncRootResult(cx, h));
                        assert_eq!(value, Word::UNIT);
                    }
                    Item::Entry(entry) => {
                        let (op, wake) = open(core, ctx, &entry);
                        assert_eq!(wake, WOKE);
                        // 書き戻した小さい配列の要素と、Cが受けた位置がヒープの位置と同じかを残す
                        let look = |ctx: &mut Ctx<Checked>, w: Word, key: usize| {
                            let heap = ctx.heap();
                            let at = heap.unboxed_ptr(w).unwrap();
                            let n = heap.unboxed_len(w).unwrap();
                            let values = std::slice::from_raw_parts(at, n.min(3)).to_vec();
                            let place = kept(key as i64).unwrap() as usize;
                            seen.lock().unwrap().push(format!(
                                "{values:?} {} {}",
                                place == at.addr(),
                                PagePin::parked(at.addr())
                            ));
                        };
                        match (entry.kind, entry.word.imm_value()) {
                            (EntryKind::Start, _) => {
                                let heap = ctx.heap_mut();
                                let small = heap.alloc_unboxed(3, 5, false);
                                let large = heap.alloc_unboxed(LARGE, 6, false);
                                let text = ctx.fresh_string("abc");
                                *lent.lock().unwrap() = Some([small, large, text]);
                                let argv = [small, Word::from_bits(KEY + 1)];
                                submit_and_park(core, ctx, &mut cur, 0, &argv, 1);
                            }
                            (EntryKind::ResumeIo { .. }, 1) => {
                                let [small, large, _] = lent.lock().unwrap().unwrap();
                                let w = row(core, ctx, &mut cur, |cx| {
                                    take(cx, table.row(0), 0, op, WOKE, &[small])
                                });
                                assert_eq!(w, Word::UNIT);
                                look(ctx, small, KEY + 1);
                                let argv = [large, Word::from_bits(KEY + 2)];
                                submit_and_park(core, ctx, &mut cur, 0, &argv, 2);
                            }
                            (EntryKind::ResumeIo { .. }, 2) => {
                                let [_, large, text] = lent.lock().unwrap().unwrap();
                                row(core, ctx, &mut cur, |cx| {
                                    take(cx, table.row(0), 0, op, WOKE, &[large])
                                });
                                look(ctx, large, KEY + 2);
                                let argv = [text, Word::from_bits(KEY + 3)];
                                submit_and_park(core, ctx, &mut cur, 1, &argv, 3);
                            }
                            (EntryKind::ResumeIo { .. }, 3) => {
                                let [_, _, text] = lent.lock().unwrap().unwrap();
                                row(core, ctx, &mut cur, |cx| {
                                    take(cx, table.row(1), 1, op, WOKE, &[text])
                                });
                                let at = ctx.heap().text_payload(text).unwrap();
                                let place = kept((KEY + 3) as i64).unwrap() as usize;
                                seen.lock()
                                    .unwrap()
                                    .push(format!("text {}", place == at.addr()));
                                let argv = [Word::from_bits(9100)];
                                submit_and_park(core, ctx, &mut cur, 2, &argv, 4);
                            }
                            (EntryKind::ResumeIo { .. }, 4) => {
                                // 取り消しで再開したタスクと同じに取る
                                let answer = call(core, ctx, &mut cur, |cx| {
                                    take(cx, table.row(2), 2, op, CANCELLED, &[])
                                });
                                match answer {
                                    Err(Aside::Raise(Raise::Io { kind, message })) => {
                                        assert_eq!(kind, IO_CANCELLED);
                                        assert_eq!(message, "task was cancelled");
                                    }
                                    Ok(_) => panic!("a cancelled take answers"),
                                    Err(Aside::Fault(fault)) => panic!("a take fails: {fault}"),
                                    Err(Aside::Raise(_)) => panic!("a take raises a panic"),
                                    Err(Aside::Carried { .. }) => {
                                        panic!("a take raises a carried panic")
                                    }
                                }
                                let destroyed = noted(-9100);
                                assert_eq!(destroyed, [thread::current().id()]);
                                for w in lent.lock().unwrap().take().unwrap() {
                                    ctx.heap_mut().decref(w).unwrap();
                                }
                                row(core, ctx, &mut cur, |cx| {
                                    tasks::AsyncFinishOk(cx, Word::UNIT)
                                });
                            }
                            other => panic!("no step {other:?}"),
                        }
                        close(core, ctx, &mut cur);
                    }
                    Item::Job(_) => panic!("no compute job is forked"),
                }
            }
            Ok::<(), Halt>(())
        };
        let scripts: Vec<Box<Enter<'_, Checked, Standard>>> = vec![Box::new(
            |core: &mut WorkerCore<Standard>, ctx: &mut Ctx<Checked>, item| enter(core, ctx, item),
        )];
        let scripts = Scripts::new(|_| Standard::of(Sched::InOrder, 0), scripts);
        let config = RunConfig::new(Clock::virtual_time());
        let host = host();
        // SAFETY: 筋書きは`cells`と核を、ループが開いた項の中で、その項の`Ctx`と核と、即値か、項のヒープの物体か、
        // 行が返した語だけで使う。driverは渡さないので、runの仮想の時計が作るテストのdriverである。表は筋書きより長く
        // 生きる
        let outcome = unsafe {
            sequence::run(
                &scripts,
                Start {
                    owners: &Owners::new(),
                    host: &host,
                    config: &config,
                    driver: None,
                    session: None,
                },
            )
        };
        assert!(outcome.stop.is_none(), "{:?}", outcome.stop);
        for retiree in outcome.retired {
            let mut ctx = retiree.retired.expect("the worker keeps its context");
            assert_eq!(ctx.check_invariants(), Ok(()));
            assert!(ctx.leaks().is_empty(), "{:?}", ctx.leaks());
        }
        assert_eq!(
            *seen.lock().unwrap(),
            [
                "[5, 5, 5] false false",
                "[6, 6, 6] true false",
                "text false"
            ]
        );
    }
}
